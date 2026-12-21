//! Sessione sulla macchina: schermo verso il tecnico, mouse e tastiera filtrati
//! dal profilo accettato, chat nel terminale.

use irss_chat::{Chat, ChatEvent, ChatWire, Side};
use irss_files::{FileWorker, Notice, WorkerConfig};
use irss_input::{Injector, InputEvent, InputGate, LogInjector};
use irss_proto::Profile;
use irss_screen::{Encoder, FrameSource, SyntheticSource};
use irss_transport::console::console_lines;
use irss_transport::{CloseReason, Event, Outgoing, SecureChannel, run_session};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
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

/// Testo di aiuto dei comandi nel terminale del cliente.
pub const COMMANDS: &str = " Comandi: testo + Invio = chat · /ok N = confermo l'istruzione N · \
/invia PERCORSO = invia un file · /fine = Termina";

fn print_notice(n: Notice) {
    match n {
        Notice::Incoming {
            name,
            size,
            executable,
            resumed,
        } => {
            let r = if resumed { " (ripresa)" } else { "" };
            println!("[file] In arrivo dal tecnico: {name} ({size} byte){r}");
            if executable {
                println!(
                    "[file] ATTENZIONE: è un programma eseguibile. Aprilo solo se sei sicuro."
                );
            }
        }
        Notice::Progress {
            name,
            percent,
            outgoing,
        } => {
            let d = if outgoing { "inviato" } else { "ricevuto" };
            println!("[file] {name}: {d} {percent}%");
        }
        Notice::Received { path, record } => println!(
            "[file] Ricevuto e verificato: {} (SHA-256 {})",
            path.display(),
            record.sha256
        ),
        Notice::Sent(r) => println!(
            "[file] Inviato e verificato: {} (SHA-256 {})",
            r.name, r.sha256
        ),
        Notice::Failed { name, reason } => println!("[file] Non riuscito: {name}: {reason}"),
    }
}

/// Fa girare la sessione finché si chiude.
pub async fn machine_session<S>(
    channel: SecureChannel<S>,
    presence: Box<dyn FnMut() -> bool + Send>,
    peer_label: &str,
    profile: Profile,
    mode: ScreenMode,
    files_dir: PathBuf,
) -> CloseReason
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let (out_tx, out_rx) = mpsc::channel(8);
    let (ev_tx, mut ev_rx) = mpsc::channel(64);
    let chat = Arc::new(Mutex::new(Chat::new(Side::Machine, "it")));

    // File: consentiti solo se il cliente li ha concessi.
    let (files, files_thread) = {
        let out = out_tx.clone();
        FileWorker::spawn(
            WorkerConfig {
                log: Some(files_dir.join("registro-file.log")),
                dest: files_dir,
                allowed: profile.files,
            },
            Box::new(move |b| out.blocking_send(Outgoing::File(b)).is_ok()),
            Box::new(print_notice),
        )
    };

    // Comandi digitati dal cliente.
    let (line_tx, mut line_rx) = mpsc::channel::<String>(16);
    console_lines(line_tx);
    let commands = {
        let out = out_tx.clone();
        let chat = chat.clone();
        let files = files.clone();
        tokio::spawn(async move {
            while let Some(line) = line_rx.recv().await {
                let msg = if line == "/fine" {
                    let _ = out.send(Outgoing::End).await;
                    break;
                } else if let Some(p) = line.strip_prefix("/invia ") {
                    files.send_file(PathBuf::from(p.trim().trim_matches('"')));
                    continue;
                } else if let Some(n) = line.strip_prefix("/ok") {
                    let r = n
                        .trim()
                        .parse::<u32>()
                        .map_err(|_| irss_chat::ChatError::NothingToConfirm)
                        .and_then(|id| {
                            chat.lock()
                                .map_err(|_| irss_chat::ChatError::Invalid)?
                                .confirm(id)
                        });
                    if r.is_ok() {
                        println!("[chat] Conferma inviata al tecnico.");
                    }
                    r
                } else if line.starts_with('/') {
                    println!("{COMMANDS}");
                    continue;
                } else if line.is_empty() {
                    continue;
                } else {
                    chat.lock()
                        .map_err(|_| irss_chat::ChatError::Invalid)
                        .and_then(|mut c| c.compose(&line, false).map(|(_, w)| w))
                };
                match msg {
                    Ok(w) => {
                        if out.send(Outgoing::Chat(w.to_bytes())).await.is_err() {
                            break;
                        }
                    }
                    Err(e) => println!("[chat] {e}"),
                }
            }
        })
    };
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
                Event::Chat(b) => {
                    let r = ChatWire::from_bytes(&b).and_then(|w| {
                        chat.lock()
                            .map_err(|_| irss_chat::ChatError::Invalid)?
                            .receive(w)
                    });
                    match r {
                        Ok(ChatEvent::Message {
                            id,
                            text,
                            critical: true,
                            ..
                        }) => {
                            println!("!!! ISTRUZIONE CRITICA n.{id} da {label}: {text}");
                            println!("!!! Quando hai capito scrivi /ok {id} e premi Invio.");
                        }
                        Ok(ChatEvent::Message { text, .. }) => println!("[{label}] {text}"),
                        Ok(ChatEvent::Safety { id, text, .. }) => {
                            println!("!!! SICUREZZA n.{id}: {text}");
                            println!("!!! Quando hai capito scrivi /ok {id} e premi Invio.");
                        }
                        Ok(ChatEvent::Confirmed { .. }) => {}
                        Err(e) => println!("[chat] messaggio ignorato: {e}"),
                    }
                }
                Event::File(b) => files.incoming(b),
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
    commands.abort();
    let _ = events.await;
    let _ = tokio::task::spawn_blocking(move || {
        let _ = injector.join();
        let _ = capture.join();
        let _ = files_thread.join();
    })
    .await;
    reason
}
