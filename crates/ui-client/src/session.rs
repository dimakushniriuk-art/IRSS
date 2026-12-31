//! Sessione sulla macchina: schermo verso il tecnico, mouse e tastiera filtrati
//! dal profilo accettato e dal consenso del cliente, chat e file (nella
//! finestra o nel terminale).
//!
//! Mouse e tastiera del tecnico partono accesi solo se il consenso li ha
//! concessi. Non c'è una seconda abilitazione. Il cliente li può bloccare
//! dopo, e riaccenderli solo se il consenso li comprende.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use ters_industry_chat::{ChatWire, Side};
use ters_industry_input::{Injector, InputEvent, InputGate, LogInjector};
use ters_industry_proto::Profile;
use ters_industry_screen::{Encoder, FrameSource, ScreenCtrl, SyntheticSource};
use ters_industry_transport::tubo::{Presa, Voce};
use ters_industry_transport::{
    CloseReason, Event, Outgoing, SecureChannel, run_session, while_disconnected,
};
use ters_industry_ui_common::{ChatAction, ChatLink, LinkConfig, Show};
use tokio::sync::{Notify, mpsc};

/// Schermo solo senza perdita (`--senza-perdita`): più banda, mai sfocato.
/// Predefinito: video VP8 in movimento, nitido appena lo schermo è fermo.
pub static LOSSLESS: AtomicBool = AtomicBool::new(false);

/// Attesa massima della ripresa dopo una caduta di rete, in secondi.
pub static RESUME_SECS: AtomicU64 = AtomicU64::new(120);

/// Imposta la finestra di ripresa (`resume-secs`, da 30 a 600).
pub fn set_resume_secs(secs: u64) {
    RESUME_SECS.store(secs.clamp(30, 600), Ordering::Relaxed);
}

/// Secondi concessi per riprendere la stessa sessione.
pub fn resume_secs() -> u64 {
    RESUME_SECS.load(Ordering::Relaxed)
}

/// Blocco del cliente: vale anche se la coda dei comandi è piena.
static CUSTOMER_BLOCK: AtomicBool = AtomicBool::new(false);

/// Ultimo guasto di mouse o tastiera. `None`: il dispositivo ha risposto.
static INPUT_FAULT: Mutex<Option<String>> = Mutex::new(None);

/// Solo prova con `sim-usb`: fa fallire l'apertura del dispositivo.
static INPUT_FAIL: AtomicBool = AtomicBool::new(false);

/// Guasto corrente di mouse o tastiera, se c'è.
pub fn input_fault() -> Option<String> {
    INPUT_FAULT.lock().ok().and_then(|g| g.clone())
}

fn clear_input_fault() {
    if let Ok(mut g) = INPUT_FAULT.lock() {
        *g = None;
    }
}

fn input_fail_forced() -> bool {
    INPUT_FAIL.load(Ordering::Relaxed)
}

/// Prova di laboratorio: la prossima apertura di mouse e tastiera fallisce.
#[cfg(feature = "sim-usb")]
pub fn set_input_fail_for_proof(on: bool) {
    INPUT_FAIL.store(on, Ordering::Relaxed);
}

fn note_input_fault(show: &Show, out: &mpsc::Sender<Outgoing>, link: &ChatLink, err: &str) {
    if let Ok(mut g) = INPUT_FAULT.lock() {
        *g = Some(err.to_string());
    }
    let text = format!("Mouse and keyboard are not available on this PC: {err}");
    show(ters_industry_ui_common::Line::System(text.clone()));
    let note = ChatWire::Message {
        id: 0,
        text,
        lang: "en".into(),
        critical: false,
        translation: None,
    };
    let _ = out.try_send(Outgoing::Chat(note.to_bytes()));
    let _ = out.try_send(Outgoing::Ctrl(
        ters_industry_screen::ScreenCtrl::InputDown.to_bytes(),
    ));
    if let Some(m) = link.apply(ters_industry_ui_common::ChatAction::Control(false)) {
        let _ = out.try_send(m);
    }
}

/// Il cliente blocca mouse e tastiera del tecnico, senza aspettare la coda.
pub fn request_customer_block() {
    CUSTOMER_BLOCK.store(true, Ordering::Relaxed);
}

/// Il cliente riabilita: il blocco in sospeso non vale più.
pub fn clear_customer_block() {
    CUSTOMER_BLOCK.store(false, Ordering::Relaxed);
}

/// Prende il blocco chiesto dal cliente, se c'è.
pub fn take_customer_block() -> bool {
    CUSTOMER_BLOCK.swap(false, Ordering::Relaxed)
}

/// Manda la conferma REC finché la sessione è aperta.
async fn record_shown_loop(hub: GuestHub, stop: Arc<AtomicBool>) {
    loop {
        tokio::time::sleep(std::time::Duration::from_millis(400)).await;
        if stop.load(Ordering::Relaxed) {
            break;
        }
        if !hub.record_shown_fresh() {
            continue;
        }
        let msg = Outgoing::Ctrl(ters_industry_screen::ScreenCtrl::RecordShown.to_bytes());
        for tx in hub.record_outs() {
            let _ = tx.try_send(msg.clone());
        }
    }
}

/// Dopo lo stop dell'operatore, oscuramento e blocco non tornano fino a fine sessione.
pub fn want_after_stop(
    mut want: ters_industry_screen::SessionWant,
    stopped: bool,
) -> ters_industry_screen::SessionWant {
    if stopped {
        want.video = false;
        want.privacy = false;
        want.local_lock = false;
        want.files = false;
    }
    want
}

/// Se gli hook non partono, oscuramento e blocco non si accettano.
pub fn refuse_without_hooks(
    mut want: ters_industry_screen::SessionWant,
) -> ters_industry_screen::SessionWant {
    want.privacy = false;
    want.local_lock = false;
    want
}

/// Tecnici di **questa** sessione oltre al primo, e chi ha il comando.
///
/// Il centralino dice chi c'è, ma non decide da solo: entra e comanda solo chi
/// il cliente ha accettato su questo PC.
#[derive(Clone, Default)]
pub struct GuestHub {
    inner: Arc<Mutex<HubState>>,
}

impl std::fmt::Debug for GuestHub {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("GuestHub")
    }
}

struct Guest {
    out: mpsc::Sender<Outgoing>,
    stop: Arc<Notify>,
}

impl Guest {
    /// Saluta e chiude; un invitato che non risponde viene tagliato lo stesso.
    fn dismiss(self) {
        let _ = self.out.try_send(Outgoing::End);
        self.stop.notify_one();
    }
}

#[derive(Default)]
struct HubState {
    /// Accettati su questo PC: sessione e nome mostrato al cliente.
    accepted: HashMap<[u8; 16], String>,
    /// Canale in apertura o aperto.
    busy: HashSet<[u8; 16]>,
    guests: HashMap<[u8; 16], Guest>,
    host: [u8; 16],
    input: Option<std::sync::mpsc::Sender<InputMsg>>,
    /// Verso il primo tecnico (senza ripassare dagli invitati).
    host_out: Option<mpsc::Sender<Outgoing>>,
    link: Option<Arc<ChatLink>>,
    /// Vero dopo il primo fotogramma inviato su questo collegamento.
    frame_ready: Arc<AtomicBool>,
    /// Chiede un'immagine intera alla cattura.
    reset: Option<Arc<AtomicBool>>,
    last_reset: Option<Instant>,
    /// Comandi di sessione del tecnico (video, privacy, mouse locale, file).
    session: Option<Arc<dyn Fn(ters_industry_screen::SessionWant) + Send + Sync>>,
    /// Chi ha usato mouse o tastiera per ultimo, e quando.
    mosso: Option<([u8; 16], Instant)>,
    /// Ultimo tecnico che ha mosso il puntatore, con la posizione.
    actor: Option<(String, u16, u16)>,
    /// Nome del primo tecnico, per il puntatore.
    host_name: String,
    /// Codice di invito in corso, da ripetere a chi entra dopo.
    invite: Option<String>,
    /// Tecnici che hanno chiesto di registrare.
    recording: HashSet<[u8; 16]>,
    /// Ultima volta che la finestra ha disegnato REC (millisecondi Unix).
    shown_ms: Option<u64>,
}

