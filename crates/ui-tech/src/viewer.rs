//! Sessione nella finestra del tecnico: barra (cliente verificato, durata,
//! permessi, rete, «Termina»), schermo del cliente, mouse e tastiera, chat.

use crate::rapporto::{ReportForm, open_folder};
use eframe::egui;
use irss_input::{Button, InputEvent, KeyCode, NamedKey};
use irss_proto::Profile;
use irss_screen::Decoder;
use irss_transport::Outgoing;
use irss_ui_common::art::{self, Icon};

use crate::cellulare::{PhoneLink, PhonePanel};
use irss_ui_common::{
    ChatAction, ChatLink, ChatLog, ChatWindow, Line, Role, save_pasted_image, theme,
};
use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

/// Stato condiviso tra la rete e la finestra.
#[derive(Debug, Default)]
pub struct Shared {
    /// Schermo ricostruito.
    pub decoder: Decoder,
    /// Aumenta a ogni aggiornamento dello schermo.
    pub version: u64,
    /// Chat (tutta la cronologia).
    pub log: ChatLog,
    /// Motivo di chiusura, quando la sessione è finita.
    pub closed: Option<String>,
    /// Per chiedere alla finestra di ridisegnarsi.
    pub ctx: Option<egui::Context>,
    /// Byte dello schermo ricevuti dall'ultima misura.
    pub rx_bytes: u64,
    /// Schermi della macchina.
    pub monitors: Vec<irss_screen::MonitorInfo>,
    /// Schermo scelto.
    pub monitor: u32,
    /// Partecipanti, se la sessione è condivisa.
    pub party: Option<irss_proto::PartyView>,
    /// Ultimo invito creato.
    pub invite: Option<String>,
    /// Il tecnico ha chiesto un invito.
    pub invite_wanted: bool,
    /// Azione sul gettone da mandare al centralino.
    pub party_click: Option<irss_ui_common::party::PartyClick>,
    /// Nome di questo tecnico.
    pub me: String,
    /// Rete caduta, riconnessione in corso: mouse e tastiera non partono.
    pub reconnecting: bool,
    /// Comandi di sessione confermati dalla macchina.
    pub session: irss_screen::SessionWant,
    rx_since: Option<Instant>,
    rx_bps: u64,
}

impl Shared {
    /// Aggiunge un avviso alla chat.
    pub fn push_chat(&mut self, line: String) {
        self.log.push(Line::System(line));
    }

    /// Banda dello schermo ricevuta (bit/s), media sull'ultimo secondo.
    pub fn rx_rate(&mut self) -> u64 {
        let now = Instant::now();
        let since = *self.rx_since.get_or_insert(now);
        let dt = now.duration_since(since).as_secs_f64();
        if dt >= 1.0 {
            self.rx_bps = (self.rx_bytes as f64 * 8.0 / dt) as u64;
            self.rx_bytes = 0;
            self.rx_since = Some(now);
        }
        self.rx_bps
    }

    /// Chiede un nuovo disegno della finestra.
    pub fn repaint(&self) {
        if let Some(c) = &self.ctx {
            c.request_repaint();
        }
    }
}

/// Scelta del tecnico dopo la fine della sessione.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndChoice {
    /// Torna alla schermata «New session».
    New,
    /// Chiude il programma.
    Exit,
}

/// Chi è dall'altra parte e cosa può fare il tecnico.
#[derive(Debug, Clone)]
pub struct SessionInfo {
    /// Nome verificato della macchina (dal certificato).
    pub machine: String,
    /// Cliente (organizzazione del certificato della macchina).
    pub customer: String,
    /// Profilo concesso dal cliente.
    pub granted: Profile,
    /// Profilo chiesto dal tecnico.
    pub requested: Profile,
    /// Lingua del cliente.
    pub language: String,
}

/// Lo schermo del cliente con la barra della sessione.
pub struct Viewer {
    shared: Arc<Mutex<Shared>>,
    out: mpsc::Sender<Outgoing>,
    info: SessionInfo,
    tex: Option<egui::TextureHandle>,
    seen: u64,
    remote_focus: bool,
    mods: (bool, bool, bool),
    keys_down: HashSet<KeyCode>,
    buttons_down: HashSet<Button>,
    last_move: Option<(u16, u16)>,
    /// Ultima posizione del puntatore nella finestra.
    pointer: Option<egui::Pos2>,
    /// Rotella non ancora mandata (i touchpad danno frazioni di riga).
    wheel: f32,
    /// Eventi della finestra presi prima di egui (vedi `take_keys`).
    captured: Option<Vec<egui::Event>>,
    ended: bool,
    link: Arc<ChatLink>,
    chat: ChatWindow,
    started: Instant,
    closed_after: Option<Duration>,
    real_size: bool,
    confirm_end: bool,
    show_summary: bool,
    /// Cartella dove salvare screenshot e registrazioni, senza chiedere il percorso.
    save_dir: std::path::PathBuf,
    /// Registrazione in corso di ciò che il tecnico vede.
    recording: Option<irss_screen::ScreenRecord>,
    /// Ultimo fotogramma preso per la registrazione.
    record_at: Option<Instant>,
    /// Il cliente ha abilitato mouse e tastiera.
    control_on: bool,
    /// Cellulare del cliente (video e voce).
    phone: PhonePanel,
    /// Messaggi del cellulare da mandare al cliente.
    phone_out: Vec<ChatAction>,
    /// Messaggi da mostrare a fine sessione (registro salvato, consegnato…);
    /// `None` finché il salvataggio è in corso.
    pub notes: Option<Vec<String>>,
    /// Offrire «New session» a fine sessione (finestra completa).
    pub offer_new: bool,
    /// Rapporto PDF di fine sessione.
    report: ReportForm,
    /// Registro della sessione, per gli eventi della finestra.
    rec: Option<irss_ui_common::Recorder>,
    /// Altezza della barra di sessione, misurata al disegno precedente.
    bar_h: f32,
    /// Alto del riquadro centrale, dove parte la barra.
    page_top: f32,
}

impl Viewer {
    /// Nuova vista della sessione.
    pub fn new(
        shared: Arc<Mutex<Shared>>,
        out: mpsc::Sender<Outgoing>,
        info: SessionInfo,
        link: Arc<ChatLink>,
    ) -> Self {
        let mut chat = ChatWindow::new(Role::Technician, &info.machine).with_lang(&link.lang());
        // Come il telefono: la chat parte chiusa e si apre a comparsa.
        chat.open = false;
        if let Ok(mut s) = shared.lock() {
            let (r, g) = (info.requested, info.granted);
            if (r.control && !g.control) || (r.files && !g.files) {
                s.push_chat(format!(
                    "The customer granted less than requested: {}.",
                    g.describe()
                ));
            }
        }
        Viewer {
            shared,
            out,
            info,
            tex: None,
            seen: 0,
            remote_focus: false,
            mods: (false, false, false),
            keys_down: HashSet::new(),
            buttons_down: HashSet::new(),
            last_move: None,
            pointer: None,
            wheel: 0.0,
            captured: None,
            ended: false,
            link,
            chat,
            started: Instant::now(),
            closed_after: None,
            real_size: false,
            confirm_end: false,
            show_summary: true,
            save_dir: std::env::temp_dir().join("IRSS-ricevuti"),
            recording: None,
            record_at: None,
            control_on: false,
            phone: PhonePanel::new(None),
            phone_out: Vec::new(),
            notes: None,
            offer_new: false,
            report: ReportForm::default(),
            rec: None,
            bar_h: 96.0,
            page_top: 0.0,
        }
    }

    /// Sessione ancora aperta.
    pub fn is_open(&self) -> bool {
        self.shared.lock().is_ok_and(|s| s.closed.is_none())
    }

    /// Titolo della finestra: dice sempre su quale macchina si lavora.
    pub fn title(&self) -> String {
        format!("TERS - {} · {}", self.info.customer, self.info.machine)
    }

    /// La sessione passa in una scheda non visibile.
    pub fn park(&mut self) {
        self.take_back();
        self.phone.mute();
    }

    /// Ciò che va fatto anche quando la scheda non si vede: il telefono si
    /// stacca se il cliente lo chiede o la sessione finisce. La registrazione
    /// continua e, a sessione chiusa, il file si salva.
    pub fn background(&mut self, ctx: &egui::Context) {
        let shared = self.shared.clone();
        let Ok(s) = shared.lock() else { return };
        let closed = s.closed.is_some();
        let actions = if !closed {
            self.phone.poll(ctx, &s.log)
        } else {
            self.phone.stop()
        };
        drop(s);
        // Un telefono collegato mentre la scheda è nascosta non deve sentire.
        self.phone.mute();
        for a in actions {
            if let Some(o) = self.link.apply(a) {
                let _ = self.out.try_send(o);
            }
        }
        if closed {
            self.finish_record();
        } else {
            self.capture_record_frame(ctx);
        }
    }

