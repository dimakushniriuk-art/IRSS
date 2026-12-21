//! Finestra completa del programma del tecnico: un solo schermo per
//! collegarsi (chiave, codice, permessi, «COLLEGATI»), attesa dell'«Accetta»,
//! sessione e riepilogo, senza riga di comando.

use crate::codice::{self, CodeCheck};
use crate::config::Config;
use crate::cronologia::{self, Outcome};
use crate::rete::{self, Accepted, Net, Step, TechIdentity};
use crate::viewer::{EndChoice, SessionInfo, Shared, Viewer, clock};
use eframe::egui;
use egui::{Color32, RichText};
use irss_proto::Profile;
use irss_ui_common::{bold, theme};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Tempo del cliente per rispondere (come il centralino).
const ANSWER_TIME: Duration = Duration::from_secs(120);
/// Ogni quanto si misura il centralino fuori dalle sessioni.
const PING_EVERY: Duration = Duration::from_secs(30);

/// Messaggi dalle attività di rete alla finestra.
enum Msg {
    Step(Step),
    Requested(Result<Box<Accepted>, String>),
    Notes(Vec<String>, cronologia::Entry),
    Ping(Result<u64, String>),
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
    history: Vec<cronologia::Entry>,
    ping: Option<Result<u64, String>>,
    last_ping: Option<Instant>,
}

