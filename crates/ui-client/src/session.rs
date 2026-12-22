//! Sessione sulla macchina: schermo verso il tecnico, mouse e tastiera filtrati
//! dal profilo accettato e dal consenso del cliente, chat e file (nella
//! finestra o nel terminale).
//!
//! Mouse e tastiera del tecnico partono sempre **bloccati**, anche se il
//! profilo accettato comprende il controllo: passano solo dopo che il cliente
//! li abilita (pulsante nella finestra o `/comando si`), e il cliente li può
//! bloccare di nuovo in ogni momento.

use irss_chat::Side;
use irss_input::{Injector, InputEvent, InputGate, LogInjector};
use irss_proto::Profile;
use irss_screen::{Encoder, FrameSource, SyntheticSource};
use irss_transport::console::console_lines;
use irss_transport::{CloseReason, Event, Outgoing, SecureChannel, run_session};
use irss_ui_common::{ChatAction, ChatLink, LinkConfig, Show, parse_console};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Instant;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::mpsc;

/// Schermo solo senza perdita (`--senza-perdita`): più banda, mai sfocato.
/// Predefinito: video VP8 in movimento, nitido appena lo schermo è fermo.
pub static LOSSLESS: AtomicBool = AtomicBool::new(false);

/// Inizio del programma: base per [`LAST_TECH_INPUT`].
static EPOCH: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
/// Ultimo evento del tecnico inviato al sistema (ms da [`EPOCH`], 0 = mai).
static LAST_TECH_INPUT: AtomicU64 = AtomicU64::new(0);

fn now_ms() -> u64 {
    let e = *EPOCH.get_or_init(Instant::now);
    u64::try_from(e.elapsed().as_millis())
        .unwrap_or(u64::MAX)
        .max(1)
}

/// Vero se il tecnico ha mosso mouse o tastiera di questo PC nell'ultimo
/// secondo. In quel momento la finestra del cliente sospende i pulsanti che
/// solo il cliente può premere (conferme), perché un clic potrebbe essere suo.
pub fn tech_input_recent() -> bool {
    let last = LAST_TECH_INPUT.load(Ordering::Relaxed);
    last != 0 && now_ms().saturating_sub(last) < 1000
}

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
/comando si|no = abilito o blocco mouse e tastiera del tecnico · /file si|no = consento o blocco i file · \
/invia PERCORSO = invia un file · /fine = Termina";

/// Richieste dell'utente (dalla finestra o dal terminale).
#[derive(Debug)]
pub enum UserCmd {
    /// Chat o file.
    Chat(ChatAction),
    /// «Termina».
    End,
}

/// Verso il thread di mouse e tastiera.
enum InputMsg {
    /// Evento dal tecnico (ancora da controllare).
    Event(Vec<u8>),
    /// Consenso del cliente cambiato.
    Control(bool),
}

/// Interfaccia della sessione: da dove arrivano i comandi e dove si mostra la chat.
pub struct Front {
    /// Comandi dell'utente.
    pub cmds: mpsc::Receiver<UserCmd>,
    /// Righe della chat da mostrare.
    pub show: Show,
    /// Dati per il rapporto PDF del tecnico (`None`: nessun PDF).
    pub report: Option<irss_ui_common::report::ReportContext>,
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
        report: None,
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
    let flow = irss_transport::Flow::new();
    // File: consentiti solo se il cliente li ha concessi.
    let link = ChatLink::start(
        LinkConfig {
            side: Side::Machine,
            lang,
            files_allowed: profile.files,
            dest: files_dir,
            translator: None,
            flow: Some(flow.clone()),
            report: front.report,
        },
        out_tx.clone(),
        front.show,
    );

    // Input: un thread dedicato che possiede filtro e iniettore.
    let (in_tx, in_rx) = std::sync::mpsc::channel::<InputMsg>();
    let ctl_tx = in_tx.clone();
    let commands = {
        let out = out_tx.clone();
        let link = link.clone();
        let mut cmds = front.cmds;
        tokio::spawn(async move {
            while let Some(cmd) = cmds.recv().await {
                let msg = match cmd {
                    UserCmd::End => Some(Outgoing::End),
                    // Prima il filtro sulla macchina, poi l'avviso al tecnico:
                    // bloccando, nessun evento passa dopo il clic del cliente.
                    UserCmd::Chat(ChatAction::Control(on)) => {
                        if on && !profile.control {
                            continue;
                        }
                        if ctl_tx.send(InputMsg::Control(on)).is_err() {
                            continue;
                        }
                        link.apply(ChatAction::Control(on))
                    }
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

    // Cattura: un thread dedicato, regolato dal flusso (nessuna coda di immagini).
    let capture = {
        let stop = stop.clone();
        let out = out_tx.clone();
        let flow = flow.clone();
        std::thread::spawn(move || {
            let mut source = match open_source(mode) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("Screen not available: {e}");
                    return;
                }
            };
            let mut enc = if LOSSLESS.load(Ordering::Relaxed) {
                Encoder::new()
            } else {
                Encoder::video(irss_ui_common::MAX_FPS, flow.bitrate())
            };
            irss_ui_common::send_screen(source.as_mut(), &mut enc, &flow, &out, &stop);
        })
    };
    drop(out_tx);

    let injector = std::thread::spawn(move || {
        // Bloccato finché il cliente non abilita mouse e tastiera.
        let mut gate = InputGate::paused(profile);
        let mut inj = match open_injector(mode) {
            Ok(i) => i,
            Err(e) => {
                eprintln!("Mouse and keyboard not available: {e}");
                return;
            }
        };
        let mut warned = false;
        while let Ok(msg) = in_rx.recv() {
            let bytes = match msg {
                InputMsg::Event(b) => b,
                InputMsg::Control(on) => {
                    for ev in gate.set_enabled(on).unwrap_or_default() {
                        let _ = inj.inject(&ev);
                    }
                    warned = false;
                    continue;
                }
            };
            let checked =
                InputEvent::from_bytes(&bytes).and_then(|ev| gate.check(ev, Instant::now()));
            match checked {
                Ok(ev) => {
                    // Prima dell'invio: la finestra vede subito che il
                    // prossimo clic può venire dal tecnico.
                    LAST_TECH_INPUT.store(now_ms(), Ordering::Relaxed);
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
                        if in_tx.send(InputMsg::Event(b)).is_err() {
                            break;
                        }
                    }
                    Event::Screen(_) => {}
                }
            }
        })
    };

    let reason = run_session(channel, Some(presence), out_rx, ev_tx, flow).await;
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