    /// Mentre si comanda la macchina i tasti sono suoi: egui li userebbe per
    /// spostarsi tra i pulsanti (Tab, frecce) e premerli (Spazio, Invio).
    /// Il puntatore resta alla finestra: Termina, chat e «clic fuori» devono
    /// funzionare anche mentre si comanda.
    pub fn take_keys(&mut self, raw: &mut egui::RawInput) {
        self.captured = None;
        if !self.remote_focus || self.confirm_end {
            return;
        }
        let mut keys = Vec::new();
        raw.events.retain(|ev| {
            let steal = matches!(
                ev,
                egui::Event::Key { .. }
                    | egui::Event::Text(_)
                    | egui::Event::Ime(_)
                    | egui::Event::ModifiersChanged(_)
                    | egui::Event::Copy
                    | egui::Event::Cut
                    | egui::Event::Paste(_)
                    | egui::Event::PasteImage(_)
            );
            if steal {
                keys.push(ev.clone());
                false
            } else {
                true
            }
        });
        self.captured = Some(keys);
    }

    /// Nome della macchina di questa sessione.
    pub fn machine_name(&self) -> String {
        self.info.machine.clone()
    }

    /// Collega il registro di sessione agli eventi della finestra.
    pub fn with_recorder(mut self, rec: irss_ui_common::Recorder) -> Self {
        self.rec = Some(rec);
        self
    }

    fn note(&self, text: &str) {
        if let Some(r) = &self.rec {
            r.event(text);
        }
    }

    /// Permette il cellulare del cliente (serve il collegamento al centralino).
    pub fn with_phone(mut self, link: PhoneLink) -> Self {
        self.phone = PhonePanel::new(Some(link));
        self
    }

    /// Cartella di salvataggio automatico di screenshot e registrazioni.
    pub fn with_save_dir(mut self, dir: std::path::PathBuf) -> Self {
        self.save_dir = dir;
        self
    }

    /// Pulsante «Cellulare»: apre la finestra e fa comparire il QR al cliente.
    /// Un secondo clic la nasconde anche se il telefono non è collegato.
    fn phone_button(&mut self) {
        self.take_back();
        if self.phone.open {
            self.phone.open = false;
            return;
        }
        self.phone.open = true;
        let a = self.phone.start();
        self.phone_out.extend(a);
    }

    fn stamp() -> String {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        format!("{secs}")
    }

    fn toggle_record(&mut self) {
        if self.recording.is_some() {
            self.finish_record();
            return;
        }
        let mut rec = irss_screen::ScreenRecord::new(irss_ui_common::MAX_FPS);
        if let Some(frame) = self
            .shared
            .lock()
            .ok()
            .and_then(|s| s.decoder.frame().cloned())
        {
            let _ = rec.push(&frame);
        }
        self.recording = Some(rec);
        self.record_at = None;
        if let Ok(mut s) = self.shared.lock() {
            s.push_chat("Recording started.".into());
        }
        self.note("recording started");
    }

    fn capture_record_frame(&mut self, ctx: &egui::Context) {
        if self.recording.is_none() {
            return;
        }
        let step = Duration::from_millis(1000 / u64::from(irss_ui_common::MAX_FPS.max(1)));
        if let Some(at) = self.record_at
            && at.elapsed() < step
        {
            ctx.request_repaint_after(step.saturating_sub(at.elapsed()));
            return;
        }
        self.record_at = Some(Instant::now());
        if let Some(rec) = self.recording.as_mut()
            && let Some(frame) = self
                .shared
                .lock()
                .ok()
                .and_then(|s| s.decoder.frame().cloned())
        {
            let _ = rec.push(&frame);
        }
        ctx.request_repaint_after(step);
    }

    fn finish_record(&mut self) {
        let Some(rec) = self.recording.take() else {
            return;
        };
        self.record_at = None;
        let _ = std::fs::create_dir_all(&self.save_dir);
        let path = self
            .save_dir
            .join(format!("irss-registrazione-{}.webm", Self::stamp()));
        match rec.finish().and_then(|b| {
            std::fs::write(&path, b).map_err(|_| irss_screen::ScreenError::Capture("write".into()))
        }) {
            Ok(()) => {
                if let Ok(mut s) = self.shared.lock() {
                    s.push_chat(format!("Recording saved: {}", path.display()));
                }
                self.note(&format!("recording saved: {}", path.display()));
            }
            Err(e) => {
                if let Ok(mut s) = self.shared.lock() {
                    s.push_chat(format!("Recording not saved: {e}"));
                }
            }
        }
    }

    fn send_input(&self, ev: InputEvent) {
        // Coda piena: l'evento si perde invece di bloccare la finestra.
        let _ = self.out.try_send(Outgoing::Input(ev.to_bytes()));
    }

    /// Salva il rapporto su questo PC, lo invia al cliente e chiude.
    fn end_with_report(&mut self) {
        if self.ended {
            return;
        }
        self.ended = true;
        self.report.saved = Some(self.link.save_report(&self.report.text));
        let msgs = self.link.send_report_and_end(&self.report.text);
        if msgs.is_empty() {
            return;
        }
        self.send_all(msgs);
    }

    /// In ordine e senza perdere «fine» se la coda è piena.
    fn send_all(&self, msgs: Vec<Outgoing>) {
        let out = self.out.clone();
        let _ = std::thread::Builder::new()
            .name("irss-fine".into())
            .spawn(move || {
                for m in msgs {
                    if out.blocking_send(m).is_err() {
                        break;
                    }
                }
            });
    }

    /// Chiude la sessione senza rapporto.
    pub fn end(&mut self) {
        self.finish_record();
        if !self.ended {
            self.ended = true;
            self.send_all(vec![Outgoing::End]);
        }
    }

    fn key(&mut self, key: KeyCode, down: bool) {
        if down {
            self.keys_down.insert(key);
        } else if !self.keys_down.remove(&key) {
            return;
        }
        self.send_input(InputEvent::Key { key, down });
    }

    /// `over(p)`: il punto è sull'immagine e non sotto la chat.
    /// `typing`: un campo di testo ha la tastiera.
    fn forward(
        &mut self,
        events: &[egui::Event],
        rect: egui::Rect,
        over: &dyn Fn(egui::Pos2) -> bool,
        typing: bool,
    ) {
        let kb = self.remote_focus && !typing;
        let norm = |p: egui::Pos2| {
            let x = ((p.x - rect.min.x) / rect.width()).clamp(0.0, 1.0);
            let y = ((p.y - rect.min.y) / rect.height()).clamp(0.0, 1.0);
            ((x * 65535.0) as u16, (y * 65535.0) as u16)
        };
        for ev in events {
            if let egui::Event::PointerMoved(p) | egui::Event::PointerButton { pos: p, .. } = ev {
                self.pointer = Some(*p);
            }
            match ev {
                // Solo mentre si comanda: passando sopra l'immagine il puntatore
                // della macchina si muoverebbe sotto le mani dell'operatore.
                egui::Event::PointerMoved(p)
                    if over(*p) && (self.remote_focus || !self.buttons_down.is_empty()) =>
                {
                    let (x, y) = norm(*p);
                    if self.last_move != Some((x, y)) {
                        self.last_move = Some((x, y));
                        self.send_input(InputEvent::MouseMove { x, y });
                    }
                }
                egui::Event::PointerButton {
                    pos,
                    button,
                    pressed,
                    ..
                } => {
                    let button = match button {
                        egui::PointerButton::Primary => Button::Left,
                        egui::PointerButton::Secondary => Button::Right,
                        egui::PointerButton::Middle => Button::Middle,
                        _ => continue,
                    };
                    // Pressione solo sull'immagine; rilascio solo se la pressione è stata inviata.
                    let send = if *pressed {
                        over(*pos) && self.buttons_down.insert(button)
                    } else {
                        self.buttons_down.remove(&button)
                    };
                    if !send {
                        continue;
                    }
                    let (x, y) = norm(*pos);
                    self.send_input(InputEvent::MouseMove { x, y });
                    self.send_input(InputEvent::Button {
                        button,
                        down: *pressed,
                    });
                }
                egui::Event::WindowFocused(false) => self.release_all(),
                egui::Event::MouseWheel { unit, delta, .. }
                    if self.remote_focus && self.pointer.is_some_and(over) =>
                {
                    let lines = match unit {
                        egui::MouseWheelUnit::Line => delta.y,
                        egui::MouseWheelUnit::Point => delta.y / 40.0,
                        egui::MouseWheelUnit::Page => delta.y * 10.0,
                    };
                    self.wheel += lines;
                    let whole = self.wheel.trunc();
                    self.wheel -= whole;
                    let dy = (-whole).clamp(-10.0, 10.0) as i8;
                    if dy != 0 {
                        self.send_input(InputEvent::Wheel { dy });
                    }
                }
                egui::Event::ModifiersChanged(m) if kb => {
                    let now = (m.command || m.ctrl || m.mac_cmd, m.shift, m.alt);
                    // Ctrl o Alt rilasciati: si rilasciano anche le lettere delle scorciatoie.
                    if (self.mods.0 && !now.0) || (self.mods.2 && !now.2) {
                        let chars: Vec<KeyCode> = self
                            .keys_down
                            .iter()
                            .filter(|k| matches!(k, KeyCode::Char(_)))
                            .copied()
                            .collect();
                        for k in chars {
                            self.key(k, false);
                        }
                    }
                    let pairs = [
                        (self.mods.0, now.0, NamedKey::Ctrl),
                        (self.mods.1, now.1, NamedKey::Shift),
                        (self.mods.2, now.2, NamedKey::Alt),
                    ];
                    for (before, after, k) in pairs {
                        if before != after {
                            self.key(KeyCode::Named(k), after);
                        }
                    }
                    self.mods = now;
                }
                egui::Event::Copy
                | egui::Event::Cut
                | egui::Event::Paste(_)
                | egui::Event::PasteImage(_)
                    if kb =>
                {
                    // Scorciatoie: si inviano i tasti, non il contenuto degli appunti.
                    let c = match ev {
                        egui::Event::Copy => 'c',
                        egui::Event::Cut => 'x',
                        _ => 'v',
                    };
                    self.key(KeyCode::Char(c), true);
                }
                egui::Event::Key { key, pressed, .. } if kb => {
                    if let Some(k) = map_key(*key, self.mods.0 || self.mods.2) {
                        self.key(k, *pressed);
                    }
                }
                egui::Event::Text(t) if kb && !self.mods.0 => {
                    self.send_input(InputEvent::Text(t.clone()));
                }
                _ => {}
            }
        }
    }
}

