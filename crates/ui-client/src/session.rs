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
use irss_screen::{Encoder, FrameSource, ScreenCtrl, SyntheticSource};
use irss_transport::console::console_lines;
use irss_transport::{CloseReason, Event, Outgoing, SecureChannel, run_session};
use irss_ui_common::{ChatAction, ChatLink, LinkConfig, Show, parse_console};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tokio::sync::mpsc;

/// Schermo solo senza perdita (`--senza-perdita`): più banda, mai sfocato.
/// Predefinito: video VP8 in movimento, nitido appena lo schermo è fermo.
pub static LOSSLESS: AtomicBool = AtomicBool::new(false);

/// Canali verso i tecnici invitati di **questa** sessione.
/// Lo schermo si codifica una volta e si copia; la chat è di gruppo.
#[derive(Clone, Default)]
pub struct GuestHub {
    inner: Arc<GuestInner>,
}

impl std::fmt::Debug for GuestHub {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("GuestHub")
    }
}

struct GuestInner {
    outs: Mutex<Vec<([u8; 16], mpsc::Sender<Outgoing>)>>,
    input: Mutex<Option<std::sync::mpsc::Sender<InputMsg>>>,
    allow: Mutex<HashMap<[u8; 16], Arc<AtomicBool>>>,
    link: Mutex<Option<Arc<ChatLink>>>,
    /// Sessione del primo tecnico.
    host: Mutex<Option<[u8; 16]>>,
    /// Il primo tecnico ha il gettone. Vero finché l'elenco non dice altro.
    host_allow: AtomicBool,
}

impl Default for GuestInner {
    fn default() -> Self {
        Self {
            outs: Mutex::new(Vec::new()),
            input: Mutex::new(None),
            allow: Mutex::new(HashMap::new()),
            link: Mutex::new(None),
            host: Mutex::new(None),
            host_allow: AtomicBool::new(true),
        }
    }
}

impl GuestHub {
    /// Hub vuoto per una sessione.
    pub fn new() -> Self {
        Self::default()
    }

    /// Registra il canale di un tecnico invitato.
    pub fn add_out(&self, session: [u8; 16], tx: mpsc::Sender<Outgoing>) {
        if let Ok(mut g) = self.inner.outs.lock() {
            g.push((session, tx));
        }
    }

    /// Coda mouse/tastiera della sessione principale.
    pub fn set_input(&self, tx: std::sync::mpsc::Sender<InputMsg>) {
        if let Ok(mut slot) = self.inner.input.lock() {
            *slot = Some(tx);
        }
    }

    /// Sessione del primo tecnico: il suo input segue lo stesso gettone.
    pub fn set_host(&self, session: [u8; 16]) {
        if let Ok(mut slot) = self.inner.host.lock() {
            *slot = Some(session);
        }
    }

    /// Vero se il primo tecnico può mandare mouse e tastiera.
    pub fn host_allows(&self) -> bool {
        self.inner.host_allow.load(Ordering::Relaxed)
    }

    /// Chat della macchina, per i messaggi dei colleghi.
    pub fn set_link(&self, link: Arc<ChatLink>) {
        if let Ok(mut slot) = self.inner.link.lock() {
            *slot = Some(link);
        }
    }

    /// Gettone di questo ospite: aggiornato a ogni elenco partecipanti.
    pub fn allow_flag(&self, session: [u8; 16], on: bool) -> Arc<AtomicBool> {
        let mut map = self.inner.allow.lock().unwrap_or_else(|e| e.into_inner());
        let flag = map
            .entry(session)
            .or_insert_with(|| Arc::new(AtomicBool::new(on)))
            .clone();
        flag.store(on, Ordering::Relaxed);
        if self
            .inner
            .host
            .lock()
            .ok()
            .is_some_and(|h| *h == Some(session))
        {
            self.inner.host_allow.store(on, Ordering::Relaxed);
        }
        flag
    }

    /// Copia schermo, controlli, chat e file verso ogni ospite.
    pub fn fanout(&self, msg: &Outgoing) {
        self.fanout_except(None, msg);
    }

    /// Come [`Self::fanout`], senza rimandare il messaggio a chi l'ha scritto.
    pub fn fanout_except(&self, skip: Option<[u8; 16]>, msg: &Outgoing) {
        let copy = match msg {
            Outgoing::Screen(b) => Outgoing::Screen(b.clone()),
            Outgoing::Ctrl(b) => Outgoing::Ctrl(b.clone()),
            Outgoing::Chat(b) => Outgoing::Chat(b.clone()),
            Outgoing::File(b) => Outgoing::File(b.clone()),
            _ => return,
        };
        if let Ok(mut g) = self.inner.outs.lock() {
            g.retain(|(id, tx)| {
                if skip == Some(*id) {
                    return true;
                }
                tx.try_send(clone_outgoing(&copy)).is_ok()
            });
        }
    }

