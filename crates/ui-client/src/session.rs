//! Sessione sulla macchina: schermo verso il tecnico, mouse e tastiera filtrati
//! dal profilo accettato, chat nel terminale.

use irss_input::{Injector, InputEvent, InputGate, LogInjector};
use irss_proto::Profile;
use irss_screen::{Encoder, FrameSource, SyntheticSource};
use irss_transport::console::console_input;
use irss_transport::{CloseReason, Event, Outgoing, SecureChannel, run_session};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::mpsc;

/// Intervallo tra due catture (10 immagini al secondo al massimo).
const FRAME_INTERVAL: Duration = Duration::from_millis(100);

/// Da dove prendere lo schermo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenMode {
    /// Schermo vero (solo Windows).
    Real,
    /// Immagine sintetica e input solo stampato (prove su qualunque sistema).
    Synthetic,
}

#[cfg_attr(not(windows), allow(unused_variables))]
fn open_source(mode: ScreenMode) -> Result<Box<dyn FrameSource>, String> {
    #[cfg(windows)]
    if mode == ScreenMode::Real {
        return irss_screen::WindowsSource::primary()
            .map(|s| Box::new(s) as Box<dyn FrameSource>)
            .map_err(|e| e.to_string());
    }
    Ok(Box::new(SyntheticSource::new(1280, 720)))
}

#[cfg_attr(not(windows), allow(unused_variables))]
fn open_injector(mode: ScreenMode) -> Result<Box<dyn Injector>, String> {
    #[cfg(windows)]
    if mode == ScreenMode::Real {
        return irss_input::WindowsInjector::new()
            .map(|i| Box::new(i) as Box<dyn Injector>)
            .map_err(|e| e.to_string());
    }
    Ok(Box::new(LogInjector))
}

/// Fa girare la sessione finché si chiude.
pub async fn machine_session<S>(
    channel: SecureChannel<S>,
    presence: Box<dyn FnMut() -> bool + Send>,
    peer_label: &str,
    profile: Profile,
    mode: ScreenMode,
) -> CloseReason
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let (out_tx, out_rx) = mpsc::channel(8);
    let (ev_tx, mut ev_rx) = mpsc::channel(64);
    console_input(out_tx.clone());
    let stop = Arc::new(AtomicBool::new(false));

    // Cattura: un thread dedicato, con l'attesa dell'invio come freno naturale.
    let capture = {
        let stop = stop.clone();
        let out = out_tx.clone();
        std::thread::spawn(move || {
            let mut source = match open_source(mode) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("Schermo non disponibile: {e}");
                    return;
                }
            };
            let mut enc = Encoder::new();
            while !stop.load(Ordering::Relaxed) {
                let t0 = Instant::now();
                match source.capture().and_then(|f| enc.encode(f)) {
                    Ok(msgs) => {
                        for m in msgs {
                            if out.blocking_send(Outgoing::Screen(m)).is_err() {
                                return;
                            }
                        }
                    }
                    Err(e) => eprintln!("{e}"),
                }
                std::thread::sleep(FRAME_INTERVAL.saturating_sub(t0.elapsed()));
            }
        })
    };
    drop(out_tx);

    // Input: un thread dedicato che possiede filtro e iniettore.
    let (in_tx, in_rx) = std::sync::mpsc::channel::<Vec<u8>>();
    let injector = std::thread::spawn(move || {
        let mut gate = InputGate::new(profile);
        let mut inj = match open_injector(mode) {
            Ok(i) => i,
            Err(e) => {
                eprintln!("Mouse e tastiera non disponibili: {e}");
                return;
            }
        };
        let mut warned = false;
        while let Ok(bytes) = in_rx.recv() {
            let checked =
                InputEvent::from_bytes(&bytes).and_then(|ev| gate.check(ev, Instant::now()));
            match checked {
                Ok(ev) => {
                    if let Err(e) = inj.inject(&ev) {
                        eprintln!("{e}");
                    }
                }
                Err(e) if !warned => {
                    eprintln!("{e}");
                    warned = true;
                }
                Err(_) => {}
            }
        }
        for ev in gate.release_all() {
            let _ = inj.inject(&ev);
        }
    });

    let label = peer_label.to_owned();
    let events = tokio::spawn(async move {
        while let Some(ev) = ev_rx.recv().await {
            match ev {
                Event::Text(t) => println!("[{label}] {t}"),
                Event::Input(b) => {
                    if in_tx.send(b).is_err() {
                        break;
                    }
                }
                Event::Screen(_) => {}
            }
        }
    });

    let reason = run_session(channel, Some(presence), out_rx, ev_tx).await;
    stop.store(true, Ordering::Relaxed);
    let _ = events.await;
    let _ = tokio::task::spawn_blocking(move || {
        let _ = injector.join();
        let _ = capture.join();
    })
    .await;
    reason
}
