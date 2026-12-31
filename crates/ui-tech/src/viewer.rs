//! Sessione nella finestra del tecnico: barra (cliente verificato, durata,
//! permessi, rete, «Termina»), schermo del cliente, mouse e tastiera, chat.

use crate::rapporto::ReportForm;
use crate::stato::Comando;
use eframe::egui;
use ters_industry_input::{Button, InputEvent, KeyCode, NamedKey};
use ters_industry_proto::Profile;
use ters_industry_screen::Decoder;
use ters_industry_transport::Outgoing;
use ters_industry_ui_common::forma::{self, Libera, Posto, icone};
use ters_industry_ui_common::lingua::{self, t};

use crate::cellulare::{PhoneLink, PhonePanel};
use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ters_industry_ui_common::{
    CLIENTE, ChatAction, ChatLink, ChatLog, ChatWindow, Line, Parte, Persona, Role, Tono,
    save_pasted_image, theme,
};
use tokio::sync::mpsc;

pub(crate) mod barra;
mod disegno;
mod immagine;
mod registra;
mod riepilogo;
pub use barra::{SceltaBarra, Scheda};
use disegno::Disegno;

/// Che cosa sta in primo piano.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Vista {
    /// Solo il PC del cliente.
    Pc,
    /// PC grande e telefono in una finestra libera.
    Insieme,
    /// Telefono grande e PC in piccolo.
    Telefono,
}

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
    /// Lo schermo è mostrato a meno di metà della sua grandezza.
    ridotta: bool,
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
    recording: Option<registra::Registra>,
    /// Il file della registrazione è stato scritto.
    record_saved: bool,
    /// Ultimo fotogramma preso per la registrazione.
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
    /// Scorciatoia locale che rilascia il controllo.
    release_shortcut: (bool, bool, bool, egui::Key),
    /// Segni sullo schermo.
    disegno: Disegno,
    /// Barre visibili.
    barra: bool,
    /// Il tecnico ha scelto di guardare soltanto.
    guarda: bool,
    vista: Vista,
    /// Vista da riaprire con la linguetta del telefono.
    vista_prima: Vista,
    /// Il PC piccolo è nascosto sul bordo.
    pc_via: bool,
    /// Chat di fianco al PC invece che libera.
    lato: bool,
    /// Finestre libere tutte a destra.
    a_destra: bool,
    f_chat: Libera,
    f_tel: Libera,
    f_pc: Libera,
    /// Dialogo «Che cosa stai per muovere?».
    chiede_movimento: Option<Parte>,
    chiede_riavvio: bool,
    fatto_scelto: Option<usize>,
    /// Avviso breve in basso.
    nota: Option<(String, Instant)>,
    /// Messaggi da mandare al cliente a fine disegno.
    da_mandare: Vec<ChatAction>,
    /// Scelta fatta nella barra, per il programma.
    pub scelta: Option<SceltaBarra>,
    /// Quando è arrivata la prima immagine, per l'entrata.
    prima_immagine: Option<Instant>,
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
        chat.open = true;
        if let Ok(mut s) = shared.lock() {
            s.log.fatto("Support started", Tono::Neutro);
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
            ridotta: false,
            fill: false,
            zoom: 100,
            await_size: None,
            confirm_end: false,
            show_summary: true,
            save_dir: std::env::temp_dir().join("TERS-Industry-ricevuti"),
            recording: None,
            record_saved: false,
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
            release_shortcut: (true, true, false, egui::Key::F9),
            disegno: Disegno::default(),
            barra: true,
            guarda: false,
            vista: Vista::Pc,
            vista_prima: Vista::Insieme,
            pc_via: false,
            lato: false,
            a_destra: false,
            f_chat: Libera::default(),
            f_tel: Libera::default(),
            f_pc: Libera::default(),
            chiede_movimento: None,
            chiede_riavvio: false,
            fatto_scelto: None,
            nota: None,
            da_mandare: Vec::new(),
            scelta: None,
            prima_immagine: None,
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
        may_command(self.info.granted)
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

    /// Pulsante «Telefono»: apre la finestra e fa comparire il QR al cliente.
    /// Un secondo clic la nasconde anche se il telefono non è collegato.
    fn phone_button(&mut self) {
        self.take_back();
        if self.vista != Vista::Pc {
            self.vista_prima = self.vista;
            self.vista = Vista::Pc;
            return;
        }
        self.vista = Vista::Insieme;
        self.pc_via = false;
        let a = self.phone.start();
        self.phone_out.extend(a);
    }

    fn avvisa(&mut self, testo: &str) {
        self.nota = Some((testo.to_owned(), Instant::now()));
    }

    fn stato_sessione(&self) -> ters_industry_screen::SessionWant {
        self.shared.lock().ok().map_or_else(
            || ters_industry_screen::SessionWant::start(self.info.granted.files),
            |s| s.session,
        )
    }

    fn scegli_schermo(&mut self, m: &ters_industry_screen::MonitorInfo) {
        if let Ok(mut s) = self.shared.lock() {
            s.monitor = m.id;
        }
        self.await_size = Some((m.width, m.height));
        self.note(&format!("screen selected: {}", etichetta_schermo(m)));
        let _ = self.out.try_send(Outgoing::Ctrl(
            ters_industry_screen::ScreenCtrl::Select(m.id).to_bytes(),
        ));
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
        let Some(mut rec) = registra::Registra::nuova() else {
            if let Ok(mut s) = self.shared.lock() {
                s.push_chat("Recording not started.".into());
            }
            return;
        };
        if let Ok(s) = self.shared.lock()
            && let Some(f) = s.decoder.frame().cloned()
        {
            let versione = s.version;
            drop(s);
            rec.aggiungi(f, versione);
        }
        self.recording = Some(rec);
        if let Ok(mut s) = self.shared.lock() {
            s.push_chat("Recording started.".into());
            s.log.fatto("Recording started", Tono::Rosso);
        }
        self.note("recording started");
    }

    fn capture_record_frame(&mut self, ctx: &egui::Context) {
        let Some(rec) = self.recording.as_mut() else {
            return;
        };
        let Ok(s) = self.shared.lock() else { return };
        let versione = s.version;
        if rec.attesa(versione).is_zero()
            && let Some(f) = s.decoder.frame().cloned()
        {
            drop(s);
            rec.aggiungi(f, versione);
        }
        // Un minimo evita di girare a vuoto se il thread è indietro.
        ctx.request_repaint_after(rec.attesa(versione).max(Duration::from_millis(30)));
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
        self.record_ack = None;
        if let Ok(mut s) = self.shared.lock() {
            s.log.fatto("Recording stopped", Tono::Rosso);
        }
        let _ = self.out.try_send(Outgoing::Ctrl(
            ters_industry_screen::ScreenCtrl::Record(false).to_bytes(),
        ));
        let _ = std::fs::create_dir_all(&self.save_dir);
        let path = self.save_dir.join(format!(
            "ters-industry-registrazione-{}.webm",
            Self::stamp()
        ));
        let ultima = self
            .shared
            .lock()
            .ok()
            .and_then(|s| s.decoder.frame().cloned());
        match rec.chiudi(ultima).and_then(|b| {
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

/// Chi può comandare: tutti i tecnici insieme, se il cliente ha concesso
/// mouse e tastiera.
fn may_command(granted: Profile) -> bool {
    granted.control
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
        let may = may_command(self.info.granted);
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

    /// Prepara la schermata per le immagini dei documenti.
    #[cfg(debug_assertions)]
    pub(crate) fn vetrina(&mut self, fase: &str) {
        match fase {
            "lato" => self.lato = true,
            "destra" => self.a_destra = true,
            "nascoste" => {
                self.barra = false;
                self.chat.open = false;
            }
            "telefono" => self.vista = Vista::Insieme,
            "solotelefono" => {
                self.vista = Vista::Telefono;
                self.chat.open = false;
            }
            "movimento" => self.chiede_movimento = Some(Parte::Asse),
            "fine" => self.confirm_end = true,
            "file" => self.chat.apri_file(),
            "disegni" => {
                use ters_industry_ui_common::{Forma, Segno};
                self.chat.open = false;
                self.disegno.acceso = true;
                let s = |forma, colore, a: [u16; 2], b: [u16; 2], t: &str| Segno {
                    forma,
                    colore,
                    punti: if t.is_empty() { vec![a, b] } else { vec![a] },
                    testo: t.into(),
                };
                self.disegno.segni = vec![
                    s(Forma::Archi, 0, [46700, 39800], [57800, 43300], ""),
                    s(Forma::Numero, 2, [50200, 53600], [0, 0], "1"),
                    s(Forma::Freccia, 1, [30000, 9000], [36800, 15000], ""),
                    s(Forma::Testo, 4, [20000, 5500], [0, 0], "Qui"),
                ];
            }
            _ => {}
        }
        self.disegno.mostra_schermo(&self.shared);
    }

    /// Persone con cui scrivere, dal punto di vista di questo tecnico.
    fn persone(&self) -> Vec<Persona> {
        let mut v = vec![Persona {
            id: CLIENTE,
            nome: self.info.machine.clone(),
            ruolo: self.info.customer.clone(),
            si_toglie: false,
            si_passa: false,
        }];
        if let Ok(s) = self.shared.lock()
            && let Some(p) = &s.party
        {
            let passa = ters_industry_ui_common::party::puo_passare(p, &s.me);
            v.extend(
                p.participants
                    .iter()
                    .filter(|x| x.session_id != s.me)
                    .map(|x| Persona {
                        id: x.session_id,
                        nome: p.label(&x.session_id),
                        ruolo: x.org.clone(),
                        si_toglie: false,
                        si_passa: passa,
                    }),
            );
        }
        v
    }

    /// Dove partono le finestre libere: agli angoli o tutte a destra.
    fn posti(&self, campo: egui::Rect) -> [egui::Rect; 3] {
        let (w, h) = (campo.width(), campo.height());
        let m = 12.0;
        let r = |x: f32, y: f32, w: f32, h: f32| {
            egui::Rect::from_min_size(campo.min + egui::vec2(x, y), egui::vec2(w, h))
        };
        let d = self.a_destra;
        let ch = (if d { 540.0_f32 } else { 440.0 }).min(h - 78.0).max(200.0);
        let cw = 336.0_f32.min(w - 24.0);
        let (tw, th) = (306.0_f32.min(w * 0.3), 330.0_f32.min(h - 24.0));
        let pw = 460.0_f32.min(w * 0.4);
        let ph = pw * 9.0 / 16.0 + forma::TESTATA;
        [
            r(if d { w - cw - m } else { m }, h - ch - 66.0, cw, ch),
            r(
                if d { m } else { w - tw - m },
                if d { h - th - m } else { m },
                tw,
                th,
            ),
            r(w - pw - m, h - ph - m, pw, ph),
        ]
    }

    /// Chat, telefono e PC in piccolo sopra il campo, e le linguette di ciò che
    /// è nascosto.
    fn finestre(
        &mut self,
        ctx: &egui::Context,
        campo: egui::Rect,
        active: bool,
    ) -> Vec<ChatAction> {
        let mut azioni = Vec::new();
        self.chat.lingua_finestra(lingua::attuale());
        let [q_chat, q_tel, q_pc] = self.posti(campo);
        let persone = self.persone();
        let alta = self
            .shared
            .lock()
            .ok()
            .and_then(|s| self.chat.alta_ridotta(&s.log))
            .map(|h| h + forma::TESTATA);
        let p_chat = Posto {
            id: "chat",
            titolo: t("Chat"),
            campo,
            base: q_chat,
            alta_ridotta: alta,
        };
        let p_tel = Posto {
            id: "telefono",
            titolo: t("Phone"),
            campo,
            base: q_tel,
            alta_ridotta: None,
        };
        let p_pc = Posto {
            id: "pc",
            titolo: t("Customer's PC"),
            campo,
            base: q_pc,
            alta_ridotta: None,
        };
        if self.vista == Vista::Telefono && !self.pc_via {
            let tex = self.tex.as_ref().map(|t| (t.id(), t.resolution_vec2()));
            let mut torna = false;
            let e = self.f_pc.show(
                ctx,
                &p_pc,
                |_| {},
                |ui| {
                    let r = ui.max_rect();
                    ui.painter().rect_filled(r, 0.0, theme::bg());
                    if let Some((id, m)) = tex {
                        ui.painter().image(
                            id,
                            contain_rect(r, m),
                            egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
                            egui::Color32::WHITE,
                        );
                    }
                    let resp = ui.interact(r, ui.scope_id().with("torna"), egui::Sense::click());
                    ters_industry_ui_common::art::accessibile(ui, &resp, t("Back to the large PC"));
                    torna = resp.on_hover_text(t("Back to the large PC")).clicked();
                },
            );
            self.pc_via = e.nascondi;
            if torna {
                self.vista = Vista::Insieme;
            }
        }
        if self.vista == Vista::Insieme {
            let mut esito = crate::cellulare::EsitoTel::default();
            let (phone, f) = (&mut self.phone, &mut self.f_tel);
            let phone = std::cell::RefCell::new(phone);
            let ridotta = f.ridotta;
            let mut e2 = crate::cellulare::EsitoTel::default();
            let e = f.show(
                ctx,
                &p_tel,
                |ui| phone.borrow_mut().comandi(ui, false, &mut esito),
                |ui| {
                    if !ridotta {
                        phone.borrow_mut().corpo(ui, &mut e2);
                    }
                },
            );
            esito.azioni.append(&mut e2.azioni);
            if e.nascondi {
                self.vista_prima = Vista::Insieme;
                self.vista = Vista::Pc;
            }
            self.dopo_telefono(esito, &mut azioni);
        }
        if self.chat.open && !self.lato {
            let ridotta = self.f_chat.ridotta;
            let shared = self.shared.clone();
            let chat = &mut self.chat;
            let e = self.f_chat.show(
                ctx,
                &p_chat,
                |_| {},
                |ui| {
                    if let Ok(mut s) = shared.lock() {
                        azioni.extend(chat.contenuto(ui, &mut s.log, active, &persone, ridotta));
                    }
                },
            );
            if e.nascondi {
                self.chat.open = false;
            }
        }
        // Linguette, dall'alto in basso su ogni bordo, senza coprirsi.
        let unread = self
            .shared
            .lock()
            .map(|s| self.chat.unread(&s.log))
            .unwrap_or(0);
        let mut via = Vec::new();
        if !self.chat.open {
            let s = !self.lato && self.f_chat.a_sinistra(&p_chat);
            via.push((
                s,
                self.f_chat.riquadro(&p_chat).top(),
                icone::CHAT,
                t("Chat"),
                unread,
                0,
            ));
        }
        if self.vista == Vista::Pc && (self.phone.connected() || self.phone.pending()) {
            let s = self.f_tel.a_sinistra(&p_tel);
            via.push((
                s,
                self.f_tel.riquadro(&p_tel).top(),
                icone::TELEFONO,
                t("Phone"),
                0,
                1,
            ));
        }
        if self.vista == Vista::Telefono && self.pc_via {
            let s = self.f_pc.a_sinistra(&p_pc);
            via.push((
                s,
                self.f_pc.riquadro(&p_pc).top(),
                icone::SCHERMO,
                "PC",
                0,
                2,
            ));
        }
        via.sort_by(|a, b| a.1.total_cmp(&b.1));
        let mut usato = [campo.top(); 2];
        for (sinistra, y, icona, nome, nuovi, chi) in via {
            let mut premuta = false;
            let i = usize::from(!sinistra);
            egui::Area::new(egui::Id::unique(("linguetta", nome)))
                .order(egui::Order::Middle)
                .fixed_pos(egui::pos2(0.0, 0.0))
                .constrain(false)
                .show(ctx, |ui| {
                    let h = forma::alta_linguetta(ui, nome, nuovi);
                    let y = y.min(campo.bottom() - h - 60.0).max(usato[i]);
                    usato[i] = y + h + 10.0;
                    let x = if sinistra {
                        campo.left()
                    } else {
                        campo.right() - 34.0
                    };
                    let r = egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(34.0, h));
                    premuta = forma::linguetta(ui, r, sinistra, icona, nome, nuovi).clicked();
                });
            if premuta {
                match chi {
                    0 => self.chat.open = true,
                    1 => self.vista = self.vista_prima,
                    _ => self.pc_via = false,
                }
            }
        }
        if let Some(id) = self.chat.passa.take()
            && let Ok(mut s) = self.shared.lock()
        {
            s.party_click = Some(ters_industry_ui_common::party::PartyClick::Handover(id));
            s.repaint();
        }
        azioni
    }

    fn dopo_telefono(&mut self, e: crate::cellulare::EsitoTel, azioni: &mut Vec<ChatAction>) {
        azioni.extend(e.azioni);
        if e.ingrandisci {
            self.vista = if self.vista == Vista::Telefono {
                Vista::Insieme
            } else {
                Vista::Telefono
            };
            self.pc_via = false;
            self.disegno.acceso = false;
            self.take_back();
        }
        if let Some(img) = e.foto {
            if self.info.granted.files
                && self.link.files_ui().allowed
                && let Some(p) = save_pasted_image(&img)
            {
                azioni.push(ChatAction::File(p));
                self.avvisa(t("Photo sent in the chat"));
                if let Ok(mut s) = self.shared.lock() {
                    s.log.fatto("Photo from the phone", Tono::Dato);
                }
            } else {
                self.avvisa(t("Photo not sent: file transfer is off"));
            }
        }
    }

    /// Disegna la sessione. A sessione chiusa restituisce la scelta del tecnico.
    pub fn draw(&mut self, ui: &mut egui::Ui, schede: &[Scheda]) -> Option<EndChoice> {
        let ctx = ui.ctx().clone();
        // Prima dello stato condiviso: i due lucchetti si prendono sempre in quest'ordine.
        let movimento = self.link.movimento_in_attesa();
        let shared_arc = self.shared.clone();
        let Ok(mut shared) = shared_arc.lock() else {
            return None;
        };
        if shared.version != self.seen {
            self.seen = shared.version;
            let pronto = shared
                .decoder
                .frame()
                .is_some_and(|f| frame_pronto(f.width, f.height, self.await_size));
            if pronto {
                self.await_size = None;
                immagine::aggiorna(&ctx, &mut self.tex, &mut shared.decoder, self.ridotta);
            }
            drop(shared);
            let Ok(next) = shared_arc.lock() else {
                return None;
            };
            shared = next;
        }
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
        // Ctrl+Maiusc+B resta sul PC del tecnico: nasconde o mostra le barre.
        if active
            && ctx.input_mut(|i| {
                i.consume_key(egui::Modifiers::CTRL | egui::Modifiers::SHIFT, egui::Key::B)
            })
        {
            self.barra = !self.barra;
        }
        let elapsed = self.closed_after.unwrap_or_else(|| self.started.elapsed());
        let g = self.info.granted;
        // Mouse e tastiera: solo se il cliente li ha concessi e abilitati.
        // Il lucchetto è già tenuto: un secondo `lock` sulla stessa Mutex blocca la finestra.
        let abilitato = self.await_size.is_none() && Comando::ammesso(&shared, g);
        // Un movimento in attesa ferma il comando qui e sul PC del cliente.
        let ctl = abilitato && !self.guarda && !movimento;
        if active {
            let a = self.phone.poll(&ctx, &shared.log);
            self.phone_out.extend(a);
            if std::mem::take(&mut self.phone.open) && self.vista == Vista::Pc {
                self.vista = Vista::Insieme;
            }
        } else {
            let _ = self.phone.stop();
            self.vista = Vista::Pc;
        }
        if !ctl {
            self.take_back();
        }
        self.control_on = abilitato;

        if let Some(reason) = &closed
            && self.show_summary
        {
            let (_, _, files_in, files_out) = shared.log.summary();
            drop(shared);
            self.finish_record();
            return self.summary(ui, reason, elapsed, files_in, files_out);
        }

        let unread = self.chat.unread(&shared.log);
        let video_on = shared.session.video;
        let me_name = shared.me_name.clone();
        drop(shared);
        self.chat.set_files(self.link.files_ui());
        self.barra(ui, active, elapsed, unread, schede);
        let mut actions = Vec::new();
        if self.lato && self.chat.open {
            self.chat.lingua_finestra(lingua::attuale());
            let persone = self.persone();
            let shared = self.shared.clone();
            egui::Panel::right("chat-di-fianco")
                .exact_size(336.0)
                .resizable(false)
                .frame(egui::Frame::new().fill(theme::panel()))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.set_height(forma::TESTATA);
                        ui.add_space(14.0);
                        ui.label(ters_industry_ui_common::bold(t("Chat"), 13.0));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.add_space(6.0);
                            if forma::icona(ui, icone::DESTRA, 26.0, false, t("Hide on the edge"))
                                .clicked()
                            {
                                self.chat.open = false;
                            }
                        });
                    });
                    if let Ok(mut s) = shared.lock() {
                        actions = self.chat.contenuto(ui, &mut s.log, active, &persone, false);
                    }
                });
        }
        let mut central = None;
        let mut campo = ctx.content_rect();
        let stato = self.colore_stato();
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::bg()))
            .show(ui, |ui| {
                campo = ui.max_rect();
                if self.vista == Vista::Telefono {
                    let mut e = crate::cellulare::EsitoTel::default();
                    ui.horizontal(|ui| {
                        ui.set_height(forma::TESTATA);
                        ui.add_space(14.0);
                        ui.label(ters_industry_ui_common::bold(t("Phone"), 13.0));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.add_space(6.0);
                            if forma::icona(ui, icone::DESTRA, 26.0, false, t("Hide on the edge"))
                                .clicked()
                            {
                                self.vista_prima = Vista::Telefono;
                                self.vista = Vista::Pc;
                            }
                            self.phone.comandi(ui, true, &mut e);
                        });
                    });
                    self.phone.corpo(ui, &mut e);
                    self.dopo_telefono(e, &mut actions);
                    return;
                }
                let screen_rect = campo.shrink2(egui::vec2(10.0, 5.0));
                let mut ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(screen_rect)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                ui.set_clip_rect(campo);
                let ui = &mut ui;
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
                            .size(16.0)
                            .color(theme::muted()),
                        )
                    });
                    return;
                };
                let entrata = self.prima_immagine.get_or_insert_with(Instant::now);
                let sense = egui::Sense::click_and_drag();
                let (resp, image_rect) = if self.real_size || self.zoom != 100 {
                    ui.set_clip_rect(screen_rect);
                    let source = if self.remote_focus {
                        egui::scroll_area::ScrollSource::SCROLL_BAR
                    } else {
                        egui::scroll_area::ScrollSource::ALL
                    };
                    // 100% è un punto del cliente su un punto di questo schermo,
                    // qualunque sia l'ingrandimento scelto in Windows.
                    let shown = immagine::vera(img, ctx.pixels_per_point())
                        * (f32::from(self.zoom) / 100.0);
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
                    let (rect, resp) = ui.allocate_exact_size(ui.available_size(), sense);
                    let image_rect = if self.fill {
                        cover_rect(rect, img)
                    } else {
                        contain_rect(rect, img)
                    };
                    let image_rect = immagine::aggancia(image_rect, img, ctx.pixels_per_point());
                    let k = entrata.elapsed().as_secs_f32() / 0.95;
                    if k < 1.0 && ters_industry_ui_common::aspetto::effetti() {
                        disegno::entra_in_prospettiva(ui.painter(), tex_id, image_rect, k);
                        ctx.request_repaint();
                    } else {
                        egui::Image::new((tex_id, img))
                            .corner_radius(egui::CornerRadius::same(12))
                            .paint_at(
                                &ui.new_child(egui::UiBuilder::new().max_rect(rect)),
                                image_rect,
                            );
                    }
                    (resp, image_rect)
                };
                let ridotta = immagine::ridotta(image_rect, img, ctx.pixels_per_point());
                if ridotta != self.ridotta
                    && let Ok(mut s) = shared_arc.lock()
                {
                    // Cambia il filtro: l'immagine si ricarica intera al prossimo giro.
                    self.ridotta = ridotta;
                    s.decoder.tutto_sporco();
                    self.seen = self.seen.wrapping_sub(1);
                    ctx.request_repaint();
                }
                let visible = image_rect.intersect(ui.clip_rect());
                let bordo = image_rect.intersect(screen_rect);
                if entrata.elapsed() > Duration::from_millis(900)
                    || !ters_industry_ui_common::aspetto::effetti()
                {
                    let p = ui.painter().with_clip_rect(campo);
                    forma::cornice(&p, bordo, stato);
                    let [r, g, b, _] = stato.to_array();
                    let k = forma::cambio(
                        &ctx,
                        egui::Id::unique("cornice"),
                        u64::from(r) << 16 | u64::from(g) << 8 | u64::from(b),
                        1.15,
                    );
                    forma::lampo(&p, bordo.expand(1.0), 12.0, stato, k);
                }
                self.disegno
                    .dipingi(&ui.painter().with_clip_rect(visible), image_rect);
                if self.disegno.acceso && active {
                    self.disegna(ui, &resp, image_rect, campo);
                }
                if active && !video_on {
                    ui.painter().rect_filled(
                        bordo,
                        egui::CornerRadius::same(12),
                        egui::Color32::from_black_alpha(160),
                    );
                    ui.painter().text(
                        bordo.center(),
                        egui::Align2::CENTER_CENTER,
                        t("Video paused · connection still open"),
                        forma::forte(18.0),
                        egui::Color32::WHITE,
                    );
                }
                if (resp.clicked() || resp.drag_started())
                    && ctl
                    && active
                    && !self.disegno.acceso
                    && resp
                        .interact_pointer_pos()
                        .is_some_and(|p| visible.contains(p))
                {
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
                        forma::medio(12.0),
                        theme::COMANDA,
                    );
                }
                central = Some((image_rect, visible, ui.layer_id()));
            });
        if active {
            self.poll_record();
            self.capture_record_frame(&ctx);
        } else {
            self.finish_record();
        }
        actions.extend(self.finestre(&ctx, campo, active));
        self.avvisi(&ctx, campo, active);
        self.barra_ridotta(&ctx, campo, elapsed);
        self.dialoghi(&ctx);
        if active {
            self.manda_segni();
        }
        actions.append(&mut self.da_mandare);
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
        let modal_open = self.confirm_end || self.chiede_movimento.is_some() || self.chiede_riavvio;
        if let Some((rect, visible, layer)) = central
            && ctl
            && active
            && !modal_open
            && !self.disegno.acceso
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

        if active {
            self.conferma_fine(&ctx);
        }
        ctx.request_repaint_after(Duration::from_millis(100));
        None
    }
}