fn record_now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

impl HubState {
    fn remove(&mut self, session: [u8; 16]) {
        self.accepted.remove(&session);
        if let Some(g) = self.guests.remove(&session) {
            g.dismiss();
        }
        if self.mosso.is_some_and(|(who, _)| who == session) {
            self.mosso = None;
        }
    }

    fn want_full(&mut self) {
        let now = Instant::now();
        if self
            .last_reset
            .is_some_and(|t| now.duration_since(t) < GUEST_RESET_GAP)
        {
            return;
        }
        self.last_reset = Some(now);
        if let Some(r) = &self.reset {
            r.store(true, Ordering::Relaxed);
        }
    }
}

/// Un invitato non può far ripartire il video di tutti più spesso di così.
const GUEST_RESET_GAP: std::time::Duration = std::time::Duration::from_secs(1);

/// Dopo questo tempo senza movimenti nessuno risulta al comando.
const MOSSO_ADESSO: std::time::Duration = std::time::Duration::from_millis(1500);

/// Attesa massima di un messaggio degli invitati verso il primo tecnico.
const HOST_WAIT: std::time::Duration = std::time::Duration::from_secs(20);

impl GuestHub {
    /// Hub vuoto per una sessione.
    pub fn new() -> Self {
        Self::default()
    }

    fn state(&self) -> std::sync::MutexGuard<'_, HubState> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Sessione del primo tecnico.
    pub fn set_host(&self, session: [u8; 16]) {
        self.state().host = session;
    }

    /// ID della sessione del primo tecnico.
    pub fn host(&self) -> [u8; 16] {
        self.state().host
    }

    /// Nome del primo tecnico.
    pub fn set_host_name(&self, name: &str) {
        self.state().host_name = name.into();
    }

    /// Chi sta usando mouse o tastiera adesso.
    pub fn chi_muove(&self) -> Option<[u8; 16]> {
        self.state()
            .mosso
            .filter(|(_, at)| at.elapsed() < MOSSO_ADESSO)
            .map(|(who, _)| who)
    }

    /// Dice a tutti i tecnici chi sta usando mouse e tastiera.
    pub fn annuncia_chi_muove(&self, who: Option<[u8; 16]>) {
        let msg = Outgoing::Ctrl(ters_industry_screen::ScreenCtrl::Actor(who).to_bytes());
        let s = self.state();
        if let Some(tx) = &s.host_out {
            let _ = tx.try_send(msg.clone());
        }
        for g in s.guests.values() {
            let _ = g.out.try_send(msg.clone());
        }
    }

    /// Vero se resta almeno un collega con il canale aperto o in apertura.
    pub fn has_guests(&self) -> bool {
        let s = self.state();
        !s.guests.is_empty() || !s.busy.is_empty() || !s.accepted.is_empty()
    }

    /// Sessioni accettate su questo PC.
    #[cfg(test)]
    pub fn accepted_ids(&self) -> Vec<[u8; 16]> {
        self.state().accepted.keys().copied().collect()
    }

    /// Codice di invito in corso, per le prove.
    #[cfg(test)]
    pub fn invite_code(&self) -> Option<String> {
        self.state().invite.clone()
    }

    /// Invitati il cui canale è già aperto su questo PC.
    #[cfg(test)]
    pub fn open_guest_count(&self) -> usize {
        self.state().guests.len()
    }

    /// Ultimo tecnico sul puntatore.
    pub fn actor(&self) -> Option<(String, u16, u16)> {
        self.state().actor.clone()
    }

    /// Canale verso il primo tecnico, per le prove senza la sessione intera.
    #[cfg(test)]
    pub fn set_host_out(&self, tx: mpsc::Sender<Outgoing>) {
        self.state().host_out = Some(tx);
    }

    /// Un tecnico chiede di mostrare o togliere REC.
    pub fn set_recording(&self, who: [u8; 16], on: bool) {
        let mut s = self.state();
        if on {
            s.recording.insert(who);
        } else {
            s.recording.remove(&who);
            if s.recording.is_empty() {
                s.shown_ms = None;
            }
        }
    }

    /// Vero se almeno un tecnico sta registrando o aspetta REC.
    pub fn recording_on(&self) -> bool {
        !self.state().recording.is_empty()
    }

    /// La finestra ha appena disegnato REC.
    pub fn note_record_shown(&self) {
        self.state().shown_ms = Some(record_now_ms());
    }

    /// REC non è più a schermo.
    pub fn clear_record_shown(&self) {
        self.state().shown_ms = None;
    }

    /// Conferma solo se REC è stato disegnato da poco.
    pub fn record_shown_fresh(&self) -> bool {
        let s = self.state();
        !s.recording.is_empty()
            && ters_industry_screen::record_confirm_alive(s.shown_ms, record_now_ms())
    }

    /// Canali dei tecnici che aspettano la conferma di REC.
    pub fn record_outs(&self) -> Vec<mpsc::Sender<Outgoing>> {
        let s = self.state();
        let mut out = Vec::new();
        for who in &s.recording {
            if *who == s.host {
                if let Some(tx) = &s.host_out {
                    out.push(tx.clone());
                }
            } else if let Some(g) = s.guests.get(who) {
                out.push(g.out.clone());
            }
        }
        out
    }

    /// Manda il codice di invito sul canale cifrato.
    /// La coda dello schermo è corta: l'invito aspetta il posto, non si perde.
    pub fn send_invite(&self, code: &str) {
        let bytes = ters_industry_proto::invite_ctrl(code);
        let (host, guests) = {
            let mut s = self.state();
            s.invite = Some(code.to_string());
            (
                s.host_out.clone(),
                s.guests.values().map(|g| g.out.clone()).collect::<Vec<_>>(),
            )
        };
        tokio::spawn(async move {
            if let Some(tx) = host {
                let _ = tx.send(Outgoing::Ctrl(bytes.clone())).await;
            }
            for tx in guests {
                let _ = tx.send(Outgoing::Ctrl(bytes.clone())).await;
            }
        });
    }

    fn start(
        &self,
        input: std::sync::mpsc::Sender<InputMsg>,
        link: Arc<ChatLink>,
        reset: Arc<AtomicBool>,
        host_out: mpsc::Sender<Outgoing>,
        session: Arc<dyn Fn(ters_industry_screen::SessionWant) + Send + Sync>,
    ) {
        let mut s = self.state();
        s.host_out = Some(host_out);
        s.input = Some(input);
        s.link = Some(link);
        s.reset = Some(reset);
        s.session = Some(session);
    }

