//! Misura di una sessione TERS Industry su rete simulata: tempo dal movimento del mouse
//! del tecnico allo schermo aggiornato, immagini al secondo, banda.
//! Passa dal relay vero, dal canale cifrato vero e dal controllo del flusso vero.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::rete::{self, Link};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ters_industry_core_crypto::{Signer, SoftKey};
use ters_industry_files::{FileWorker, Notice, WorkerConfig};
use ters_industry_proto::{
    CertBody, CertKind, Certificate, Env, FORMAT_VERSION, RevocationList, TrustAnchor,
};
use ters_industry_screen::{Decoder, Encoder, Frame};
use ters_industry_transport::{
    Event, Flow, OpenRelay, Outgoing, PeerIdentity, RelayClient, RelayServer, Role,
    establish_on_relay, run_session,
};
use tokio::sync::mpsc;

pub(crate) const DAY: u64 = 86_400;

pub(crate) fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

pub(crate) fn cert(
    ca: &SoftKey,
    kind: CertKind,
    key: &SoftKey,
    subject: &str,
    serial: u8,
) -> Certificate {
    Certificate::issue(
        CertBody {
            v: FORMAT_VERSION,
            env: Env::Dev,
            kind,
            serial: [serial; 16],
            subject: subject.into(),
            person_id: "prs-stabile".into(),
            organization: "Cliente Srl".into(),
            company: String::new(),
            customers: vec!["Cliente Srl".into()],
            key_serial: "SIM".into(),
            public_key: key.public_key().to_sec1(),
            not_before: now() - DAY,
            not_after: now() + DAY,
            issuer: [0; 8],
        },
        ca,
    )
    .unwrap()
}

/// Schermo di prova: testo fisso, una finestra trascinata, il cursore
/// (quadrato magenta) dove il tecnico ha mosso il mouse.
fn scena(w: u32, h: u32, t: u32, cursor: (u32, u32), moving: bool) -> Frame {
    let mut f = Frame::black(w, h);
    let off = if moving { t * 6 } else { 0 };
    let (bw, bh) = (w / 3, h * 3 / 8);
    let (bx, by) = ((w / 10 + off) % (w - bw), h / 5);
    for y in 0..h {
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            let mut c = [40u8, 60, 90];
            if y % 18 < 12 && (x * 7 + y * 3) % 11 < 6 && x % 300 < 260 {
                c = [235, 235, 235];
            }
            if x >= bx && x < bx + bw && y >= by && y < by + bh {
                c = if (y - by) % 20 < 14 && (x + y) % 9 < 5 {
                    [20, 20, 20]
                } else {
                    [245, 245, 240]
                };
            }
            f.rgba[i..i + 3].copy_from_slice(&c);
        }
    }
    segna(&mut f, cursor);
    f
}

fn segna(f: &mut Frame, (cx, cy): (u32, u32)) {
    for y in cy..(cy + 24).min(f.height) {
        for x in cx..(cx + 24).min(f.width) {
            let i = ((y * f.width + x) * 4) as usize;
            f.rgba[i..i + 3].copy_from_slice(&[255, 0, 255]);
        }
    }
}

/// Caratteri di prova: ogni casella 8×16 è una lettera diversa, come in un testo vero.
fn inchiostro(pagina: u32, x: u32, y: u32) -> u8 {
    let (cx, cy) = (x / 8, y / 16);
    let mut n =
        (cx / 9).wrapping_mul(7919) ^ cy.wrapping_mul(104_729) ^ pagina.wrapping_mul(15_485);
    n = (n ^ (n >> 13)).wrapping_mul(0x5bd1_e995);
    n ^= n >> 15;
    // Parole di lunghezza diversa e righe che finiscono prima.
    if cx % 9 > n % 9 || cx > 60 + (n % 2) * 60 + (cy * 37 + pagina) % 90 {
        return 255;
    }
    let mut g = (n.wrapping_add(cx * 31)) % 60;
    g = (g + 1).wrapping_mul(0x9e37_79b9);
    let bit = (x % 8) / 2 + ((y % 16) / 3) * 4;
    if x % 8 == 7 || y % 16 > 11 || (g >> bit) & 1 == 0 {
        255
    } else if x.is_multiple_of(2) {
        30
    } else {
        120
    }
}