    /// Messaggio di chat arrivato da un ospite: lo vede la macchina.
    pub fn chat_in(&self, bytes: &[u8]) {
        if let Ok(slot) = self.inner.link.lock()
            && let Some(link) = slot.as_ref()
        {
            link.chat_in(bytes);
        }
    }

    /// Mouse/tastiera di un ospite, solo se ha il gettone.
    pub fn input_event(&self, bytes: Vec<u8>, allow: bool) {
        if !allow {
            return;
        }
        if let Ok(slot) = self.inner.input.lock()
            && let Some(tx) = slot.as_ref()
        {
            let _ = tx.send(InputMsg::Event(bytes));
        }
    }

    /// Fine sessione: chiude gli ospiti e libera la coda input.
    pub fn close(&self) {
        if let Ok(mut g) = self.inner.outs.lock() {
            g.clear();
        }
        if let Ok(mut slot) = self.inner.input.lock() {
            *slot = None;
        }
        if let Ok(mut slot) = self.inner.link.lock() {
            *slot = None;
        }
        if let Ok(mut map) = self.inner.allow.lock() {
            map.clear();
        }
    }
}

fn clone_outgoing(msg: &Outgoing) -> Outgoing {
    match msg {
        Outgoing::Screen(b) => Outgoing::Screen(b.clone()),
        Outgoing::Ctrl(b) => Outgoing::Ctrl(b.clone()),
        Outgoing::Chat(b) => Outgoing::Chat(b.clone()),
        Outgoing::File(b) => Outgoing::File(b.clone()),
        Outgoing::Input(b) => Outgoing::Input(b.clone()),
        Outgoing::End => Outgoing::End,
        Outgoing::BrokerClosed(s) => Outgoing::BrokerClosed(s.clone()),
    }
}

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
/comando si|no = abilito o blocco mouse e tastiera del tecnico · /invia PERCORSO = invia un file · \
/fine = Termina";

/// Richieste dell'utente (dalla finestra o dal terminale).
#[derive(Debug)]
pub enum UserCmd {
    /// Chat o file.
    Chat(ChatAction),
    /// «Termina».
    End,
}

/// Verso il thread di mouse e tastiera.
pub(crate) enum InputMsg {
    /// Evento dal tecnico (ancora da controllare).
    Event(Vec<u8>),
    /// Consenso del cliente cambiato.
    Control(bool),
    /// Schermo scelto: origine e dimensione per il mouse.
    Monitor { x: i32, y: i32, w: u32, h: u32 },
}

/// Dati per rientrare nella sessione già accettata se cade la rete.
pub struct Rejoin {
    /// Collegamento al centralino.
    pub client: irss_transport::RelayClient,
    /// Login della macchina.
    pub token: [u8; 16],
    /// Sessione.
    pub session_id: [u8; 16],
    /// Radice.
    pub anchor: irss_proto::TrustAnchor,
    /// Revoche.
    pub crl: irss_proto::RevocationList,
    /// Certificato della macchina.
    pub cert: irss_proto::Certificate,
    /// Chiave della macchina.
    pub signer: Arc<dyn irss_core_crypto::Signer + Send + Sync>,
    /// Nome del tecnico atteso.
    pub expect_subject: String,
}

fn reconnectable(r: &CloseReason) -> bool {
    matches!(r, CloseReason::Timeout | CloseReason::Error(_))
}

/// Interfaccia della sessione: da dove arrivano i comandi e dove si mostra la chat.
pub struct Front {
    /// Comandi dell'utente.
    pub cmds: mpsc::Receiver<UserCmd>,
    /// Righe della chat da mostrare.
    pub show: Show,
    /// Dati per il rapporto PDF del tecnico (`None`: nessun PDF).
    pub report: Option<irss_ui_common::report::ReportContext>,
    /// Stato dei file per la finestra (`None`: terminale).
    pub files_ui: Option<std::sync::Arc<std::sync::Mutex<irss_ui_common::FilesUi>>>,
    /// Tecnici invitati (`None`: sessione 1 a 1, hub interno).
    pub hub: Option<GuestHub>,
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
        files_ui: None,
        hub: None,
    }
}

/// Fa girare la sessione finché si chiude.
pub async fn machine_session(
    channel: SecureChannel<irss_transport::RelayStream>,
    presence: Box<dyn FnMut() -> bool + Send>,
    profile: Profile,
    mode: ScreenMode,
    files_dir: PathBuf,
    lang: String,
    front: Front,
) -> CloseReason {
    machine_session_inner(
        channel, presence, profile, mode, files_dir, lang, front, None,
    )
    .await
}