impl Drop for Viewer {
    fn drop(&mut self) {
        self.finish_record();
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
    fn le_finestre_partono_dentro_il_campo() {
        let (mut v, _rx) = viewer();
        for (w, h) in [(1440.0, 812.0), (1024.0, 560.0), (520.0, 330.0)] {
            let campo = egui::Rect::from_min_size(egui::pos2(0.0, 52.0), egui::vec2(w, h));
            for destra in [false, true] {
                v.a_destra = destra;
                for q in v.posti(campo) {
                    let f = Libera::default();
                    let r = f.riquadro(&Posto {
                        id: "x",
                        titolo: "x",
                        campo,
                        base: q,
                        alta_ridotta: None,
                    });
                    assert!(campo.expand(0.1).contains_rect(r), "{w}x{h}: {r:?}");
                }
            }
        }
    }

    #[test]
    fn tutti_i_tecnici_comandano_insieme() {
        let mut s = Shared {
            me: [2; 16],
            ..Default::default()
        };
        assert!(!may_command(Profile::VIEW_ONLY));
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
        assert!(!may_command(Profile::VIEW_ONLY));
        assert!(may_command(Profile::FULL));
        s.me = [0; 16];
        s.party = Some(party());
        assert!(!may_command(Profile::VIEW_ONLY));
        assert!(may_command(Profile::FULL));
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
        assert!(v.recording.as_ref().is_some_and(|r| !r.attesa(0).is_zero()));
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
