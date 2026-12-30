//! Sessione nella finestra del tecnico: barra (cliente verificato, durata,
//! permessi, rete, «Termina»), schermo del cliente, mouse e tastiera, chat.

use crate::rapporto::{ReportForm, open_folder};
use eframe::egui;
use ters_industry_input::{Button, InputEvent, KeyCode, NamedKey};
use ters_industry_proto::Profile;
use ters_industry_screen::Decoder;
use ters_industry_transport::Outgoing;
use ters_industry_ui_common::art::{self, Icon};
use ters_industry_ui_common::lingua::{self, t, tm};

use crate::cellulare::{PhoneLink, PhonePanel};
use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ters_industry_ui_common::{
    CHAT_DOCK, CHAT_RAIL, ChatAction, ChatLink, ChatLog, ChatWindow, Line, Role, save_pasted_image,
    theme,
};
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
    pub monitors: Vec<ters_industry_screen::MonitorInfo>,
    /// Schermo scelto.
    pub monitor: u32,
    /// Partecipanti, se la sessione è condivisa.
    pub party: Option<ters_industry_proto::PartyView>,
    /// Ultimo invito creato.
    pub invite: Option<String>,
    /// Passaggio di responsabilità da mandare al centralino.
    pub party_click: Option<ters_industry_ui_common::party::PartyClick>,
    /// Sessione di questo tecnico.
    pub me: [u8; 16],
    /// Nome verificato di questo tecnico, accanto al puntatore.
    pub me_name: String,
    /// Chi sta usando mouse e tastiera, secondo il PC del cliente.
    pub actor: Option<[u8; 16]>,
    /// Rete caduta, riconnessione in corso: mouse e tastiera non partono.
    pub reconnecting: bool,
    /// Vero dopo la prima immagine aggiornata di questo collegamento.
    pub frame_ready: bool,
    /// Conferme REC arrivate dal PC del cliente.
    pub record_acks: u64,
    /// Il tecnico vuole REC sul cliente: registrazione in corso o in attesa.
    pub record_wanted: bool,
    /// Comandi di sessione confermati dalla macchina.
    pub session: ters_industry_screen::SessionWant,
    /// Ultimo comando di sessione inviato, finché la macchina non conferma.
    pub session_sent: ters_industry_screen::SessionWant,
    /// Mouse e tastiera non disponibili sul PC del cliente.
    pub input_down: bool,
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
    /// Consenso completo. Senza, niente oscuramento né blocco locale.
    pub complete: bool,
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
    /// Riempie il riquadro e taglia i bordi. Spento: Adatta mostra tutto.
    fill: bool,
    /// Zoom a passi, in percento. 100 con Adatta o 1:1.
    zoom: u16,
    /// Dopo un cambio schermo si aspetta un fotogramma di questa misura.
    await_size: Option<(u32, u32)>,
    confirm_end: bool,
    show_summary: bool,
    /// Cartella dove salvare screenshot e registrazioni, senza chiedere il percorso.
    save_dir: std::path::PathBuf,
    /// Registrazione in corso di ciò che il tecnico vede.
    recording: Option<ters_industry_screen::ScreenRecord>,
    /// Il file della registrazione è stato scritto.
    record_saved: bool,
    /// Ultimo fotogramma preso per la registrazione.
    record_at: Option<Instant>,
    /// REC chiesto, in attesa che il PC del cliente lo mostri.
    record_wait: Option<Instant>,
    /// Ultima conferma REC ricevuta.
    record_ack: Option<Instant>,
    /// Conferme REC già viste.
    record_acks_seen: u64,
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
    rec: Option<ters_industry_ui_common::Recorder>,
    /// Altezza della barra di sessione, misurata al disegno precedente.
    bar_h: f32,
    /// Barra compatta: destinazione, stato, Rilascia, Altro, Termina.
    bar_compact: bool,
    /// Il tecnico ha scelto la barra a mano: la larghezza non la cambia da sola.
    bar_manual: bool,
    /// In barra compatta, Altro mostra le azioni rare.
    bar_more: bool,
    /// Scorciatoia locale che rilascia il controllo.
    release_shortcut: (bool, bool, bool, egui::Key),
    /// Alto del riquadro centrale, dove parte la barra.
    page_top: f32,
    /// Annotazione locale sullo schermo del tecnico.
    annotate: bool,
    /// Segni già chiusi, in coordinate 0..=1 dello schermo remoto.
    marks: Vec<Mark>,
    /// Segno in corso.
    draft: Option<Mark>,
    mark_tool: MarkTool,
    mark_color: u8,
    mark_pick: Option<usize>,
    mark_undo: Vec<Vec<Mark>>,
    ink_text: String,
    ink_at: Option<[f32; 2]>,
    drag_from: Option<[f32; 2]>,
    /// Larghezza vera della colonna chat (o della striscia).
    chat_w: f32,
}