/// Tasti speciali sempre; lettere e cifre solo con Ctrl o Alt (altrimenti
/// arrivano come testo).
fn map_key(key: egui::Key, with_command: bool) -> Option<KeyCode> {
    use egui::Key as K;
    let named = match key {
        K::Enter => NamedKey::Enter,
        K::Tab => NamedKey::Tab,
        K::Escape => NamedKey::Escape,
        K::Backspace => NamedKey::Backspace,
        K::Delete => NamedKey::Delete,
        K::Insert => NamedKey::Insert,
        K::Home => NamedKey::Home,
        K::End => NamedKey::End,
        K::PageUp => NamedKey::PageUp,
        K::PageDown => NamedKey::PageDown,
        K::ArrowUp => NamedKey::Up,
        K::ArrowDown => NamedKey::Down,
        K::ArrowLeft => NamedKey::Left,
        K::ArrowRight => NamedKey::Right,
        K::F1 => NamedKey::F(1),
        K::F2 => NamedKey::F(2),
        K::F3 => NamedKey::F(3),
        K::F4 => NamedKey::F(4),
        K::F5 => NamedKey::F(5),
        K::F6 => NamedKey::F(6),
        K::F7 => NamedKey::F(7),
        K::F8 => NamedKey::F(8),
        K::F9 => NamedKey::F(9),
        K::F10 => NamedKey::F(10),
        K::F11 => NamedKey::F(11),
        K::F12 => NamedKey::F(12),
        other => {
            let name = other.name();
            let mut chars = name.chars();
            return match (chars.next(), chars.next()) {
                (Some(c), None) if with_command && c.is_ascii_alphanumeric() => {
                    Some(KeyCode::Char(c.to_ascii_lowercase()))
                }
                _ => None,
            };
        }
    };
    Some(KeyCode::Named(named))
}

