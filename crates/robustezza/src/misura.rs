//! Misura di una sessione TERS Industry su rete simulata: tempo dal movimento del mouse
//! del tecnico allo schermo aggiornato, immagini al secondo, banda.
//! Passa dal relay vero, dal canale cifrato vero e dal controllo del flusso vero.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::rete::{self, Link};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ters_industry_core_crypto::{Signer, SoftKey};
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
    let (cx, cy) = cursor;
    for y in cy..(cy + 24).min(h) {
        for x in cx..(cx + 24).min(w) {
            let i = ((y * w + x) * 4) as usize;
            f.rgba[i..i + 3].copy_from_slice(&[255, 0, 255]);
        }
    }
    f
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
}

/// Prova `secondi` secondi su uno schermo `w`×`h` con la rete `link` tra la
/// macchina e il relay (in entrambe le direzioni).
pub async fn prova(w: u32, h: u32, link: Link, secondi: u64, moving: bool) -> Risultato {
    let ca = SoftKey::generate().unwrap();
    let anchor = TrustAnchor::new(Env::Dev, &ca.public_key());
    let crl = RevocationList::issue(Env::Dev, vec![], now() - 60, now() + DAY, &ca).unwrap();
    let mk = SoftKey::generate().unwrap();
    let tk = SoftKey::generate().unwrap();
    let mc = cert(&ca, CertKind::Machine, &mk, "MAC-0001", 1);
    let tc = cert(&ca, CertKind::Technician, &tk, "Mario Rossi", 2);

    let relay = RelayServer::bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let raddr = relay.local_addr().unwrap();
    let rcert = relay.certificate_der();
    tokio::spawn(relay.serve(Arc::new(OpenRelay)));
    // La rete scarsa è tra la macchina e il relay (in entrambe le direzioni).
    let (maddr, counters) = rete::start(raddr, link, link).await.unwrap();
    let m_rc = RelayClient::new(maddr, &rcert).unwrap();
    let t_rc = RelayClient::new(raddr, &rcert).unwrap();
    let sid = [7u8; 16];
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
    let mh = tokio::spawn(async move {
        let mut rx = m_out_rx;
        run_session(m, None, &mut rx, m_ev_tx, m_flow_run).await
    });
    let th = tokio::spawn(async move {
        let mut rx = t_out_rx;
        run_session(t, None, &mut rx, t_ev_tx, Flow::new()).await
    });

    // Macchina: il mouse sposta il cursore disegnato; un pezzo perso
    // chiede di nuovo un fotogramma intero.
    let cursor = Arc::new((AtomicU32::new(100), AtomicU32::new(100)));
    let stop = Arc::new(AtomicBool::new(false));
    let reset = Arc::new(AtomicBool::new(false));
    {
        let (cursor, reset) = (cursor.clone(), reset.clone());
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
    let mut latenze = Vec::new();
    let mut perse = 0;
    let mut k: u32 = 1;
    while misura.elapsed() < Duration::from_secs(secondi) {
        k += 1;
        let pos = (100 + (k * 397) % (w - 200), 100 + (k * 211) % (h - 200));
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
    if let Some(c) = &r.caduta {
        println!("{:<34} SESSIONE CADUTA: {c}", "");
    }
}