/// Inchiostri dell'annotazione, leggibili sullo schermo remoto.
const INK: [egui::Color32; 4] = [
    egui::Color32::from_rgb(0xff, 0x51, 0x47),
    egui::Color32::from_rgb(0xff, 0xcf, 0x33),
    egui::Color32::from_rgb(0x35, 0xbc, 0xff),
    egui::Color32::WHITE,
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum MarkTool {
    Select,
    Arrow,
    Box,
    Oval,
    Pen,
    Text,
    Step,
}

#[derive(Clone)]
enum Mark {
    Pen {
        color: u8,
        pts: Vec<[f32; 2]>,
    },
    Arrow {
        color: u8,
        a: [f32; 2],
        b: [f32; 2],
    },
    Rect {
        color: u8,
        a: [f32; 2],
        b: [f32; 2],
    },
    Oval {
        color: u8,
        a: [f32; 2],
        b: [f32; 2],
    },
    Text {
        color: u8,
        at: [f32; 2],
        text: String,
    },
    Step {
        color: u8,
        at: [f32; 2],
        n: u8,
    },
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
        // La chat parte aperta, nella colonna a destra.
        chat.open = true;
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
            fill: false,
            zoom: 100,
            await_size: None,
            confirm_end: false,
            show_summary: true,
            save_dir: std::env::temp_dir().join("TERS-Industry-ricevuti"),
            recording: None,
            record_saved: false,
            record_at: None,
            record_wait: None,
            record_ack: None,
            record_acks_seen: 0,
            control_on: false,
            phone: PhonePanel::new(None),
            phone_out: Vec::new(),
            notes: None,
            offer_new: false,
            report: ReportForm::default(),
            rec: None,
            bar_h: 96.0,
            bar_compact: false,
            bar_manual: false,
            bar_more: false,
            release_shortcut: (true, true, false, egui::Key::F9),
            page_top: 0.0,
            annotate: false,
            marks: Vec::new(),
            draft: None,
            mark_tool: MarkTool::Pen,
            mark_color: 0,
            mark_pick: None,
            mark_undo: Vec::new(),
            ink_text: String::new(),
            ink_at: None,
            drag_from: None,
            chat_w: CHAT_DOCK,
        }
    }

    /// Sessione ancora aperta.
    pub fn is_open(&self) -> bool {
        self.shared.lock().is_ok_and(|s| s.closed.is_none())
    }

    /// Vero se il tecnico ha scritto un rapporto e non è stato salvato.
    pub fn report_pending(&self) -> bool {
        self.report.pending()
    }

    /// Titolo della finestra: dice sempre su quale macchina si lavora.
    pub fn title(&self) -> String {
        format!(
            "TERS Industry · {} · {}",
            self.info.customer, self.info.machine
        )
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
            if self.closed_after.is_none() {
                self.closed_after = Some(self.started.elapsed());
            }
            self.remote_focus = false;
            self.finish_record();
        } else {
            self.poll_record();
            self.capture_record_frame(ctx);
        }
    }

    /// Mentre si comanda la macchina i tasti sono suoi: egui li userebbe per
    /// spostarsi tra i pulsanti (Tab, frecce) e premerli (Spazio, Invio).
    /// Il puntatore resta alla finestra: Termina, chat e «clic fuori» devono
    /// funzionare anche mentre si comanda.
    pub fn take_keys(&mut self, raw: &mut egui::RawInput) {
        self.captured = None;
        let (ctrl, shift, alt, key) = self.release_shortcut;
        let release = raw.events.iter().any(|ev| {
            matches!(
                ev,
                egui::Event::Key {
                    key: k,
                    pressed: true,
                    modifiers,
                    ..
                } if *k == key && modifiers.ctrl == ctrl && modifiers.shift == shift && modifiers.alt == alt
            )
        });
        if release {
            self.take_back();
            raw.events.retain(|ev| {
                !matches!(
                    ev,
                    egui::Event::Key { key: k, .. } if *k == key
                ) && !matches!(ev, egui::Event::Text(_))
            });
            return;
        }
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

    /// Cliente verificato di questa sessione.
    pub fn customer_name(&self) -> String {
        self.info.customer.clone()
    }

    /// Messaggi non letti, per la scheda.
    pub fn tab_unread(&self) -> usize {
        self.shared
            .lock()
            .ok()
            .map(|s| self.chat.unread(&s.log))
            .unwrap_or(0)
    }

    /// Mouse e tastiera concessi su questa macchina.
    pub fn tab_control(&self) -> bool {
        self.shared
            .lock()
            .is_ok_and(|s| may_command(&s, self.info.granted))
    }

    /// Telefono del cliente collegato.
    pub fn tab_call(&self) -> bool {
        self.phone.connected()
    }

    /// Registrazione in corso o in attesa di REC.
    pub fn tab_recording(&self) -> bool {
        self.recording.is_some() || self.record_wait.is_some()
    }

    /// Il file della registrazione di questa scheda è stato scritto.
    pub fn record_saved(&self) -> bool {
        self.record_saved
    }

    /// Tempo della sessione, per la scheda nascosta.
    pub fn tab_elapsed(&self) -> Duration {
        self.closed_after.unwrap_or_else(|| self.started.elapsed())
    }

    /// Collega il registro di sessione agli eventi della finestra.
    pub fn with_recorder(mut self, rec: ters_industry_ui_common::Recorder) -> Self {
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

    /// Scorciatoia locale per rilasciare mouse e tastiera.
    pub fn with_release(mut self, text: &str) -> Self {
        if let Ok((ctrl, shift, alt, name)) = crate::config::scorciatoia(text)
            && let Some(key) = tasto_rilascio(&name)
        {
            self.release_shortcut = (ctrl, shift, alt, key);
        }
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
        if self.recording.is_some() || self.record_wait.is_some() {
            self.finish_record();
            return;
        }
        // Il tecnico non chiede il permesso: chiede solo che REC sia visibile.
        let _ = self.out.try_send(Outgoing::Ctrl(
            ters_industry_screen::ScreenCtrl::Record(true).to_bytes(),
        ));
        self.record_wait = Some(Instant::now());
        self.record_ack = None;
        self.set_record_wanted(true);
    }

    fn set_record_wanted(&self, on: bool) {
        if let Ok(mut s) = self.shared.lock() {
            s.record_wanted = on;
        }
    }

    /// Avvia la registrazione solo dopo REC, e la ferma se la conferma si perde.
    fn poll_record(&mut self) {
        let acks = self.shared.lock().ok().map(|s| s.record_acks).unwrap_or(0);
        if acks != self.record_acks_seen {
            self.record_acks_seen = acks;
            self.record_ack = Some(Instant::now());
        }
        let alive = self.record_ack.is_some_and(|at| {
            ters_industry_screen::record_confirm_alive(Some(0), at.elapsed().as_millis() as u64)
        });
        if self.record_wait.is_some() && alive {
            self.begin_record();
        } else if let Some(asked) = self.record_wait
            && asked.elapsed() > Duration::from_millis(ters_industry_screen::RECORD_LOST_MS)
        {
            self.record_wait = None;
            self.set_record_wanted(false);
            let _ = self.out.try_send(Outgoing::Ctrl(
                ters_industry_screen::ScreenCtrl::Record(false).to_bytes(),
            ));
            if let Ok(mut s) = self.shared.lock() {
                s.push_chat("Recording did not start: REC was not shown.".into());
            }
        }
        if self.recording.is_some() && !alive {
            self.finish_record();
            if let Ok(mut s) = self.shared.lock() {
                s.push_chat("Recording stopped: REC confirmation lost.".into());
            }
        }
    }

    fn begin_record(&mut self) {
        self.record_wait = None;
        let mut rec = ters_industry_screen::ScreenRecord::new(ters_industry_ui_common::MAX_FPS);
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
        let step = Duration::from_millis(1000 / u64::from(ters_industry_ui_common::MAX_FPS.max(1)));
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
        self.set_record_wanted(false);
        let waiting = self.record_wait.take().is_some();
        let Some(rec) = self.recording.take() else {
            if waiting {
                let _ = self.out.try_send(Outgoing::Ctrl(
                    ters_industry_screen::ScreenCtrl::Record(false).to_bytes(),
                ));
            }
            return;
        };
        self.record_at = None;
        self.record_ack = None;
        let _ = self.out.try_send(Outgoing::Ctrl(
            ters_industry_screen::ScreenCtrl::Record(false).to_bytes(),
        ));
        let _ = std::fs::create_dir_all(&self.save_dir);
        let path = self.save_dir.join(format!(
            "ters-industry-registrazione-{}.webm",
            Self::stamp()
        ));
        match rec.finish().and_then(|b| {
            std::fs::write(&path, b)
                .map_err(|_| ters_industry_screen::ScreenError::Capture("write".into()))
        }) {
            Ok(()) => {
                self.record_saved = true;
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
        // Comandi solo dopo la prima immagine aggiornata, e non durante la ripresa.
        let ready = self
            .shared
            .lock()
            .ok()
            .is_some_and(|s| s.frame_ready && !s.reconnecting && s.decoder.frame().is_some());
        if !ready {
            return;
        }
        // Coda piena: l'evento si perde invece di bloccare la finestra.
        let _ = self.out.try_send(Outgoing::Input(ev.to_bytes()));
    }

    /// Salva il rapporto su questo PC, lo invia al cliente e chiude. Se il file
    /// non si salva la sessione resta aperta: i testi non si perdono e si può
    /// riprovare o chiudere senza rapporto. Vero se la sessione si chiude.
    fn end_with_report(&mut self) -> bool {
        if self.ended {
            return true;
        }
        let Some(text) = self.report.ready() else {
            return false;
        };
        let saved = self.link.save_report(&text);
        let ok = saved.is_ok();
        self.report.saved = Some(saved);
        if !ok {
            return false;
        }
        self.ended = true;
        let msgs = self.link.send_report_and_end(&text);
        self.report.sent = true;
        if !msgs.is_empty() {
            self.send_all(msgs);
        }
        true
    }

    /// In ordine e senza perdere «fine» se la coda è piena.
    fn send_all(&self, msgs: Vec<Outgoing>) {
        let out = self.out.clone();
        let _ = std::thread::Builder::new()
            .name("ters-industry-fine".into())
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
        K::SuperLeft | K::SuperRight => NamedKey::Meta,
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

/// Il cliente non ha concesso mouse e tastiera.
fn control_denied(_s: &Shared, granted: Profile) -> bool {
    !granted.control
}

/// Chi può comandare: tutti i tecnici insieme, se il cliente ha concesso
/// mouse e tastiera.
fn may_command(s: &Shared, granted: Profile) -> bool {
    !control_denied(s, granted)
}

impl Viewer {
    /// Rilascia tasti e pulsanti tenuti premuti (cambio di fuoco, fine, blocco).
    pub fn release_held(&mut self) {
        self.release_all();
        self.remote_focus = false;
    }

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

    /// Chiede il riavvio. Senza consenso completo non parte.
    fn chiedi_riavvio(&self) {
        if !self.info.complete {
            return;
        }
        let _ = self.out.try_send(ters_industry_transport::Outgoing::Ctrl(
            ters_industry_screen::ScreenCtrl::Riavvio.to_bytes(),
        ));
    }

    /// Chiede Ctrl+Alt+Canc. Senza consenso completo non parte.
    fn chiedi_sas(&self) {
        if !self.info.complete {
            return;
        }
        let _ = self.out.try_send(ters_industry_transport::Outgoing::Ctrl(
            ters_industry_screen::ScreenCtrl::Sas.to_bytes(),
        ));
    }

    /// Cambia un comando di sessione e lo manda alla macchina.
    fn toggle_session(&mut self, change: impl FnOnce(&mut ters_industry_screen::SessionWant)) {
        let mut want = self
            .shared
            .lock()
            .ok()
            .map(|s| s.session_sent)
            .unwrap_or_else(|| ters_industry_screen::SessionWant::start(self.info.granted.files));
        change(&mut want);
        if !self.info.granted.files {
            want.files = false;
        }
        if let Ok(mut s) = self.shared.lock() {
            s.session_sent = want;
            s.repaint();
        }
        self.link.set_files_allowed(want.files);
        let _ = self.out.try_send(ters_industry_transport::Outgoing::Ctrl(
            ters_industry_screen::ScreenCtrl::Session(want).to_bytes(),
        ));
        if !want.video {
            self.take_back();
        }
    }

    /// Colonna chat a destra, con partecipanti e stato del comando.
    fn chat_dock(
        &mut self,
        ui: &mut egui::Ui,
        active: bool,
        may: bool,
        ctl: bool,
    ) -> Vec<ChatAction> {
        let area = ui.ctx().content_rect();
        if !self.chat.open {
            self.chat_w = CHAT_RAIL;
            egui::Panel::right("chat-rail-tecnico")
                .resizable(false)
                .exact_size(CHAT_RAIL)
                .frame(
                    egui::Frame::new()
                        .fill(theme::SIDE())
                        .inner_margin(egui::Margin::symmetric(6, 8)),
                )
                .show(ui, |ui| {
                    self.chat.lingua_finestra(lingua::attuale());
                    if let Ok(shared) = self.shared.lock() {
                        self.chat.show_rail(ui, &shared.log);
                    }
                });
            return Vec::new();
        }
        self.chat.lingua_finestra(lingua::attuale());
        let mut party_click = None;
        let mut invite = None;
        let mut party = None;
        let mut me = [0; 16];
        let mut closed = None;
        let mut reconnecting = false;
        let mut frame_ready = false;
        let mut pending_session = false;
        let mut shared_session = false;
        let mut input_down = false;
        if let Ok(shared) = self.shared.lock() {
            party = shared.party.clone();
            me = shared.me;
            invite = shared.invite.clone();
            closed = shared.closed.clone();
            reconnecting = shared.reconnecting;
            input_down = shared.input_down;
            frame_ready = shared.frame_ready;
            pending_session = shared.session_sent != shared.session;
            shared_session = shared.party.is_some() && !control_denied(&shared, self.info.granted);
        }
        let hint = match closed.as_deref() {
            Some(r) => tm(&format!("Session closed: {r}")),
            None if input_down => {
                t("Mouse and keyboard are not available on this PC. View only.").into()
            }
            None if reconnecting => t("Network lost: reconnecting · mouse and keyboard off").into(),
            None if !frame_ready => {
                t("Waiting for an updated image · mouse and keyboard off").into()
            }
            None if pending_session => {
                t("Command sent · waiting for the machine to apply it").into()
            }
            None if !may && shared_session => {
                t("View only: another technician has the command").into()
            }
            None if !may => t("View only: the customer did not grant mouse and keyboard").into(),
            None if self.annotate => t("Annotating · mouse stays on this PC").into(),
            None if !ctl => t("Mouse blocked · Ask for control").into(),
            None if self.remote_focus => t("Controlling · click outside to take back").into(),
            None => t("Click the screen to control").into(),
        };
        let mut ask = false;
        let dock = ChatWindow::dock_width(area.width());
        let shown = egui::Panel::right("chat-tecnico")
            .resizable(true)
            .default_size(dock)
            .min_size(280.0)
            .max_size((area.width() - 280.0).max(280.0))
            .frame(
                egui::Frame::new()
                    .fill(theme::SIDE())
                    .inner_margin(egui::Margin::symmetric(12, 10)),
            )
            .show(ui, |ui| {
                if let Ok(mut shared) = self.shared.lock() {
                    self.chat.show_dock(ui, &mut shared.log, active, |ui| {
                        ui.label(ters_industry_ui_common::bold(
                            format!("{} · {}", self.info.customer, self.info.machine),
                            14.0,
                        ));
                        if let Some(party) = &party {
                            party_click = ters_industry_ui_common::party::bar(
                                ui,
                                party,
                                ters_industry_ui_common::party::Viewer::Technician { me },
                                ters_industry_ui_common::testi::ui(lingua::attuale()),
                            );
                        }
                        if let Some(code) = &invite {
                            ui.label(tm(&format!("Code for a colleague: {code}")));
                        }
                        ui.label(
                            egui::RichText::new(tm(&format!(
                                "Customer speaks {}",
                                self.info.language
                            )))
                            .small()
                            .color(theme::MUTED()),
                        );
                        ui.label(egui::RichText::new(&hint).small().color(theme::MUTED()));
                        if active
                            && may
                            && !ctl
                            && !input_down
                            && ui.button(t("Ask for control")).clicked()
                        {
                            ask = true;
                        }
                    })
                } else {
                    Vec::new()
                }
            });
        self.chat_w = shown.response.rect.width();
        let actions = shown.inner;
        if ask {
            self.ask_control();
        }
        if let Some(click) = party_click
            && let Ok(mut s) = self.shared.lock()
        {
            s.party_click = Some(click);
            s.repaint();
        }
        actions
    }

    fn ink_color(color: u8) -> egui::Color32 {
        INK[usize::from(color).min(INK.len() - 1)]
    }

    fn image_pos(image: egui::Rect, [x, y]: [f32; 2]) -> egui::Pos2 {
        egui::pos2(
            image.left() + x * image.width(),
            image.top() + y * image.height(),
        )
    }

    /// Disegna i segni sull'immagine remota. Restano solo su questo PC.
    fn paint_marks(&self, painter: &egui::Painter, image: egui::Rect) {
        let paint = |mark: &Mark, selected: bool| {
            let color = Self::ink_color(match mark {
                Mark::Pen { color, .. }
                | Mark::Arrow { color, .. }
                | Mark::Rect { color, .. }
                | Mark::Oval { color, .. }
                | Mark::Text { color, .. }
                | Mark::Step { color, .. } => *color,
            });
            let stroke = egui::Stroke::new(if selected { 3.5 } else { 2.5 }, color);
            match mark {
                Mark::Pen { pts, .. } if pts.len() >= 2 => {
                    let line: Vec<egui::Pos2> =
                        pts.iter().map(|p| Self::image_pos(image, *p)).collect();
                    painter.add(egui::Shape::line(line, stroke));
                }
                Mark::Arrow { a, b, .. } => {
                    let a = Self::image_pos(image, *a);
                    let b = Self::image_pos(image, *b);
                    painter.line_segment([a, b], stroke);
                    let d = b - a;
                    let len = d.length().max(1.0);
                    let u = d / len;
                    let n = egui::vec2(-u.y, u.x);
                    let head = 12.0;
                    painter.line_segment([b, b - u * head + n * 5.0], stroke);
                    painter.line_segment([b, b - u * head - n * 5.0], stroke);
                }
                Mark::Rect { a, b, .. } => {
                    let rect = egui::Rect::from_two_pos(
                        Self::image_pos(image, *a),
                        Self::image_pos(image, *b),
                    );
                    painter.rect_stroke(rect, 0.0, stroke, egui::StrokeKind::Middle);
                }
                Mark::Oval { a, b, .. } => {
                    let rect = egui::Rect::from_two_pos(
                        Self::image_pos(image, *a),
                        Self::image_pos(image, *b),
                    );
                    let c = rect.center();
                    let rx = rect.width() * 0.5;
                    let ry = rect.height() * 0.5;
                    let pts: Vec<egui::Pos2> = (0..=32)
                        .map(|i| {
                            let t = std::f32::consts::TAU * i as f32 / 32.0;
                            egui::pos2(c.x + rx * t.cos(), c.y + ry * t.sin())
                        })
                        .collect();
                    painter.add(egui::Shape::line(pts, stroke));
                }
                Mark::Text { at, text, .. } => {
                    painter.text(
                        Self::image_pos(image, *at),
                        egui::Align2::LEFT_TOP,
                        text,
                        egui::FontId::proportional(16.0),
                        color,
                    );
                }
                Mark::Step { at, n, .. } => {
                    let c = Self::image_pos(image, *at);
                    painter.circle_filled(c, 11.0, color);
                    painter.text(
                        c,
                        egui::Align2::CENTER_CENTER,
                        n.to_string(),
                        egui::FontId::proportional(13.0),
                        egui::Color32::from_rgb(0x17, 0x17, 0x17),
                    );
                }
                Mark::Pen { .. } => {}
            }
        };
        for (i, mark) in self.marks.iter().enumerate() {
            paint(mark, self.mark_pick == Some(i));
        }
        if let Some(draft) = &self.draft {
            paint(draft, false);
        }
    }

    fn remember_marks(&mut self) {
        self.mark_undo.push(self.marks.clone());
        if self.mark_undo.len() > 40 {
            self.mark_undo.remove(0);
        }
    }

    fn undo_marks(&mut self) {
        if let Some(prev) = self.mark_undo.pop() {
            self.marks = prev;
            self.draft = None;
            self.mark_pick = None;
            self.ink_at = None;
        }
    }

    fn commit_draft(&mut self) {
        if let Some(draft) = self.draft.take() {
            let keep = match &draft {
                Mark::Pen { pts, .. } => pts.len() >= 2,
                Mark::Arrow { a, b, .. } | Mark::Rect { a, b, .. } | Mark::Oval { a, b, .. } => {
                    (a[0] - b[0]).abs() + (a[1] - b[1]).abs() > 0.01
                }
                Mark::Text { text, .. } => !text.trim().is_empty(),
                Mark::Step { .. } => true,
            };
            if keep {
                self.remember_marks();
                self.marks.push(draft);
            }
        }
    }

    fn hit_mark(mark: &Mark, p: [f32; 2]) -> bool {
        let near = |a: [f32; 2]| (a[0] - p[0]).hypot(a[1] - p[1]) < 0.03;
        match mark {
            Mark::Pen { pts, .. } => pts.iter().any(|q| near(*q)),
            Mark::Arrow { a, b, .. } => {
                near(*a) || near(*b) || near([(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5])
            }
            Mark::Rect { a, b, .. } | Mark::Oval { a, b, .. } => {
                let min_x = a[0].min(b[0]) - 0.02;
                let max_x = a[0].max(b[0]) + 0.02;
                let min_y = a[1].min(b[1]) - 0.02;
                let max_y = a[1].max(b[1]) + 0.02;
                p[0] >= min_x && p[0] <= max_x && p[1] >= min_y && p[1] <= max_y
            }
            Mark::Text { at, .. } | Mark::Step { at, .. } => {
                near(*at) || (at[0] - p[0]).abs() < 0.08 && (p[1] - at[1]).abs() < 0.04
            }
        }
    }

    fn shift_mark(mark: &mut Mark, dx: f32, dy: f32) {
        let shift = |p: &mut [f32; 2]| {
            p[0] = (p[0] + dx).clamp(0.0, 1.0);
            p[1] = (p[1] + dy).clamp(0.0, 1.0);
        };
        match mark {
            Mark::Pen { pts, .. } => pts.iter_mut().for_each(shift),
            Mark::Arrow { a, b, .. } | Mark::Rect { a, b, .. } | Mark::Oval { a, b, .. } => {
                shift(a);
                shift(b);
            }
            Mark::Text { at, .. } | Mark::Step { at, .. } => shift(at),
        }
    }

    fn next_step(&self) -> u8 {
        self.marks
            .iter()
            .filter_map(|m| match m {
                Mark::Step { n, .. } => Some(*n),
                _ => None,
            })
            .max()
            .unwrap_or(0)
            .saturating_add(1)
            .min(99)
    }

    fn place_text(&mut self) {
        let text = self.ink_text.trim().to_owned();
        if let Some(at) = self.ink_at.take()
            && !text.is_empty()
        {
            self.remember_marks();
            self.marks.push(Mark::Text {
                color: self.mark_color,
                at,
                text: text.chars().take(120).collect(),
            });
        }
        self.ink_text.clear();
    }

    fn annotate_pointer(&mut self, resp: &egui::Response, image: egui::Rect) {
        let Some(p) = resp.interact_pointer_pos() else {
            if resp.drag_stopped() {
                self.commit_draft();
                self.drag_from = None;
            }
            return;
        };
        if !image.contains(p) && !resp.dragged() && !resp.drag_stopped() {
            return;
        }
        let at = Self::mark_at(p, image);
        match self.mark_tool {
            MarkTool::Pen => {
                if resp.drag_started() || resp.clicked() {
                    self.draft = Some(Mark::Pen {
                        color: self.mark_color,
                        pts: vec![at],
                    });
                } else if resp.dragged()
                    && let Some(Mark::Pen { pts, .. }) = &mut self.draft
                {
                    pts.push(at);
                }
                if resp.drag_stopped() || (resp.clicked() && !resp.dragged()) {
                    self.commit_draft();
                }
            }
            MarkTool::Arrow | MarkTool::Box | MarkTool::Oval => {
                if resp.drag_started() || resp.clicked() {
                    self.drag_from = Some(at);
                    self.draft = Some(Self::shape_mark(self.mark_tool, self.mark_color, at, at));
                } else if resp.dragged()
                    && let Some(start) = self.drag_from
                {
                    self.draft = Some(Self::shape_mark(self.mark_tool, self.mark_color, start, at));
                }
                if resp.drag_stopped() {
                    self.commit_draft();
                    self.drag_from = None;
                }
            }
            MarkTool::Text => {
                if resp.clicked() {
                    self.place_text();
                    self.ink_at = Some(at);
                    self.ink_text.clear();
                }
            }
            MarkTool::Step => {
                if resp.clicked() {
                    self.remember_marks();
                    self.marks.push(Mark::Step {
                        color: self.mark_color,
                        at,
                        n: self.next_step(),
                    });
                }
            }
            MarkTool::Select => {
                if resp.drag_started() || resp.clicked() {
                    self.mark_pick = self.marks.iter().rposition(|mark| Self::hit_mark(mark, at));
                    self.drag_from = self.mark_pick.map(|_| at);
                    if self.mark_pick.is_some() && resp.drag_started() {
                        self.remember_marks();
                    }
                } else if resp.dragged()
                    && let (Some(i), Some(from)) = (self.mark_pick, self.drag_from)
                {
                    if let Some(mark) = self.marks.get_mut(i) {
                        Self::shift_mark(mark, at[0] - from[0], at[1] - from[1]);
                    }
                    self.drag_from = Some(at);
                }
                if resp.drag_stopped() {
                    self.drag_from = None;
                }
            }
        }
    }

    fn shape_mark(tool: MarkTool, color: u8, a: [f32; 2], b: [f32; 2]) -> Mark {
        match tool {
            MarkTool::Box => Mark::Rect { color, a, b },
            MarkTool::Oval => Mark::Oval { color, a, b },
            _ => Mark::Arrow { color, a, b },
        }
    }

    fn paint_ink_tools(&mut self, ui: &mut egui::Ui, visible: egui::Rect) {
        let tools = [
            (MarkTool::Select, Icon::MarkSelect, t("Select and move")),
            (MarkTool::Arrow, Icon::Arrow, t("Arrow")),
            (MarkTool::Box, Icon::MarkBox, t("Rectangle")),
            (MarkTool::Oval, Icon::MarkOval, t("Ellipse")),
            (MarkTool::Pen, Icon::Pen, t("Freehand")),
            (MarkTool::Text, Icon::MarkText, t("Text")),
            (MarkTool::Step, Icon::MarkStep, t("Numbered step")),
        ];
        let width = 7.0 * 36.0 + 5.0 * 36.0 + 28.0;
        let origin = egui::pos2(visible.center().x - width * 0.5, visible.bottom() - 52.0);
        egui::Area::new(egui::Id::unique("ink-tools"))
            .order(egui::Order::Foreground)
            .fixed_pos(origin)
            .show(ui.ctx(), |ui| {
                egui::Frame::new()
                    .fill(theme::PANEL())
                    .stroke(egui::Stroke::new(1.0, theme::LINE()))
                    .corner_radius(egui::CornerRadius::same(20))
                    .inner_margin(egui::Margin::symmetric(6, 4))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            for (tool, icon, tip) in tools {
                                if ink_button(ui, icon, self.mark_tool == tool, tip).clicked() {
                                    self.place_text();
                                    self.commit_draft();
                                    self.mark_tool = tool;
                                }
                            }
                            let color = Self::ink_color(self.mark_color);
                            let (rect, resp) = ui
                                .allocate_exact_size(egui::vec2(32.0, 32.0), egui::Sense::click());
                            ui.painter().circle_filled(rect.center(), 8.0, color);
                            ui.painter().circle_stroke(
                                rect.center(),
                                8.0,
                                egui::Stroke::new(1.0, theme::LINE()),
                            );
                            art::accessibile(ui, &resp, t("Change color"));
                            if resp
                                .on_hover_text(t("Change color"))
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                            {
                                self.mark_color = (self.mark_color + 1) % 4;
                            }
                            if ink_button(ui, Icon::MarkUndo, false, t("Undo")).clicked() {
                                self.undo_marks();
                            }
                            if ink_button(ui, Icon::Close, false, t("Delete selected")).clicked()
                                && let Some(i) = self.mark_pick
                                && i < self.marks.len()
                            {
                                self.remember_marks();
                                self.marks.remove(i);
                                self.mark_pick = None;
                            }
                            if ui
                                .add_enabled(
                                    !self.marks.is_empty(),
                                    egui::Button::new(t("Clear")).min_size(egui::vec2(0.0, 32.0)),
                                )
                                .on_hover_text(t("Clear all annotations"))
                                .clicked()
                            {
                                self.remember_marks();
                                self.marks.clear();
                                self.draft = None;
                                self.mark_pick = None;
                            }
                            if ink_button(ui, Icon::Check, true, t("Finish annotating")).clicked() {
                                self.place_text();
                                self.commit_draft();
                                self.annotate = false;
                            }
                        });
                    });
            });
        let ctx = ui.ctx();
        if !ctx.egui_wants_keyboard_input() {
            let undo = ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Z));
            let delete = ctx
                .input(|i| i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace));
            if undo {
                self.undo_marks();
            }
            if delete
                && let Some(i) = self.mark_pick
                && i < self.marks.len()
            {
                self.remember_marks();
                self.marks.remove(i);
                self.mark_pick = None;
            }
        }
    }

    fn paint_ink_text(&mut self, ui: &mut egui::Ui, image: egui::Rect) {
        let Some(at) = self.ink_at else {
            return;
        };
        let pos = Self::image_pos(image, at);
        let mut commit = false;
        egui::Area::new(egui::Id::unique("ink-text"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos)
            .show(ui.ctx(), |ui| {
                let edit = ui.add(
                    egui::TextEdit::singleline(&mut self.ink_text)
                        .hint_text(t("Type here…"))
                        .desired_width(180.0)
                        .char_limit(120),
                );
                edit.request_focus();
                if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    commit = true;
                }
            });
        if commit {
            self.place_text();
        }
    }

    /// Avviso di annotazione, leggibile su uno schermo chiaro o scuro.
    fn paint_annotate_hint(painter: &egui::Painter, visible: egui::Rect) {
        let galley = painter.layout_no_wrap(
            t("Annotating · mouse stays on this PC").to_owned(),
            egui::FontId::proportional(13.0),
            egui::Color32::WHITE,
        );
        let pad = egui::vec2(8.0, 5.0);
        let origin = visible.left_top() + egui::vec2(10.0, 10.0);
        let rect = egui::Rect::from_min_size(origin, galley.size() + pad * 2.0);
        painter.rect_filled(rect, 6.0, egui::Color32::from_black_alpha(190));
        painter.galley(origin + pad, galley, egui::Color32::WHITE);
    }

    /// Punto del tratto, in coordinate 0..=1 dell'immagine.
    fn mark_at(p: egui::Pos2, image: egui::Rect) -> [f32; 2] {
        [
            ((p.x - image.left()) / image.width().max(1.0)).clamp(0.0, 1.0),
            ((p.y - image.top()) / image.height().max(1.0)).clamp(0.0, 1.0),
        ]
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
            if let Some(f) = shared.decoder.frame()
                && frame_pronto(f.width, f.height, self.await_size)
            {
                self.await_size = None;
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
        if active
            && let Some(chosen) = schermo_dopo_distacco(shared.monitor, &shared.monitors).cloned()
            && chosen.id != shared.monitor
        {
            shared.monitor = chosen.id;
            self.await_size = Some((chosen.width, chosen.height));
            let _ = self.out.try_send(ters_industry_transport::Outgoing::Ctrl(
                ters_industry_screen::ScreenCtrl::Select(chosen.id).to_bytes(),
            ));
        }
        if !active && self.closed_after.is_none() {
            self.closed_after = Some(self.started.elapsed());
            self.remote_focus = false;
        }
        if ctx.input(|i| i.viewport().close_requested()) && active {
            // Chiudere la finestra a sessione aperta chiede conferma.
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.confirm_end = true;
        }
        // Ctrl+Maiusc+B resta sul PC del tecnico: apre o chiude la barra compatta.
        if active
            && ctx.input_mut(|i| {
                i.consume_key(egui::Modifiers::CTRL | egui::Modifiers::SHIFT, egui::Key::B)
            })
        {
            self.bar_compact = !self.bar_compact;
            self.bar_manual = true;
            if !self.bar_compact {
                self.bar_more = false;
            }
        }
        if active && !self.bar_manual {
            self.bar_compact = ctx.content_rect().width() < 900.0;
        }
        let elapsed = self.closed_after.unwrap_or_else(|| self.started.elapsed());
        let g = self.info.granted;
        // Mouse e tastiera: solo se il cliente li ha concessi e abilitati.
        // Il lucchetto è già tenuto: un secondo `lock` sulla stessa Mutex blocca la finestra.
        let may = may_command(&shared, g);
        let reconnecting = shared.reconnecting;
        let input_down = shared.input_down;
        let ctl = may
            && !reconnecting
            && !input_down
            && self.await_size.is_none()
            && shared.frame_ready
            && shared.decoder.frame().is_some()
            && shared.log.control_enabled();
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

        // Colonna chat a destra, poi lo schermo nel riquadro che resta.
        // Partecipanti e stato del mouse stanno sopra i messaggi.
        let unread = self.chat.unread(&shared.log);
        let video_on = shared.session.video;
        let me_name = shared.me_name.clone();
        drop(shared);
        self.chat.set_files(self.link.files_ui());
        // Barra a tutta larghezza, poi chat a destra, poi lo schermo.
        self.page_top = ctx.content_rect().top();
        self.bar_h = self.toolbar(ui, active, may, elapsed, rate, unread);
        let mut actions = self.chat_dock(ui, active, may, ctl);
        let mut central = None;
        let mut page_top = ctx.content_rect().top();
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::BG_DEEP()))
            .show(ui, |ui| {
                let full = ui.max_rect();
                page_top = full.top();
                // Video nel riquadro rimasto: la barra resta sopra, in primo piano.
                let screen_rect = full;
                let mut ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(screen_rect)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                ui.set_clip_rect(screen_rect.expand(4.0));
                let ui = &mut ui;
                let panel = ui.max_rect();
                let Some((tex_id, img)) = self
                    .tex
                    .as_ref()
                    .map(|tex| (tex.id(), tex.resolution_vec2()))
                else {
                    ui.centered_and_justified(|ui| {
                        ui.label(
                            egui::RichText::new(if active {
                                t("Waiting for the customer's screen...")
                            } else {
                                t("No image received.")
                            })
                            .color(theme::MUTED()),
                        )
                    });
                    central = Some((panel, panel, panel, ui.layer_id(), false));
                    return;
                };
                let sense = egui::Sense::click_and_drag();
                let clip = ui.clip_rect();
                let (resp, image_rect) = if self.real_size || self.zoom != 100 {
                    let source = if self.remote_focus {
                        egui::scroll_area::ScrollSource::SCROLL_BAR
                    } else {
                        egui::scroll_area::ScrollSource::ALL
                    };
                    let shown = if self.zoom == 100 {
                        img
                    } else {
                        img * (f32::from(self.zoom) / 100.0)
                    };
                    let resp = egui::ScrollArea::both()
                        .auto_shrink(false)
                        .scroll_source(source)
                        .show(ui, |ui| {
                            ui.add(egui::Image::new((tex_id, shown)).sense(sense))
                        })
                        .inner;
                    let image_rect = resp.rect;
                    (resp, image_rect)
                } else {
                    // Adatta: tutta l'immagine, bande se serve. Riempi: bordi tagliati.
                    let avail = ui.available_size();
                    let (rect, resp) = ui.allocate_exact_size(avail, sense);
                    let image_rect = if self.fill {
                        cover_rect(rect, img)
                    } else {
                        contain_rect(rect, img)
                    };
                    ui.painter().with_clip_rect(rect).image(
                        tex_id,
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
                self.paint_marks(&ui.painter().with_clip_rect(visible), image_rect);
                if self.annotate && active {
                    self.annotate_pointer(&resp, image_rect);
                    Self::paint_annotate_hint(ui.painter(), visible);
                    self.paint_ink_tools(ui, visible);
                    self.paint_ink_text(ui, image_rect);
                }
                if active && !video_on {
                    ui.painter()
                        .rect_filled(visible, 4.0, egui::Color32::from_black_alpha(160));
                    ui.painter().text(
                        visible.center(),
                        egui::Align2::CENTER_CENTER,
                        t("Video paused · connection still open"),
                        egui::FontId::proportional(20.0),
                        egui::Color32::WHITE,
                    );
                }
                if (resp.clicked() || resp.drag_started()) && ctl && active && !self.annotate {
                    self.remote_focus = true;
                    ui.memory_mut(|m| m.stop_text_input());
                }
                if self.remote_focus
                    && let Some(p) = self.pointer
                    && !me_name.is_empty()
                {
                    ui.painter().text(
                        p + egui::vec2(12.0, 14.0),
                        egui::Align2::LEFT_TOP,
                        &me_name,
                        egui::FontId::proportional(12.0),
                        theme::ACCENT(),
                    );
                }
                central = Some((panel, image_rect, visible, ui.layer_id(), true));
            });
        if active {
            self.poll_record();
            self.capture_record_frame(&ctx);
        } else {
            self.finish_record();
        }
        self.page_top = page_top;
        if active {
            let a = self.phone.window(&ctx, self.page_top + 8.0, self.chat_w);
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
            && !self.annotate
        {
            let over = |p: egui::Pos2| {
                visible.contains(p) && rect.contains(p) && ctx.layer_id_at(p) == Some(layer)
            };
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
                                ui.label(ters_industry_ui_common::bold(t("End the session?"), 21.0));
                                ui.label(
                                    egui::RichText::new(t("PDF report in Documents\\Assistenza."))
                                        .small()
                                        .color(theme::MUTED()),
                                );
                            });
                        });
                        ui.add_space(12.0);
                        self.report.fields(ui);
                        if let Some(Err(e)) = &self.report.saved {
                            ui.add_space(6.0);
                            ui.label(
                                egui::RichText::new(tm(&format!(
                                    "Report not saved: {e}. The session is still open: try again or end without report."
                                )))
                                .color(theme::DANGER_TEXT()),
                            );
                        }
                        ui.add_space(14.0);
                        let mut close = false;
                        ui.horizontal_wrapped(|ui| {
                            if ui
                                .add(
                                    egui::Button::new(ters_industry_ui_common::bold(
                                        t("Continue"), 14.0,
                                    ))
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
                                    ters_industry_ui_common::bold(t("End without report"), 14.0)
                                        .color(theme::DANGER_TEXT()),
                                )
                                .fill(theme::PANEL())
                                .stroke(egui::Stroke::new(2.0, theme::LINE()))
                                .corner_radius(egui::CornerRadius::same(16))
                                .min_size(egui::vec2(170.0, 46.0)),
                            )
                            .on_hover_text(
                                t("You can still save the report from the summary, on your PC only."),
                            )
                            .clicked()
                        {
                            close = true;
                            self.release_all();
                            self.end();
                        }
                            if ui
                                .add_enabled(
                                    self.report.outcome.is_some(),
                                    egui::Button::new(
                                        ters_industry_ui_common::bold(t("Save report and end"), 14.0)
                                            .color(theme::on_fill(theme::DANGER())),
                                    )
                                    .fill(theme::DANGER())
                                    .stroke(egui::Stroke::NONE)
                                    .corner_radius(egui::CornerRadius::same(16))
                                    .min_size(egui::vec2(ui.available_width(), 46.0)),
                                )
                                .clicked()
                            {
                                self.release_all();
                                close = self.end_with_report();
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

    /// Barra della sessione, a tutta larghezza sopra schermo e chat.
    #[allow(clippy::too_many_arguments)]
    fn toolbar(
        &mut self,
        ui: &mut egui::Ui,
        active: bool,
        may: bool,
        elapsed: Duration,
        rate: u64,
        unread: usize,
    ) -> f32 {
        let g = self.info.granted;
        // Sotto ~1400 px «Ask for control» diventa icona: i pulsanti TERS sono più
        // larghi e, altrimenti, End finisce sulla riga sotto.
        let compact = self.bar_compact;
        let narrow_labels = ui.ctx().content_rect().width() < 1400.0;
        let bar = egui::Panel::top("barra-sessione")
            .frame(
                egui::Frame::new()
                    .fill(theme::PANEL())
                    .inner_margin(egui::Margin {
                        left: 10,
                        right: 8,
                        top: 7,
                        bottom: 7,
                    }),
            )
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
                                    ui.label(ters_industry_ui_common::bold(
                                        format!("{} · {}", self.info.customer, self.info.machine),
                                        14.5,
                                    ))
                                    .on_hover_text(
                                        t("Customer and machine verified by the machine certificate (TERS Industry CA)"),
                                    );
                                    ui.label(
                                        egui::RichText::new(t("Confirmed"))
                                            .small()
                                            .color(theme::OK_TEXT()),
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
                                .unwrap_or_else(|| ters_industry_screen::SessionWant::start(g.files));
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
                                art::accessibile(ui, &resp, tip);
                                let resp = resp.on_hover_text(tip);
                                if clickable {
                                    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
                                } else {
                                    resp
                                }
                            };
                            let colleague = self.shared.lock().ok().is_some_and(|s| {
                                s.actor.is_some_and(|a| a != s.me)
                            });
                            let (state, keys_to) = stato_tasti(
                                self.control_on || may,
                                colleague,
                                self.remote_focus,
                            );
                            ui.label(
                                egui::RichText::new(state)
                                    .small()
                                    .color(if self.remote_focus {
                                        theme::ACCENT()
                                    } else {
                                        theme::MUTED()
                                    }),
                            );
                            ui.label(
                                egui::RichText::new(keys_to)
                                    .small()
                                    .color(theme::MUTED()),
                            );
                            let release = egui::Button::new(
                                ters_industry_ui_common::bold(t("Release"), 13.0),
                            )
                            .fill(theme::PANEL())
                            .stroke(egui::Stroke::new(1.0, theme::LINE()))
                            .corner_radius(egui::CornerRadius::same(13))
                            .min_size(egui::vec2(0.0, 40.0));
                            if ui
                                .add_enabled(self.remote_focus || self.control_on, release)
                                .on_hover_text(t("Returns mouse and keyboard to this PC. Ctrl+Shift+F9 does the same"))
                                .clicked()
                            {
                                self.take_back();
                            }
                            if compact {
                                let more = if self.bar_more { t("Less") } else { t("More") };
                                if ui
                                    .add(
                                        egui::Button::new(ters_industry_ui_common::bold(more, 13.0))
                                            .fill(theme::PANEL())
                                            .stroke(egui::Stroke::new(1.0, theme::LINE()))
                                            .corner_radius(egui::CornerRadius::same(13))
                                            .min_size(egui::vec2(0.0, 40.0)),
                                    )
                                    .on_hover_text(t("Ctrl+Shift+B switches the compact bar"))
                                    .clicked()
                                {
                                    self.bar_more = !self.bar_more;
                                }
                            }
                            if self.phone.connected() {
                                art::icon(ui, Icon::Phone, 16.0, theme::OK()).on_hover_text(t("Phone"));
                            }
                            if !compact || self.bar_more {
                            ui.separator();
                            if perm_icon(
                                ui,
                                Icon::Pause,
                                active,
                                !session.video,
                                theme::NAVY(),
                                if session.video {
                                    t("Pause video: stop the screen transfer, keep the connection")
                                } else {
                                    t("Resume video")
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
                                    t("Privacy screen on: click to show the customer's desktop again")
                                } else {
                                    t("Privacy screen: black screen on the customer's PC")
                                },
                                active && self.info.complete,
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
                                    t("Local mouse and touch locked: click to unlock")
                                } else {
                                    t("Lock local mouse and touch on the customer's PC")
                                },
                                active && self.info.complete,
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
                                    t("Files: not granted")
                                } else if session.files {
                                    t("Files on: click to pause transfer both ways")
                                } else {
                                    t("Files paused: click to allow transfer again")
                                },
                                active && g.files,
                            )
                            .clicked()
                            {
                                self.toggle_session(|s| s.files = !s.files);
                            }
                            ui.separator();
                            if ui
                                .add_enabled(
                                    active && self.info.complete,
                                    egui::Button::new(if lingua::attuale() == "it" { "Ctrl+Alt+Canc" } else { "Ctrl+Alt+Del" }),
                                )
                                .on_hover_text(
                                    t("Send Ctrl+Alt+Del to the customer's PC"),
                                )
                                .clicked()
                            {
                                self.chiedi_sas();
                            }
                            if ui
                                .add_enabled(
                                    active && self.info.complete,
                                    egui::Button::new(t("Restart")),
                                )
                                .on_hover_text(
                                    t("Restart the customer's PC. One resume only, within 10 minutes."),
                                )
                                .clicked()
                            {
                                self.chiedi_riavvio();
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
                                    .map(etichetta_schermo)
                                    .unwrap_or_else(|| t("Screen").into());
                                egui::ComboBox::from_id_salt("monitor")
                                    .selected_text(label)
                                    .show_ui(ui, |ui| {
                                        for m in &monitors {
                                            if ui
                                                .selectable_label(
                                                    m.id == current,
                                                    etichetta_schermo(m),
                                                )
                                                .clicked()
                                            {
                                                if let Ok(mut s) = self.shared.lock() {
                                                    s.monitor = m.id;
                                                }
                                                self.await_size = Some((m.width, m.height));
                                                self.note(&format!(
                                                    "screen selected: {}",
                                                    etichetta_schermo(m)
                                                ));
                                                let _ = self.out.try_send(
                                                    ters_industry_transport::Outgoing::Ctrl(
                                                        ters_industry_screen::ScreenCtrl::Select(m.id)
                                                            .to_bytes(),
                                                    ),
                                                );
                                            }
                                        }
                                    });
                            }
                            if self.tex.is_some() {
                                // Il gruppo intero passa alla riga dopo se non ci sta: a 1280 px «+» e «Reset view» restano visibili.
                                const ZOOM_GROUP_W: f32 = 230.0;
                                if ui.available_size_before_wrap().x < ZOOM_GROUP_W {
                                    ui.end_row();
                                }
                                ui.horizontal(|ui| {
                                    if ui.small_button("−").clicked() {
                                        self.zoom = passo_zoom(self.zoom, false);
                                        self.real_size = self.zoom == 100 && self.real_size;
                                        self.fill = false;
                                    }
                                    ui.label(
                                        egui::RichText::new(testo_scala(
                                            self.zoom,
                                            self.real_size,
                                            self.fill,
                                        ))
                                        .small()
                                        .color(theme::MUTED()),
                                    );
                                    if ui.small_button("+").clicked() {
                                        self.zoom = passo_zoom(self.zoom, true);
                                        self.real_size = false;
                                        self.fill = false;
                                    }
                                    if ui.small_button(t("Reset view")).clicked() {
                                        self.zoom = 100;
                                        self.real_size = false;
                                        self.fill = false;
                                    }
                                });
                            }
                            if self.await_size.is_some() {
                                ui.label(
                                    egui::RichText::new(t("Waiting for the new screen"))
                                        .small()
                                        .color(theme::MUTED()),
                                );
                            }
                            if self.tex.is_some()
                                && bar_tool(
                                    ui,
                                    Icon::Expand,
                                    false,
                                    theme::TEXT(),
                                    if self.real_size {
                                        t("Fit to window")
                                    } else if self.fill {
                                        t("Actual size (1:1)")
                                    } else {
                                        t("Fill window")
                                    },
                                )
                                .clicked()
                            {
                                self.zoom = 100;
                                if self.real_size {
                                    self.real_size = false;
                                    self.fill = false;
                                } else if self.fill {
                                    self.fill = false;
                                    self.real_size = true;
                                } else {
                                    self.fill = true;
                                }
                            }
                            if self.fill && !self.real_size {
                                ui.label(
                                    egui::RichText::new(t("Fill crops the edges"))
                                        .small()
                                        .color(theme::MUTED()),
                                );
                            }
                            if bar_tool(
                                ui,
                                Icon::Pen,
                                self.annotate,
                                theme::NAVY(),
                                if self.annotate {
                                    t("Stop annotating")
                                } else {
                                    t("Annotate screen")
                                },
                            )
                            .clicked()
                            {
                                self.annotate = !self.annotate;
                                if self.annotate {
                                    self.take_back();
                                } else {
                                    self.place_text();
                                    self.commit_draft();
                                }
                            }
                            if !self.marks.is_empty()
                                && ui
                                    .add(
                                        egui::Button::new(ters_industry_ui_common::bold(t("Clear"), 13.0))
                                            .fill(theme::PANEL())
                                            .stroke(egui::Stroke::new(1.0, theme::LINE()))
                                            .corner_radius(egui::CornerRadius::same(13))
                                            .min_size(egui::vec2(0.0, 40.0)),
                                    )
                                    .on_hover_text(t("Clear annotations"))
                                    .clicked()
                            {
                                self.remember_marks();
                                self.marks.clear();
                                self.draft = None;
                                self.mark_pick = None;
                                self.ink_at = None;
                            }
                            ui.separator();
                            let chat = bar_tool(ui, Icon::Chat, self.chat.open, theme::NAVY(), t("Chat"));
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
                                        t("Customer's phone connected: show or hide the video")
                                    } else {
                                        t("Customer's phone: shows the QR on their PC (video and voice)")
                                    },
                                )
                                .clicked()
                                {
                                    self.phone_button();
                                }
                            }
                            }
                            if active {
                                if (!compact || self.bar_more)
                                    && g.files
                                    && self.link.files_ui().allowed
                                    && bar_tool(
                                        ui,
                                        Icon::Upload,
                                        false,
                                        theme::TEXT(),
                                        t("Send a file"),
                                    )
                                    .clicked()
                                {
                                    self.chat.open = true;
                                    self.take_back();
                                }
                                let input_down = self
                                    .shared
                                    .lock()
                                    .map(|s| s.input_down)
                                    .unwrap_or(false);
                                if (!compact || self.bar_more) && may && !self.control_on && !input_down {
                                    if narrow_labels {
                                        if bar_tool(
                                            ui,
                                            Icon::Cursor,
                                            false,
                                            theme::ACCENT(),
                                            t("Ask for control"),
                                        )
                                        .clicked()
                                        {
                                            self.ask_control();
                                        }
                                    } else {
                                        let b = egui::Button::new(
                                            ters_industry_ui_common::bold(t("Ask for control"), 14.0)
                                                .color(theme::ACCENT()),
                                        )
                                        .fill(theme::ACCENT_SOFT())
                                        .stroke(egui::Stroke::NONE)
                                        .corner_radius(egui::CornerRadius::same(13))
                                        .min_size(egui::vec2(0.0, 40.0));
                                        if ui
                                            .add(b)
                                            .on_hover_text(
                                                t("Asks the customer to enable mouse and keyboard"),
                                            )
                                            .clicked()
                                        {
                                            self.ask_control();
                                        }
                                    }
                                }
                                let b = egui::Button::new((
                                    egui::Atom::custom(egui::IdSalt::new("ico-fine"), egui::vec2(16.0, 16.0)),
                                    ters_industry_ui_common::bold(t("End"), 14.0).color(theme::on_fill(theme::DANGER())),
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
                                    theme::on_fill(theme::DANGER()),
                                );
                                if resp.clicked() {
                                    self.confirm_end = true;
                                }
                            } else if ui.add(theme::primary(t("Summary"), 14.0).min_size(egui::vec2(0.0, 40.0))).clicked() {
                                self.show_summary = true;
                            }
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
                                ui.label(ters_industry_ui_common::bold(t("PDF report saved"), 15.0));
                                ui.label(
                                    egui::RichText::new(path.display().to_string())
                                        .small()
                                        .color(theme::MUTED()),
                                );
                                ui.label(
                                    egui::RichText::new(if self.report.sent {
                                        t("Also sent to the customer. Delivery is not confirmed.")
                                    } else {
                                        t("On this PC only: not sent to the customer.")
                                    })
                                    .small()
                                    .color(theme::MUTED()),
                                );
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.button(t("Open folder")).clicked() {
                                    open_folder(&path);
                                }
                            });
                        });
                    }
                    other => {
                        if let Some(Err(e)) = other {
                            ui.label(
                                egui::RichText::new(tm(&format!("Report not saved: {e}")))
                                    .color(theme::DANGER_TEXT()),
                            );
                            ui.add_space(6.0);
                        }
                        self.report.prefill(self.link.first_peer_message());
                        ui.horizontal(|ui| {
                            art::icon(ui, Icon::File, 22.0, theme::ACCENT());
                            ui.vertical(|ui| {
                                ui.label(ters_industry_ui_common::bold(t("PDF report"), 15.0));
                                ui.label(
                                    egui::RichText::new(
                                        t("The session is closed: the report is saved on your PC only."),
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
                            .add_enabled(
                                self.report.outcome.is_some(),
                                theme::primary(t("Save report"), 15.0)
                                    .min_size(egui::vec2(180.0, 40.0)),
                            )
                            .clicked()
                            && let Some(text) = self.report.ready()
                        {
                            self.report.saved = Some(self.link.save_report(&text));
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
                                        theme::on_fill(theme::ACCENT()),
                                    );
                                }
                                ui.add_space(6.0);
                                ui.label(ters_industry_ui_common::bold(t("Support finished"), 34.0));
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
                                                ui.label(ters_industry_ui_common::bold(big, 24.0));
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
                                    tm(&format!("{files_in} in · {files_out} out")),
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
                                                    t("Signing, encrypting and delivering the log..."),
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
                                        theme::primary(t("New session"), 19.0).min_size(egui::vec2(
                                            theme::fit_width(180.0, ui.available_width()),
                                            58.0,
                                        )),
                                    );
                                    if resp.clicked() {
                                        choice = Some(EndChoice::New);
                                    }
                                }
                                let plain = |t: &str, w: f32| {
                                    egui::Button::new(ters_industry_ui_common::bold(t, 14.5))
                                        .fill(theme::PANEL())
                                        .stroke(egui::Stroke::new(2.0, theme::LINE()))
                                        .corner_radius(egui::CornerRadius::same(18))
                                        .min_size(egui::vec2(w, 58.0))
                                };
                                if ui.add(plain(t("Review the chat"), 150.0)).clicked() {
                                    self.show_summary = false;
                                    self.chat.open = true;
                                }
                                if ui.add_enabled(ready, plain(t("Exit"), 90.0)).clicked() {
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

impl Drop for Viewer {
    fn drop(&mut self) {
        self.finish_record();
    }
}

/// Pulsante piccolo della barra di annotazione.
fn ink_button(ui: &mut egui::Ui, icon: Icon, on: bool, tip: &str) -> egui::Response {
    let (fill, fg) = if on {
        (theme::NAVY(), theme::ON_ACCENT())
    } else {
        (theme::PANEL(), theme::TEXT())
    };
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(32.0, 32.0), egui::Sense::click());
    let fill = if resp.hovered() {
        fill.gamma_multiply(0.92)
    } else {
        fill
    };
    ui.painter()
        .rect_filled(rect, egui::CornerRadius::same(16), fill);
    art::paint_icon(ui.painter(), rect.shrink(7.0), icon, fg);
    art::accessibile(ui, &resp, tip);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tip)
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
    art::accessibile(ui, &resp, tip);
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
        (theme::DANGER(), theme::on_fill(theme::DANGER()))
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
    art::accessibile(
        ui,
        &resp,
        if on {
            t("Stop and save the recording")
        } else {
            t("Record the screen")
        },
    );
    let resp = resp.on_hover_text(if on {
        t("REC: click to stop and save the recording")
    } else {
        t("REC: record what you see and save it automatically")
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

/// Riquadro che mostra tutta l'immagine, centrata, con bande se serve.
fn contain_rect(view: egui::Rect, img: egui::Vec2) -> egui::Rect {
    if img.x <= 0.0 || img.y <= 0.0 || view.width() <= 0.0 || view.height() <= 0.0 {
        return view;
    }
    let scale = (view.width() / img.x).min(view.height() / img.y);
    egui::Rect::from_center_size(view.center(), img * scale)
}

const ZOOM_STEPS: [u16; 4] = [100, 125, 150, 200];

fn passo_zoom(now: u16, up: bool) -> u16 {
    if up {
        ZOOM_STEPS
            .iter()
            .copied()
            .find(|step| *step > now)
            .unwrap_or(200)
    } else {
        ZOOM_STEPS
            .iter()
            .copied()
            .rev()
            .find(|step| *step < now)
            .unwrap_or(100)
    }
}

fn etichetta_schermo(m: &ters_industry_screen::MonitorInfo) -> String {
    format!("{} · {}×{}", m.name, m.width, m.height)
}

fn testo_scala(zoom: u16, real_size: bool, fill: bool) -> String {
    if zoom != 100 {
        format!("{zoom}%")
    } else if real_size {
        "100%".into()
    } else if fill {
        t("Fill").into()
    } else {
        t("Fit").into()
    }
}

fn frame_pronto(width: u32, height: u32, await_size: Option<(u32, u32)>) -> bool {
    match await_size {
        None => true,
        Some((w, h)) => width == w && height == h,
    }
}

/// Schermo ancora presente, altrimenti il primo rimasto.
fn schermo_dopo_distacco(
    current: u32,
    monitors: &[ters_industry_screen::MonitorInfo],
) -> Option<&ters_industry_screen::MonitorInfo> {
    monitors
        .iter()
        .find(|m| m.id == current)
        .or_else(|| monitors.first())
}

fn tasto_rilascio(name: &str) -> Option<egui::Key> {
    Some(match name {
        "escape" => egui::Key::Escape,
        "backspace" => egui::Key::Backspace,
        "pause" => egui::Key::Pause,
        "f8" => egui::Key::F8,
        "f9" => egui::Key::F9,
        "f10" => egui::Key::F10,
        other if other.len() == 1 => egui::Key::from_name(&other.to_ascii_uppercase())?,
        _ => return None,
    })
}

/// Stato del controllo e destinazione dei tasti.
fn stato_tasti(may: bool, colleague: bool, remote_focus: bool) -> (&'static str, &'static str) {
    if remote_focus && may {
        (t("You are controlling"), t("Keys: customer"))
    } else if colleague {
        (t("Colleague controlling"), t("Keys: this PC"))
    } else if may {
        (t("You can control"), t("Keys: this PC"))
    } else {
        (t("View only"), t("Keys: this PC"))
    }
}

/// Punto sull'immagine, oppure niente se cade nella banda.
#[cfg(test)]
fn punto_immagine(p: egui::Pos2, image: egui::Rect) -> Option<[f32; 2]> {
    if !image.contains(p) || image.width() <= 0.0 || image.height() <= 0.0 {
        return None;
    }
    Some([
        (p.x - image.left()) / image.width(),
        (p.y - image.top()) / image.height(),
    ])
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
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
            ters_industry_ui_common::LinkConfig {
                side: ters_industry_chat::Side::Technician,
                lang: "it".into(),
                files_allowed: false,
                dest: std::env::temp_dir().join("ters-industry-test-viewer"),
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
            complete: true,
            requested: Profile::FULL,
            language: "it".into(),
        };
        let shared = Arc::new(Mutex::new(Shared::default()));
        {
            let mut enc = ters_industry_screen::Encoder::new();
            let frame = ters_industry_screen::Frame::black(8, 8);
            let mut s = shared.lock().unwrap();
            for m in enc.encode(frame).unwrap() {
                let _ = s.decoder.apply(&m);
            }
            s.frame_ready = s.decoder.frame().is_some();
            let start = ters_industry_screen::SessionWant::start(true);
            s.session = start;
            s.session_sent = start;
        }
        (Viewer::new(shared, out, info, link), rx)
    }

    #[test]
    fn senza_immagine_i_comandi_non_partono() {
        let (out, mut rx) = mpsc::channel(8);
        let link = ChatLink::start(
            ters_industry_ui_common::LinkConfig {
                side: ters_industry_chat::Side::Technician,
                lang: "it".into(),
                files_allowed: false,
                dest: std::env::temp_dir().join("ters-industry-test-viewer-vuoto"),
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
            complete: true,
            requested: Profile::FULL,
            language: "it".into(),
        };
        let shared = Arc::new(Mutex::new(Shared::default()));
        let v = Viewer::new(shared, out, info, link);
        v.send_input(InputEvent::MouseMove { x: 1, y: 1 });
        assert!(inputs(&mut rx).is_empty());
    }

    #[test]
    fn comando_di_sessione_resta_inviato_finche_la_macchina_non_conferma() {
        let (mut v, mut rx) = viewer();
        v.toggle_session(|s| s.privacy = true);
        let s = v.shared.lock().unwrap();
        assert!(s.session_sent.privacy);
        assert!(!s.session.privacy, "applicato solo dopo SessionState");
        drop(s);
        let mut inviato = false;
        while let Ok(m) = rx.try_recv() {
            if let Outgoing::Ctrl(b) = m
                && matches!(
                    ters_industry_screen::ScreenCtrl::from_bytes(&b),
                    Some(ters_industry_screen::ScreenCtrl::Session(w)) if w.privacy
                )
            {
                inviato = true;
            }
        }
        assert!(inviato);
        if let Ok(mut s) = v.shared.lock() {
            s.session = s.session_sent;
        }
        let s = v.shared.lock().unwrap();
        assert_eq!(s.session, s.session_sent);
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
    fn stato_distingue_fuoco_e_permesso() {
        assert_eq!(
            stato_tasti(true, false, false),
            (t("You can control"), t("Keys: this PC"))
        );
        assert_eq!(
            stato_tasti(true, false, true),
            (t("You are controlling"), t("Keys: customer"))
        );
        assert_eq!(
            stato_tasti(false, true, false),
            (t("Colleague controlling"), t("Keys: this PC"))
        );
        assert_eq!(
            stato_tasti(false, false, false),
            (t("View only"), t("Keys: this PC"))
        );
        // Il permesso da solo non dice che si sta controllando.
        assert_ne!(stato_tasti(true, false, false).0, t("You are controlling"));
    }

    #[test]
    fn la_scorciatoia_rilascia_e_non_arriva_alla_macchina() {
        let (mut v, mut rx) = viewer();
        v.remote_focus = true;
        let mut r = egui::RawInput {
            events: vec![key(
                egui::Key::F9,
                egui::Modifiers {
                    shift: true,
                    ctrl: true,
                    command: true,
                    ..Default::default()
                },
            )],
            ..Default::default()
        };
        v.take_keys(&mut r);
        assert!(!v.remote_focus);
        assert!(r.events.is_empty());
        assert!(v.captured.is_none());
        assert!(inputs(&mut rx).is_empty());
        // Senza i modificatori F9 resta un tasto della macchina.
        v.remote_focus = true;
        let mut other = egui::RawInput {
            events: vec![key(egui::Key::F9, egui::Modifiers::NONE)],
            ..Default::default()
        };
        v.take_keys(&mut other);
        assert!(v.remote_focus);
        assert!(other.events.is_empty());
        assert_eq!(v.captured.as_ref().map(Vec::len), Some(1));
    }

    #[test]
    fn zoom_e_formati_tengono_i_bordi() {
        assert_eq!(passo_zoom(100, true), 125);
        assert_eq!(passo_zoom(125, true), 150);
        assert_eq!(passo_zoom(150, true), 200);
        assert_eq!(passo_zoom(200, true), 200);
        assert_eq!(passo_zoom(200, false), 150);
        assert_eq!(passo_zoom(100, false), 100);
        let view = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1024.0, 768.0));
        let portrait = contain_rect(view, egui::vec2(1080.0, 1920.0));
        assert!((portrait.height() - 768.0).abs() < 0.01);
        assert!(portrait.width() < 1024.0);
        assert!(punto_immagine(portrait.left_top(), portrait).is_some());
        assert!(punto_immagine(portrait.right_bottom(), portrait).is_some());
        let wide = contain_rect(view, egui::vec2(2560.0, 1080.0));
        assert!((wide.width() - 1024.0).abs() < 0.01);
        assert!(wide.height() < 768.0);
        assert!(punto_immagine(egui::pos2(10.0, 10.0), wide).is_none());
        let zoomed = egui::vec2(1280.0, 720.0) * 1.25;
        assert_eq!(zoomed, egui::vec2(1600.0, 900.0));
        let image = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), zoomed);
        let mid = punto_immagine(image.center(), image).expect("centro");
        assert!((mid[0] - 0.5).abs() < 0.001);
        assert!(!frame_pronto(1280, 720, Some((1024, 768))));
        assert!(frame_pronto(1024, 768, Some((1024, 768))));
        let left = ters_industry_screen::MonitorInfo {
            id: 0,
            name: "Screen 1".into(),
            width: 1280,
            height: 720,
            x: 0,
            y: 0,
            primary: true,
        };
        let gone = schermo_dopo_distacco(1, std::slice::from_ref(&left)).expect("rimasto");
        assert_eq!(gone.id, 0);
        assert_eq!(etichetta_schermo(&left), "Screen 1 · 1280×720");
    }

    #[test]
    fn adatta_mostra_tutti_i_bordi() {
        let view = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1024.0, 768.0));
        let image = contain_rect(view, egui::vec2(1920.0, 1080.0));
        assert!((image.width() - 1024.0).abs() < 0.01);
        assert!((image.height() - 576.0).abs() < 0.01);
        assert!((image.top() - 96.0).abs() < 0.01);
        assert!((view.bottom() - image.bottom() - 96.0).abs() < 0.01);
        let corners = [
            image.left_top(),
            image.right_top(),
            image.left_bottom(),
            image.right_bottom(),
            image.center(),
        ];
        let expect = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0], [0.5, 0.5]];
        for (p, e) in corners.iter().zip(expect) {
            let got = punto_immagine(*p, image).expect("angolo");
            assert!((got[0] - e[0]).abs() < 0.001);
            assert!((got[1] - e[1]).abs() < 0.001);
        }
        assert!(punto_immagine(egui::pos2(512.0, 20.0), image).is_none());
        assert!(punto_immagine(egui::pos2(512.0, 740.0), image).is_none());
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
    fn la_colonna_chat_lascia_spazio_allo_schermo() {
        assert_eq!(ChatWindow::dock_width(1440.0), CHAT_DOCK);
        assert!(ChatWindow::dock_width(500.0) <= 280.0);
        assert!(ChatWindow::dock_width(500.0) >= 280.0);
    }

    #[test]
    fn il_tratto_resta_sull_immagine() {
        let image = egui::Rect::from_min_size(egui::pos2(10.0, 20.0), egui::vec2(100.0, 50.0));
        let [x, y] = Viewer::mark_at(egui::pos2(60.0, 45.0), image);
        assert!((x - 0.5).abs() < 0.001);
        assert!((y - 0.5).abs() < 0.001);
        let [x0, y0] = Viewer::mark_at(egui::pos2(0.0, 0.0), image);
        assert_eq!([x0, y0], [0.0, 0.0]);
        let step = Mark::Step {
            color: 0,
            at: [0.5, 0.5],
            n: 1,
        };
        assert!(Viewer::hit_mark(&step, [0.5, 0.5]));
        assert!(!Viewer::hit_mark(&step, [0.1, 0.1]));
    }

    #[test]
    fn tutti_i_tecnici_comandano_insieme() {
        let mut s = Shared {
            me: [2; 16],
            ..Default::default()
        };
        assert!(!may_command(&s, Profile::VIEW_ONLY));
        let party = || ters_industry_proto::PartyView {
            room: [0; 16],
            machine: "MAC-1".into(),
            responsible: None,
            participants: vec![ters_industry_proto::Participant {
                name: "Anna".into(),
                org: String::new(),
                session_id: [0; 16],
            }],
        };
        s.party = Some(party());
        assert!(!may_command(&s, Profile::VIEW_ONLY));
        assert!(may_command(&s, Profile::FULL));
        s.me = [0; 16];
        s.party = Some(party());
        assert!(!may_command(&s, Profile::VIEW_ONLY));
        assert!(may_command(&s, Profile::FULL));
    }

    #[test]
    fn registrazione_parte_solo_dopo_rec_e_si_ferma_se_manca() {
        let (mut v, mut rx) = viewer();
        v.toggle_record();
        assert!(v.recording.is_none(), "nessun fotogramma prima di REC");
        let mut chiesto = false;
        while let Ok(m) = rx.try_recv() {
            if let Outgoing::Ctrl(b) = m
                && ters_industry_screen::ScreenCtrl::from_bytes(&b)
                    == Some(ters_industry_screen::ScreenCtrl::Record(true))
            {
                chiesto = true;
            }
        }
        assert!(chiesto);
        v.poll_record();
        assert!(v.recording.is_none());
        if let Ok(mut s) = v.shared.lock() {
            s.record_acks = 1;
        }
        v.poll_record();
        assert!(v.recording.as_ref().is_some_and(|r| !r.is_empty()));
        // Conferma persa: la registrazione si ferma. L'orologio è quello simulato
        // nella funzione di scadenza; qui si arretra l'ultima conferma.
        v.record_ack =
            Some(Instant::now() - Duration::from_millis(ters_industry_screen::RECORD_LOST_MS + 1));
        v.poll_record();
        assert!(v.recording.is_none());
        let mut spento = false;
        while let Ok(m) = rx.try_recv() {
            if let Outgoing::Ctrl(b) = m
                && ters_industry_screen::ScreenCtrl::from_bytes(&b)
                    == Some(ters_industry_screen::ScreenCtrl::Record(false))
            {
                spento = true;
            }
        }
        assert!(spento, "REC sparisce solo a registrazione finita");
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

    #[test]
    fn sas_parte_solo_con_consenso_completo() {
        let (mut v, mut rx) = viewer();
        v.chiedi_sas();
        let mut visto = false;
        while let Ok(m) = rx.try_recv() {
            if let Outgoing::Ctrl(b) = m
                && ters_industry_screen::ScreenCtrl::from_bytes(&b)
                    == Some(ters_industry_screen::ScreenCtrl::Sas)
            {
                visto = true;
            }
        }
        assert!(visto);
        v.info.complete = false;
        v.chiedi_sas();
        while let Ok(m) = rx.try_recv() {
            if let Outgoing::Ctrl(b) = m {
                assert_ne!(
                    ters_industry_screen::ScreenCtrl::from_bytes(&b),
                    Some(ters_industry_screen::ScreenCtrl::Sas)
                );
            }
        }
    }
}
