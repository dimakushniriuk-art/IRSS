//! Sessione sulla macchina: schermo verso il tecnico, mouse e tastiera filtrati
//! dal profilo accettato, chat e file (nella finestra o nel terminale).

use irss_chat::Side;
use irss_input::{Injector, InputEvent, InputGate, LogInjector};
use irss_proto::Profile;
use irss_screen::{Encoder, FrameSource, SyntheticSource};
use irss_transport::console::console_lines;
use irss_transport::{CloseReason, Event, Outgoing, SecureChannel, run_session};
use irss_ui_common::{ChatAction, ChatLink, LinkConfig, Show, parse_console};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::mpsc;

/// Intervallo tra due catture (10 immagini al secondo al massimo).
const FRAME_INTERVAL: Duration = Duration::from_millis(100);

/// Schermo solo senza perdita (`--senza-perdita`): più banda, mai sfocato.
/// Predefinito: video VP8 in movimento, nitido appena lo schermo è fermo.
pub static LOSSLESS: AtomicBool = AtomicBool::new(false);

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

/// Richieste dell'utente (dalla finestra o dal terminale).
#[derive(Debug)]
pub enum UserCmd {
    /// Chat o file.
    Chat(ChatAction),
    /// «Termina».
    End,
}

/// Interfaccia della sessione: da dove arrivano i comandi e dove si mostra la chat.
pub struct Front {
    /// Comandi dell'utente.
    pub cmds: mpsc::Receiver<UserCmd>,
    /// Righe della chat da mostrare.
    pub show: Show,
}

/// Interfaccia da terminale.
pub fn console_front(peer: &str) -> Front {
    let (line_tx, mut line_rx) = mpsc::channel::<String>(16);
    console_lines(line_tx);
    let (tx, cmds) = mpsc::channel(16);
    tokio::spawn(async move {
        while let Some(line) = line_rx.recv().await {
            let cmd = if line.trim() == "/fine" {
                UserCmd::End
            } else {
                match parse_console(&line) {
                    Ok(Some(a)) => UserCmd::Chat(a),
                    Ok(None) => continue,
                    Err(t) => {
                        println!("{t}");
                        continue;
                    }
                }
            };
            if tx.send(cmd).await.is_err() {
                break;
            }
        }
    });
    let peer = peer.to_owned();
    Front {
        cmds,
        show: Arc::new(move |l| println!("{}", l.console_text(&peer))),
    }
}

/// Fa girare la sessione finché si chiude.
pub async fn machine_session<S>(
    channel: SecureChannel<S>,
    presence: Box<dyn FnMut() -> bool + Send>,
    profile: Profile,
    mode: ScreenMode,
    files_dir: PathBuf,
    lang: String,
    front: Front,
) -> CloseReason
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let (out_tx, out_rx) = mpsc::channel(8);
    let (ev_tx, mut ev_rx) = mpsc::channel(64);
    // File: consentiti solo se il cliente li ha concessi.
    let link = ChatLink::start(
        LinkConfig {
            side: Side::Machine,
            lang,
            files_allowed: profile.files,
            dest: files_dir,
            translator: None,
        },
        out_tx.clone(),
        front.show,
    );

    let commands = {
        let out = out_tx.clone();
        let link = link.clone();
        let mut cmds = front.cmds;
        tokio::spawn(async move {
            while let Some(cmd) = cmds.recv().await {
                let msg = match cmd {
                    UserCmd::End => Some(Outgoing::End),
                    UserCmd::Chat(a) => link.apply(a),
                };
                let end = matches!(msg, Some(Outgoing::End));
                if let Some(m) = msg
                    && (out.send(m).await.is_err() || end)
                {
                    break;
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
            let mut enc = if LOSSLESS.load(Ordering::Relaxed) {
                Encoder::new()
            } else {
                Encoder::video(
                    (1000 / FRAME_INTERVAL.as_millis().max(1)) as u32,
                    irss_screen::video::DEFAULT_BITRATE,
                )
            };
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

    let events = {
        let link = link.clone();
        tokio::spawn(async move {
            while let Some(ev) = ev_rx.recv().await {
                match ev {
                    Event::Chat(b) => link.chat_in(&b),
                    Event::File(b) => link.file_in(b),
                    Event::Input(b) => {
                        if in_tx.send(b).is_err() {
                            break;
                        }
                    }
                    Event::Screen(_) => {}
                }
            }
        })
    };

    let reason = run_session(channel, Some(presence), out_rx, ev_tx).await;
    stop.store(true, Ordering::Relaxed);
    commands.abort();
    let _ = events.await;
    let _ = tokio::task::spawn_blocking(move || {
        let _ = injector.join();
        let _ = capture.join();
        link.finish();
    })
    .await;
    reason
}