/// Programma da ufficio fermo: barra, menu a sinistra e una pagina di testo che
/// cambia solo quando il mouse passa in un'altra fascia dello schermo.
fn ufficio(w: u32, h: u32, cursor: (u32, u32)) -> Frame {
    let mut f = Frame::black(w, h);
    let pagina = fascia(h, cursor.1);
    for y in 0..h {
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            let c = if y < 40 {
                [32, 60, 110]
            } else if x < 200 {
                let v = inchiostro(99, x, y);
                [v / 4 * 3, v / 5 * 4, v / 8 * 7]
            } else {
                [inchiostro(pagina, x, y); 3]
            };
            f.rgba[i..i + 3].copy_from_slice(&c);
        }
    }
    segna(&mut f, cursor);
    f
}

fn fascia(h: u32, y: u32) -> u32 {
    y / (h / 4).max(1)
}

/// Identità dello schermo quando si muove solo il mouse.
#[derive(Debug, Clone, Default)]
pub struct Qualita {
    /// Per ogni movimento: millesimi di punti diversi dal PC del cliente nel
    /// momento in cui il mouse si vede nella posizione nuova.
    pub sporco: Vec<f64>,
    /// Per ogni pagina nuova: tempo fino allo schermo identico punto per punto.
    pub pagine: Vec<Duration>,
    /// Pagine non ancora identiche dopo dieci secondi.
    pub mancate: usize,
}

fn diversi(a: &Frame, b: &Frame) -> f64 {
    if a.rgba.len() != b.rgba.len() {
        return 1000.0;
    }
    let n = a
        .rgba
        .chunks_exact(4)
        .zip(b.rgba.chunks_exact(4))
        .filter(|(a, b)| a[..3] != b[..3])
        .count();
    n as f64 * 4000.0 / a.rgba.len() as f64
}

struct Scena {
    w: u32,
    h: u32,
    t: u32,
    cursor: Arc<(AtomicU32, AtomicU32)>,
    moving: bool,
}

impl ters_industry_screen::FrameSource for Scena {
    fn capture(&mut self) -> Result<Frame, ters_industry_screen::ScreenError> {
        let c = (
            self.cursor.0.load(Ordering::SeqCst),
            self.cursor.1.load(Ordering::SeqCst),
        );
        self.t += 1;
        if !self.moving {
            return Ok(ufficio(self.w, self.h, c));
        }
        Ok(scena(self.w, self.h, self.t, c, self.moving))
    }
}

fn cursor_at(f: &Frame, (x, y): (u32, u32)) -> bool {
    let i = (((y + 12) * f.width + x + 12) * 4) as usize;
    f.rgba.len() > i + 2 && f.rgba[i] > 190 && f.rgba[i + 1] < 90 && f.rgba[i + 2] > 190
}

/// Risultato di una prova.
#[derive(Debug, Clone)]
pub struct Risultato {
    /// Tempo fino alla prima immagine.
    pub prima: Duration,
    /// Motivo, se la sessione è caduta.
    pub caduta: Option<String>,
    /// Tempi mouse → schermo.
    pub latenze: Vec<Duration>,
    /// Movimenti mai visti entro 5 s.
    pub perse: usize,
    /// Immagini ricevute.
    pub immagini: u64,
    /// Durata della misura.
    pub secondi: f64,
    /// Byte dalla macchina al relay.
    pub byte_giu: u64,
    /// Byte dei file arrivati interi al tecnico durante la misura.
    pub byte_file: u64,
    /// Identità dell'immagine, misurata solo con lo schermo fermo.
    pub qualita: Qualita,
}

/// Relay e rete della sede del cliente, comuni a più sessioni.
pub struct Sede {
    relay: std::net::SocketAddr,
    cert: Vec<u8>,
    macchina: std::net::SocketAddr,
    contatori: Arc<rete::Counters>,
}

impl Sede {
    /// Accende un relay e mette `link` tra la sede e il relay, nei due sensi.
    pub async fn apri(link: Link) -> Self {
        let relay = RelayServer::bind("127.0.0.1:0".parse().unwrap()).unwrap();
        let raddr = relay.local_addr().unwrap();
        let cert = relay.certificate_der();
        tokio::spawn(relay.serve(Arc::new(OpenRelay)));
        let (macchina, contatori) = rete::start(raddr, link, link).await.unwrap();
        Self {
            relay: raddr,
            cert,
            macchina,
            contatori,
        }
    }