impl TechApp {
    /// Nuovo programma; `cfg` è il risultato della lettura della configurazione.
    pub fn new(
        rt: tokio::runtime::Handle,
        cfg: Result<Config, String>,
        ctx: egui::Context,
    ) -> Self {
        theme::apply(&ctx);
        let (tx, rx) = channel();
        let (cfg, net, phase) = match cfg.and_then(|c| Net::from_config(&c).map(|n| (c, n))) {
            Ok((c, n)) => (Some(c), Some(n), Self::key_phase(None)),
            Err(e) => (None, None, Phase::Setup(e)),
        };
        let history = cfg
            .as_ref()
            .map(|c| cronologia::recent(&c.files_dir(), 6))
            .unwrap_or_default();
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
            history,
            ping: None,
            last_ping: None,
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

    fn reload_history(&mut self) {
        if let Some(c) = &self.cfg {
            self.history = cronologia::recent(&c.files_dir(), 6);
        }
    }

    fn remember(&mut self, e: &cronologia::Entry) {
        if let Some(c) = &self.cfg {
            cronologia::append(&c.files_dir(), e);
        }
        self.reload_history();
    }

    /// Misura il centralino ogni 30 secondi fuori dalle sessioni.
    fn maybe_ping(&mut self) {
        if matches!(self.phase, Phase::Session(_) | Phase::Waiting { .. })
            || self.last_ping.is_some_and(|t| t.elapsed() < PING_EVERY)
        {
            return;
        }
        let Some(net) = self.net.clone() else {
            return;
        };
        self.last_ping = Some(Instant::now());
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        self.rt.spawn(async move {
            let r = tokio::time::timeout(Duration::from_secs(5), rete::ping(&net))
                .await
                .unwrap_or_else(|_| Err("nessuna risposta".into()));
            let _ = tx.send(Msg::Ping(r));
            ctx.request_repaint();
        });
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
                Msg::Notes(n, entry) => {
                    self.remember(&entry);
                    if let Phase::Session(v) = &mut self.phase {
                        v.notes = Some(n);
                    }
                }
                Msg::Ping(r) => self.ping = Some(r),
            }
        }
    }

    /// Fine della richiesta: sessione aperta oppure ritorno al codice.
    fn requested(&mut self, r: Result<Box<Accepted>, String>) {
        let Phase::Waiting {
            step,
            code,
            requested,
            machine,
            ..
        } = &self.phase
        else {
            return;
        };
        let (step, code, requested, machine) = (*step, code.clone(), *requested, machine.clone());
        let (acc, id, cfg) = match (r, self.identity.clone(), self.cfg.clone()) {
            (Ok(acc), Some(id), Some(cfg)) => (acc, id, cfg),
            (Err(e), _, _) => {
                // Dopo l'invio il codice è consumato: ne serve uno nuovo.
                let (msg, code) = if step >= 2 {
                    self.remember(&cronologia::Entry {
                        when: rete_now(),
                        customer: String::new(),
                        machine,
                        seconds: 0,
                        perms: String::new(),
                        result: e.trim_end_matches('.').to_string(),
                        outcome: Outcome::Failed,
                    });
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
            language: acc.language.clone(),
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
        let started = rete_now();
        let t0 = Instant::now();
        self.rt.spawn(async move {
            let (reason, outcome) = match task.await {
                Ok(r) => {
                    let o = match r {
                        irss_transport::CloseReason::LocalEnd
                        | irss_transport::CloseReason::PeerClosed(_) => Outcome::Ok,
                        _ => Outcome::Warning,
                    };
                    (r.to_string(), o)
                }
                Err(e) => (format!("errore interno: {e}"), Outcome::Warning),
            };
            let seconds = t0.elapsed().as_secs();
            let notes =
                rete::finish_log(audit.as_deref(), &rec, &id, &client, &files_dir, &reason).await;
            client.shutdown().await;
            let entry = cronologia::Entry {
                when: started,
                customer: info.customer,
                machine: info.machine,
                seconds,
                perms: short_perms(&info.granted),
                result: reason,
                outcome,
            };
            let _ = tx.send(Msg::Notes(notes, entry));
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

    fn header(&self, ui: &mut egui::Ui) {
        egui::Panel::top("intestazione")
            .frame(
                egui::Frame::new()
                    .fill(theme::BG)
                    .inner_margin(egui::Margin::symmetric(24, 14))
                    .stroke(egui::Stroke::new(1.0, theme::LINE)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(30.0, 30.0), egui::Sense::hover());
                    ui.painter()
                        .rect_filled(rect, egui::CornerRadius::same(8), theme::ACCENT);
                    let c = rect.center();
                    let s = egui::Stroke::new(2.4, theme::ON_ACCENT);
                    let pts = [
                        c + egui::vec2(-9.0, 0.0),
                        c + egui::vec2(-3.0, 0.0),
                        c + egui::vec2(-1.0, -6.0),
                        c + egui::vec2(2.0, 6.0),
                        c + egui::vec2(4.0, 0.0),
                        c + egui::vec2(9.0, 0.0),
                    ];
                    ui.painter().add(egui::Shape::line(pts.to_vec(), s));
                    ui.label(bold("IRSS", 20.0));
                    ui.label(RichText::new("Tecnico").color(theme::MUTED));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let (text, fill, color) = match (&self.identity, &self.phase) {
                            (Some(_), _) => ("Chiave IRSS sbloccata", theme::OK_SOFT, theme::OK),
                            (None, Phase::Key { found, .. }) if !found.is_empty() => (
                                "Chiave inserita: scrivi il PIN",
                                theme::ACCENT_SOFT,
                                theme::ACCENT,
                            ),
                            _ => ("Nessuna chiave", theme::PANEL, theme::MUTED),
                        };
                        egui::Frame::new()
                            .fill(fill)
                            .corner_radius(egui::CornerRadius::same(16))
                            .inner_margin(egui::Margin::symmetric(12, 6))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    theme::dot(ui, color, 4.0);
                                    ui.label(RichText::new(text).small());
                                });
                            });
                    });
                });
            });
    }

    fn left(&self, ui: &mut egui::Ui) {
        egui::Panel::left("identita")
            .resizable(false)
            .exact_size(290.0)
            .frame(
                egui::Frame::new()
                    .fill(theme::BG)
                    .inner_margin(egui::Margin::same(22))
                    .stroke(egui::Stroke::new(1.0, theme::LINE)),
            )
            .show(ui, |ui| {
                let Some(id) = &self.identity else {
                    ui.label(theme::kicker("Tecnico", theme::MUTED));
                    ui.label(RichText::new("Nessuna chiave sbloccata.").color(theme::MUTED));
                    ui.add_space(8.0);
                    self.server_line(ui);
                    return;
                };
                ui.horizontal(|ui| {
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(46.0, 46.0), egui::Sense::hover());
                    ui.painter().circle_filled(
                        rect.center(),
                        23.0,
                        Color32::from_rgb(0x23, 0x28, 0x30),
                    );
                    let initials: String = id
                        .body
                        .subject
                        .split_whitespace()
                        .filter_map(|w| w.chars().next())
                        .take(2)
                        .collect();
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        initials,
                        egui::FontId::new(
                            17.0,
                            egui::FontFamily::Name(irss_ui_common::BOLD.into()),
                        ),
                        theme::TEXT,
                    );
                    ui.vertical(|ui| {
                        ui.label(bold(id.body.subject.clone(), 16.0));
                        ui.label(
                            RichText::new(&id.body.organization)
                                .small()
                                .color(theme::MUTED),
                        );
                    });
                });
                ui.add_space(10.0);
                let days = id.days_left();
                let (t, c) = if days < 14 {
                    (format!("{days} giorni: chiedi il rinnovo"), theme::ACCENT)
                } else {
                    (format!("valido, {days} giorni"), theme::OK)
                };
                row(ui, "Certificato", &t, c);
                self.server_line(ui);
                let models = self
                    .cfg
                    .as_ref()
                    .and_then(|c| c.modelli.clone())
                    .or_else(|| {
                        std::env::current_exe()
                            .ok()
                            .and_then(|e| e.parent().map(|d| d.join("modelli-traduzione")))
                    })
                    .is_some_and(|d| d.is_dir());
                if models {
                    row(ui, "Traduzione", "sul tuo PC", theme::OK);
                } else {
                    row(ui, "Traduzione", "modelli non installati", theme::MUTED);
                }
                ui.add_space(8.0);
                ui.separator();
                ui.add_space(4.0);
                ui.label(theme::kicker("Clienti abilitati", theme::MUTED));
                for c in &id.body.customers {
                    theme::card(theme::PANEL, theme::PANEL)
                        .inner_margin(egui::Margin::symmetric(10, 7))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(c);
                        });
                }
                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    ui.label(
                        RichText::new("Togli la chiave e IRSS si blocca: serve di nuovo il PIN.")
                            .small()
                            .color(theme::MUTED),
                    );
                });
            });
    }

    fn server_line(&self, ui: &mut egui::Ui) {
        match &self.ping {
            None => row(ui, "Centralino", "verifica...", theme::MUTED),
            Some(Ok(ms)) => row(
                ui,
                "Centralino",
                &format!("raggiungibile, {ms} ms"),
                theme::OK,
            ),
            Some(Err(_)) => row(ui, "Centralino", "non raggiungibile", theme::DANGER_TEXT),
        }
    }

    fn right(&self, ui: &mut egui::Ui) {
        egui::Panel::right("cronologia")
            .resizable(false)
            .exact_size(340.0)
            .frame(
                egui::Frame::new()
                    .fill(theme::BG)
                    .inner_margin(egui::Margin::same(22))
                    .stroke(egui::Stroke::new(1.0, theme::LINE)),
            )
            .show(ui, |ui| {
                ui.label(theme::kicker("Ultime sessioni", theme::MUTED));
                if self.history.is_empty() {
                    ui.label(
                        RichText::new("Ancora nessuna sessione su questo PC.").color(theme::MUTED),
                    );
                }
                let now = rete_now();
                for e in &self.history {
                    theme::card(theme::PANEL, theme::PANEL).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            let who = if e.customer.is_empty() {
                                &e.machine
                            } else {
                                &e.customer
                            };
                            ui.label(bold(who.clone(), 14.0));
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        RichText::new(cronologia::ago(e.when, now))
                                            .small()
                                            .color(theme::MUTED),
                                    );
                                },
                            );
                        });
                        if e.seconds > 0 {
                            ui.label(
                                RichText::new(format!(
                                    "{} · {} · {}",
                                    e.machine,
                                    clock(Duration::from_secs(e.seconds)),
                                    e.perms
                                ))
                                .small()
                                .color(theme::MUTED),
                            );
                        }
                        ui.horizontal(|ui| {
                            let c = match e.outcome {
                                Outcome::Ok => theme::OK,
                                Outcome::Warning => theme::ACCENT,
                                Outcome::Failed => theme::DANGER,
                            };
                            theme::dot(ui, c, 3.5);
                            ui.label(RichText::new(&e.result).small());
                        });
                    });
                }
                ui.add_space(4.0);
                ui.label(
                    RichText::new(
                        "Solo cronologia: per ricollegarti serve sempre un codice nuovo del cliente.",
                    )
                    .small()
                    .color(theme::MUTED),
                );
            });
    }

    fn draw_setup(ui: &mut egui::Ui, error: &str) {
        ui.label(theme::kicker("Configurazione", theme::ACCENT));
        ui.label(bold("Programma non configurato", 34.0));
        ui.add_space(8.0);
        ui.label(RichText::new(error).color(theme::DANGER_TEXT));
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
        ui.label(theme::kicker("Accesso", theme::ACCENT));
        ui.label(bold(
            if found.is_empty() {
                "Inserisci la tua chiave IRSS."
            } else {
                "Scrivi il PIN della chiave."
            },
            44.0,
        ));
        ui.add_space(6.0);
        if let Some(e) = error {
            ui.label(RichText::new(e.as_str()).color(theme::DANGER_TEXT));
        }
        if found.is_empty() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(
                    RichText::new("La chiave viene riconosciuta da sola appena la inserisci.")
                        .color(theme::MUTED),
                );
            });
            return;
        }
        if found.len() == 1 {
            ui.label(
                RichText::new(format!("Chiave trovata in {}", found[0].display()))
                    .color(theme::MUTED),
            );
        } else {
            egui::ComboBox::from_label("Chiave")
                .selected_text(found[*chosen].display().to_string())
                .show_ui(ui, |ui| {
                    for (i, f) in found.iter().enumerate() {
                        ui.selectable_value(chosen, i, f.display().to_string());
                    }
                });
        }
        ui.add_space(10.0);
        let mut go = false;
        ui.horizontal(|ui| {
            let r = ui.add(
                egui::TextEdit::singleline(pin)
                    .password(true)
                    .hint_text("PIN")
                    .font(egui::FontId::new(22.0, egui::FontFamily::Monospace))
                    .desired_width(220.0)
                    .min_size(egui::vec2(0.0, 48.0)),
            );
            if !r.has_focus() && pin.is_empty() {
                r.request_focus();
            }
            go = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            go |= ui
                .add_enabled(
                    !pin.is_empty(),
                    theme::primary("SBLOCCA", 17.0).min_size(egui::vec2(160.0, 48.0)),
                )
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

    fn draw_ready(&mut self, ui: &mut egui::Ui) {
        let Phase::Ready {
            code,
            control,
            files,
            error,
        } = &mut self.phase
        else {
            return;
        };
        ui.label(theme::kicker("Nuova assistenza", theme::ACCENT));
        ui.label(bold("Incolla il codice del cliente.", 44.0));
        ui.label(
            RichText::new("Anche copiato da una e-mail: righe e «>» vengono tolti da soli.")
                .color(theme::MUTED),
        );
        ui.add_space(6.0);
        if let Some(e) = error {
            ui.label(RichText::new(e.as_str()).color(theme::DANGER_TEXT));
        }
        let check = codice::check(code, rete_now());
        let ok = matches!(check, CodeCheck::Readable { .. });
        // Invio con un codice leggibile = «COLLEGATI» (non va a capo nel campo).
        let enter = ok && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
        let border = match &check {
            CodeCheck::Empty => theme::LINE,
            CodeCheck::Invalid => theme::DANGER,
            CodeCheck::Readable { remaining, .. } if *remaining > 0 => theme::OK,
            CodeCheck::Readable { .. } => theme::ACCENT,
        };
        egui::Frame::new()
            .fill(theme::BG_DEEP)
            .stroke(egui::Stroke::new(2.0, border))
            .corner_radius(egui::CornerRadius::same(14))
            .inner_margin(egui::Margin::same(14))
            .show(ui, |ui| {
                let r = ui.add(
                    egui::TextEdit::multiline(code)
                        .font(egui::FontId::new(15.0, egui::FontFamily::Monospace))
                        .frame(egui::Frame::NONE)
                        .desired_rows(3)
                        .desired_width(f32::INFINITY)
                        .hint_text("IRSS1-..."),
                );
                if code.is_empty() && !r.has_focus() {
                    r.request_focus();
                }
            });
        match &check {
            CodeCheck::Empty => {}
            CodeCheck::Invalid => {
                ui.label(
                    RichText::new(
                        "Non è un codice IRSS completo: ricopialo per intero (inizia con IRSS1-).",
                    )
                    .color(theme::DANGER_TEXT),
                );
            }
            CodeCheck::Readable { machine, remaining } if *remaining > 0 => {
                ui.horizontal(|ui| {
                    theme::dot(ui, theme::OK, 4.5);
                    ui.label(RichText::new("Codice per la macchina").color(theme::OK));
                    ui.label(bold(machine.clone(), 14.5));
                    ui.label(
                        RichText::new(format!(
                            "· scade tra {}",
                            clock(Duration::from_secs(remaining.unsigned_abs()))
                        ))
                        .color(theme::MUTED),
                    );
                });
            }
            CodeCheck::Readable { machine, .. } => {
                ui.label(
                    RichText::new(format!(
                        "Il codice per {machine} sembra scaduto (orologio di questo PC): se il centralino lo rifiuta, chiedi al cliente un codice nuovo."
                    ))
                    .color(theme::ACCENT),
                );
            }
        }
        ui.add_space(10.0);
        ui.label(theme::kicker("Cosa chiedi", theme::MUTED));
        ui.columns(3, |cols| {
            tile(
                &mut cols[0],
                "Vedere",
                "sempre",
                &mut true,
                false,
                theme::OK,
            );
            tile(
                &mut cols[1],
                "Comandare",
                "mouse e tastiera",
                control,
                true,
                theme::ACCENT,
            );
            tile(
                &mut cols[2],
                "File",
                "solo se serve",
                files,
                true,
                theme::INFO,
            );
        });
        ui.add_space(10.0);
        let send = ui
            .add_enabled(
                ok,
                theme::primary("COLLEGATI", 22.0).min_size(egui::vec2(ui.available_width(), 60.0)),
            )
            .clicked()
            || enter;
        ui.vertical_centered(|ui| {
            ui.label(
                RichText::new(
                    "Invio = Collegati · il cliente vede il tuo nome verificato e i permessi, e decide lui.",
                )
                .small()
                .color(theme::MUTED),
            );
        });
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
        let step = *step;
        let left = sent_at.map_or(ANSWER_TIME, |t| ANSWER_TIME.saturating_sub(t.elapsed()));
        ui.vertical_centered(|ui| {
            ui.add_space(10.0);
            ui.label(theme::kicker("Collegamento in corso", theme::ACCENT));
            ui.label(bold(
                match step {
                    0 => "Login al centralino...",
                    1 => "Il centralino verifica il codice...",
                    2 => "Aspetto l'«Accetta» del cliente",
                    _ => "Apro il canale cifrato...",
                },
                36.0,
            ));
            let m = if machine.is_empty() {
                "La macchina"
            } else {
                machine.as_str()
            };
            ui.label(
                RichText::new(format!("{m} · chiedi: {}", requested.describe()))
                    .color(theme::MUTED),
            );
            ui.add_space(18.0);
            // Anello del tempo rimasto al cliente.
            let (rect, _) = ui.allocate_exact_size(egui::vec2(200.0, 200.0), egui::Sense::hover());
            let p = ui.painter();
            let c = rect.center();
            p.circle_stroke(c, 88.0, egui::Stroke::new(11.0, theme::PANEL));
            let frac = left.as_secs_f32() / ANSWER_TIME.as_secs_f32();
            let n = 90;
            let pts: Vec<egui::Pos2> = (0..=n)
                .map(|i| {
                    let a = -std::f32::consts::FRAC_PI_2
                        + std::f32::consts::TAU * frac * i as f32 / n as f32;
                    c + 88.0 * egui::vec2(a.cos(), a.sin())
                })
                .collect();
            p.add(egui::Shape::line(
                pts,
                egui::Stroke::new(11.0, theme::ACCENT),
            ));
            p.text(
                c - egui::vec2(0.0, 8.0),
                egui::Align2::CENTER_CENTER,
                clock(left),
                egui::FontId::new(46.0, egui::FontFamily::Name(irss_ui_common::BOLD.into())),
                theme::TEXT,
            );
            p.text(
                c + egui::vec2(0.0, 28.0),
                egui::Align2::CENTER_CENTER,
                "poi scade",
                egui::FontId::proportional(13.0),
                theme::MUTED,
            );
            ui.add_space(18.0);
        });
        // Tu → centralino → macchina.
        let last = if machine.is_empty() {
            "Macchina"
        } else {
            machine.as_str()
        };
        let nodes = [
            ("Tu", "Login con la tua chiave"),
            ("Centralino", "Codice: firma, revoca, uso unico"),
            (last, "Il cliente decide"),
        ];
        ui.columns(3, |cols| {
            for (i, (title, sub)) in nodes.iter().enumerate() {
                let i8 = i as u8;
                let (fill, stroke) = if step > i8 && !(i == 2 && step == 2) {
                    (theme::PANEL, theme::OK)
                } else if step == i8 || (i == 2 && step >= 2) {
                    (theme::ACCENT_SOFT, theme::ACCENT)
                } else {
                    (theme::PANEL, theme::LINE)
                };
                theme::card(fill, stroke).show(&mut cols[i], |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        theme::dot(ui, stroke, 5.0);
                        ui.label(bold(*title, 15.0));
                    });
                    ui.label(RichText::new(*sub).small().color(theme::MUTED));
                });
            }
        });
        ui.add_space(16.0);
        ui.vertical_centered(|ui| {
            let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
            if step < 3
                && (ui
                    .add(egui::Button::new("Annulla  (Esc)").min_size(egui::vec2(160.0, 44.0)))
                    .clicked()
                    || esc)
            {
                cancel.store(true, Ordering::Relaxed);
            }
            ui.label(
                RichText::new("Appena il cliente accetta si apre lo schermo, senza altri clic.")
                    .small()
                    .color(theme::MUTED),
            );
        });
        self.ctx.request_repaint_after(Duration::from_millis(250));
    }
}