    /// Applica un comando di sessione arrivato da un tecnico.
    pub fn apply_session(&self, want: ters_industry_screen::SessionWant) {
        if let Some(f) = self.state().session.clone() {
            f(want);
        }
    }

    /// Il cliente ha accettato questa persona (nome mostrato sulla richiesta).
    pub fn accept(&self, session: [u8; 16], name: &str) {
        self.state().accepted.insert(session, name.into());
    }

    /// Allinea all'elenco del centralino. Restituisce gli invitati con il canale
    /// da aprire.
    pub fn sync(&self, party: &ters_industry_proto::PartyView) -> Vec<([u8; 16], String)> {
        let mut s = self.state();
        let listed: HashSet<[u8; 16]> = party.participants.iter().map(|p| p.session_id).collect();
        let gone: Vec<[u8; 16]> = s
            .accepted
            .keys()
            .filter(|k| !listed.contains(*k))
            .copied()
            .collect();
        for g in gone {
            s.remove(g);
        }
        let open: Vec<_> = s
            .accepted
            .iter()
            .filter(|(k, _)| !s.busy.contains(*k))
            .map(|(k, n)| (*k, n.clone()))
            .collect();
        s.busy.extend(open.iter().map(|(k, _)| *k));
        open
    }

    /// Il canale di questo invitato non c'è (più): si potrà riaprire.
    pub fn free(&self, session: [u8; 16]) {
        self.state().busy.remove(&session);
    }

    /// Il cliente caccia un invitato: vale subito. Falso se è il primo tecnico
    /// (o nessuno): in quel caso si chiude tutta la sessione.
    pub fn kick(&self, session: [u8; 16]) -> bool {
        let mut s = self.state();
        let known = s.accepted.contains_key(&session);
        if known {
            s.remove(session);
        }
        known
    }

    /// Copia verso gli invitati di ciò che va a tutti: schermo, elenco dei
    /// monitor e chat del cliente. Mai i file (concessi al primo tecnico), le
    /// conferme e il cellulare.
    pub fn fanout(&self, msg: &Outgoing) {
        self.fanout_except(None, msg);
    }

    /// Come [`Self::fanout`], senza rimandare il messaggio a chi l'ha scritto.
    pub fn fanout_except(&self, skip: Option<[u8; 16]>, msg: &Outgoing) {
        let copy = |m: &Outgoing| match m {
            Outgoing::Screen(b) => Some(Outgoing::Screen(b.clone())),
            Outgoing::Ctrl(b) => Some(Outgoing::Ctrl(b.clone())),
            Outgoing::Chat(b)
                if matches!(
                    ChatWire::from_bytes(b),
                    Ok(ChatWire::Message { .. }
                        | ChatWire::Hello { .. }
                        | ChatWire::Control { .. })
                ) =>
            {
                Some(Outgoing::Chat(b.clone()))
            }
            _ => None,
        };
        let mut s = self.state();
        if s.guests.is_empty() {
            return;
        }
        let mut behind = false;
        for (id, g) in &s.guests {
            if skip != Some(*id)
                && let Some(m) = copy(msg)
                && let Err(mpsc::error::TrySendError::Full(Outgoing::Screen(_))) = g.out.try_send(m)
            {
                behind = true;
            }
        }
        // A chi è indietro manca un pezzo: serve un'immagine intera.
        if behind {
            s.want_full();
        }
    }

    /// Mouse o tastiera da questa sessione: passano solo da chi il cliente ha
    /// accettato su questo PC.
    fn input_event(&self, session: Option<[u8; 16]>, bytes: Vec<u8>) {
        let mut s = self.state();
        let who = session.unwrap_or(s.host);
        let allowed = session.is_none() || s.accepted.contains_key(&who) || who == s.host;
        if allowed && s.frame_ready.load(Ordering::Relaxed) {
            s.mosso = Some((who, Instant::now()));
            if let Ok(ters_industry_input::InputEvent::MouseMove { x, y }) =
                ters_industry_input::InputEvent::from_bytes(&bytes)
            {
                let name = if who == s.host {
                    s.host_name.clone()
                } else {
                    s.accepted.get(&who).cloned().unwrap_or_default()
                };
                s.actor = Some((name, x, y));
            }
            if let Some(tx) = &s.input {
                let _ = tx.send(InputMsg::Event { who, bytes });
            }
        }
    }

    /// Messaggio di un invitato, per il primo tecnico.
    fn to_host(&self, msg: Outgoing) {
        if let Some(tx) = self.state().host_out.clone()
            && let Err(mpsc::error::TrySendError::Full(msg)) = tx.try_send(msg)
        {
            // Coda piena di schermo: si aspetta, senza fermare l'invitato.
            tokio::spawn(async move { tx.send_timeout(msg, HOST_WAIT).await });
        }
    }

    fn link(&self) -> Option<Arc<ChatLink>> {
        self.state().link.clone()
    }

    /// Segnale del primo fotogramma di questo collegamento.
    pub fn frame_ready(&self) -> Arc<AtomicBool> {
        self.state().frame_ready.clone()
    }

    /// Dopo una caduta i comandi aspettano di nuovo la prima immagine.
    pub fn clear_frame(&self) {
        self.state().frame_ready.store(false, Ordering::Relaxed);
    }

    /// Blocca subito mouse e tastiera di chiunque e chiude gli invitati.
    pub fn close(&self) {
        let mut s = self.state();
        if let Some(tx) = s.input.take() {
            let _ = tx.send(InputMsg::Control(false));
        }
        s.accepted.clear();
        for (_, g) in s.guests.drain() {
            g.dismiss();
        }
        s.host_out = None;
        s.link = None;
        s.reset = None;
        s.session = None;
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

fn session_text(s: ters_industry_screen::SessionWant) -> String {
    format!(
        "session controls: video {}, privacy {}, local mouse {}, files {}",
        if s.video { "on" } else { "paused" },
        if s.privacy { "on" } else { "off" },
        if s.local_lock { "locked" } else { "free" },
        if s.files { "on" } else { "off" },
    )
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
        return ters_industry_screen::WindowsSource::primary()
            .map(|s| Box::new(s) as Box<dyn FrameSource>)
            .map_err(|e| e.to_string());
    }
    Ok(Box::new(SyntheticSource::new(1280, 720)))
}

#[cfg_attr(not(windows), allow(unused_variables))]
fn open_injector(mode: ScreenMode) -> Result<Box<dyn Injector>, String> {
    if input_fail_forced() {
        return Err("input device did not start".into());
    }
    #[cfg(windows)]
    if mode == ScreenMode::Real {
        return ters_industry_input::WindowsInjector::new()
            .map(|i| Box::new(i) as Box<dyn Injector>)
            .map_err(|e| e.to_string());
    }
    Ok(Box::new(LogInjector))
}

/// Il servizio non dice quale tasto è stato premuto: manda un evento vuoto. Qui
/// vale come una rotella ferma, che segna chi sta usando il PC e non fa nulla.
fn mosso_o_tasto(b: Vec<u8>) -> Vec<u8> {
    if b.is_empty() {
        InputEvent::Wheel { dy: 0 }.to_bytes()
    } else {
        b
    }
}

/// Col servizio mouse e tastiera li muove l'aiuto. Qui si tiene solo il conto
/// di quando il tecnico li usa.
struct NessunComando;

impl Injector for NessunComando {
    fn inject(&mut self, _ev: &InputEvent) -> Result<(), ters_industry_input::InputError> {
        Ok(())
    }
}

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
    Event { who: [u8; 16], bytes: Vec<u8> },
    /// Consenso del cliente cambiato.
    Control(bool),
    /// Un tecnico è uscito: rilascia solo ciò che teneva lui.
    ReleaseFrom([u8; 16]),
    /// Schermo scelto: origine e dimensione per il mouse.
    Monitor { x: i32, y: i32, w: u32, h: u32 },
    /// Mouse e touch locali bloccati dal tecnico.
    LocalLock(bool),
    /// Un movimento aspetta la risposta del cliente: nessun evento passa,
    /// qualunque sia il consenso, e i tasti tenuti si rilasciano.
    Sospendi(bool),
}