/// Come [`machine_session`], con riconnessione sulla sessione già accettata.
#[allow(clippy::too_many_arguments)]
pub async fn machine_session_rejoin(
    channel: SecureChannel<irss_transport::RelayStream>,
    presence: Box<dyn FnMut() -> bool + Send>,
    profile: Profile,
    mode: ScreenMode,
    files_dir: PathBuf,
    lang: String,
    front: Front,
    rejoin: Rejoin,
) -> CloseReason {
    machine_session_inner(
        channel,
        presence,
        profile,
        mode,
        files_dir,
        lang,
        front,
        Some(rejoin),
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn machine_session_inner(
    mut channel: SecureChannel<irss_transport::RelayStream>,
    presence: Box<dyn FnMut() -> bool + Send>,
    profile: Profile,
    mode: ScreenMode,
    files_dir: PathBuf,
    lang: String,
    front: Front,
    rejoin: Option<Rejoin>,
) -> CloseReason {
    let hub = front.hub.clone().unwrap_or_default();
    if let Some(r) = rejoin.as_ref() {
        hub.set_host(r.session_id);
    }
    let (wire_tx, out_rx) = mpsc::channel(8);
    let (out_tx, mut fan_rx) = mpsc::channel(8);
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
            files_ui: front.files_ui,
        },
        out_tx.clone(),
        front.show.clone(),
    );
    hub.set_link(link.clone());
    let fan_hub = hub.clone();
    let fan = tokio::spawn(async move {
        while let Some(m) = fan_rx.recv().await {
            fan_hub.fanout(&m);
            if wire_tx.send(m).await.is_err() {
                break;
            }
        }
    });

    // Input: un thread dedicato che possiede filtro e iniettore.
    let (in_tx, in_rx) = std::sync::mpsc::channel::<InputMsg>();
    hub.set_input(in_tx.clone());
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
    let reset_enc = Arc::new(AtomicBool::new(false));
    let (sel_tx, sel_rx) = std::sync::mpsc::channel::<u32>();

    // Cattura: un thread dedicato, regolato dal flusso (nessuna coda di immagini).
    // La sorgente nasce qui: su Windows lo schermo è legato al thread.
    let capture = {
        let stop = stop.clone();
        let reset_enc = reset_enc.clone();
        let out = out_tx.clone();
        let flow = flow.clone();
        let in_tx = in_tx.clone();
        std::thread::spawn(move || {
            let mut source = match open_source(mode) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("Screen not available: {e}");
                    Box::new(SyntheticSource::new(1280, 720)) as Box<dyn FrameSource>
                }
            };
            let mut enc = if LOSSLESS.load(Ordering::Relaxed) {
                Encoder::new()
            } else {
                Encoder::video(irss_ui_common::MAX_FPS, flow.bitrate())
            };
            irss_ui_common::send_screen(
                &mut *source,
                &mut enc,
                &flow,
                &out,
                &irss_ui_common::ScreenCtl {
                    stop: &stop,
                    reset: &reset_enc,
                    select: &sel_rx,
                },
                |m| {
                    let _ = in_tx.send(InputMsg::Monitor {
                        x: m.x,
                        y: m.y,
                        w: m.width,
                        h: m.height,
                    });
                },
            );
        })
    };
    if let Some(r) = rejoin.as_ref() {
        let client = r.client.clone();
        let token = r.token;
        let session_id = r.session_id;
        let out = out_tx.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                let Ok(mut api) = client.api().await else {
                    continue;
                };
                match irss_transport::client_api::session_pulse(&mut api, token, session_id).await {
                    Ok(None) => {}
                    Ok(Some(reason)) => {
                        let _ = out.send(Outgoing::BrokerClosed(reason)).await;
                        break;
                    }
                    Err(_) => {}
                }
            }
        });
    }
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
                InputMsg::Monitor { x, y, w, h } => {
                    inj.set_monitor(x, y, w, h);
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
        let hub = hub.clone();
        let reset_enc = reset_enc.clone();
        let in_tx = in_tx.clone();
        let show = front.show.clone();
        tokio::spawn(async move {
            while let Some(ev) = ev_rx.recv().await {
                match ev {
                    Event::Chat(b) => {
                        link.chat_in(&b);
                        hub.fanout(&Outgoing::Chat(b));
                    }
                    Event::File(b) => {
                        hub.fanout(&Outgoing::File(b.clone()));
                        link.file_in(b);
                    }
                    Event::Input(b) => {
                        if !hub.host_allows() {
                            continue;
                        }
                        if in_tx.send(InputMsg::Event(b)).is_err() {
                            break;
                        }
                    }
                    Event::Ctrl(b) => {
                        if b == b"need-full" {
                            reset_enc.store(true, Ordering::Relaxed);
                            continue;
                        }
                        if let Some(ScreenCtrl::Select(id)) = ScreenCtrl::from_bytes(&b) {
                            show(irss_ui_common::Line::System(format!(
                                "technician selected screen {id}"
                            )));
                            let _ = sel_tx.send(id);
                        }
                    }
                    Event::Screen(_) => {}
                }
            }
        })
    };

    let presence = Arc::new(Mutex::new(presence));
    let mut out_rx = out_rx;
    let reason = loop {
        let p = presence.clone();
        let reason = run_session(
            channel,
            Some(Box::new(move || p.lock().map(|mut f| f()).unwrap_or(false))),
            &mut out_rx,
            ev_tx.clone(),
            flow.clone(),
        )
        .await;
        if !reconnectable(&reason) {
            break reason;
        }
        let Some(r) = rejoin.as_ref() else {
            break reason;
        };
        flow.resume();
        reset_enc.store(true, Ordering::Relaxed);
        (front.show)(irss_ui_common::Line::System(
            "Network lost: reconnecting to the same session…".into(),
        ));
        match try_rejoin(r).await {
            Ok(ch) => {
                (front.show)(irss_ui_common::Line::System("Reconnected.".into()));
                channel = ch;
            }
            Err(_) => {
                (front.show)(irss_ui_common::Line::System("Reconnect failed.".into()));
                break reason;
            }
        }
    };
    if let Some(r) = &rejoin {
        let _ = close_on_broker(r).await;
    }
    flow.close();
    stop.store(true, Ordering::Relaxed);
    commands.abort();
    hub.close();
    drop(out_rx);
    drop(ev_tx);
    drop(in_tx);
    fan.abort();
    let _ = events.await;
    let _ = tokio::task::spawn_blocking(move || {
        // Prima la cattura: tiene un mittente verso il thread dell'input.
        let _ = capture.join();
        let _ = injector.join();
        link.finish();
    })
    .await;
    reason
}

