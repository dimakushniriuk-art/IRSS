//! Invio dello schermo dalla macchina, regolato dal flusso della sessione.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};
use ters_industry_screen::{Encoder, FrameSource, MonitorInfo, ScreenCtrl};
use ters_industry_transport::{Flow, Outgoing};
use tokio::sync::mpsc;

/// Immagini al secondo massime.
pub const MAX_FPS: u32 = 30;

/// Segnali della sessione verso il thread di cattura.
pub struct ScreenCtl<'a> {
    /// Fine sessione.
    pub stop: &'a AtomicBool,
    /// Chiede un fotogramma intero.
    pub reset: &'a AtomicBool,
    /// Schermo scelto dal tecnico.
    pub select: &'a Receiver<u32>,
    /// Falso: si tiene il collegamento ma non si invia lo schermo.
    pub video: &'a AtomicBool,
    /// Diventa vero dopo il primo fotogramma inviato. Assente se non serve.
    pub frame_ready: Option<&'a AtomicBool>,
}

/// Cattura e invia lo schermo finché `stop` o la sessione si chiude.
///
/// Si cattura solo quando la rete ha spazio per una nuova immagine: su rete
/// lenta arrivano meno immagini, ma sempre quella più recente, senza code.
/// Ogni immagine riceve i byte che la linea porta adesso: finché bastano, il
/// tecnico vede gli stessi pixel del cliente.
///
/// `on_monitor` riceve origine e dimensione dello schermo in uso (per il mouse).
pub fn send_screen(
    source: &mut dyn FrameSource,
    enc: &mut Encoder,
    flow: &Flow,
    out: &mpsc::Sender<Outgoing>,
    ctl: &ScreenCtl<'_>,
    mut on_monitor: impl FnMut(&MonitorInfo),
) {
    let ScreenCtl {
        stop,
        reset,
        select,
        video,
        frame_ready,
    } = *ctl;
    announce(source, out, &mut on_monitor);
    let interval = Duration::from_millis(1000 / u64::from(MAX_FPS));
    let mut last = Instant::now() - interval;
    let mut warned = false;
    let mut last_mon = Some(source.current());
    let mut last_list = source.monitors();
    while !stop.load(Ordering::Relaxed) && !flow.is_closed() {
        while let Ok(id) = select.try_recv() {
            if source.select(id).is_ok() {
                reset.store(true, Ordering::Relaxed);
            }
        }
        let list = source.monitors();
        if list != last_list {
            if !list.iter().any(|m| m.id == source.current())
                && let Some(first) = list.first()
            {
                let _ = source.select(first.id);
                reset.store(true, Ordering::Relaxed);
            }
            announce(source, out, &mut on_monitor);
            last_list = list;
            last_mon = Some(source.current());
        }
        let wait = interval.saturating_sub(last.elapsed());
        if !wait.is_zero() {
            std::thread::sleep(wait);
        }
        if !video.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(20));
            continue;
        }
        if !flow.screen_ready() {
            std::thread::sleep(Duration::from_millis(3));
            continue;
        }
        last = Instant::now();
        if reset.swap(false, Ordering::Relaxed) {
            enc.reset();
            if let Some(ready) = frame_ready {
                ready.store(false, Ordering::Relaxed);
            }
        }
        enc.set_bitrate(flow.bitrate());
        enc.set_spazio(flow.spazio());
        let cur = source.current();
        if last_mon != Some(cur) {
            enc.reset();
            last_mon = Some(cur);
            announce(source, out, &mut on_monitor);
        }
        let nuova = source.capture_nuova();
        enc.set_puntatore(source.cursor());
        let msgs = nuova.and_then(|f| match f {
            Some(f) => enc.encode(f),
            None => enc.continua(),
        });
        match msgs {
            Ok(msgs) => {
                for m in msgs {
                    flow.screen_submitted(m.len());
                    if stop.load(Ordering::Relaxed) || flow.is_closed() {
                        return;
                    }
                    if out.blocking_send(Outgoing::Screen(m)).is_err() {
                        return;
                    }
                    if let Some(ready) = frame_ready {
                        ready.store(true, Ordering::Relaxed);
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

fn announce(
    source: &dyn FrameSource,
    out: &mpsc::Sender<Outgoing>,
    on_monitor: &mut impl FnMut(&MonitorInfo),
) {
    let list = source.monitors();
    if let Some(m) = list.iter().find(|m| m.id == source.current()) {
        on_monitor(m);
    }
    let _ = out.blocking_send(Outgoing::Ctrl(ScreenCtrl::Monitors(list).to_bytes()));
}