/// Dati per rientrare nella sessione già accettata se cade la rete.
pub struct Rejoin {
    /// Collegamento al centralino.
    pub client: ters_industry_transport::RelayClient,
    /// Login della macchina.
    pub token: [u8; 16],
    /// Sessione.
    pub session_id: [u8; 16],
    /// Radice.
    pub anchor: ters_industry_proto::TrustAnchor,
    /// Radice successiva, durante il passaggio.
    pub next_anchor: Option<ters_industry_proto::TrustAnchor>,
    /// Revoche.
    pub crl: ters_industry_proto::RevocationList,
    /// Certificato della macchina.
    pub cert: ters_industry_proto::Certificate,
    /// Chiave della macchina.
    pub signer: Arc<dyn ters_industry_core_crypto::Signer + Send + Sync>,
    /// Nome del tecnico atteso.
    pub expect_subject: String,
    /// Differenza tra l'ora del centralino e quella di questo PC.
    pub offset: i64,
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
    pub report: Option<ters_industry_ui_common::report::ReportContext>,
    /// Stato dei file per la finestra (`None`: terminale).
    pub files_ui: Option<std::sync::Arc<std::sync::Mutex<ters_industry_ui_common::FilesUi>>>,
    /// Tecnici invitati (`None`: sessione 1 a 1, hub interno).
    pub hub: Option<GuestHub>,
    /// Stato dei comandi di sessione per la finestra (`None`: terminale).
    pub session_ui: Option<Arc<dyn Fn(ters_industry_screen::SessionWant) + Send + Sync>>,
    /// Consenso del cliente. `None`: si ricava dal profilo, mouse e tastiera insieme.
    pub grant: Option<ters_industry_proto::ConsentGrant>,
}

/// Da dove passa la sessione.
pub enum Canale {
    /// Canale cifrato aperto da questo programma.
    Diretto(Box<SecureChannel<ters_industry_transport::RelayStream>>),
    /// Servizio di Windows: canale, chiave, schermo e comandi li tiene lui.
    /// Qui restano chat, file, REC e rapporto.
    Servizio(Box<Presa>),
}

#[cfg(test)]
impl Canale {
    /// Il canale cifrato, per le prove che lo usano da sole.
    #[allow(clippy::panic)]
    pub fn diretto(self) -> SecureChannel<ters_industry_transport::RelayStream> {
        match self {
            Canale::Diretto(c) => *c,
            Canale::Servizio(_) => panic!("atteso un canale diretto"),
        }
    }
}

impl From<SecureChannel<ters_industry_transport::RelayStream>> for Canale {
    fn from(c: SecureChannel<ters_industry_transport::RelayStream>) -> Self {
        Canale::Diretto(Box::new(c))
    }
}

impl From<Presa> for Canale {
    fn from(p: Presa) -> Self {
        Canale::Servizio(Box::new(p))
    }
}

/// Fa girare la sessione finché si chiude.
pub async fn machine_session(
    channel: impl Into<Canale>,
    presence: Box<dyn FnMut() -> bool + Send>,
    profile: Profile,
    mode: ScreenMode,
    files_dir: PathBuf,
    lang: String,
    front: Front,
) -> CloseReason {
    machine_session_inner(
        channel.into(),
        presence,
        profile,
        mode,
        files_dir,
        lang,
        front,
        None,
    )
    .await
}