/// Riga «etichetta ... valore» nel pannello di sinistra.
fn row(ui: &mut egui::Ui, label: &str, value: &str, color: Color32) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).small().color(theme::MUTED));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(value).small().color(color));
        });
    });
}

/// Riquadro di un permesso con interruttore.
fn tile(ui: &mut egui::Ui, title: &str, sub: &str, on: &mut bool, editable: bool, color: Color32) {
    let lit = *on && editable;
    let (fill, stroke) = if lit {
        (theme::ACCENT_SOFT, color)
    } else {
        (theme::PANEL, theme::LINE)
    };
    let resp = egui::Frame::new()
        .fill(fill)
        .stroke(egui::Stroke::new(if lit { 2.0 } else { 1.0 }, stroke))
        .corner_radius(egui::CornerRadius::same(12))
        .inner_margin(egui::Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(bold(title, 15.0));
                    ui.label(RichText::new(sub).small().color(theme::MUTED));
                });
                if editable {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let (r, _) =
                            ui.allocate_exact_size(egui::vec2(38.0, 22.0), egui::Sense::hover());
                        let p = ui.painter();
                        p.rect_filled(
                            r,
                            egui::CornerRadius::same(11),
                            if *on { color } else { theme::LINE },
                        );
                        let x = if *on {
                            r.right() - 11.0
                        } else {
                            r.left() + 11.0
                        };
                        p.circle_filled(
                            egui::pos2(x, r.center().y),
                            8.0,
                            if *on { theme::ON_ACCENT } else { theme::MUTED },
                        );
                    });
                }
            });
        })
        .response;
    if editable {
        let resp = resp
            .interact(egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if resp.clicked() {
            *on = !*on;
        }
    }
}

