//! Prova del collegamento con il telefono senza centralino: questo programma fa
//! da tecnico e da piccolo server web su 127.0.0.1.
//!
//! ```text
//! cargo run -p ters-industry-phone --example prova-telefono -- [secondi]
//! ```
//!
//! Stampa l'indirizzo da aprire (con un browser vero o con
//! `scripts/prova-telefono.mjs`, che usa una fotocamera finta), invia al
//! telefono un tono a 440 Hz e alla fine scrive quante immagini e quanti
//! pacchetti audio sono arrivati.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream, UdpSocket};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use ters_industry_phone::{Certificato, Collegamento, Evento, Invito, PAGINA, g711};

type Offerta = (String, Vec<u8>, mpsc::Sender<Result<String, String>>);

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let secondi: u64 = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(20);
    let cert = Certificato::nuovo()?;
    let invito = Invito::nuovo(cert.impronta)?;
    let web = TcpListener::bind("127.0.0.1:0")?;
    let udp = UdpSocket::bind("127.0.0.1:0")?;
    let locale = udp.local_addr()?;
    println!(
        "INDIRIZZO {}",
        invito.indirizzo(&format!("http://{}", web.local_addr()?))
    );
    let (tx, rx) = mpsc::channel::<Offerta>();
    let id = invito.id_testo();
    std::thread::spawn(move || {
        for s in web.incoming().flatten() {
            let tx = tx.clone();
            let id = id.clone();
            std::thread::spawn(move || {
                let _ = http(s, &id, &tx);
            });
        }
    });

    // Attende l'offerta del telefono.
    let (sdp, mac, risposta) = rx.recv_timeout(Duration::from_secs(secondi))?;
    let now = Instant::now();
    let (mut c, answer) = match Collegamento::accetta(&cert, &invito, &sdp, &mac, locale, now) {
        Ok(v) => v,
        Err(e) => {
            let _ = risposta.send(Err(e.to_string()));
            return Err(e.into());
        }
    };
    risposta.send(Ok(answer))?;

    let fine = Instant::now() + Duration::from_secs(secondi);
    let mut buf = vec![0u8; 2000];
    let mut prossimo_audio = Instant::now();
    let mut fase = 0f64;
    let mut collegato = false;
    let mut dimensioni = (0, 0);
    let mut audio_rx = 0usize;
    while Instant::now() < fine && !c.chiuso() {
        while let Some(e) = c.prossimo() {
            match e {
                Evento::Invia { a, dati, .. } => {
                    let _ = udp.send_to(&dati, a);
                }
                Evento::Collegato => {
                    collegato = true;
                    println!("COLLEGATO");
                }
                Evento::Immagine(f) => {
                    dimensioni = (f.width, f.height);
                    if let Ok(percorso) = std::env::var("SALVA_IMMAGINE") {
                        // Ultima immagine ricevuta in formato PPM, per controllarla a occhio.
                        let mut ppm = format!("P6 {} {} 255\n", f.width, f.height).into_bytes();
                        for px in f.rgba.chunks_exact(4) {
                            ppm.extend_from_slice(&px[..3]);
                        }
                        let _ = std::fs::write(percorso, ppm);
                    }
                }
                Evento::Audio(pcm) => audio_rx += pcm.len(),
                Evento::Chiuso => println!("CHIUSO"),
            }
        }
        let now = Instant::now();
        if collegato && now >= prossimo_audio {
            // Tono a 440 Hz verso il telefono, 20 ms alla volta.
            let pcm: Vec<i16> = (0..g711::CAMPIONI_20MS)
                .map(|_| {
                    fase += 2.0 * std::f64::consts::PI * 440.0 / g711::FREQUENZA as f64;
                    (fase.sin() * 8000.0) as i16
                })
                .collect();
            c.invia_audio(&pcm, now);
            prossimo_audio += Duration::from_millis(20);
            continue;
        }
        let attesa = c
            .scadenza()
            .min(prossimo_audio.max(now + Duration::from_millis(1)))
            .saturating_duration_since(now)
            .clamp(Duration::from_millis(1), Duration::from_millis(20));
        udp.set_read_timeout(Some(attesa))?;
        match udp.recv_from(&mut buf) {
            Ok((n, da)) => c.ricevi(da, &buf[..n], Instant::now()),
            Err(_) => c.tempo(Instant::now()),
        }
    }
    println!(
        "RISULTATO immagini={} dimensioni={}x{} audio_campioni={} pacchetti_audio={}",
        c.immagini, dimensioni.0, dimensioni.1, audio_rx, c.pacchetti_audio
    );
    Ok(())
}

/// Piccolissimo server HTTP solo per questa prova.
fn http(
    mut s: TcpStream,
    id: &str,
    tx: &mpsc::Sender<Offerta>,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut r = BufReader::new(s.try_clone()?);
    let mut prima = String::new();
    r.read_line(&mut prima)?;
    let mut lunghezza = 0usize;
    loop {
        let mut riga = String::new();
        r.read_line(&mut riga)?;
        if riga.trim().is_empty() {
            break;
        }
        if let Some(v) = riga.to_ascii_lowercase().strip_prefix("content-length:") {
            lunghezza = v.trim().parse()?;
        }
    }
    let mut corpo = vec![0u8; lunghezza.min(64 * 1024)];
    r.read_exact(&mut corpo)?;
    let (stato, tipo, testo) = if prima.starts_with("GET /t ") {
        ("200 OK", "text/html; charset=utf-8", PAGINA.to_string())
    } else if prima.starts_with("POST /api/telefono/offerta ") {
        let v: serde_json::Value = serde_json::from_slice(&corpo)?;
        let (Some(i), Some(sdp), Some(mac)) =
            (v["id"].as_str(), v["sdp"].as_str(), v["mac"].as_str())
        else {
            return Err("richiesta".into());
        };
        if i != id {
            ("404 Not Found", "text/plain", "id".into())
        } else {
            let (rtx, rrx) = mpsc::channel();
            tx.send((
                sdp.to_string(),
                ters_industry_phone::invito::da_base64url(mac)?,
                rtx,
            ))?;
            match rrx.recv_timeout(Duration::from_secs(10))? {
                Ok(a) => (
                    "200 OK",
                    "application/json",
                    serde_json::json!({ "sdp": a }).to_string(),
                ),
                Err(e) => ("403 Forbidden", "text/plain", e),
            }
        }
    } else {
        ("404 Not Found", "text/plain", "?".into())
    };
    write!(
        s,
        "HTTP/1.1 {stato}\r\nContent-Type: {tipo}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{testo}",
        testo.len()
    )?;
    Ok(())
}