/// Come [`machine_session`], con riconnessione sulla sessione già accettata.
#[allow(clippy::too_many_arguments)]
pub async fn machine_session_rejoin(
    channel: impl Into<Canale>,
    presence: Box<dyn FnMut() -> bool + Send>,
    profile: Profile,
    mode: ScreenMode,
    files_dir: PathBuf,
    lang: String,
    front: Front,
    rejoin: Rejoin,
) -> CloseReason {
    machine_session_inner(
        channel.into(),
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
    channel: Canale,
    presence: Box<dyn FnMut() -> bool + Send>,
    profile: Profile,
    mode: ScreenMode,
    files_dir: PathBuf,
    lang: String,
    front: Front,
    rejoin: Option<Rejoin>,
) -> CloseReason {
    let grant = front
        .grant
        .unwrap_or_else(|| ters_industry_proto::ConsentGrant::from_profile(profile));
    let hub = front.hub.clone().unwrap_or_default();
    if let Some(r) = rejoin.as_ref() {
        hub.set_host(r.session_id);
    }
    // Col servizio il filtro vero sta nella rete: ogni cambio va detto a lui.
    let al_servizio = match &channel {
        Canale::Servizio(p) => {
            hub.set_host(p.tecnico.sessione);
            Some(p.uscita().clone())
        }
        Canale::Diretto(_) => None,
    };
    let servizio = al_servizio.is_some();
    let nome_primo = match (&channel, rejoin.as_ref()) {
        (Canale::Servizio(p), _) => p.tecnico.nome.clone(),
        (_, Some(r)) => r.expect_subject.clone(),
        _ => String::new(),
    };
    // Canale diretto in uso, o quello nuovo dopo una ripresa.
    let (mut diretto, mut presa) = match channel {
        Canale::Diretto(c) => (Some(*c), None),
        Canale::Servizio(p) => (None, Some(p)),
    };
    // Lo schermo lo manda l'aiuto: qui non c'è una prima immagine da aspettare.
    hub.frame_ready().store(servizio, Ordering::Relaxed);
    ters_industry_input::arm_operator_stop(std::time::Duration::from_millis(
        ters_industry_input::hold_ms(),
    ));
    let (wire_tx, out_rx) = mpsc::channel(8);
    let (out_tx, mut fan_rx) = mpsc::channel(8);
    let (ev_tx, mut ev_rx) = mpsc::channel(64);
    let flow = ters_industry_transport::Flow::new();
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
    link.set_primo(hub.host(), wire_tx.clone());
    let fan_hub = hub.clone();
    let to_wire = wire_tx.clone();
    let host_live = Arc::new(AtomicBool::new(true));
    let host_live_fan = host_live.clone();
    let fan = tokio::spawn(async move {
        while let Some(m) = fan_rx.recv().await {
            fan_hub.fanout(&m);
            if host_live_fan.load(Ordering::Relaxed) && to_wire.send(m).await.is_err() {
                host_live_fan.store(false, Ordering::Relaxed);
            }
        }
    });

    // Input: un thread dedicato che possiede filtro e iniettore.
    let (in_tx, in_rx) = std::sync::mpsc::channel::<InputMsg>();
    let reset_enc = Arc::new(AtomicBool::new(false));
    let stop = Arc::new(AtomicBool::new(false));
    let video_on = Arc::new(AtomicBool::new(true));
    let (sel_tx, sel_rx) = std::sync::mpsc::channel::<u32>();
    let session_now = Arc::new(Mutex::new(ters_industry_screen::SessionWant::start(
        profile.files,
    )));
    let files_revoked = Arc::new(AtomicBool::new(false));
    let apply_session = {
        let video_on = video_on.clone();
        let reset_enc = reset_enc.clone();
        let link = link.clone();
        let in_tx = in_tx.clone();
        let out = out_tx.clone();
        let show = front.show.clone();
        let session_ui = front.session_ui.clone();
        let session_now = session_now.clone();
        let files_granted = profile.files;
        let files_revoked_apply = files_revoked.clone();
        Arc::new(move |want: ters_industry_screen::SessionWant| {
            let mut applied = ters_industry_screen::SessionWant {
                video: want.video,
                // Oscuramento e blocco locale solo con consenso completo.
                privacy: want.privacy && grant.complete,
                local_lock: want.local_lock && grant.complete,
                files: want.files && files_granted && !files_revoked_apply.load(Ordering::Relaxed),
            };
            applied = want_after_stop(applied, ters_industry_input::operator_stop_requested());
            let hooks = if applied.local_lock {
                ters_industry_input::set_local_blocked(true)
            } else if applied.privacy {
                ters_industry_input::start_guard()
            } else {
                let _ = ters_industry_input::set_local_blocked(false);
                Ok(())
            };
            if let Err(e) = hooks {
                applied = refuse_without_hooks(applied);
                let _ = ters_industry_input::set_local_blocked(false);
                show(ters_industry_ui_common::Line::System(
                    "Local lock is not available.".into(),
                ));
                let note = ters_industry_chat::ChatWire::Message {
                    id: 0,
                    text: format!("Local lock is not available: {e}"),
                    lang: "en".into(),
                    critical: false,
                    translation: None,
                };
                let _ = out.try_send(Outgoing::Ctrl(
                    ters_industry_screen::ScreenCtrl::SessionState(applied).to_bytes(),
                ));
                let _ = out.try_send(Outgoing::Chat(note.to_bytes()));
            }
            let changed = session_now.lock().map(|s| *s != applied).unwrap_or(true);
            let was_video = video_on.swap(applied.video, Ordering::Relaxed);
            if applied.video && !was_video {
                reset_enc.store(true, Ordering::Relaxed);
            }
            let _ = in_tx.send(InputMsg::LocalLock(applied.local_lock));
            link.set_files_allowed(applied.files);
            if let Ok(mut now) = session_now.lock() {
                *now = applied;
            }
            if let Some(ui) = &session_ui {
                ui(applied);
            }
            if changed {
                show(ters_industry_ui_common::Line::System(session_text(applied)));
            }
            let _ = out.try_send(Outgoing::Ctrl(
                ters_industry_screen::ScreenCtrl::SessionState(applied).to_bytes(),
            ));
        }) as Arc<dyn Fn(ters_industry_screen::SessionWant) + Send + Sync>
    };
    hub.start(
        in_tx.clone(),
        link.clone(),
        reset_enc.clone(),
        wire_tx.clone(),
        apply_session.clone(),
    );
    let rec_hub = hub.clone();
    let rec_stop = stop.clone();
    let rec_task = tokio::spawn(record_shown_loop(rec_hub, rec_stop));
    clear_customer_block();
    clear_input_fault();
    apply_session(ters_industry_screen::SessionWant::start(profile.files));
    let (mouse_on, keyboard_on) = grant.devices();
    let want_control = mouse_on || keyboard_on;
    // Solo per il primo tecnico: gli invitati hanno già avuto la loro copia.
    let host_tx = wire_tx;
    let ctl_tx = in_tx.clone();
    let enabled = Arc::new(AtomicBool::new(false));
    // Perché chiudere, anche quando il canale è fermo o sta riconnettendo.
    let (cut_tx, cut_rx) = tokio::sync::watch::channel::<Option<CloseReason>>(None);
    let commands = {
        let link = link.clone();
        let mut cmds = front.cmds;
        let enabled = enabled.clone();
        let cut = cut_tx.clone();
        let files_revoked = files_revoked.clone();
        let session_now = session_now.clone();
        let apply_session = apply_session.clone();
        // Coda propria verso la rete: con la rete ferma un clic su «Blocca»
        // non deve aspettare che parta il messaggio di prima.
        let (net_tx, mut net_rx) = mpsc::unbounded_channel();
        let out = out_tx.clone();
        tokio::spawn(async move {
            while let Some(m) = net_rx.recv().await {
                if out.send(m).await.is_err() {
                    break;
                }
            }
        });
        tokio::spawn(async move {
            while let Some(cmd) = cmds.recv().await {
                let msg = match cmd {
                    UserCmd::End => {
                        let _ = ctl_tx.send(InputMsg::Control(false));
                        let _ = cut.send(Some(CloseReason::LocalEnd));
                        Some(Outgoing::End)
                    }
                    // Prima il filtro sulla macchina, poi l'avviso al tecnico:
                    // bloccando, nessun evento passa dopo il clic del cliente.
                    UserCmd::Chat(ChatAction::Control(on)) => {
                        if on && (!profile.control || input_fault().is_some()) {
                            continue;
                        }
                        if ctl_tx.send(InputMsg::Control(on)).is_err() {
                            continue;
                        }
                        // Il blocco dalla finestra e quello del tasto possono arrivare insieme:
                        // la riga in chat si scrive una sola volta.
                        if enabled.swap(on, Ordering::Relaxed) == on {
                            None
                        } else {
                            link.apply(ChatAction::Control(on))
                        }
                    }
                    UserCmd::Chat(ChatAction::RevokeFiles) => {
                        files_revoked.store(true, Ordering::Relaxed);
                        let mut want = session_now
                            .lock()
                            .map(|s| *s)
                            .unwrap_or_else(|_| ters_industry_screen::SessionWant::start(false));
                        want.files = false;
                        apply_session(want);
                        link.apply(ChatAction::RevokeFiles)
                    }
                    // «Non ora»: il comando si blocca prima di togliere la sospensione.
                    UserCmd::Chat(ChatAction::RispondiMovimento(ok)) => {
                        if !link.movimento_in_attesa() {
                            continue;
                        }
                        if !ok {
                            let _ = ctl_tx.send(InputMsg::Control(false));
                            if enabled.swap(false, Ordering::Relaxed)
                                && let Some(m) = link.apply(ChatAction::Control(false))
                            {
                                let _ = net_tx.send(m);
                            }
                        }
                        let _ = ctl_tx.send(InputMsg::Sospendi(false));
                        link.apply(ChatAction::RispondiMovimento(ok))
                    }
                    UserCmd::Chat(a) => link.apply(a),
                };
                let end = matches!(msg, Some(Outgoing::End));
                if let Some(m) = msg
                    && (net_tx.send(m).is_err() || end)
                {
                    break;
                }
            }
        })
    };
    // Cattura: un thread dedicato, regolato dal flusso (nessuna coda di immagini).
    // La sorgente nasce qui: su Windows lo schermo è legato al thread.
    let capture = {
        let stop = stop.clone();
        let reset_enc = reset_enc.clone();
        let video_on = video_on.clone();
        let out = out_tx.clone();
        let flow = flow.clone();
        let in_tx = in_tx.clone();
        let frame_ready = hub.frame_ready();
        std::thread::spawn(move || {
            if servizio {
                return;
            }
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
                Encoder::video(ters_industry_ui_common::MAX_FPS, flow.bitrate())
            };
            ters_industry_ui_common::send_screen(
                &mut *source,
                &mut enc,
                &flow,
                &out,
                &ters_industry_ui_common::ScreenCtl {
                    stop: &stop,
                    reset: &reset_enc,
                    select: &sel_rx,
                    video: &video_on,
                    frame_ready: Some(frame_ready.as_ref()),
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
    let pulse = rejoin.as_ref().map(|r| {
        let client = r.client.clone();
        let token = r.token;
        let session_id = r.session_id;
        let out = out_tx.clone();
        tokio::spawn(async move {
            let mut api = None;
            loop {
                tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                if api.is_none() {
                    api = client.api().await.ok();
                }
                let Some(mut open) = api.take() else {
                    continue;
                };
                match ters_industry_transport::client_api::session_pulse(
                    &mut open, token, session_id,
                )
                .await
                {
                    Ok(None) => api = Some(open),
                    Ok(Some(reason)) => {
                        let _ = out.send(Outgoing::BrokerClosed(reason)).await;
                        break;
                    }
                    Err(_) => {}
                }
            }
        })
    });
    let block_out = out_tx.clone();
    drop(out_tx);

    let injector = {
        let show = front.show.clone();
        let out = block_out.clone();
        let link = link.clone();
        let enabled = enabled.clone();
        std::thread::spawn(move || {
            // Mouse e tastiera partono accesi solo se il consenso li ha concessi.
            let (mouse, keyboard) = grant.devices();
            let mut gate = InputGate::granted(profile, mouse, keyboard);
            let aperto = if servizio {
                Ok(Box::new(NessunComando) as Box<dyn Injector>)
            } else {
                open_injector(mode)
            };
            let mut inj = match aperto {
                Ok(i) => i,
                Err(e) => {
                    eprintln!("Mouse and keyboard not available: {e}");
                    note_input_fault(&show, &out, &link, &e);
                    return;
                }
            };
            if want_control {
                for ev in gate.set_enabled(true).unwrap_or_default() {
                    let _ = inj.inject(&ev);
                }
                enabled.store(true, Ordering::Relaxed);
                if let Some(m) = link.apply(ters_industry_ui_common::ChatAction::Control(true)) {
                    let _ = out.try_send(m);
                }
            }
            let mut warned = false;
            let mut sospeso = false;
            let mut acceso = want_control;
            while let Ok(msg) = in_rx.recv() {
                let (who, bytes) = match msg {
                    InputMsg::Event { .. } if sospeso => continue,
                    InputMsg::Event { who, bytes } => (who, bytes),
                    InputMsg::Sospendi(on) => {
                        if on != sospeso {
                            sospeso = on;
                            if let Some(u) = &al_servizio {
                                u.subito(&Voce::Comandi(acceso && !on));
                            }
                            for ev in gate.release_all() {
                                let _ = inj.inject(&ev);
                            }
                        }
                        continue;
                    }
                    InputMsg::Control(on) => {
                        acceso = on;
                        if let Some(u) = &al_servizio {
                            u.subito(&Voce::Comandi(on && !sospeso));
                        }
                        for ev in gate.set_enabled(on).unwrap_or_default() {
                            let _ = inj.inject(&ev);
                        }
                        warned = false;
                        continue;
                    }
                    InputMsg::ReleaseFrom(who) => {
                        for ev in gate.release_from(who) {
                            let _ = inj.inject(&ev);
                        }
                        continue;
                    }
                    InputMsg::Monitor { x, y, w, h } => {
                        inj.set_monitor(x, y, w, h);
                        continue;
                    }
                    InputMsg::LocalLock(on) => {
                        if let Err(e) = ters_industry_input::set_local_blocked(on) {
                            eprintln!("{e}");
                        }
                        continue;
                    }
                };
                let checked = InputEvent::from_bytes(&bytes)
                    .and_then(|ev| gate.check_from(who, ev, Instant::now()));
                match checked {
                    Ok(None) => {}
                    Ok(Some(ev)) => {
                        // Prima dell'invio: la finestra vede subito che il
                        // prossimo clic può venire dal tecnico.
                        LAST_TECH_INPUT.store(now_ms(), Ordering::Relaxed);
                        if let Err(e) = inj.inject(&ev) {
                            eprintln!("{e}");
                            if input_fault().is_none() {
                                note_input_fault(&show, &out, &link, &e.to_string());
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
            for ev in gate.release_all() {
                let _ = inj.inject(&ev);
            }
            let _ = ters_industry_input::set_local_blocked(false);
        })
    };

    let events = {
        let link = link.clone();
        let hub = hub.clone();
        let reset_enc = reset_enc.clone();
        let apply_session = apply_session.clone();
        let show = front.show.clone();
        let host = nome_primo;
        let sospendi = in_tx.clone();
        tokio::spawn(async move {
            let mut sospeso = false;
            while let Some(ev) = ev_rx.recv().await {
                match ev {
                    Event::Chat(b) => {
                        if let Some(copy) = link.chat_from(&host, &b) {
                            hub.fanout(&copy);
                        }
                        // Sulla stessa coda dei comandi: chi arriva dopo la
                        // richiesta di movimento trova già tutto fermo.
                        let ora = link.movimento_in_attesa();
                        if ora || sospeso {
                            sospeso = ora;
                            let _ = sospendi.send(InputMsg::Sospendi(ora));
                        }
                    }
                    Event::File(b) => link.file_in(b),
                    Event::Input(b) => hub.input_event(None, mosso_o_tasto(b)),
                    Event::Ctrl(b) => {
                        if b == b"need-full" {
                            reset_enc.store(true, Ordering::Relaxed);
                            continue;
                        }
                        match ScreenCtrl::from_bytes(&b) {
                            Some(ScreenCtrl::Select(id)) => {
                                show(ters_industry_ui_common::Line::System(format!(
                                    "technician selected screen {id}"
                                )));
                                let _ = sel_tx.send(id);
                            }
                            Some(ScreenCtrl::Session(want)) => apply_session(want),
                            Some(ScreenCtrl::Record(on)) => hub.set_recording(hub.host(), on),
                            _ => {}
                        }
                    }
                    Event::Screen(_) => {}
                }
            }
        })
    };

    let presence = Arc::new(Mutex::new(presence));
    // La chiave si guarda anche fuori dal canale: durante una riconnessione o
    // con la rete ferma nessun altro la controlla, e gli invitati continuano.
    let watchdog = {
        let p = presence.clone();
        let hub = hub.clone();
        let cut_tx = cut_tx.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(KEY_CHECK).await;
                if !p.lock().map(|mut f| f()).unwrap_or(false) {
                    hub.close();
                    let _ = cut_tx.send(Some(CloseReason::KeyRemoved));
                    // Tenuto aperto: chi aspetta il motivo deve poterlo leggere.
                    cut_tx.closed().await;
                    break;
                }
            }
        })
    };
    let stop_watch = {
        let cut = cut_tx.clone();
        let input = in_tx.clone();
        let apply = apply_session.clone();
        let link = link.clone();
        let capture_stop = stop.clone();
        let enabled = enabled.clone();
        let out = block_out;
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                if take_customer_block() {
                    let _ = input.send(InputMsg::Control(false));
                    if enabled.swap(false, Ordering::Relaxed)
                        && let Some(m) =
                            link.apply(ters_industry_ui_common::ChatAction::Control(false))
                    {
                        let _ = out.try_send(m);
                    }
                }
                ters_industry_input::poll_operator_stop();
                if ters_industry_input::operator_stop_requested() {
                    let _ = crate::servizio::ferma_se_pronto();
                    // Prima si chiude in locale: la coda dei comandi può essere piena.
                    apply(ters_industry_screen::SessionWant {
                        video: false,
                        privacy: false,
                        local_lock: false,
                        files: false,
                    });
                    let _ = input.send(InputMsg::Control(false));
                    let _ = input.send(InputMsg::LocalLock(false));
                    let _ = link.apply(ters_industry_ui_common::ChatAction::PhoneStop);
                    capture_stop.store(true, Ordering::Relaxed);
                    let _ = cut.send(Some(CloseReason::LocalEnd));
                    break;
                }
                if cut.is_closed() {
                    break;
                }
            }
        })
    };
    let mut out_rx = out_rx;
    let reason = loop {
        let p = presence.clone();
        let sessione = async {
            if let Some(presa) = presa.as_mut() {
                return presa.sessione(&mut out_rx, &ev_tx).await;
            }
            let Some(channel) = diretto.take() else {
                return CloseReason::Error("no channel".into());
            };
            run_session(
                channel,
                Some(Box::new(move || p.lock().map(|mut f| f()).unwrap_or(false))),
                &mut out_rx,
                ev_tx.clone(),
                flow.clone(),
            )
            .await
        };
        let reason = tokio::select! {
            r = sessione => r,
            // Il canale saluta da sé; se è fermo non si aspetta oltre.
            r = cut(cut_rx.clone(), CUT_GRACE) => r,
        };
        // Il pulsante che il tecnico teneva premuto non resta giù mentre si
        // riconnette: chi è alla macchina non lo saprebbe.
        let host = hub.host();
        let _ = in_tx.send(InputMsg::ReleaseFrom(host));
        if !reconnectable(&reason) {
            // Il primo tecnico è uscito: se restano colleghi, l'intervento continua.
            if hub.has_guests()
                && matches!(
                    reason,
                    CloseReason::PeerClosed(_) | CloseReason::BrokerClosed(_)
                )
                && presence.lock().map(|mut f| f()).unwrap_or(false)
            {
                host_live.store(false, Ordering::Relaxed);
                (front.show)(ters_industry_ui_common::Line::System(
                    "The first technician left. The others stay connected.".into(),
                ));
                let end = loop {
                    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
                    if !presence.lock().map(|mut f| f()).unwrap_or(false) {
                        break CloseReason::KeyRemoved;
                    }
                    if let Some(why) = cut_rx.borrow().clone() {
                        break why;
                    }
                    if !hub.has_guests() {
                        break reason.clone();
                    }
                };
                break end;
            }
            break reason;
        }
        if rejoin.is_none() && !servizio {
            break reason;
        }
        link.lost();
        reset_enc.store(true, Ordering::Relaxed);
        hub.clear_frame();
        (front.show)(ters_industry_ui_common::Line::System(
            "Network lost: reconnecting to the same session…".into(),
        ));
        // Intanto la coda si svuota: gli invitati continuano a vedere.
        let rientro = async {
            match (presa.as_mut(), rejoin.as_ref()) {
                (Some(p), _) => p.ripresa().await.map(|()| None),
                (None, Some(r)) => try_rejoin(r).await.map(Some),
                (None, None) => Err(String::new()),
            }
        };
        let again = tokio::select! {
            r = while_disconnected(&mut out_rx, &flow, rientro) => r,
            why = cut(cut_rx.clone(), std::time::Duration::ZERO) => break why,
        };
        let (again, held) = match again {
            Ok(x) => x,
            Err(why) => break why,
        };
        match again {
            Ok(ch) => {
                (front.show)(ters_industry_ui_common::Line::System("Reconnected.".into()));
                diretto = ch;
                if servizio {
                    hub.frame_ready().store(true, Ordering::Relaxed);
                }
                // Conferma e consenso forse persi nella caduta.
                let state = ChatWire::Control {
                    enabled: enabled.load(Ordering::Relaxed),
                };
                let session = session_now
                    .lock()
                    .map(|s| *s)
                    .unwrap_or_else(|_| ters_industry_screen::SessionWant::start(profile.files));
                let lost = link.resync();
                let tx = host_tx.clone();
                tokio::spawn(async move {
                    let state = Outgoing::Chat(state.to_bytes());
                    let session = Outgoing::Ctrl(
                        ters_industry_screen::ScreenCtrl::SessionState(session).to_bytes(),
                    );
                    for m in held.into_iter().chain(lost).chain([state, session]) {
                        let _ = tx.send(m).await;
                    }
                });
            }
            Err(_) => {
                (front.show)(ters_industry_ui_common::Line::System(
                    "Reconnect failed.".into(),
                ));
                break reason;
            }
        }
    };
    // Prima si ferma tutto su questo PC, poi si avvisa il centralino: se non
    // risponde, il tecnico è già fuori.
    let _ = in_tx.send(InputMsg::Control(false));
    let _ = in_tx.send(InputMsg::LocalLock(false));
    let _ = link.apply(ters_industry_ui_common::ChatAction::PhoneStop);
    hub.close();
    flow.close();
    stop.store(true, Ordering::Relaxed);
    rec_task.abort();
    commands.abort();
    stop_watch.abort();
    watchdog.abort();
    if let Some(p) = pulse {
        p.abort();
    }
    drop(host_tx);
    drop(out_rx);
    drop(ev_tx);
    drop(in_tx);
    fan.abort();
    // Gli ultimi messaggi ricevuti entrano nel registro.
    let _ = tokio::time::timeout(CUT_GRACE, events).await;
    // Il thread dell'input esce solo quando nessuno tiene più il mittente.
    drop(apply_session);
    let teardown = tokio::task::spawn_blocking(move || {
        // Prima la cattura: tiene un mittente verso il thread dell'input.
        let _ = capture.join();
        let _ = injector.join();
        link.finish();
    });
    let tell = async {
        if let Some(p) = &presa {
            p.uscita().subito(&Voce::Basta);
        }
        if let Some(r) = &rejoin {
            let _ = tokio::time::timeout(BROKER_CLOSE, close_on_broker(r)).await;
        }
    };
    let _ = tokio::join!(teardown, tell);
    ters_industry_input::clear_operator_stop();
    ters_industry_input::disarm_operator_stop();
    reason
}

/// Ogni quanto si guarda la chiave fuori dal canale.
const KEY_CHECK: std::time::Duration = std::time::Duration::from_millis(400);
/// Tempo lasciato al canale per salutare prima di tagliarlo.
const CUT_GRACE: std::time::Duration = std::time::Duration::from_secs(1);
/// Attesa massima del centralino a fine sessione.
const BROKER_CLOSE: std::time::Duration = std::time::Duration::from_secs(3);

/// Aspetta un motivo di chiusura, poi ancora `grace`.
async fn cut(
    mut rx: tokio::sync::watch::Receiver<Option<CloseReason>>,
    grace: std::time::Duration,
) -> CloseReason {
    let why = match rx.wait_for(Option::is_some).await {
        Ok(r) => r.clone(),
        Err(_) => None,
    };
    match why {
        Some(r) => {
            tokio::time::sleep(grace).await;
            r
        }
        None => std::future::pending().await,
    }
}

/// Durata massima di un tentativo: l'altro capo può essere già rientrato e
/// caduto di nuovo, aspettarlo i due minuti del relay bloccherebbe tutto.
const REJOIN_ATTEMPT: std::time::Duration = std::time::Duration::from_secs(15);

async fn try_rejoin(
    r: &Rejoin,
) -> Result<SecureChannel<ters_industry_transport::RelayStream>, String> {
    let start = Instant::now();
    loop {
        let attempt = tokio::time::timeout(REJOIN_ATTEMPT, async {
            let io = r
                .client
                .open(
                    r.session_id,
                    ters_industry_transport::Role::Machine.code(),
                    r.token,
                )
                .await
                .map_err(|e| e.to_string())?;
            let me = ters_industry_transport::PeerIdentity {
                anchor: &r.anchor,
                next_anchor: r.next_anchor.as_ref(),
                crl: &r.crl,
                my_cert: &r.cert,
                signer: &*r.signer,
                expect_subject: &r.expect_subject,
                expect_org: None,
            };
            ters_industry_transport::establish_on_relay(
                io,
                ters_industry_transport::Role::Machine,
                r.session_id,
                &me,
                ters_industry_transport::client_api::server_now(r.offset),
            )
            .await
            .map_err(|e| e.to_string())
        })
        .await;
        if let Ok(Ok(ch)) = attempt {
            return Ok(ch);
        }
        if start.elapsed() > std::time::Duration::from_secs(resume_secs()) {
            return Err("reconnect failed".into());
        }
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    }
}

/// Sessione di un tecnico invitato: stesso schermo, mouse e tastiera solo se ha
/// il comando. Finisce quando il cliente o il centralino lo tolgono.
pub async fn guest_session(
    channel: impl Into<Canale>,
    hub: GuestHub,
    session_id: [u8; 16],
    name: String,
) -> CloseReason {
    let (out_tx, mut out_rx) = mpsc::channel(64);
    let stop = Arc::new(Notify::new());
    let Some(link) = hub.link() else {
        return CloseReason::LocalEnd;
    };
    {
        let mut s = hub.state();
        // Cacciato mentre il canale si apriva.
        if !s.accepted.contains_key(&session_id) {
            return CloseReason::LocalEnd;
        }
        s.guests.insert(
            session_id,
            Guest {
                out: out_tx.clone(),
                stop: stop.clone(),
            },
        );
        // Chi entra dopo non ha le immagini di prima.
        s.last_reset = None;
        s.want_full();
        if let Some(code) = s.invite.clone() {
            let tx = out_tx.clone();
            tokio::spawn(async move {
                let _ = tx
                    .send(Outgoing::Ctrl(ters_industry_proto::invite_ctrl(&code)))
                    .await;
            });
        }
    }
    link.add_guest(session_id, &name, out_tx);
    let (ev_tx, mut ev_rx) = mpsc::channel(32);
    let hub_ev = hub.clone();
    let link_ev = link.clone();
    let events = tokio::spawn(async move {
        while let Some(ev) = ev_rx.recv().await {
            match ev {
                Event::Input(b) => hub_ev.input_event(Some(session_id), mosso_o_tasto(b)),
                Event::Chat(b) => {
                    if let Some(copy) = link_ev.guest_in(session_id, &b) {
                        hub_ev.fanout_except(Some(session_id), &copy);
                        hub_ev.to_host(copy);
                    }
                }
                Event::Ctrl(b) if b == b"need-full" => hub_ev.state().want_full(),
                Event::Ctrl(b) => match ters_industry_screen::ScreenCtrl::from_bytes(&b) {
                    Some(ters_industry_screen::ScreenCtrl::Session(want)) => {
                        hub_ev.apply_session(want);
                    }
                    Some(ters_industry_screen::ScreenCtrl::Record(on)) => {
                        hub_ev.set_recording(session_id, on);
                    }
                    _ => {}
                },
                Event::Screen(_) | Event::File(_) => {}
            }
        }
    });
    let sessione = async {
        match channel.into() {
            Canale::Diretto(c) => {
                let flow = ters_industry_transport::Flow::new();
                run_session(*c, None, &mut out_rx, ev_tx, flow).await
            }
            Canale::Servizio(mut p) => p.sessione(&mut out_rx, &ev_tx).await,
        }
    };
    let reason = tokio::select! {
        r = sessione => r,
        () = async {
            stop.notified().await;
            tokio::time::sleep(CUT_GRACE).await;
        } => CloseReason::BrokerClosed("removed by the customer".into()),
    };
    events.abort();
    link.remove_guest(session_id);
    {
        let mut s = hub.state();
        s.guests.remove(&session_id);
        s.busy.remove(&session_id);
        s.recording.remove(&session_id);
        if s.recording.is_empty() {
            s.shown_ms = None;
        }
        if let Some(tx) = &s.input {
            let _ = tx.send(InputMsg::ReleaseFrom(session_id));
        }
    }
    reason
}

async fn close_on_broker(r: &Rejoin) -> Result<(), String> {
    let mut api = r.client.api().await.map_err(|e| e.to_string())?;
    ters_industry_transport::client_api::call(
        &mut api,
        &ters_industry_proto::ApiRequest::SessionClosed {
            token: r.token,
            session_id: r.session_id,
        },
    )
    .await?;
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod stop_tests {
    use super::{refuse_without_hooks, want_after_stop};

    #[cfg(feature = "sim-usb")]
    #[test]
    fn input_guasto_non_apre_il_dispositivo() {
        super::set_input_fail_for_proof(true);
        let err = super::open_injector(super::ScreenMode::Synthetic)
            .err()
            .unwrap_or_default();
        super::set_input_fail_for_proof(false);
        assert!(err.contains("did not start"));
        assert!(super::open_injector(super::ScreenMode::Synthetic).is_ok());
    }

    #[test]
    fn dopo_lo_stop_oscuramento_e_blocco_non_tornano() {
        let want = ters_industry_screen::SessionWant {
            video: true,
            privacy: true,
            local_lock: true,
            files: true,
        };
        let kept = want_after_stop(want, false);
        assert!(kept.privacy && kept.local_lock);
        let stopped = want_after_stop(want, true);
        assert!(!stopped.privacy && !stopped.local_lock);
        assert!(!stopped.video && !stopped.files);
    }

    #[test]
    fn blocco_del_cliente_passa_anche_senza_coda() {
        super::clear_customer_block();
        assert!(!super::take_customer_block());
        super::request_customer_block();
        assert!(super::take_customer_block());
        assert!(!super::take_customer_block());
        super::request_customer_block();
        super::clear_customer_block();
        assert!(!super::take_customer_block());
    }

    #[tokio::test]
    async fn il_ciclo_rec_si_ferma_con_la_sessione() {
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let hub = super::GuestHub::new();
        let task = tokio::spawn(super::record_shown_loop(hub, stop.clone()));
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        assert!(!task.is_finished());
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        tokio::time::timeout(std::time::Duration::from_secs(2), task)
            .await
            .expect("il ciclo REC deve uscire a fine sessione")
            .expect("ciclo REC");
    }

    #[test]
    fn senza_hook_oscuramento_e_blocco_non_si_accettano() {
        let want = ters_industry_screen::SessionWant {
            video: true,
            privacy: true,
            local_lock: true,
            files: true,
        };
        let refused = refuse_without_hooks(want);
        assert!(!refused.privacy && !refused.local_lock);
        assert!(refused.video && refused.files);
    }
}