/// Durata come «m:ss» oppure «h:mm:ss».
pub fn clock(d: Duration) -> String {
    let s = d.as_secs();
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// Banda ricevuta in forma leggibile.
fn rate_text(bps: u64) -> String {
    if bps >= 1_000_000 {
        format!("{:.1} Mbit/s", bps as f64 / 1e6)
    } else {
        format!("{} kbit/s", bps / 1000)
    }
}

/// Il cliente non ha concesso mouse e tastiera: vale per il primo tecnico, che
/// ha chiesto il permesso. L'invitato entra in sola visione e segue il gettone.
fn control_denied(s: &Shared, granted: Profile) -> bool {
    !granted.control
        && s.party.as_ref().is_none_or(|p| {
            p.participants
                .iter()
                .any(|t| t.session_id == p.room && t.name == s.me)
        })
}

/// Chi può comandare: chi ha il permesso del cliente e, con più tecnici, il
/// gettone.
fn may_command(s: &Shared, granted: Profile) -> bool {
    !control_denied(s, granted)
        && s.party
            .as_ref()
            .is_none_or(|p| p.together || p.commander.as_deref() == Some(s.me.as_str()))
}

impl Viewer {
    /// Rilascia tasti e pulsanti tenuti premuti (cambio di fuoco, fine).
    fn release_all(&mut self) {
        for k in self.keys_down.clone() {
            self.key(k, false);
        }
        for b in std::mem::take(&mut self.buttons_down) {
            self.send_input(InputEvent::Button {
                button: b,
                down: false,
            });
        }
        self.mods = (false, false, false);
    }

    /// Asks the customer to enable mouse and keyboard.
    fn ask_control(&mut self) {
        let may = self
            .shared
            .lock()
            .is_ok_and(|s| may_command(&s, self.info.granted));
        if may && let Some(o) = self.link.apply(ChatAction::RequestControl) {
            let _ = self.out.try_send(o);
        }
    }

    fn take_back(&mut self) {
        if self.remote_focus {
            self.release_all();
            self.remote_focus = false;
        }
    }

    /// Cambia un comando di sessione e lo manda alla macchina.
    fn toggle_session(&mut self, change: impl FnOnce(&mut irss_screen::SessionWant)) {
        let mut want = self
            .shared
            .lock()
            .ok()
            .map(|s| s.session)
            .unwrap_or_else(|| irss_screen::SessionWant::start(self.info.granted.files));
        change(&mut want);
        if !self.info.granted.files {
            want.files = false;
        }
        if let Ok(mut s) = self.shared.lock() {
            s.session = want;
            s.repaint();
        }
        self.link.set_files_allowed(want.files);
        let _ = self.out.try_send(irss_transport::Outgoing::Ctrl(
            irss_screen::ScreenCtrl::Session(want).to_bytes(),
        ));
        if !want.video {
            self.take_back();
        }
    }

    /// Chat a comparsa, con il menu di sessione (partecipanti e comando).
    fn chat_popup(
        &mut self,
        ctx: &egui::Context,
        active: bool,
        may: bool,
        ctl: bool,
    ) -> Vec<ChatAction> {
        if !self.chat.open {
            return if let Ok(mut shared) = self.shared.lock() {
                self.chat.show(ctx, &mut shared.log, active)
            } else {
                Vec::new()
            };
        }
        let mut actions = Vec::new();
        let mut open = true;
        let area = ctx.content_rect();
        let top = popup_top(self.page_top.max(area.top()), self.bar_h);
        let max_w = (area.width() - 24.0).clamp(280.0, 560.0);
        let chat_w = 500.0_f32.min(max_w);
        let max_h = (area.bottom() - top - 12.0).max(160.0);
        let chat_area = egui::Rect::from_min_max(
            egui::pos2(area.left() + 8.0, top),
            egui::pos2(area.right() - 8.0, area.bottom() - 8.0),
        );
        let mut party_click = None;
        let mut invite = None;
        let mut party = None;
        let mut me = String::new();
        let mut closed = None;
        let mut reconnecting = false;
        let mut shared_session = false;
        if let Ok(shared) = self.shared.lock() {
            party = shared.party.clone();
            me = shared.me.clone();
            invite = shared.invite.clone();
            closed = shared.closed.clone();
            reconnecting = shared.reconnecting;
            shared_session = shared.party.is_some() && !control_denied(&shared, self.info.granted);
        }
        let hint = match closed.as_deref() {
            Some(r) => format!("Session closed: {r}"),
            None if reconnecting => "Network lost: reconnecting · mouse and keyboard off".into(),
            None if !may && shared_session => {
                "View only: another technician has the command".into()
            }
            None if !may => "View only: the customer did not grant mouse and keyboard".into(),
            None if !ctl => "Mouse blocked · Ask for control".into(),
            None if self.remote_focus => "Controlling · click outside to take back".into(),
            None => "Click the screen to control".into(),
        };
        let mut ask = false;
        egui::Window::new(format!("Chat with {}", self.info.machine))
            .id(egui::Id::unique("chat-tecnico"))
            .open(&mut open)
            .collapsible(true)
            .resizable(true)
            .constrain(true)
            .constrain_to(chat_area)
            .max_size([max_w, max_h])
            .default_size([chat_w, max_h.min(520.0)])
            .default_pos(egui::pos2(chat_area.right() - chat_w - 4.0, top))
            .show(ctx, |ui| {
                egui::CollapsingHeader::new("Session")
                    .default_open(true)
                    .show(ui, |ui| {
                        if let Some(party) = &party {
                            party_click = irss_ui_common::party::bar(ui, party, false, &me);
                        }
                        if let Some(code) = &invite {
                            ui.label(format!("Invite code: {code}"));
                        }
                        ui.label(
                            egui::RichText::new(format!("Customer speaks {}", self.info.language))
                                .small()
                                .color(theme::MUTED()),
                        );
                        ui.label(egui::RichText::new(&hint).small().color(theme::MUTED()));
                        if active && may && !ctl && ui.button("Ask for control").clicked() {
                            ask = true;
                        }
                    });
                ui.separator();
                if let Ok(mut shared) = self.shared.lock() {
                    actions = self.chat.show_in(ui, &mut shared.log, active);
                }
            });
        self.chat.open = open;
        if ask {
            self.ask_control();
        }
        if let Some(click) = party_click
            && let Ok(mut s) = self.shared.lock()
        {
            match click {
                irss_ui_common::party::PartyClick::Invite => {
                    s.invite_wanted = true;
                }
                other => {
                    s.party_click = Some(other);
                }
            }
            s.repaint();
        }
        actions
    }

    /// Disegna la sessione. A sessione chiusa restituisce la scelta del tecnico.
    pub fn draw(&mut self, ui: &mut egui::Ui) -> Option<EndChoice> {
        let ctx = ui.ctx().clone();
        let shared_arc = self.shared.clone();
        let Ok(mut shared) = shared_arc.lock() else {
            return None;
        };
        if shared.version != self.seen {
            self.seen = shared.version;
            if let Some(f) = shared.decoder.frame() {
                let img = egui::ColorImage::from_rgba_unmultiplied(
                    [f.width as usize, f.height as usize],
                    &f.rgba,
                );
                match &mut self.tex {
                    Some(t) => t.set(img, egui::TextureOptions::LINEAR),
                    None => {
                        self.tex =
                            Some(ctx.load_texture("schermo", img, egui::TextureOptions::LINEAR));
                    }
                }
            }
            drop(shared);
            let Ok(next) = shared_arc.lock() else {
                return None;
            };
            shared = next;
        }
        let rate = shared.rx_rate();
        let closed = shared.closed.clone();
        let active = closed.is_none();
        if !active && self.closed_after.is_none() {
            self.closed_after = Some(self.started.elapsed());
            self.remote_focus = false;
        }
        if ctx.input(|i| i.viewport().close_requested()) && active {
            // Chiudere la finestra a sessione aperta chiede conferma.
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.confirm_end = true;
        }
        let elapsed = self.closed_after.unwrap_or_else(|| self.started.elapsed());
        let g = self.info.granted;
        // Mouse e tastiera: gettone della sessione condivisa, altrimenti il
        // profilo accettato. Il cliente deve comunque averli abilitati.
        // Il lucchetto è già tenuto: un secondo `lock` sulla stessa Mutex blocca la finestra.
        let may = may_command(&shared, g);
        let reconnecting = shared.reconnecting;
        let ctl = may && !reconnecting && shared.log.control_enabled();
        if active {
            let a = self.phone.poll(&ctx, &shared.log);
            self.phone_out.extend(a);
        } else {
            let _ = self.phone.stop();
        }
        if self.control_on && !ctl {
            self.take_back();
        }
        self.control_on = ctl;

        if let Some(reason) = &closed
            && self.show_summary
        {
            let (_, _, files_in, files_out) = shared.log.summary();
            drop(shared);
            self.finish_record();
            return self.summary(ui, reason, elapsed, files_in, files_out);
        }

        // Schermo del cliente a tutta finestra. Chat e telefono sono finestre
        // a comparsa, come su TeamViewer: non tolgono spazio all'immagine.
        // Partecipanti e stato del mouse stanno nel menu Session della chat.
        let mut actions = Vec::new();
        let mut central = None;
        let mut page_top = ctx.content_rect().top();
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::BG_DEEP()))
            .show(ui, |ui| {
                let full = ui.max_rect();
                page_top = full.top();
                // Video a tutta finestra: la barra resta sopra, in primo piano.
                let screen_rect = full;
                let mut ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(screen_rect)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                ui.set_clip_rect(screen_rect.expand(4.0));
                let ui = &mut ui;
                let panel = ui.max_rect();
                let Some(tex) = &self.tex else {
                    ui.centered_and_justified(|ui| {
                        ui.label(
                            egui::RichText::new(if active {
                                "Waiting for the customer's screen..."
                            } else {
                                "No image received."
                            })
                            .color(theme::MUTED()),
                        )
                    });
                    central = Some((panel, panel, panel, ui.layer_id(), false));
                    return;
                };
                let img = tex.resolution_vec2();
                let sense = egui::Sense::click_and_drag();
                let clip = ui.clip_rect();
                let (resp, image_rect) = if self.real_size {
                    let source = if self.remote_focus {
                        egui::scroll_area::ScrollSource::SCROLL_BAR
                    } else {
                        egui::scroll_area::ScrollSource::ALL
                    };
                    let resp = egui::ScrollArea::both()
                        .auto_shrink(false)
                        .scroll_source(source)
                        .show(ui, |ui| {
                            ui.add(egui::Image::new((tex.id(), img)).sense(sense))
                        })
                        .inner;
                    let image_rect = resp.rect;
                    (resp, image_rect)
                } else {
                    // Riempie il riquadro: stessa proporzione, bordi tagliati se serve.
                    let avail = ui.available_size();
                    let (rect, resp) = ui.allocate_exact_size(avail, sense);
                    let image_rect = cover_rect(rect, img);
                    ui.painter().with_clip_rect(rect).image(
                        tex.id(),
                        image_rect,
                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        egui::Color32::WHITE,
                    );
                    (resp, image_rect)
                };
                let visible = resp.rect.intersect(clip);
                let (w, c) = if self.remote_focus {
                    (3.0, theme::ACCENT())
                } else {
                    (1.0, theme::LINE())
                };
                ui.painter().rect_stroke(
                    visible.expand(w),
                    egui::CornerRadius::same(4),
                    egui::Stroke::new(w, c),
                    egui::StrokeKind::Inside,
                );
                let video_on = shared.session.video;
                if active && !video_on {
                    ui.painter()
                        .rect_filled(visible, 4.0, egui::Color32::from_black_alpha(160));
                    ui.painter().text(
                        visible.center(),
                        egui::Align2::CENTER_CENTER,
                        "Video paused · connection still open",
                        egui::FontId::proportional(20.0),
                        egui::Color32::WHITE,
                    );
                }
                if (resp.clicked() || resp.drag_started()) && ctl && active {
                    self.remote_focus = true;
                    ui.memory_mut(|m| m.stop_text_input());
                }
                if self.remote_focus
                    && let Some(p) = self.pointer
                    && !shared.me.is_empty()
                {
                    ui.painter().text(
                        p + egui::vec2(12.0, 14.0),
                        egui::Align2::LEFT_TOP,
                        &shared.me,
                        egui::FontId::proportional(12.0),
                        theme::ACCENT(),
                    );
                }
                central = Some((panel, image_rect, visible, ui.layer_id(), true));
            });
        let unread = self.chat.unread(&shared.log);
        drop(shared);
        if active {
            self.capture_record_frame(&ctx);
        } else {
            self.finish_record();
        }
        let panel = central.map_or(ctx.content_rect(), |c| c.0);

        // La barra sta in primo piano sopra il video a tutta finestra.
        let bar_area = egui::Rect::from_min_max(egui::pos2(panel.left(), page_top), panel.max);
        self.page_top = page_top;
        self.bar_h = self.toolbar(&ctx, bar_area, active, may, elapsed, rate, unread);
        self.chat.set_files(self.link.files_ui());
        actions.append(&mut self.chat_popup(&ctx, active, may, ctl));
        if active {
            let top = popup_top(self.page_top.max(ctx.content_rect().top()), self.bar_h);
            let chat_w = if self.chat.open {
                let max_w = (ctx.content_rect().width() - 24.0).clamp(280.0, 560.0);
                500.0_f32.min(max_w)
            } else {
                0.0
            };
            let a = self.phone.window(&ctx, top, chat_w);
            self.phone_out.extend(a);
        }
        actions.append(&mut self.phone_out);
        actions.append(&mut self.chat.file_actions(&ctx));
        for a in actions {
            if let Some(o) = self.link.apply(a) {
                let _ = self.out.try_send(o);
            }
        }

        let typing = ctx.egui_wants_keyboard_input();
        let mut events = ctx.input(|i| i.events.clone());
        if let Some(keys) = self.captured.take() {
            events.extend(keys);
        }
        // Immagine incollata (Ctrl+V) mentre si scrive in chat: si invia come file.
        if active && (typing || !self.remote_focus) {
            for ev in &events {
                if let egui::Event::PasteImage(img) = ev
                    && let Some(p) = save_pasted_image(img)
                    && let Some(o) = self.link.apply(ChatAction::File(p))
                {
                    let _ = self.out.try_send(o);
                }
            }
        }
        let modal_open = self.confirm_end;
        if let Some((_, rect, visible, layer, true)) = central
            && ctl
            && active
            && !modal_open
        {
            let over = |p: egui::Pos2| visible.contains(p) && ctx.layer_id_at(p) == Some(layer);
            // Clic fuori dallo schermo: mouse e tastiera tornano al tecnico.
            if self.remote_focus
                && ctx.input(|i| i.pointer.any_pressed())
                && let Some(p) = ctx.input(|i| i.pointer.interact_pos())
                && !over(p)
            {
                self.take_back();
            }
            self.forward(&events, rect, &over, typing);
        } else if modal_open {
            self.take_back();
        }

        if self.confirm_end && active {
            self.report.prefill(self.link.first_peer_message());
            let m = egui::Modal::new(egui::Id::unique("conferma-termina"))
                .frame(theme::sheet(24, 26))
                .show(&ctx, |ui| {
                    ui.set_width(theme::modal_width(&ctx, 520.0));
                    ui.set_max_height((ctx.content_rect().height() - 48.0).max(220.0));
                    theme::modal_body(ui, |ui| {
                        ui.horizontal(|ui| {
                            let (r, _) = ui
                                .allocate_exact_size(egui::vec2(48.0, 48.0), egui::Sense::hover());
                            ui.painter()
                                .circle_filled(r.center(), 24.0, theme::DANGER_SOFT());
                            art::paint_icon(
                                ui.painter(),
                                r.shrink(13.0),
                                Icon::Power,
                                theme::DANGER(),
                            );
                            ui.vertical(|ui| {
                                ui.label(irss_ui_common::bold("End the session?", 21.0));
                                ui.label(
                                    egui::RichText::new("PDF report in Documents\\Assistenza.")
                                        .small()
                                        .color(theme::MUTED()),
                                );
                            });
                        });
                        ui.add_space(12.0);
                        self.report.fields(ui);
                        ui.add_space(14.0);
                        let mut close = false;
                        ui.horizontal_wrapped(|ui| {
                            if ui
                                .add(
                                    egui::Button::new(irss_ui_common::bold("Continue", 14.0))
                                        .fill(theme::PANEL())
                                        .stroke(egui::Stroke::new(2.0, theme::LINE()))
                                        .corner_radius(egui::CornerRadius::same(16))
                                        .min_size(egui::vec2(110.0, 46.0)),
                                )
                                .clicked()
                            {
                                self.confirm_end = false;
                            }
                            if ui
                            .add(
                                egui::Button::new(
                                    irss_ui_common::bold("End without report", 14.0)
                                        .color(theme::DANGER_TEXT()),
                                )
                                .fill(theme::PANEL())
                                .stroke(egui::Stroke::new(2.0, theme::LINE()))
                                .corner_radius(egui::CornerRadius::same(16))
                                .min_size(egui::vec2(170.0, 46.0)),
                            )
                            .on_hover_text(
                                "You can still save the report from the summary, on your PC only.",
                            )
                            .clicked()
                        {
                            close = true;
                            self.release_all();
                            self.end();
                        }
                            if ui
                                .add(
                                    egui::Button::new(
                                        irss_ui_common::bold("Save report and end", 14.0)
                                            .color(egui::Color32::WHITE),
                                    )
                                    .fill(theme::DANGER())
                                    .stroke(egui::Stroke::NONE)
                                    .corner_radius(egui::CornerRadius::same(16))
                                    .min_size(egui::vec2(ui.available_width(), 46.0)),
                                )
                                .clicked()
                            {
                                close = true;
                                self.release_all();
                                self.end_with_report();
                            }
                        });
                        if close {
                            self.confirm_end = false;
                        }
                    });
                });
            if m.should_close() {
                self.confirm_end = false;
            }
        }
        ctx.request_repaint_after(Duration::from_millis(100));
        None
    }

    /// Barra mobile sopra lo schermo.
    #[allow(clippy::too_many_arguments)]
    fn toolbar(
        &mut self,
        ctx: &egui::Context,
        panel: egui::Rect,
        active: bool,
        may: bool,
        elapsed: Duration,
        rate: u64,
        unread: usize,
    ) -> f32 {
        let g = self.info.granted;
        // Sotto ~1400 px «Ask for control» diventa icona: i pulsanti TERS sono più
        // larghi e, altrimenti, End finisce sulla riga sotto.
        let compact = panel.width() < 1400.0;
        let bar = egui::Area::new(egui::Id::unique("barra-sessione"))
            .order(egui::Order::Foreground)
            .pivot(egui::Align2::CENTER_TOP)
            .fixed_pos(egui::pos2(panel.center().x, panel.top() + 8.0))
            .show(ctx, |ui| {
                ui.set_max_width((panel.width() - 16.0).max(200.0));
                egui::Frame::new()
                    .fill(theme::PANEL())
                    .corner_radius(egui::CornerRadius::same(26))
                    .inner_margin(egui::Margin { left: 10, right: 8, top: 7, bottom: 7 })
                    .shadow(egui::Shadow {
                        offset: [0, 8],
                        blur: 28,
                        spread: 0,
                        color: egui::Color32::from_rgba_premultiplied(0x0D, 0x0D, 0x0D, 0x30),
                    })
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            let (r, _) =
                                ui.allocate_exact_size(egui::vec2(44.0, 40.0), egui::Sense::hover());
                            art::machine(
                                ui.painter(),
                                r.center() + egui::vec2(0.0, 4.0),
                                17.0,
                                egui::Color32::TRANSPARENT,
                            );
                            ui.vertical(|ui| {
                                ui.horizontal(|ui| {
                                    ui.label(irss_ui_common::bold(
                                        format!("{} · {}", self.info.customer, self.info.machine),
                                        14.5,
                                    ))
                                    .on_hover_text(
                                        "Customer and machine verified by the machine certificate (TERS CA)",
                                    );
                                    let (r, _) = ui
                                        .allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::hover());
                                    if active {
                                        art::check_badge(ui.painter(), r.center(), 8.0);
                                    } else {
                                        ui.painter().circle_filled(r.center(), 8.0, theme::DANGER());
                                    }
                                });
                                let net = if active {
                                    rate_text(rate)
                                } else {
                                    "closed".to_string()
                                };
                                ui.label(
                                    egui::RichText::new(format!("{} · {net}", clock(elapsed)))
                                        .small()
                                        .color(theme::MUTED()),
                                );
                            });
                            ui.separator();
                            let session = self
                                .shared
                                .lock()
                                .ok()
                                .map(|s| s.session)
                                .unwrap_or_else(|| irss_screen::SessionWant::start(g.files));
                            let perm_icon = |ui: &mut egui::Ui,
                                             icon: Icon,
                                             on: bool,
                                             strong: bool,
                                             color: egui::Color32,
                                             tip: &str,
                                             clickable: bool| {
                                // Anche senza permesso l'icona resta visibile: bordo e tratto, non un fantasma.
                                let (fill, fg, stroke) = match (on, strong) {
                                    (false, _) => (theme::BG_DEEP(), theme::MUTED(), theme::LINE()),
                                    (true, true) => (color, theme::on_fill(color), color),
                                    (true, false) => (theme::PANEL(), color, color),
                                };
                                let sense = if clickable {
                                    egui::Sense::click()
                                } else {
                                    egui::Sense::hover()
                                };
                                let (r, resp) =
                                    ui.allocate_exact_size(egui::vec2(40.0, 40.0), sense);
                                let fill = if clickable && resp.hovered() {
                                    fill.gamma_multiply(0.92)
                                } else {
                                    fill
                                };
                                ui.painter().rect_filled(r, egui::CornerRadius::same(13), fill);
                                ui.painter().rect_stroke(
                                    r,
                                    egui::CornerRadius::same(13),
                                    egui::Stroke::new(1.5, stroke),
                                    egui::StrokeKind::Inside,
                                );
                                art::paint_icon(ui.painter(), r.shrink(10.0), icon, fg);
                                let resp = resp.on_hover_text(tip);
                                if clickable {
                                    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
                                } else {
                                    resp
                                }
                            };
                            let command = self.shared.lock().ok().is_some_and(|s| {
                                s.party
                                    .as_ref()
                                    .map(|p| p.commander.as_deref() == Some(s.me.as_str()))
                                    .unwrap_or(self.control_on)
                            });
                            if !compact {
                                ui.label(
                                    egui::RichText::new(if command { "Command" } else { "View only" })
                                        .small()
                                        .color(if command { theme::ACCENT() } else { theme::MUTED() }),
                                );
                            }
                            if self.phone.connected() {
                                art::icon(ui, Icon::Phone, 16.0, theme::OK()).on_hover_text("Phone");
                            }
                            ui.separator();
                            if perm_icon(
                                ui,
                                Icon::Pause,
                                active,
                                !session.video,
                                theme::NAVY(),
                                if session.video {
                                    "Pause video: stop the screen transfer, keep the connection"
                                } else {
                                    "Resume video"
                                },
                                active,
                            )
                            .clicked()
                            {
                                self.toggle_session(|s| s.video = !s.video);
                            }
                            if perm_icon(
                                ui,
                                Icon::Eye,
                                active,
                                session.privacy,
                                theme::INFO(),
                                if session.privacy {
                                    "Privacy screen on: click to show the customer's desktop again"
                                } else {
                                    "Privacy screen: black screen on the customer's PC"
                                },
                                active,
                            )
                            .clicked()
                            {
                                self.toggle_session(|s| s.privacy = !s.privacy);
                            }
                            if perm_icon(
                                ui,
                                Icon::Lock,
                                active,
                                session.local_lock,
                                theme::ACCENT(),
                                if session.local_lock {
                                    "Local mouse and touch locked: click to unlock"
                                } else {
                                    "Lock local mouse and touch on the customer's PC"
                                },
                                active,
                            )
                            .clicked()
                            {
                                self.toggle_session(|s| s.local_lock = !s.local_lock);
                            }
                            if perm_icon(
                                ui,
                                Icon::Folder,
                                g.files,
                                g.files && session.files,
                                theme::FILES(),
                                if !g.files {
                                    "Files: not granted"
                                } else if session.files {
                                    "Files on: click to pause transfer both ways"
                                } else {
                                    "Files paused: click to allow transfer again"
                                },
                                active && g.files,
                            )
                            .clicked()
                            {
                                self.toggle_session(|s| s.files = !s.files);
                            }
                            ui.separator();
                            // Registrazione: un solo pulsante con la scritta REC, sempre visibile.
                            if rec_button(ui, self.recording.is_some(), active).clicked() {
                                self.toggle_record();
                            }
                            ui.separator();
                            let monitors = self
                                .shared
                                .lock()
                                .ok()
                                .map(|s| s.monitors.clone())
                                .unwrap_or_default();
                            if monitors.len() > 1 {
                                let current = self
                                    .shared
                                    .lock()
                                    .ok()
                                    .map(|s| s.monitor)
                                    .unwrap_or(0);
                                let label = monitors
                                    .iter()
                                    .find(|m| m.id == current)
                                    .map(|m| m.name.clone())
                                    .unwrap_or_else(|| "Screen".into());
                                egui::ComboBox::from_id_salt("monitor")
                                    .selected_text(label)
                                    .show_ui(ui, |ui| {
                                        for m in &monitors {
                                            if ui
                                                .selectable_label(m.id == current, &m.name)
                                                .clicked()
                                            {
                                                if let Ok(mut s) = self.shared.lock() {
                                                    s.monitor = m.id;
                                                }
                                                self.note(&format!("screen selected: {}", m.name));
                                                let _ = self.out.try_send(
                                                    irss_transport::Outgoing::Ctrl(
                                                        irss_screen::ScreenCtrl::Select(m.id)
                                                            .to_bytes(),
                                                    ),
                                                );
                                            }
                                        }
                                    });
                            }
                            if self.tex.is_some()
                                && bar_tool(
                                    ui,
                                    Icon::Expand,
                                    false,
                                    theme::TEXT(),
                                    if self.real_size {
                                        "Fit to window"
                                    } else {
                                        "Actual size (1:1)"
                                    },
                                )
                                .clicked()
                            {
                                self.real_size = !self.real_size;
                            }
                            ui.separator();
                            let chat = bar_tool(ui, Icon::Chat, self.chat.open, theme::NAVY(), "Chat");
                            if unread > 0 && !self.chat.open {
                                let c = chat.rect.right_top() + egui::vec2(-4.0, 4.0);
                                ui.painter().circle_filled(c, 9.0, theme::ACCENT());
                                ui.painter().text(
                                    c,
                                    egui::Align2::CENTER_CENTER,
                                    unread.min(99).to_string(),
                                    egui::FontId::proportional(11.0),
                                    theme::ON_ACCENT(),
                                );
                            }
                            if chat.clicked() {
                                self.chat.open = !self.chat.open;
                            }
                            if active && self.phone.available() {
                                let on = self.phone.connected();
                                let open = self.phone.open;
                                if bar_tool(
                                    ui,
                                    Icon::Phone,
                                    on || open,
                                    if on { theme::OK() } else { theme::NAVY() },
                                    if on {
                                        "Customer's phone connected: show or hide the video"
                                    } else {
                                        "Customer's phone: shows the QR on their PC (video and voice)"
                                    },
                                )
                                .clicked()
                                {
                                    self.phone_button();
                                }
                            }
                            if active {
                                if g.files
                                    && self.link.files_ui().allowed
                                    && bar_tool(
                                        ui,
                                        Icon::Upload,
                                        false,
                                        theme::TEXT(),
                                        "Send a file",
                                    )
                                    .clicked()
                                {
                                    self.chat.open = true;
                                    self.take_back();
                                }
                                if may && !self.control_on {
                                    if compact {
                                        if bar_tool(
                                            ui,
                                            Icon::Cursor,
                                            false,
                                            theme::ACCENT(),
                                            "Ask for control",
                                        )
                                        .clicked()
                                        {
                                            self.ask_control();
                                        }
                                    } else {
                                        let b = egui::Button::new(
                                            irss_ui_common::bold("Ask for control", 14.0)
                                                .color(theme::ACCENT()),
                                        )
                                        .fill(theme::ACCENT_SOFT())
                                        .stroke(egui::Stroke::NONE)
                                        .corner_radius(egui::CornerRadius::same(13))
                                        .min_size(egui::vec2(0.0, 40.0));
                                        if ui
                                            .add(b)
                                            .on_hover_text(
                                                "Asks the customer to enable mouse and keyboard",
                                            )
                                            .clicked()
                                        {
                                            self.ask_control();
                                        }
                                    }
                                }
                                let b = egui::Button::new((
                                    egui::Atom::custom(egui::IdSalt::new("ico-fine"), egui::vec2(16.0, 16.0)),
                                    irss_ui_common::bold("End", 14.0).color(egui::Color32::WHITE),
                                ))
                                .fill(theme::DANGER())
                                .stroke(egui::Stroke::NONE)
                                .corner_radius(egui::CornerRadius::same(13))
                                .min_size(egui::vec2(0.0, 40.0));
                                let resp = ui.add(b);
                                art::paint_icon(
                                    ui.painter(),
                                    egui::Rect::from_center_size(
                                        resp.rect.left_center() + egui::vec2(20.0, 0.0),
                                        egui::vec2(16.0, 16.0),
                                    ),
                                    Icon::Power,
                                    egui::Color32::WHITE,
                                );
                                if resp.clicked() {
                                    self.confirm_end = true;
                                }
                            } else if ui.add(theme::primary("Summary", 14.0).min_size(egui::vec2(0.0, 40.0))).clicked() {
                                self.show_summary = true;
                            }
                        });
                    });
            });
        bar.response.rect.height()
    }

    /// Rapporto nel riepilogo: dove è stato salvato, oppure il modulo per
    /// salvarlo ora (solo su questo PC: la sessione è già chiusa).
    fn report_card(&mut self, ui: &mut egui::Ui) {
        egui::Frame::new()
            .fill(theme::BG_DEEP())
            .corner_radius(egui::CornerRadius::same(16))
            .inner_margin(egui::Margin::same(14))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                match &self.report.saved {
                    Some(Ok(path)) => {
                        let path = path.clone();
                        ui.horizontal(|ui| {
                            art::icon(ui, Icon::File, 22.0, theme::OK());
                            ui.vertical(|ui| {
                                ui.label(irss_ui_common::bold("PDF report saved", 15.0));
                                ui.label(
                                    egui::RichText::new(path.display().to_string())
                                        .small()
                                        .color(theme::MUTED()),
                                );
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.button("Open folder").clicked() {
                                    open_folder(&path);
                                }
                            });
                        });
                    }
                    other => {
                        if let Some(Err(e)) = other {
                            ui.label(
                                egui::RichText::new(format!("Report not saved: {e}"))
                                    .color(theme::DANGER_TEXT()),
                            );
                            ui.add_space(6.0);
                        }
                        self.report.prefill(self.link.first_peer_message());
                        ui.horizontal(|ui| {
                            art::icon(ui, Icon::File, 22.0, theme::ACCENT());
                            ui.vertical(|ui| {
                                ui.label(irss_ui_common::bold("PDF report", 15.0));
                                ui.label(
                                    egui::RichText::new(
                                        "The session is closed: the report is saved on your PC only.",
                                    )
                                    .small()
                                    .color(theme::MUTED()),
                                );
                            });
                        });
                        ui.add_space(8.0);
                        self.report.fields(ui);
                        ui.add_space(8.0);
                        if ui
                            .add(theme::primary("Save report", 15.0).min_size(egui::vec2(180.0, 40.0)))
                            .clicked()
                        {
                            self.report.saved = Some(self.link.save_report(&self.report.text));
                        }
                    }
                }
            });
    }

    /// Riepilogo a fine sessione, a schermo intero.
    fn summary(
        &mut self,
        ui: &mut egui::Ui,
        reason: &str,
        elapsed: Duration,
        files_in: usize,
        files_out: usize,
    ) -> Option<EndChoice> {
        let mut choice = None;
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::BG()))
            .show(ui, |ui| {
                theme::page(ui, |ui| {
                    let width = ui.available_width().min(860.0);
                    ui.add_space(16.0);
                    ui.vertical_centered(|ui| {
                        theme::sheet(32, if width < 640.0 { 18 } else { 40 }).show(ui, |ui| {
                            let width =
                                (width - if width < 640.0 { 36.0 } else { 80.0 }).max(200.0);
                            ui.set_width(width);
                            ui.vertical_centered(|ui| {
                                let (r, _) = ui.allocate_exact_size(
                                    egui::vec2(200.0, 140.0),
                                    egui::Sense::hover(),
                                );
                                let p = ui.painter();
                                let c = r.center() + egui::vec2(0.0, 6.0);
                                let ended_well =
                                    !reason.contains("error") && !reason.contains("removed");
                                art::machine(
                                    p,
                                    c,
                                    62.0,
                                    if ended_well {
                                        theme::OK_SOFT()
                                    } else {
                                        theme::ACCENT_SOFT()
                                    },
                                );
                                if ended_well {
                                    art::check_badge(p, c + egui::vec2(52.0, -48.0), 22.0);
                                } else {
                                    p.circle_filled(
                                        c + egui::vec2(52.0, -48.0),
                                        22.0,
                                        theme::ACCENT(),
                                    );
                                    art::paint_icon(
                                        p,
                                        egui::Rect::from_center_size(
                                            c + egui::vec2(52.0, -48.0),
                                            egui::vec2(26.0, 26.0),
                                        ),
                                        Icon::Alert,
                                        egui::Color32::WHITE,
                                    );
                                }
                                ui.add_space(6.0);
                                ui.label(irss_ui_common::bold("Support finished", 34.0));
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{} · {} · {reason}",
                                        self.info.customer, self.info.machine
                                    ))
                                    .color(theme::MUTED()),
                                );
                            });
                            ui.add_space(16.0);
                            let stat = |ui: &mut egui::Ui,
                                        icon: Icon,
                                        color: egui::Color32,
                                        soft: egui::Color32,
                                        big: String,
                                        small: String| {
                                egui::Frame::new()
                                    .fill(soft)
                                    .corner_radius(egui::CornerRadius::same(20))
                                    .inner_margin(egui::Margin::same(16))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.horizontal(|ui| {
                                            art::icon(ui, icon, 34.0, color);
                                            ui.vertical(|ui| {
                                                ui.label(irss_ui_common::bold(big, 24.0));
                                                ui.label(
                                                    egui::RichText::new(small)
                                                        .small()
                                                        .color(theme::TEXT()),
                                                );
                                            });
                                        });
                                    });
                            };
                            if theme::stacked(ui, 640.0) {
                                stat(
                                    ui,
                                    Icon::Clock,
                                    theme::INFO(),
                                    theme::INFO_SOFT(),
                                    clock(elapsed),
                                    "duration".into(),
                                );
                                stat(
                                    ui,
                                    Icon::File,
                                    theme::ACCENT(),
                                    theme::ACCENT_SOFT(),
                                    (files_in + files_out).to_string(),
                                    format!("{files_in} in · {files_out} out"),
                                );
                            } else {
                                ui.columns(2, |cols| {
                                    stat(
                                        &mut cols[0],
                                        Icon::Clock,
                                        theme::INFO(),
                                        theme::INFO_SOFT(),
                                        clock(elapsed),
                                        "duration".into(),
                                    );
                                    stat(
                                        &mut cols[1],
                                        Icon::File,
                                        theme::ACCENT(),
                                        theme::ACCENT_SOFT(),
                                        (files_in + files_out).to_string(),
                                        format!("files: {files_in} received, {files_out} sent"),
                                    );
                                });
                            }
                            ui.add_space(12.0);
                            egui::Frame::new()
                                .fill(theme::BG_DEEP())
                                .corner_radius(egui::CornerRadius::same(16))
                                .inner_margin(egui::Margin::same(14))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        art::icon(ui, Icon::Lock, 22.0, theme::OK());
                                        ui.vertical(|ui| match &self.notes {
                                            None => {
                                                ui.horizontal(|ui| {
                                                    ui.spinner();
                                                    ui.label(
                                                    "Signing, encrypting and delivering the log...",
                                                );
                                                });
                                            }
                                            Some(n) => {
                                                for line in n {
                                                    ui.label(egui::RichText::new(line).small());
                                                }
                                            }
                                        });
                                    });
                                });
                            ui.add_space(12.0);
                            self.report_card(ui);
                            ui.add_space(16.0);
                            let ready = self.notes.is_some();
                            ui.horizontal_wrapped(|ui| {
                                if self.offer_new {
                                    let resp = ui.add_enabled(
                                        ready,
                                        theme::primary("New session", 19.0).min_size(egui::vec2(
                                            theme::fit_width(180.0, ui.available_width()),
                                            58.0,
                                        )),
                                    );
                                    if resp.clicked() {
                                        choice = Some(EndChoice::New);
                                    }
                                }
                                let plain = |t: &str, w: f32| {
                                    egui::Button::new(irss_ui_common::bold(t, 14.5))
                                        .fill(theme::PANEL())
                                        .stroke(egui::Stroke::new(2.0, theme::LINE()))
                                        .corner_radius(egui::CornerRadius::same(18))
                                        .min_size(egui::vec2(w, 58.0))
                                };
                                if ui.add(plain("Review the chat", 150.0)).clicked() {
                                    self.show_summary = false;
                                    self.chat.open = true;
                                }
                                if ui.add_enabled(ready, plain("Exit", 90.0)).clicked() {
                                    choice = Some(EndChoice::Exit);
                                }
                            });
                        });
                    });
                });
            });
        ui.ctx().request_repaint_after(Duration::from_millis(250));
        choice
    }
}

