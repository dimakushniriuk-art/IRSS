//! Finestra completa del programma del tecnico: chiave e PIN, codice del
//! cliente, attesa dell'«Accetta», sessione e riepilogo, senza riga di comando.

use crate::codice::{self, CodeCheck};
use crate::config::Config;
use crate::rete::{self, Accepted, Net, Step, TechIdentity};
use crate::viewer::{EndChoice, SessionInfo, Shared, Viewer, clock};
use eframe::egui;
use irss_proto::Profile;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const GREEN: egui::Color32 = egui::Color32::from_rgb(0, 140, 60);
const RED: egui::Color32 = egui::Color32::from_rgb(180, 30, 30);
const ORANGE: egui::Color32 = egui::Color32::from_rgb(210, 110, 0);
/// Tempo del cliente per rispondere (come il centralino).
const ANSWER_TIME: Duration = Duration::from_secs(120);

/// Messaggi dalle attività di rete alla finestra.
enum Msg {
    Step(Step),
    Requested(Result<Box<Accepted>, String>),
    Notes(Vec<String>),
}

/// Schermata attuale.
enum Phase {
    /// Configurazione mancante o errata.
    Setup(String),
    /// Inserire la chiave e il PIN.
    Key {
        found: Vec<PathBuf>,
        chosen: usize,
        pin: String,
        error: Option<String>,
    },
    /// Chiave aperta: incollare il codice del cliente.
    Ready {
        code: String,
        control: bool,
        files: bool,
        error: Option<String>,
    },
    /// Richiesta in corso.
    Waiting {
        machine: String,
        step: u8,
        sent_at: Option<Instant>,
        cancel: Arc<AtomicBool>,
        code: String,
        requested: Profile,
    },
    /// Sessione (anche chiusa, finché il tecnico non sceglie).
    Session(Box<Viewer>),
}

/// Il programma.
pub struct TechApp {
    rt: tokio::runtime::Handle,
    cfg: Option<Config>,
    net: Option<Net>,
    phase: Phase,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    ctx: egui::Context,
    identity: Option<Arc<TechIdentity>>,
    last_check: Instant,
    /// Ultimi permessi scelti (restano per la richiesta seguente).
    want: (bool, bool),
}

impl TechApp {
    /// Nuovo programma; `cfg` è il risultato della lettura della configurazione.
    pub fn new(
        rt: tokio::runtime::Handle,
        cfg: Result<Config, String>,
        ctx: egui::Context,
    ) -> Self {
        let (tx, rx) = channel();
        let (cfg, net, phase) = match cfg.and_then(|c| Net::from_config(&c).map(|n| (c, n))) {
            Ok((c, n)) => (Some(c), Some(n), Self::key_phase(None)),
            Err(e) => (None, None, Phase::Setup(e)),
        };
        let mut app = TechApp {
            rt,
            cfg,
            net,
            phase,
            tx,
            rx,
            ctx,
            identity: None,
            last_check: Instant::now() - Duration::from_secs(10),
            want: (true, false),
        };
        app.scan_keys();
        app
    }

    fn key_phase(error: Option<String>) -> Phase {
        Phase::Key {
            found: Vec::new(),
            chosen: 0,
            pin: String::new(),
            error,
        }
    }

    fn ready_phase(&self, error: Option<String>, code: String) -> Phase {
        Phase::Ready {
            code,
            control: self.want.0,
            files: self.want.1,
            error,
        }
    }

    /// Cerca la chiave (ogni secondo) e controlla che sia ancora inserita.
    fn scan_keys(&mut self) {
        if self.last_check.elapsed() < Duration::from_secs(1) {
            return;
        }
        self.last_check = Instant::now();
        if let Some(id) = &self.identity
            && !id.present()
            && matches!(self.phase, Phase::Ready { .. })
        {
            self.identity = None;
            self.phase = Self::key_phase(Some(
                "La chiave è stata tolta: inseriscila di nuovo per continuare.".into(),
            ));
        }
        if let Phase::Key { found, chosen, .. } = &mut self.phase {
            let roots = match self.cfg.as_ref().and_then(|c| c.chiave.clone()) {
                Some(p) => vec![p],
                None => rete::candidate_roots(),
            };
            *found = rete::find_tech_keys(&roots);
            if *chosen >= found.len() {
                *chosen = 0;
            }
        }
    }