/// Permessi in breve per la cronologia.
fn short_perms(p: &Profile) -> String {
    match (p.control, p.files) {
        (true, true) => "comando, file".into(),
        (true, false) => "comando".into(),
        (false, true) => "vista, file".into(),
        (false, false) => "solo vista".into(),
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
        self.maybe_ping();
        if let Phase::Session(v) = &mut self.phase {
            match v.draw(ui) {
                Some(EndChoice::New) => {
                    self.ctx
                        .send_viewport_cmd(egui::ViewportCommand::Title("IRSS - Tecnico".into()));
                    self.last_ping = None;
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
        self.header(ui);
        egui::Panel::bottom("sviluppo")
            .frame(
                egui::Frame::new()
                    .fill(theme::BG)
                    .inner_margin(egui::Margin::symmetric(24, 4)),
            )
            .show(ui, |ui| {
                ui.label(
                    RichText::new(
                        "Versione di sviluppo: chiave del tecnico simulata su chiavetta USB.",
                    )
                    .small()
                    .color(theme::ACCENT),
                );
            });
        let wide = ui.available_width() >= 1180.0;
        if wide && !matches!(self.phase, Phase::Setup(_)) {
            self.left(ui);
            self.right(ui);
        }
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(theme::BG)
                    .inner_margin(egui::Margin::symmetric(48, 40)),
            )
            .show(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    let width = ui.available_width().min(760.0);
                    ui.horizontal(|ui| {
                        ui.add_space(((ui.available_width() - width) / 2.0).max(0.0));
                        ui.vertical(|ui| {
                            ui.set_width(width);
                            match &self.phase {
                                Phase::Setup(e) => Self::draw_setup(ui, &e.clone()),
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