/// Alto della chat a comparsa: sotto la barra, così il titolo resta visibile.
fn popup_top(page_top: f32, bar_h: f32) -> f32 {
    page_top + 8.0 + bar_h.max(56.0) + 12.0
}

impl Drop for Viewer {
    fn drop(&mut self) {
        self.finish_record();
    }
}

/// Icona 40×40 della barra, con bordo, così si vede che si può cliccare.
fn bar_tool(
    ui: &mut egui::Ui,
    icon: Icon,
    on: bool,
    color: egui::Color32,
    tip: &str,
) -> egui::Response {
    let (fill, fg, stroke) = if on {
        (color, theme::on_fill(color), color)
    } else {
        (theme::PANEL(), theme::TEXT(), theme::LINE())
    };
    let (r, resp) = ui.allocate_exact_size(egui::vec2(40.0, 40.0), egui::Sense::click());
    let fill = if resp.hovered() {
        fill.gamma_multiply(0.92)
    } else {
        fill
    };
    ui.painter()
        .rect_filled(r, egui::CornerRadius::same(13), fill);
    ui.painter().rect_stroke(
        r,
        egui::CornerRadius::same(13),
        egui::Stroke::new(1.5, stroke),
        egui::StrokeKind::Inside,
    );
    art::paint_icon(ui.painter(), r.shrink(10.0), icon, fg);
    resp.on_hover_text(tip)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Pulsante REC: fotocamera e scritta insieme, rosso anche da spento.
fn rec_button(ui: &mut egui::Ui, on: bool, clickable: bool) -> egui::Response {
    let sense = if clickable {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (r, resp) = ui.allocate_exact_size(egui::vec2(86.0, 40.0), sense);
    let (fill, fg) = if on {
        (theme::DANGER(), egui::Color32::WHITE)
    } else {
        (theme::PANEL(), theme::DANGER())
    };
    let fill = if clickable && resp.hovered() {
        fill.gamma_multiply(0.92)
    } else {
        fill
    };
    ui.painter()
        .rect_filled(r, egui::CornerRadius::same(13), fill);
    ui.painter().rect_stroke(
        r,
        egui::CornerRadius::same(13),
        egui::Stroke::new(1.5, theme::DANGER()),
        egui::StrokeKind::Inside,
    );
    art::paint_icon(
        ui.painter(),
        egui::Rect::from_center_size(
            r.left_center() + egui::vec2(18.0, 0.0),
            egui::vec2(18.0, 18.0),
        ),
        Icon::Camera,
        fg,
    );
    ui.painter().text(
        r.left_center() + egui::vec2(32.0, 0.0),
        egui::Align2::LEFT_CENTER,
        if on { "REC ●" } else { "REC" },
        egui::FontId::proportional(13.0),
        fg,
    );
    let resp = resp.on_hover_text(if on {
        "REC: click to stop and save the recording"
    } else {
        "REC: record what you see and save it automatically"
    });
    if clickable {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// Riquadro dell'immagine che riempie `view` senza bande: i bordi in eccesso si tagliano.
fn cover_rect(view: egui::Rect, img: egui::Vec2) -> egui::Rect {
    if img.x <= 0.0 || img.y <= 0.0 || view.width() <= 0.0 || view.height() <= 0.0 {
        return view;
    }
    let scale = (view.width() / img.x).max(view.height() / img.y);
    egui::Rect::from_center_size(view.center(), img * scale)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn durata_e_banda_leggibili() {
        assert_eq!(clock(Duration::from_secs(5)), "0:05");
        assert_eq!(clock(Duration::from_secs(754)), "12:34");
        assert_eq!(clock(Duration::from_secs(3_725)), "1:02:05");
        assert_eq!(rate_text(2_150_000), "2.1 Mbit/s");
        assert_eq!(rate_text(256_000), "256 kbit/s");
    }

    fn viewer() -> (Viewer, mpsc::Receiver<Outgoing>) {
        let (out, rx) = mpsc::channel(64);
        let link = ChatLink::start(
            irss_ui_common::LinkConfig {
                side: irss_chat::Side::Technician,
                lang: "it".into(),
                files_allowed: false,
                dest: std::env::temp_dir().join("irss-test-viewer"),
                translator: None,
                flow: None,
                report: None,
                files_ui: None,
            },
            out.clone(),
            Arc::new(|_| {}),
        );
        let info = SessionInfo {
            machine: "MAC-1".into(),
            customer: "Rossi".into(),
            granted: Profile::FULL,
            requested: Profile::FULL,
            language: "it".into(),
        };
        let shared = Arc::new(Mutex::new(Shared::default()));
        (Viewer::new(shared, out, info, link), rx)
    }

    fn inputs(rx: &mut mpsc::Receiver<Outgoing>) -> Vec<InputEvent> {
        let mut v = Vec::new();
        while let Ok(m) = rx.try_recv() {
            if let Outgoing::Input(b) = m {
                v.push(InputEvent::from_bytes(&b).unwrap());
            }
        }
        v
    }

    fn key(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    const RECT: egui::Rect = egui::Rect {
        min: egui::pos2(0.0, 0.0),
        max: egui::pos2(100.0, 100.0),
    };

    #[test]
    fn i_tasti_vanno_alla_macchina_e_non_ai_pulsanti() {
        let (mut v, mut rx) = viewer();
        let raw = || egui::RawInput {
            events: vec![
                key(egui::Key::Tab, egui::Modifiers::NONE),
                egui::Event::Text(" ".into()),
                egui::Event::ModifiersChanged(egui::Modifiers::COMMAND),
                key(egui::Key::K, egui::Modifiers::COMMAND),
            ],
            ..Default::default()
        };
        // Senza comando la finestra si usa normalmente.
        let mut r = raw();
        v.take_keys(&mut r);
        assert_eq!(r.events.len(), 4);
        v.remote_focus = true;
        let mut r = raw();
        r.events
            .push(egui::Event::PointerMoved(egui::pos2(10.0, 10.0)));
        v.take_keys(&mut r);
        assert_eq!(r.events.len(), 1);
        assert!(matches!(r.events[0], egui::Event::PointerMoved(_)));
        let events = v.captured.take().unwrap();
        assert_eq!(events.len(), 4);
        v.forward(&events, RECT, &|_| true, false);
        let sent = inputs(&mut rx);
        assert!(sent.contains(&InputEvent::Key {
            key: KeyCode::Named(NamedKey::Tab),
            down: true
        }));
        assert!(sent.contains(&InputEvent::Key {
            key: KeyCode::Char('k'),
            down: true
        }));
        assert!(sent.contains(&InputEvent::Text(" ".into())));
    }

    #[test]
    fn senza_comando_il_puntatore_del_cliente_non_si_muove() {
        let (mut v, mut rx) = viewer();
        let sopra = [egui::Event::PointerMoved(egui::pos2(50.0, 50.0))];
        v.forward(&sopra, RECT, &|p| RECT.contains(p), false);
        assert!(inputs(&mut rx).is_empty());
        v.remote_focus = true;
        v.forward(&sopra, RECT, &|p| RECT.contains(p), false);
        assert_eq!(inputs(&mut rx).len(), 1);
    }

    #[test]
    fn la_rotella_fuori_dallo_schermo_non_arriva() {
        let (mut v, mut rx) = viewer();
        v.remote_focus = true;
        let wheel = |y| egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: egui::vec2(0.0, y),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
            modifiers: egui::Modifiers::NONE,
        };
        let fuori = [
            egui::Event::PointerMoved(egui::pos2(150.0, 50.0)),
            wheel(3.0),
        ];
        v.forward(&fuori, RECT, &|p| RECT.contains(p), false);
        assert!(inputs(&mut rx).is_empty());
        // Mezze righe del touchpad: si sommano.
        let dentro = [
            egui::Event::PointerMoved(egui::pos2(50.0, 50.0)),
            wheel(0.4),
            wheel(0.4),
            wheel(0.4),
        ];
        v.forward(&dentro, RECT, &|p| RECT.contains(p), false);
        let wheels: Vec<_> = inputs(&mut rx)
            .into_iter()
            .filter(|e| matches!(e, InputEvent::Wheel { .. }))
            .collect();
        assert_eq!(wheels, [InputEvent::Wheel { dy: -1 }]);
    }

    #[test]
    fn passando_a_un_altra_finestra_i_tasti_si_rilasciano() {
        let (mut v, mut rx) = viewer();
        v.remote_focus = true;
        let alt = egui::Event::ModifiersChanged(egui::Modifiers::ALT);
        v.forward(
            &[alt, egui::Event::WindowFocused(false)],
            RECT,
            &|_| true,
            false,
        );
        let k = KeyCode::Named(NamedKey::Alt);
        assert_eq!(
            inputs(&mut rx),
            [
                InputEvent::Key { key: k, down: true },
                InputEvent::Key {
                    key: k,
                    down: false
                }
            ]
        );
    }

    #[test]
    fn il_video_a_tutta_finestra_tiene_il_punto_anche_se_tagliato() {
        let view = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(200.0, 100.0));
        let image = cover_rect(view, egui::vec2(100.0, 100.0));
        assert_eq!(image.width(), 200.0);
        assert_eq!(image.height(), 200.0);
        assert_eq!(image.center(), view.center());
        // Il bordo visibile in alto non è il bordo dell'immagine: il mouse deve
        // cadere a metà della fascia tagliata, non a y = 0.
        let y = ((view.top() - image.min.y) / image.height()).clamp(0.0, 1.0);
        assert!((y - 0.25).abs() < 0.001);
        let x = ((view.center().x - image.min.x) / image.width()).clamp(0.0, 1.0);
        assert!((x - 0.5).abs() < 0.001);
    }

    #[test]
    fn la_chat_parte_sotto_la_barra() {
        let top = popup_top(48.0, 54.0);
        assert!(top > 48.0 + 8.0 + 54.0);
        assert_eq!(top, 48.0 + 8.0 + 56.0 + 12.0);
    }

    #[test]
    fn l_invitato_con_il_gettone_puo_comandare() {
        let mut s = Shared {
            me: "Bruno".into(),
            ..Default::default()
        };
        assert!(!may_command(&s, Profile::VIEW_ONLY));
        let party = |commander| irss_proto::PartyView {
            room: [0; 16],
            machine: "MAC-1".into(),
            commander,
            participants: vec![irss_proto::Participant {
                name: "Anna".into(),
                org: String::new(),
                session_id: [0; 16],
                command: false,
                view_only: false,
            }],
            together: false,
        };
        s.party = Some(party(Some("Bruno".to_string())));
        assert!(may_command(&s, Profile::VIEW_ONLY));
        s.party = Some(party(None));
        assert!(!may_command(&s, Profile::FULL));
        // Il primo tecnico ha il gettone, ma il cliente ha concesso solo lo schermo.
        s.me = "Anna".into();
        s.party = Some(party(Some("Anna".to_string())));
        assert!(!may_command(&s, Profile::VIEW_ONLY));
        assert!(may_command(&s, Profile::FULL));
    }

    #[test]
    fn termina_non_si_perde_a_coda_piena() {
        let (mut v, mut rx) = viewer();
        while v.out.try_send(Outgoing::Input(Vec::new())).is_ok() {}
        v.end();
        let mut fine = false;
        while let Some(m) = rx.blocking_recv() {
            if matches!(m, Outgoing::End) {
                fine = true;
                break;
            }
        }
        assert!(fine);
    }
}