    fn poll(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Step(s) => {
                    if let Phase::Waiting {
                        machine,
                        step,
                        sent_at,
                        ..
                    } = &mut self.phase
                    {
                        match s {
                            Step::LoggedIn(_) => *step = 1,
                            Step::Sent(m) => {
                                *machine = m;
                                *step = 2;
                                *sent_at = Some(Instant::now());
                            }
                            Step::Accepted(_) => *step = 3,
                        }
                    }
                }
                Msg::Requested(r) => self.requested(r),
                Msg::Notes(n) => {
                    if let Phase::Session(v) = &mut self.phase {
                        v.notes = Some(n);
                    }
                }
            }
        }
    }

    /// Fine della richiesta: sessione aperta oppure ritorno al codice.
    fn requested(&mut self, r: Result<Box<Accepted>, String>) {
        let Phase::Waiting {
            step,
            code,
            requested,
            ..
        } = &self.phase
        else {
            return;
        };
        let (step, code, requested) = (*step, code.clone(), *requested);
        let (acc, id, cfg) = match (r, self.identity.clone(), self.cfg.clone()) {
            (Ok(acc), Some(id), Some(cfg)) => (acc, id, cfg),
            (Err(e), _, _) => {
                // Dopo l'invio il codice è consumato: ne serve uno nuovo.
                let (msg, code) = if step >= 2 {
                    (
                        format!("{e} Chiedi al cliente un codice nuovo."),
                        String::new(),
                    )
                } else {
                    (e, code)
                };
                self.phase = self.ready_phase(Some(msg), code);
                return;
            }
            _ => return,
        };
        let acc = *acc;
        let info = SessionInfo {
            machine: acc.channel.peer.subject.clone(),
            customer: acc.channel.peer.organization.clone(),
            granted: acc.granted,
            requested,
        };
        let files_dir = cfg.files_dir();
        let rec = irss_ui_common::Recorder::new(acc.session_id, "tecnico", &acc.me, &acc.machine);
        rec.event(&format!(
            "sessione aperta con {}: {}",
            acc.machine,
            acc.granted.describe()
        ));
        let link_cfg = rete::link_config(
            &cfg.lingua,
            cfg.modelli.clone(),
            &acc.granted,
            files_dir.clone(),
        );
        let mut sh = Shared::default();
        sh.ctx = Some(self.ctx.clone());
        let shared = Arc::new(Mutex::new(sh));
        let Accepted {
            channel, client, ..
        } = acc;
        let running = rete::start_session(&self.rt, channel, link_cfg, &rec, shared);
        let mut viewer = Viewer::new(running.shared, running.out, info.clone(), running.link);
        viewer.offer_new = true;
        self.ctx
            .send_viewport_cmd(egui::ViewportCommand::Title(format!(
                "IRSS - {} · {}",
                info.customer, info.machine
            )));
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        let task = running.task;
        let audit = cfg.chiave_registri.clone();
        self.rt.spawn(async move {
            let reason = task
                .await
                .map(|r| r.to_string())
                .unwrap_or_else(|e| format!("errore interno: {e}"));
            let notes =
                rete::finish_log(audit.as_deref(), &rec, &id, &client, &files_dir, &reason).await;
            client.shutdown().await;
            let _ = tx.send(Msg::Notes(notes));
            ctx.request_repaint();
        });
        self.phase = Phase::Session(Box::new(viewer));
    }

    /// Invia la richiesta di sessione.
    fn send_request(&mut self, code: String, control: bool, files: bool) {
        let (Some(id), Some(net), Some(cfg)) =
            (self.identity.clone(), self.net.as_mut(), self.cfg.as_ref())
        else {
            return;
        };
        net.reload_crl(&cfg.revoche);
        let net = net.clone();
        self.want = (control, files);
        let profile = Profile {
            view: true,
            control,
            files,
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let machine = match codice::check(&code, rete_now()) {
            CodeCheck::Readable { machine, .. } => machine,
            _ => String::new(),
        };
        self.phase = Phase::Waiting {
            machine,
            step: 0,
            sent_at: None,
            cancel: cancel.clone(),
            code: code.clone(),
            requested: profile,
        };
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        let normalized = codice::normalize(&code);
        self.rt.spawn(async move {
            let step = {
                let tx = tx.clone();
                let ctx = ctx.clone();
                move |s: Step| {
                    let _ = tx.send(Msg::Step(s));
                    ctx.request_repaint();
                }
            };
            let r = rete::request(&net, &id, &normalized, profile, &cancel, &step).await;
            let _ = tx.send(Msg::Requested(r.map(Box::new)));
            ctx.request_repaint();
        });
    }

    fn draw_setup(ui: &mut egui::Ui, error: &str) {
        ui.heading("Programma non configurato");
        ui.add_space(8.0);
        ui.label(egui::RichText::new(error).color(RED));
        ui.add_space(8.0);
        ui.label(format!(
            "Il file {} accanto al programma deve indicare il centralino e i file di fiducia IRSS. Esempio:",
            crate::config::FILE_NAME
        ));
        ui.code(
            "server = 203.0.113.10:4433\ncert-server = server.der\nradice = radice.anchor\nrevoche = revoche.crl\nchiave-registri = registri.pub\nlingua = it",
        );
    }

    fn draw_key(&mut self, ui: &mut egui::Ui) {
        let Phase::Key {
            found,
            chosen,
            pin,
            error,
        } = &mut self.phase
        else {
            return;
        };
        ui.heading("Accesso del tecnico");
        ui.add_space(8.0);
        if let Some(e) = error {
            ui.label(egui::RichText::new(e.as_str()).color(RED));
            ui.add_space(4.0);
        }
        if found.is_empty() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Inserisci la tua chiave IRSS: viene riconosciuta da sola.");
            });
            return;
        }
        if found.len() == 1 {
            ui.label(format!("Chiave trovata in {}", found[0].display()));
        } else {
            egui::ComboBox::from_label("Chiave")
                .selected_text(found[*chosen].display().to_string())
                .show_ui(ui, |ui| {
                    for (i, f) in found.iter().enumerate() {
                        ui.selectable_value(chosen, i, f.display().to_string());
                    }
                });
        }
        ui.add_space(6.0);
        let mut go = false;
        ui.horizontal(|ui| {
            ui.label("PIN della chiave");
            let r = ui.add(
                egui::TextEdit::singleline(pin)
                    .password(true)
                    .desired_width(140.0),
            );
            if !r.has_focus() && pin.is_empty() {
                r.request_focus();
            }
            go = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            go |= ui
                .add_enabled(!pin.is_empty(), egui::Button::new("Accedi"))
                .clicked();
        });
        if !go || pin.is_empty() {
            return;
        }
        let root = found[*chosen].clone();
        let pin_text = std::mem::take(pin);
        let Some(net) = &self.net else { return };
        match rete::open_key(&root, &pin_text, net) {
            Ok(id) => {
                self.identity = Some(Arc::new(id));
                self.phase = self.ready_phase(None, String::new());
            }
            Err(e) => *error = Some(format!("Accesso non riuscito: {e}.")),
        }
    }

    fn draw_identity(&mut self, ui: &mut egui::Ui) -> bool {
        let Some(id) = &self.identity else {
            return false;
        };
        let mut leave = false;
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(&id.body.subject).strong());
                ui.label(format!("· {}", id.body.organization));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    leave = ui.button("Esci dalla chiave").clicked();
                });
            });
            ui.label(format!(
                "Clienti abilitati: {}",
                if id.body.customers.is_empty() {
                    "nessuno".to_string()
                } else {
                    id.body.customers.join(", ")
                }
            ));
            let days = id.days_left();
            let t = format!("Certificato valido ancora {days} giorni");
            ui.label(if days < 14 {
                egui::RichText::new(format!("{t}: chiedi il rinnovo.")).color(ORANGE)
            } else {
                egui::RichText::new(t).weak()
            });
        });
        leave
    }

    fn draw_ready(&mut self, ui: &mut egui::Ui) {
        if self.draw_identity(ui) {
            self.identity = None;
            self.phase = Self::key_phase(None);
            return;
        }
        let Phase::Ready {
            code,
            control,
            files,
            error,
        } = &mut self.phase
        else {
            return;
        };
        ui.add_space(12.0);
        ui.heading("Nuova assistenza");
        ui.add_space(4.0);
        if let Some(e) = error {
            ui.label(egui::RichText::new(e.as_str()).color(RED));
            ui.add_space(4.0);
        }
        ui.label("Incolla il codice ricevuto dal cliente (Ctrl+V):");
        let r = ui.add(
            egui::TextEdit::multiline(code)
                .font(egui::TextStyle::Monospace)
                .desired_rows(4)
                .desired_width(f32::INFINITY)
                .hint_text("IRSS1-..."),
        );
        if code.is_empty() && !r.has_focus() {
            r.request_focus();
        }
        let check = codice::check(code, rete_now());
        let ok = matches!(check, CodeCheck::Readable { .. });
        match &check {
            CodeCheck::Empty => {}
            CodeCheck::Invalid => {
                ui.label(
                    egui::RichText::new(
                        "Non è un codice IRSS completo: ricopialo per intero (inizia con IRSS1-).",
                    )
                    .color(RED),
                );
            }
            CodeCheck::Readable { machine, remaining } if *remaining > 0 => {
                ui.label(
                    egui::RichText::new(format!(
                        "Codice per la macchina {machine} · scade tra {}",
                        clock(Duration::from_secs(remaining.unsigned_abs()))
                    ))
                    .color(GREEN),
                );
            }
            CodeCheck::Readable { machine, .. } => {
                ui.label(
                    egui::RichText::new(format!(
                        "Il codice per {machine} sembra scaduto (secondo l'orologio di questo PC): se il centralino lo rifiuta, chiedi al cliente un codice nuovo."
                    ))
                    .color(ORANGE),
                );
            }
        }
        ui.add_space(10.0);
        ui.label("Cosa chiedi al cliente:");
        ui.add_enabled(false, egui::Checkbox::new(&mut true, "Vedere lo schermo"));
        ui.checkbox(control, "Usare mouse e tastiera");
        ui.checkbox(files, "Scambiare file");
        ui.label(
            egui::RichText::new(
                "Chiedi solo quello che serve. Il cliente può concedere meno, mai di più.",
            )
            .weak(),
        );
        ui.add_space(10.0);
        let send = ui
            .add_enabled(
                ok,
                egui::Button::new(
                    egui::RichText::new("Invia richiesta")
                        .strong()
                        .color(egui::Color32::WHITE),
                )
                .fill(ui.visuals().selection.bg_fill)
                .min_size(egui::vec2(160.0, 32.0)),
            )
            .clicked();
        if send {
            let (code, control, files) = (code.clone(), *control, *files);
            self.send_request(code, control, files);
        }
    }

    fn draw_waiting(&mut self, ui: &mut egui::Ui) {
        let Phase::Waiting {
            machine,
            step,
            sent_at,
            cancel,
            requested,
            ..
        } = &self.phase
        else {
            return;
        };
        ui.heading("Richiesta in corso");
        ui.add_space(4.0);
        if !machine.is_empty() {
            ui.label(format!(
                "Macchina {machine} · chiedi: {}",
                requested.describe()
            ));
        }
        ui.add_space(8.0);
        let left = sent_at.map(|t| ANSWER_TIME.saturating_sub(t.elapsed()));
        let wait = match left {
            Some(l) => format!(
                "Il cliente deve premere «Accetta» sulla macchina ({} rimasti)",
                clock(l)
            ),
            None => "Il cliente deve premere «Accetta» sulla macchina".into(),
        };
        let steps = [
            "Login al centralino con la tua chiave".to_string(),
            "Verifica del codice (firma, certificato, revoca, uso unico)".into(),
            wait,
            "Canale cifrato e verifica della macchina".into(),
        ];
        for (i, s) in steps.iter().enumerate() {
            ui.horizontal(|ui| {
                let i = i as u8;
                if i < *step {
                    ui.label(egui::RichText::new("●").color(GREEN));
                    ui.label(s);
                } else if i == *step {
                    ui.spinner();
                    ui.label(egui::RichText::new(s).strong());
                } else {
                    ui.label(egui::RichText::new("●").weak());
                    ui.label(egui::RichText::new(s).weak());
                }
            });
        }
        ui.add_space(12.0);
        if *step < 3 && ui.button("Annulla").clicked() {
            cancel.store(true, Ordering::Relaxed);
        }
        if *step == 2 {
            ui.label(
                egui::RichText::new(
                    "Il cliente vede la tua richiesta con il tuo nome verificato e i permessi chiesti.",
                )
                .weak(),
            );
        }
        self.ctx.request_repaint_after(Duration::from_millis(500));
    }
}