    /// Traffico di un telefono sulla stessa linea della sede, finché `stop`.
    pub async fn telefono(&self, bit_al_secondo: u64, stop: Arc<AtomicBool>) {
        let udp = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let pacchetto = [0u8; 1100];
        let ogni = Duration::from_secs_f64(1100.0 * 8.0 / bit_al_secondo as f64);
        let mut passo = tokio::time::interval(ogni);
        while !stop.load(Ordering::Relaxed) {
            passo.tick().await;
            let _ = udp.send_to(&pacchetto, self.macchina).await;
        }
    }
}

/// Prova `secondi` secondi su uno schermo `w`×`h` con la rete `link` tra la
/// macchina e il relay (in entrambe le direzioni).
pub async fn prova(w: u32, h: u32, link: Link, secondi: u64, moving: bool) -> Risultato {
    let sede = Sede::apri(link).await;
    prova_in_sede(&sede, [7; 16], (w, h), secondi, moving, None).await
}

/// Come [`prova`], dentro una sede già aperta. Con `file` la macchina manda quel
/// file al tecnico, di continuo, mentre si misura.
pub async fn prova_in_sede(
    sede: &Sede,
    sid: [u8; 16],
    (w, h): (u32, u32),
    secondi: u64,
    moving: bool,
    file: Option<std::path::PathBuf>,
) -> Risultato {
    let ca = SoftKey::generate().unwrap();
    let anchor = TrustAnchor::new(Env::Dev, &ca.public_key());
    let crl = RevocationList::issue(Env::Dev, vec![], now() - 60, now() + DAY, &ca).unwrap();
    let mk = SoftKey::generate().unwrap();
    let tk = SoftKey::generate().unwrap();
    let mc = cert(&ca, CertKind::Machine, &mk, "MAC-0001", 1);
    let tc = cert(&ca, CertKind::Technician, &tk, "Mario Rossi", 2);

    let counters = sede.contatori.clone();
    let m_rc = RelayClient::new(sede.macchina, &sede.cert).unwrap();
    let t_rc = RelayClient::new(sede.relay, &sede.cert).unwrap();
    let (m_io, t_io) = tokio::join!(m_rc.open(sid, 1, [0; 16]), t_rc.open(sid, 2, [0; 16]));
    let m_id = PeerIdentity {
        anchor: &anchor,
        next_anchor: None,
        crl: &crl,
        my_cert: &mc,
        signer: &mk,
        expect_subject: "Mario Rossi",
        expect_org: None,
    };
    let t_id = PeerIdentity {
        anchor: &anchor,
        next_anchor: None,
        crl: &crl,
        my_cert: &tc,
        signer: &tk,
        expect_subject: "MAC-0001",
        expect_org: None,
    };
    let (m, t) = tokio::join!(
        establish_on_relay(m_io.unwrap(), Role::Machine, sid, &m_id, now()),
        establish_on_relay(t_io.unwrap(), Role::Technician, sid, &t_id, now())
    );
    let (m, t) = (m.unwrap(), t.unwrap());

    let (m_out, m_out_rx) = mpsc::channel(8);
    let (m_ev_tx, mut m_ev) = mpsc::channel(64);
    let (t_out, t_out_rx) = mpsc::channel(8);
    let (t_ev_tx, mut t_ev) = mpsc::channel(64);
    let m_flow = Flow::new();
    let m_flow_run = m_flow.clone();
    let t_flow = Flow::new();
    let t_flow_run = t_flow.clone();
    let mh = tokio::spawn(async move {
        let mut rx = m_out_rx;
        run_session(m, None, &mut rx, m_ev_tx, m_flow_run).await
    });
    let th = tokio::spawn(async move {
        let mut rx = t_out_rx;
        run_session(t, None, &mut rx, t_ev_tx, t_flow_run).await
    });

    // File veri sullo stesso canale dello schermo.
    let dir = tempfile::tempdir().unwrap();
    let byte_file = Arc::new(std::sync::atomic::AtomicU64::new(0));
    let lavoratore = |nome: &str, flow: Flow, out: mpsc::Sender<Outgoing>| {
        let arrivati = byte_file.clone();
        let (fatto_tx, fatto) = std::sync::mpsc::channel();
        let (w, _) = FileWorker::spawn(
            WorkerConfig {
                dest: dir.path().join(nome),
                allowed: true,
                serve: true,
                log: None,
            },
            Box::new(move |b| {
                flow.wait_file_room() && out.blocking_send(Outgoing::File(b)).is_ok()
            }),
            Box::new(move |n| match n {
                Notice::Received { record, .. } => {
                    arrivati.fetch_add(record.size, Ordering::Relaxed);
                }
                Notice::Sent(_) | Notice::Failed { .. } => {
                    let _ = fatto_tx.send(());
                }
                _ => {}
            }),
        );
        (w, fatto)
    };
    let (m_file, m_fatto) = lavoratore("macchina", m_flow.clone(), m_out.clone());
    let (t_file, _t_fatto) = lavoratore("tecnico", t_flow.clone(), t_out.clone());

    // Macchina: il mouse sposta il cursore disegnato; un pezzo perso
    // chiede di nuovo un fotogramma intero.
    let cursor = Arc::new((AtomicU32::new(100), AtomicU32::new(100)));
    let stop = Arc::new(AtomicBool::new(false));
    let reset = Arc::new(AtomicBool::new(false));
    {
        let (cursor, reset, m_file) = (cursor.clone(), reset.clone(), m_file.clone());
        tokio::spawn(async move {
            while let Some(ev) = m_ev.recv().await {
                match ev {
                    Event::Input(b) => {
                        if let Ok(ters_industry_input::InputEvent::MouseMove { x, y }) =
                            ters_industry_input::InputEvent::from_bytes(&b)
                        {
                            cursor.0.store(x as u32, Ordering::SeqCst);
                            cursor.1.store(y as u32, Ordering::SeqCst);
                        }
                    }
                    Event::Ctrl(b) if b == b"need-full" => {
                        reset.store(true, Ordering::Relaxed);
                    }
                    Event::File(b) => m_file.incoming(b),
                    _ => {}
                }
            }
        });
    }
    let capture = {
        let (stop, reset, cursor, out, flow) = (
            stop.clone(),
            reset.clone(),
            cursor.clone(),
            m_out.clone(),
            m_flow.clone(),
        );
        std::thread::spawn(move || {
            let mut src = Scena {
                w,
                h,
                t: 0,
                cursor,
                moving,
            };
            let mut enc = Encoder::video(ters_industry_ui_common::MAX_FPS, flow.bitrate());
            let (_sel_tx, sel_rx) = std::sync::mpsc::channel();
            let video = AtomicBool::new(true);
            ters_industry_ui_common::send_screen(
                &mut src,
                &mut enc,
                &flow,
                &out,
                &ters_industry_ui_common::ScreenCtl {
                    stop: &stop,
                    reset: &reset,
                    select: &sel_rx,
                    video: &video,
                    frame_ready: None,
                },
                |_| {},
            );
        })
    };

    // Tecnico: decodifica e misura.
    let frame = Arc::new(Mutex::new(None::<Frame>));
    let decoded = Arc::new(AtomicU32::new(0));
    {
        let (frame, decoded, t_out) = (frame.clone(), decoded.clone(), t_out.clone());
        tokio::spawn(async move {
            let mut dec = Decoder::new();
            while let Some(ev) = t_ev.recv().await {
                match ev {
                    Event::Screen(b) => match dec.apply(&b) {
                        Ok(true) => {
                            decoded.fetch_add(1, Ordering::Relaxed);
                            *frame.lock().unwrap() = dec.frame().cloned();
                        }
                        Ok(false) => {}
                        Err(_) => {
                            dec.reset();
                            let _ = t_out.try_send(Outgoing::Ctrl(b"need-full".to_vec()));
                        }
                    },
                    Event::Ctrl(b) if b == b"need-full" => dec.reset(),
                    Event::File(b) => t_file.incoming(b),
                    _ => {}
                }
            }
        });
    }
    // Attesa della prima immagine.
    let start = Instant::now();
    while frame.lock().unwrap().is_none() && start.elapsed() < Duration::from_secs(30) {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let prima = start.elapsed();
    let d0 = decoded.load(Ordering::Relaxed);
    // Banda dalla macchina verso il relay (schermo e conferme).
    let b0 = counters.up_bytes.load(Ordering::Relaxed);
    let misura = Instant::now();
    if let Some(file) = file {
        let stop = stop.clone();
        std::thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                m_file.send_file(file.clone());
                if m_fatto.recv_timeout(Duration::from_secs(120)).is_err() {
                    break;
                }
            }
        });
    }
    let mut latenze = Vec::new();
    let mut perse = 0;
    let mut k: u32 = 1;
    let mut qualita = Qualita::default();
    let mut pagina = fascia(h, 100);
    while misura.elapsed() < Duration::from_secs(secondi) {
        k += 1;
        let mut pos = (100 + (k * 397) % (w - 200), 100 + (k * 211) % (h - 200));
        if !moving {
            // Quattro movimenti nella stessa pagina, poi un'altra pagina.
            pos.1 = (k / 4 % 4) * (h / 4) + 10 + (k * 7) % 40;
        }
        let ev = ters_industry_input::InputEvent::MouseMove {
            x: pos.0 as u16,
            y: pos.1 as u16,
        };
        let t0 = Instant::now();
        if t_out.send(Outgoing::Input(ev.to_bytes())).await.is_err() {
            break;
        }
        loop {
            let seen = frame
                .lock()
                .unwrap()
                .as_ref()
                .is_some_and(|f| cursor_at(f, pos));
            if seen {
                latenze.push(t0.elapsed());
                break;
            }
            if t0.elapsed() > Duration::from_secs(5) {
                perse += 1;
                break;
            }
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
        if !moving {
            let vero = ufficio(w, h, pos);
            let quanto = || {
                frame
                    .lock()
                    .unwrap()
                    .as_ref()
                    .map_or(1000.0, |f| diversi(f, &vero))
            };
            let adesso = quanto();
            if fascia(h, pos.1) == pagina && latenze.len() > 4 {
                qualita.sporco.push(adesso);
            }
            let mut resta = adesso;
            while resta > 0.0 && t0.elapsed() < Duration::from_secs(10) {
                tokio::time::sleep(Duration::from_millis(5)).await;
                resta = quanto();
            }
            if resta > 0.0 {
                qualita.mancate += 1;
            } else if fascia(h, pos.1) != pagina {
                qualita.pagine.push(t0.elapsed());
            }
            pagina = fascia(h, pos.1);
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    let secs = misura.elapsed().as_secs_f64();
    let caduta = if th.is_finished() {
        Some(format!(
            "tecnico: {}; macchina: {}",
            th.await.map_or("?".into(), |r| r.to_string()),
            if mh.is_finished() {
                mh.await.map_or("?".into(), |r| r.to_string())
            } else {
                "aperta".into()
            }
        ))
    } else {
        None
    };
    let r = Risultato {
        prima,
        caduta,
        latenze,
        perse,
        immagini: (decoded.load(Ordering::Relaxed) - d0) as u64,
        secondi: secs,
        qualita,
        byte_file: byte_file.load(Ordering::Relaxed),
        byte_giu: counters.up_bytes.load(Ordering::Relaxed) - b0,
    };
    stop.store(true, Ordering::Relaxed);
    let _ = t_out.send(Outgoing::End).await;
    drop(m_out);
    let _ = tokio::task::spawn_blocking(move || capture.join()).await;
    r
}

impl Risultato {
    /// Quantile dei tempi mouse → schermo (0.5 = mediana).
    pub fn quantile(&self, p: f64) -> Option<Duration> {
        let mut l = self.latenze.clone();
        l.sort();
        l.get(((l.len() as f64 - 1.0) * p).round() as usize)
            .copied()
    }
}

/// Riga di riepilogo.
pub fn stampa(nome: &str, r: &Risultato) {
    let prima = r.prima;
    let mut l = r.latenze.clone();
    l.sort();
    let q = |p: f64| {
        l.get(((l.len() as f64 - 1.0) * p).round() as usize)
            .map_or("-".to_string(), |d| format!("{} ms", d.as_millis()))
    };
    println!(
        "{nome:<34} prima immagine {:>5} ms | mouse→schermo mediana {:>8} p95 {:>8} non visti {} | {:>4.1} img/s | {:>5.2} Mbit/s",
        prima.as_millis(),
        q(0.5),
        q(0.95),
        r.perse,
        r.immagini as f64 / r.secondi,
        r.byte_giu as f64 * 8.0 / r.secondi / 1e6
    );
    let s = &r.qualita;
    if !s.sporco.is_empty() {
        let peggio = s.sporco.iter().copied().fold(0.0, f64::max);
        let mut p = s.pagine.clone();
        p.sort();
        println!(
            "{:<34} solo mouse: punti diversi al massimo {:.2} per mille su {} movimenti | pagina nuova identica in {} ms (mediana), {} ms (peggiore), mancate {}",
            "",
            peggio,
            s.sporco.len(),
            p.get(p.len() / 2).map_or(0, Duration::as_millis),
            p.last().map_or(0, Duration::as_millis),
            s.mancate
        );
    }
    if let Some(c) = &r.caduta {
        println!("{:<34} SESSIONE CADUTA: {c}", "");
    }
}