async fn try_rejoin(r: &Rejoin) -> Result<SecureChannel<irss_transport::RelayStream>, String> {
    let start = Instant::now();
    loop {
        let attempt = async {
            let io = r
                .client
                .open(r.session_id, irss_transport::Role::Machine.code(), r.token)
                .await
                .map_err(|e| e.to_string())?;
            let me = irss_transport::PeerIdentity {
                anchor: &r.anchor,
                crl: &r.crl,
                my_cert: &r.cert,
                signer: &*r.signer,
                expect_subject: &r.expect_subject,
            };
            irss_transport::establish_on_relay(
                io,
                irss_transport::Role::Machine,
                r.session_id,
                &me,
                irss_transport::client_api::server_now(0),
            )
            .await
            .map_err(|e| e.to_string())
        }
        .await;
        if let Ok(ch) = attempt {
            return Ok(ch);
        }
        if start.elapsed() > std::time::Duration::from_secs(60) {
            return Err("reconnect failed".into());
        }
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    }
}

/// Sessione di un tecnico invitato: stesso schermo, niente comando se non ha il gettone.
pub async fn guest_session(
    channel: SecureChannel<irss_transport::RelayStream>,
    hub: GuestHub,
    session_id: [u8; 16],
    allow_input: Arc<AtomicBool>,
) -> CloseReason {
    let (out_tx, mut out_rx) = mpsc::channel(8);
    hub.add_out(session_id, out_tx);
    let (ev_tx, mut ev_rx) = mpsc::channel(32);
    let flow = irss_transport::Flow::new();
    let input = allow_input.clone();
    let hub_ev = hub.clone();
    tokio::spawn(async move {
        while let Some(ev) = ev_rx.recv().await {
            match ev {
                Event::Input(b) => {
                    hub_ev.input_event(b, input.load(Ordering::Relaxed));
                }
                Event::Chat(b) => {
                    hub_ev.chat_in(&b);
                    hub_ev.fanout_except(Some(session_id), &Outgoing::Chat(b));
                }
                Event::File(b) => {
                    hub_ev.fanout_except(Some(session_id), &Outgoing::File(b));
                }
                Event::Ctrl(_) | Event::Screen(_) => {}
            }
        }
    });
    run_session(channel, None, &mut out_rx, ev_tx, flow).await
}

async fn close_on_broker(r: &Rejoin) -> Result<(), String> {
    let mut api = r.client.api().await.map_err(|e| e.to_string())?;
    irss_transport::client_api::call(
        &mut api,
        &irss_proto::ApiRequest::SessionClosed {
            token: r.token,
            session_id: r.session_id,
        },
    )
    .await?;
    Ok(())
}