/// Ora attuale (secondi Unix).
fn rete_now() -> u64 {
    irss_transport::client_api::server_now(0)
}

impl eframe::App for TechApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.poll();
        self.scan_keys();
        if let Phase::Session(v) = &mut self.phase {
            match v.draw(ui) {
                Some(EndChoice::New) => {
                    self.ctx
                        .send_viewport_cmd(egui::ViewportCommand::Title("IRSS - Tecnico".into()));
                    self.phase = if self.identity.as_ref().is_some_and(|i| i.present()) {
                        self.ready_phase(None, String::new())
                    } else {
                        self.identity = None;
                        Self::key_phase(None)
                    };
                }
                Some(EndChoice::Exit) => {
                    self.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                None => {}
            }
            return;
        }
        if let Phase::Waiting { cancel, .. } = &self.phase
            && ui.ctx().input(|i| i.viewport().close_requested())
        {
            cancel.store(true, Ordering::Relaxed);
        }
        egui::Panel::bottom("sviluppo").show(ui, |ui| {
            ui.label(
                egui::RichText::new(
                    "Versione di sviluppo: chiave del tecnico simulata su chiavetta USB.",
                )
                .small()
                .color(ORANGE),
            );
        });
        egui::CentralPanel::default_margins().show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(16.0);
                    ui.label(egui::RichText::new("IRSS").size(28.0).strong());
                    ui.label(
                        egui::RichText::new("Industrial Remote Support System · Tecnico").weak(),
                    );
                    ui.add_space(16.0);
                });
                let width = ui.available_width().min(560.0);
                let margin = ((ui.available_width() - width) / 2.0).max(0.0);
                ui.horizontal(|ui| {
                    ui.add_space(margin);
                    ui.vertical(|ui| {
                        ui.set_width(width);
                        match &self.phase {
                            Phase::Setup(e) => Self::draw_setup(ui, e),
                            Phase::Key { .. } => self.draw_key(ui),
                            Phase::Ready { .. } => self.draw_ready(ui),
                            Phase::Waiting { .. } => self.draw_waiting(ui),
                            Phase::Session(_) => {}
                        }
                    });
                });
            });
        });
        ui.ctx().request_repaint_after(Duration::from_secs(1));
    }
}
