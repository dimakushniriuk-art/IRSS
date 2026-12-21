//! Invio dello schermo dalla macchina, regolato dal flusso della sessione.

use irss_screen::{Encoder, FrameSource};
use irss_transport::{Flow, Outgoing};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

/// Immagini al secondo massime.
pub const MAX_FPS: u32 = 15;

/// Cattura e invia lo schermo finché `stop` o la sessione si chiude.
///
/// Si cattura solo quando la rete ha spazio per una nuova immagine: su rete
/// lenta arrivano meno immagini, ma sempre quella più recente, senza code.
/// La banda del video segue quella che la rete consegna davvero.
pub fn send_screen(
    source: &mut dyn FrameSource,
    enc: &mut Encoder,
    flow: &Flow,
    out: &mpsc::Sender<Outgoing>,
    stop: &AtomicBool,
) {
    let interval = Duration::from_millis(1000 / u64::from(MAX_FPS));
    let mut last = Instant::now() - interval;
    let mut warned = false;
    while !stop.load(Ordering::Relaxed) && !flow.is_closed() {
        let wait = interval.saturating_sub(last.elapsed());
        if !wait.is_zero() {
            std::thread::sleep(wait);
        }
        if !flow.screen_ready() {
            std::thread::sleep(Duration::from_millis(3));
            continue;
        }
        last = Instant::now();
        enc.set_bitrate(flow.bitrate());
        match source.capture().and_then(|f| enc.encode(f)) {
            Ok(msgs) => {
                for m in msgs {
                    flow.screen_submitted(m.len());
                    if out.blocking_send(Outgoing::Screen(m)).is_err() {
                        return;
                    }
                }
            }
            Err(e) if !warned => {
                eprintln!("{e}");
                warned = true;
            }
            Err(_) => {}
        }
    }
}
