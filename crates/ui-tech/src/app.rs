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
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ters_proto::Profile;
use ters_ui_common::art::{self, Icon};
use ters_ui_common::{bold, brand, theme};

/// Tempo del cliente per rispondere (come il centralino).
const ANSWER_TIME: Duration = Duration::from_secs(120);
/// Ogni quanto si misura il centralino fuori dalle sessioni.
const PING_EVERY: Duration = Duration::from_secs(30);

/// Messaggi dalle attività di rete alla finestra.
enum Msg {
    Step(Step),
    Requested(Result<Box<Accepted>, String>),
    Notes([u8; 16], Vec<String>),
    Ping(Result<u64, String>),
}

/// Una sessione aperta in una scheda.
struct LiveTab {
    machine: String,
    session: [u8; 16],
    viewer: Viewer,
}

impl LiveTab {
    fn label(&self) -> String {
        if self.viewer.is_open() {
            self.machine.clone()
        } else {
            format!("{} (closed)", self.machine)
        }
    }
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
    Session(Box<Viewer>, [u8; 16]),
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
    /// Sessioni aperte (più macchine in schede).
    tabs: Vec<LiveTab>,
    /// Tenuto da chi sta ancora ritirando una richiesta o salvando un registro.
    busy: Arc<()>,
    /// Uscita chiesta con altre sessioni aperte.
    confirm_exit: bool,
}

impl TechApp {
    /// Nuovo programma; `cfg` è il risultato della lettura della configurazione.
    pub fn new(
        rt: tokio::runtime::Handle,
        cfg: Result<Config, String>,
        ctx: egui::Context,
        busy: Arc<()>,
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
            tabs: Vec::new(),
            busy,
            confirm_exit: false,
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
        if matches!(self.phase, Phase::Session(..) | Phase::Waiting { .. })
            || !self.tabs.is_empty()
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
                .unwrap_or_else(|_| Err("no answer".into()));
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
                "The key was removed: insert it again to continue.".into(),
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
                Msg::Notes(session, n) => {
                    self.reload_history();
                    if let Phase::Session(v, id) = &mut self.phase
                        && *id == session
                    {
                        v.notes = Some(n);
                    } else if let Some(tab) = self.tabs.iter_mut().find(|t| t.session == session) {
                        tab.viewer.notes = Some(n);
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
                        format!("{e} Ask the customer for a new code."),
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
        let files_dir = ters_ui_common::session_files_dir(cfg.files_dir());
        let rec = ters_ui_common::Recorder::new(acc.session_id, "tecnico", &acc.me, &acc.machine);
        rec.event(&format!(
            "session opened with {}: {}",
            acc.machine,
            acc.granted.describe()
        ));
        let mut link_cfg = rete::link_config(
            &cfg.lingua,
            cfg.modelli.clone(),
            &acc.granted,
            files_dir.clone(),
        );
        // Rapporto PDF: Documenti\Assistenza\<Cliente> (o la cartella scelta).
        link_cfg.report = Some(ters_ui_common::report::ReportContext {
            dir: cfg
                .reports_dir()
                .join(ters_ui_common::report::safe_name(&info.customer)),
            lang: "it".into(),
            customer: info.customer.clone(),
            machine: info.machine.clone(),
            technician: acc.me.clone(),
            perms: ters_ui_common::report::perms_text(
                "it",
                acc.granted.view,
                acc.granted.control,
                acc.granted.files,
            ),
            started: rete_now().try_into().unwrap_or_default(),
        });
        let mut sh = Shared::default();
        if let Some(id) = &self.identity {
            sh.me = id.body.subject.clone();
        }
        sh.ctx = Some(self.ctx.clone());
        let shared = Arc::new(Mutex::new(sh));
        let Accepted {
            channel,
            client,
            session_id,
            token,
            offset,
            ..
        } = acc;
        let rejoin = self.net.clone().map(|net| rete::TechRejoin {
            client: client.clone(),
            token,
            session_id,
            net,
            id: id.clone(),
            machine: acc.machine.clone(),
            offset,
        });
        let client = Arc::new(client);
        let running = rete::start_session(&self.rt, channel, link_cfg, &rec, shared, rejoin);
        let mut viewer = Viewer::new(running.shared, running.out, info.clone(), running.link)
            .with_recorder(rec.clone())
            .with_save_dir(files_dir.clone())
            .with_phone(crate::cellulare::PhoneLink {
                rt: self.rt.clone(),
                client: client.clone(),
                session: session_id,
                token,
            });
        viewer.offer_new = true;
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        let task = running.task;
        let audit = cfg.chiave_registri.clone();
        let started = rete_now();
        let t0 = Instant::now();
        let copies = self.rt.spawn(rete::keep_log(
            rec.clone(),
            id.clone(),
            audit.clone(),
            files_dir.clone(),
        ));
        let busy = self.busy.clone();
        self.rt.spawn(async move {
            let (reason, outcome) = match task.await {
                Ok(r) => {
                    let o = match r {
                        ters_transport::CloseReason::LocalEnd
                        | ters_transport::CloseReason::PeerClosed(_) => Outcome::Ok,
                        _ => Outcome::Warning,
                    };
                    (r.to_string(), o)
                }
                Err(e) => (format!("internal error: {e}"), Outcome::Warning),
            };
            let seconds = t0.elapsed().as_secs();
            copies.abort();
            let _ = copies.await;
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
            // Qui e non nella finestra, che all'uscita è già chiusa.
            cronologia::append(&files_dir, &entry);
            drop(busy);
            let _ = tx.send(Msg::Notes(session_id, notes));
            ctx.request_repaint();
        });
        self.show_session(viewer, session_id);
    }

    /// Porta una sessione in primo piano, con il suo nome nel titolo.
    fn show_session(&mut self, viewer: Viewer, session: [u8; 16]) {
        self.ctx
            .send_viewport_cmd(egui::ViewportCommand::Title(viewer.title()));
        self.phase = Phase::Session(Box::new(viewer), session);
    }

    /// Sessioni aperte nelle schede non visibili.
    fn parked_open(&self) -> usize {
        self.tabs.iter().filter(|t| t.viewer.is_open()).count()
    }

    /// Chiudere la finestra con altre sessioni aperte: si chiede, e uscendo si
    /// terminano davvero invece di lasciarle appese dal cliente.
    fn exit_guard(&mut self, ctx: &egui::Context) {
        // La sessione visibile, se aperta, chiede già da sé.
        let visible_open = matches!(&self.phase, Phase::Session(v, _) if v.is_open());
        let open = self.parked_open();
        if ctx.input(|i| i.viewport().close_requested()) && open > 0 && !visible_open {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.confirm_exit = true;
        }
        if !self.confirm_exit {
            return;
        }
        let m = egui::Modal::new(egui::Id::unique("conferma-uscita"))
            .frame(theme::sheet(24, 26))
            .show(ctx, |ui| {
                ui.set_width(theme::modal_width(ctx, 420.0));
                ui.label(bold("Other sessions are still open", 19.0));
                for t in self.tabs.iter().filter(|t| t.viewer.is_open()) {
                    ui.label(&t.machine);
                }
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if ui.button("Go back").clicked() {
                        self.confirm_exit = false;
                    }
                    if ui.button("End them and exit").clicked() {
                        self.confirm_exit = false;
                        for t in &mut self.tabs {
                            t.viewer.end();
                        }
                        self.tabs.clear();
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });
            });
        if m.should_close() {
            self.confirm_exit = false;
        }
    }

    /// Mette da parte la sessione visibile e torna al codice, per aprirne un'altra.
    fn park_session(&mut self) {
        let ready = self.ready_phase(None, String::new());
        if let Phase::Session(mut v, session) = std::mem::replace(&mut self.phase, ready) {
            v.park();
            self.tabs.push(LiveTab {
                machine: v.machine_name(),
                session,
                viewer: *v,
            });
            self.ctx
                .send_viewport_cmd(egui::ViewportCommand::Title("TERS - Technician".into()));
        }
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
        let busy = self.busy.clone();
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
            drop(busy);
            let _ = tx.send(Msg::Requested(r.map(Box::new)));
            ctx.request_repaint();
        });
    }

    /// Colonna blu a sinistra: logo, schermata attuale, tecnico.
    fn rail(&self, ui: &mut egui::Ui) {
        egui::Panel::left("menu")
            .resizable(false)
            .exact_size(84.0)
            .frame(
                egui::Frame::new()
                    .fill(theme::surface())
                    .inner_margin(egui::Margin::symmetric(0, 22)),
            )
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    let (r, _) =
                        ui.allocate_exact_size(egui::vec2(48.0, 48.0), egui::Sense::hover());
                    let p = ui.painter();
                    ters_ui_common::brand::paint_icon(p, r);
                    ui.add_space(26.0);
                    let (r, _) =
                        ui.allocate_exact_size(egui::vec2(54.0, 54.0), egui::Sense::hover());
                    ui.painter()
                        .rect_filled(r, egui::CornerRadius::same(18), theme::accent_soft());
                    art::paint_icon(ui.painter(), r.shrink(15.0), Icon::Home, theme::text());
                    ui.add_space(10.0);
                    let key_on = self.identity.is_some();
                    let (r, resp) =
                        ui.allocate_exact_size(egui::vec2(54.0, 54.0), egui::Sense::hover());
                    art::paint_icon(
                        ui.painter(),
                        r.shrink(15.0),
                        Icon::Key,
                        if key_on {
                            theme::screen()
                        } else {
                            theme::muted()
                        },
                    );
                    resp.on_hover_text(if key_on {
                        "TERS key unlocked"
                    } else {
                        "Key not unlocked"
                    });
                });
                if let Some(id) = &self.identity {
                    ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
                        let (r, resp) =
                            ui.allocate_exact_size(egui::vec2(48.0, 48.0), egui::Sense::hover());
                        ui.painter()
                            .circle_filled(r.center(), 24.0, theme::accent_soft());
                        ui.painter().text(
                            r.center(),
                            egui::Align2::CENTER_CENTER,
                            initials(&id.body.subject),
                            egui::FontId::new(
                                16.0,
                                egui::FontFamily::Name(ters_ui_common::BOLD.into()),
                            ),
                            theme::text(),
                        );
                        resp.on_hover_text(format!(
                            "{}\n{}\nCustomers: {}\nRemove the key and TERS locks.",
                            id.body.subject,
                            id.body.organization,
                            id.body.customers.join(", ")
                        ));
                    });
                }
            });
    }

    /// Colonna a destra: certificato, centralino, ultime assistenze.
    fn right(&self, ui: &mut egui::Ui) {
        egui::Panel::right("cronologia")
            .resizable(false)
            .exact_size(330.0)
            .frame(
                egui::Frame::new()
                    .fill(theme::bg())
                    .inner_margin(egui::Margin {
                        left: 0,
                        right: 26,
                        top: 26,
                        bottom: 26,
                    }),
            )
            .show(ui, |ui| {
                theme::page(ui, |ui| {
                    ui.columns(2, |cols| {
                        // Certificato: anello dei giorni rimasti.
                        theme::sheet(22, 14).show(&mut cols[0], |ui| {
                            ui.set_width(ui.available_width());
                            ui.vertical_centered(|ui| {
                                let (r, _) = ui.allocate_exact_size(
                                    egui::vec2(64.0, 64.0),
                                    egui::Sense::hover(),
                                );
                                let p = ui.painter();
                                match &self.identity {
                                    Some(id) => {
                                        let days = id.days_left();
                                        let total =
                                            ((id.body.not_after.saturating_sub(id.body.not_before))
                                                / 86_400)
                                                .max(1)
                                                as f32;
                                        let c = if days < 14 {
                                            theme::accent()
                                        } else {
                                            theme::ok_bright()
                                        };
                                        art::ring(
                                            p,
                                            r.center(),
                                            26.0,
                                            7.0,
                                            days as f32 / total,
                                            c,
                                            theme::line(),
                                        );
                                        p.text(
                                            r.center(),
                                            egui::Align2::CENTER_CENTER,
                                            days.to_string(),
                                            egui::FontId::new(
                                                18.0,
                                                egui::FontFamily::Name(ters_ui_common::BOLD.into()),
                                            ),
                                            theme::text(),
                                        );
                                    }
                                    None => {
                                        art::ring(
                                            p,
                                            r.center(),
                                            26.0,
                                            7.0,
                                            0.0,
                                            theme::line(),
                                            theme::line(),
                                        );
                                        art::paint_icon(
                                            p,
                                            r.shrink(20.0),
                                            Icon::Key,
                                            theme::muted(),
                                        );
                                    }
                                }
                                ui.label(
                                    RichText::new(if self.identity.is_some() {
                                        "days of certificate"
                                    } else {
                                        "key to unlock"
                                    })
                                    .small()
                                    .color(theme::muted()),
                                );
                            });
                        });
                        // Centralino: tacche del segnale.
                        theme::sheet(22, 14).show(&mut cols[1], |ui| {
                            ui.set_width(ui.available_width());
                            ui.vertical_centered(|ui| {
                                let (r, _) = ui.allocate_exact_size(
                                    egui::vec2(64.0, 64.0),
                                    egui::Sense::hover(),
                                );
                                let (on, text, color) = match &self.ping {
                                    None => (0, "broker...".to_string(), theme::muted()),
                                    Some(Ok(ms)) => (
                                        if *ms < 80 {
                                            4
                                        } else if *ms < 200 {
                                            3
                                        } else {
                                            2
                                        },
                                        format!("broker · {ms} ms"),
                                        theme::muted(),
                                    ),
                                    Some(Err(_)) => {
                                        (0, "broker unreachable".into(), theme::danger_text())
                                    }
                                };
                                art::signal(
                                    ui.painter(),
                                    r.shrink(8.0),
                                    on,
                                    theme::ok_bright(),
                                    theme::line(),
                                );
                                ui.label(RichText::new(text).small().color(color));
                            });
                        });
                    });
                    ui.add_space(8.0);
                    theme::sheet(22, 16).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            art::icon(ui, Icon::Clock, 18.0, theme::text());
                            ui.label(bold("Recent sessions", 15.5));
                        });
                        ui.add_space(4.0);
                        if self.history.is_empty() {
                            ui.label(
                                RichText::new("No support sessions on this PC yet.")
                                    .color(theme::muted()),
                            );
                        }
                        let now = rete_now();
                        for e in &self.history {
                            egui::Frame::new()
                                .fill(theme::bg_deep())
                                .corner_radius(egui::CornerRadius::same(16))
                                .inner_margin(egui::Margin::same(10))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        let (tile, dot) = match e.outcome {
                                            Outcome::Ok => (theme::ok_soft(), theme::ok_bright()),
                                            Outcome::Warning => {
                                                (theme::accent_soft(), theme::accent())
                                            }
                                            Outcome::Failed => {
                                                (theme::accent_soft(), theme::danger())
                                            }
                                        };
                                        let (r, _) = ui.allocate_exact_size(
                                            egui::vec2(44.0, 44.0),
                                            egui::Sense::hover(),
                                        );
                                        ui.painter().rect_filled(
                                            r,
                                            egui::CornerRadius::same(14),
                                            tile,
                                        );
                                        art::machine(
                                            ui.painter(),
                                            r.center() + egui::vec2(0.0, 3.0),
                                            14.0,
                                            Color32::TRANSPARENT,
                                        );
                                        ui.vertical(|ui| {
                                            let who = if e.customer.is_empty() {
                                                &e.machine
                                            } else {
                                                &e.customer
                                            };
                                            ui.label(bold(who.clone(), 14.0));
                                            let detail = if e.seconds > 0 {
                                                format!(
                                                    "{} · {} · {}",
                                                    e.machine,
                                                    cronologia::ago(e.when, now),
                                                    clock(Duration::from_secs(e.seconds))
                                                )
                                            } else {
                                                format!(
                                                    "{} · {}",
                                                    cronologia::ago(e.when, now),
                                                    e.result
                                                )
                                            };
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(detail)
                                                        .small()
                                                        .color(theme::muted()),
                                                )
                                                .truncate(),
                                            );
                                        });
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                theme::dot(ui, dot, 5.0);
                                            },
                                        )
                                        .response
                                        .on_hover_text(&e.result);
                                    });
                                });
                        }
                        ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                            ui.label(
                                RichText::new("New code needed to reconnect.")
                                    .small()
                                    .color(theme::muted()),
                            );
                        });
                    });
                });
            });
    }

    /// Saluto e stato della chiave sopra la scheda centrale.
    fn greeting(&self, ui: &mut egui::Ui) {
        let name = self
            .identity
            .as_ref()
            .and_then(|i| i.body.subject.split_whitespace().next().map(String::from));
        let hello = match name {
            Some(n) => format!("Hello, {n}"),
            None => "TERS · Technician".into(),
        };
        let title = match &self.phase {
            Phase::Key { .. } | Phase::Setup(_) => "Your key",
            Phase::Waiting { .. } => "Connecting",
            _ => "New session",
        };
        let (text, soft, color) = match (&self.identity, &self.phase) {
            (Some(_), _) => ("Key unlocked", theme::ok_soft(), theme::ok()),
            (None, Phase::Key { found, .. }) if !found.is_empty() => {
                ("Enter the PIN", theme::accent_soft(), theme::accent())
            }
            _ => ("Insert the key", theme::bg_deep(), theme::muted()),
        };
        ui.horizontal_wrapped(|ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new(hello).color(theme::muted()));
                ui.label(bold(
                    title,
                    if theme::stacked(ui, 700.0) {
                        24.0
                    } else {
                        32.0
                    },
                ));
            });
            ui.add_space(12.0);
            egui::Frame::new()
                .fill(theme::panel())
                .corner_radius(egui::CornerRadius::same(30))
                .inner_margin(egui::Margin {
                    left: 7,
                    right: 16,
                    top: 7,
                    bottom: 7,
                })
                .shadow(theme::shadow())
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (r, _) =
                            ui.allocate_exact_size(egui::vec2(36.0, 36.0), egui::Sense::hover());
                        ui.painter().circle_filled(r.center(), 18.0, soft);
                        art::paint_icon(ui.painter(), r.shrink(9.0), Icon::Key, color);
                        ui.label(bold(text, 14.0));
                    });
                });
        });
    }

    fn draw_setup(ui: &mut egui::Ui, error: &str) {
        ui.horizontal(|ui| {
            art::icon(ui, Icon::Alert, 28.0, theme::accent());
            ui.vertical(|ui| {
                ui.label(theme::kicker("Configuration", theme::accent()));
                ui.label(bold("Program not configured", 28.0));
            });
        });
        ui.add_space(8.0);
        ui.label(RichText::new(error).color(theme::danger_text()));
        ui.add_space(8.0);
        ui.label(format!(
            "Put {} next to the program. Example:",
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
        ui.vertical_centered(|ui| {
            // Disegno: chiavetta con la chiave.
            let side = theme::fit_side(
                180.0,
                ui.available_width(),
                ui.ctx().content_rect().height(),
                0.28,
            );
            let (r, _) = ui.allocate_exact_size(egui::vec2(side, side), egui::Sense::hover());
            let p = ui.painter();
            let c = r.center();
            p.circle_filled(
                c,
                side * 0.46,
                if found.is_empty() {
                    theme::bg_deep()
                } else {
                    theme::accent_soft()
                },
            );
            let stick = egui::Rect::from_center_size(
                c + egui::vec2(0.0, side * 0.08),
                egui::vec2(side * 0.36, side * 0.49),
            );
            p.rect_filled(stick, egui::CornerRadius::same(14), theme::surface());
            p.rect_filled(
                egui::Rect::from_center_size(
                    stick.center_top() - egui::vec2(0.0, 12.0),
                    egui::vec2(34.0, 26.0),
                ),
                egui::CornerRadius::same(4),
                theme::bg_deep(),
            );
            art::paint_icon(
                p,
                egui::Rect::from_center_size(
                    stick.center() + egui::vec2(0.0, 8.0),
                    egui::vec2(36.0, 36.0),
                ),
                Icon::Key,
                if found.is_empty() {
                    theme::muted()
                } else {
                    theme::amber()
                },
            );
            if !found.is_empty() {
                art::check_badge(p, c + egui::vec2(side * 0.32, -side * 0.32), side * 0.1);
            }
            ui.add_space(8.0);
            ui.label(bold(
                if found.is_empty() {
                    "Insert your TERS key"
                } else {
                    "Enter the key's PIN"
                },
                30.0,
            ));
            if let Some(e) = error {
                ui.add_space(4.0);
                ui.label(RichText::new(e.as_str()).color(theme::danger_text()));
            }
            if found.is_empty() {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(
                        RichText::new("Insert the key: it is found automatically.")
                            .color(theme::muted()),
                    );
                });
            }
        });
        if found.is_empty() {
            return;
        }
        ui.add_space(6.0);
        ui.vertical_centered(|ui| {
            if found.len() == 1 {
                ui.label(
                    RichText::new(format!("Key in {}", found[0].display())).color(theme::muted()),
                );
            } else {
                egui::ComboBox::from_label("Key")
                    .selected_text(found[*chosen].display().to_string())
                    .show_ui(ui, |ui| {
                        for (i, f) in found.iter().enumerate() {
                            ui.selectable_value(chosen, i, f.display().to_string());
                        }
                    });
            }
        });
        ui.add_space(12.0);
        let mut go = false;
        ui.horizontal_wrapped(|ui| {
            let pin_w = theme::fit_width(230.0, ui.available_width());
            let r = ui.add(
                egui::TextEdit::singleline(pin)
                    .password(true)
                    .hint_text("PIN")
                    .font(egui::FontId::new(24.0, egui::FontFamily::Monospace))
                    .desired_width(pin_w)
                    .margin(egui::Margin::symmetric(16, 12)),
            );
            if !r.has_focus() && pin.is_empty() {
                r.request_focus();
            }
            go = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            go |= ui
                .add_enabled(
                    !pin.is_empty(),
                    theme::primary("Unlock", 18.0).min_size(egui::vec2(
                        theme::fit_width(170.0, ui.available_width()),
                        54.0,
                    )),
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
            Err(e) => *error = Some(format!("Sign-in failed: {e}.")),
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
        // Disegno: tu, il centralino e la macchina del cliente.
        let check = codice::check(code, rete_now());
        let ok = matches!(check, CodeCheck::Readable { .. });
        let win_h = ui.ctx().content_rect().height();
        let art_h = if win_h < 560.0 || theme::stacked(ui, 640.0) {
            96.0
        } else {
            140.0
        };
        let (r, _) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), art_h),
            egui::Sense::hover(),
        );
        path_art(
            ui.painter(),
            r,
            if art_h < 150.0 { 36.0 } else { 52.0 },
            [true, ok, false],
            None,
        );
        ui.add_space(6.0);
        if let Some(e) = error {
            ui.label(RichText::new(e.as_str()).color(theme::danger_text()));
        }
        ui.label(bold("Customer code", 16.5));
        // Invio con un codice leggibile = «Collegati» (non va a capo nel campo).
        let enter = ok && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
        let (border, fill) = match &check {
            CodeCheck::Empty => (theme::line(), theme::bg_deep()),
            CodeCheck::Invalid => (theme::danger(), theme::danger_soft()),
            CodeCheck::Readable { remaining, .. } if *remaining > 0 => {
                (theme::ok_bright(), Color32::from_rgb(0xF3, 0xFC, 0xF8))
            }
            CodeCheck::Readable { .. } => (theme::accent(), theme::accent_soft()),
        };
        egui::Frame::new()
            .fill(fill)
            .stroke(egui::Stroke::new(2.5, border))
            .corner_radius(egui::CornerRadius::same(20))
            .inner_margin(egui::Margin::symmetric(16, 12))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    art::icon(
                        ui,
                        Icon::Qr,
                        30.0,
                        if ok { theme::ok() } else { theme::muted() },
                    );
                    let chip = 290.0;
                    let stacked_chip = ok && ui.available_width() < chip + 160.0;
                    let w = if ok && !stacked_chip {
                        ui.available_width() - chip - 12.0
                    } else {
                        ui.available_width()
                    };
                    let r = ui.add(
                        egui::TextEdit::multiline(code)
                            .font(egui::FontId::new(14.0, egui::FontFamily::Monospace))
                            .frame(egui::Frame::NONE)
                            .desired_rows(2)
                            .desired_width(w.max(120.0))
                            .text_color(if ok { theme::muted() } else { theme::text() })
                            .hint_text("TERS1-…"),
                    );
                    if code.is_empty() && !r.has_focus() {
                        r.request_focus();
                    }
                    if let CodeCheck::Readable { machine, remaining } = &check {
                        theme::sheet(14, 10).show(ui, |ui| {
                            ui.set_width(if stacked_chip {
                                ui.available_width()
                            } else {
                                chip - 24.0
                            });
                            ui.horizontal(|ui| {
                                let (r, _) = ui.allocate_exact_size(
                                    egui::vec2(40.0, 40.0),
                                    egui::Sense::hover(),
                                );
                                art::machine(
                                    ui.painter(),
                                    r.center() + egui::vec2(0.0, 3.0),
                                    15.0,
                                    Color32::TRANSPARENT,
                                );
                                ui.vertical(|ui| {
                                    ui.label(bold(machine.clone(), 14.5));
                                    if *remaining > 0 {
                                        ui.label(
                                            RichText::new(format!(
                                                "Valid code · expires in {}",
                                                clock(Duration::from_secs(
                                                    remaining.unsigned_abs()
                                                ))
                                            ))
                                            .small()
                                            .color(theme::ok()),
                                        );
                                    } else {
                                        ui.label(
                                            RichText::new("Looks expired (PC clock)")
                                                .small()
                                                .color(theme::accent()),
                                        );
                                    }
                                });
                            });
                        });
                    }
                });
            });
        if matches!(check, CodeCheck::Invalid) {
            ui.label(
                RichText::new("Not a complete TERS code: copy all of it (it starts with TERS1-).")
                    .color(theme::danger_text()),
            );
        }
        if let CodeCheck::Readable { machine, remaining } = &check
            && *remaining <= 0
        {
            ui.label(
                RichText::new(format!(
                    "The code for {machine} looks expired by this PC's clock: if the broker rejects it, ask the customer for a new code."
                ))
                .color(theme::accent()),
            );
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if art::icon_button(
                ui,
                Icon::Qr,
                theme::bg_deep(),
                theme::text(),
                "Read QR from image",
            )
            .clicked()
            {
                match crate::qrimg::pick_and_decode() {
                    Ok(text) => {
                        *code = text;
                        *error = None;
                    }
                    Err(e) if e != "no image selected" => *error = Some(e),
                    Err(_) => {}
                }
            }
            ui.label("Read QR");
        });
        ui.add_space(14.0);
        ui.label(bold("Permissions", 16.5));
        if theme::stacked(ui, 640.0) {
            tile(
                ui,
                Icon::Eye,
                "View",
                "always",
                &mut true,
                false,
                theme::info(),
                theme::info_soft(),
            );
            tile(
                ui,
                Icon::Cursor,
                "Control",
                "mouse and keyboard",
                control,
                true,
                theme::accent(),
                theme::accent_soft(),
            );
            tile(
                ui,
                Icon::Folder,
                "File",
                "only if needed",
                files,
                true,
                theme::files(),
                theme::ok_soft(),
            );
        } else {
            ui.columns(3, |cols| {
                tile(
                    &mut cols[0],
                    Icon::Eye,
                    "View",
                    "always",
                    &mut true,
                    false,
                    theme::info(),
                    theme::info_soft(),
                );
                tile(
                    &mut cols[1],
                    Icon::Cursor,
                    "Control",
                    "mouse and keyboard",
                    control,
                    true,
                    theme::accent(),
                    theme::accent_soft(),
                );
                tile(
                    &mut cols[2],
                    Icon::Folder,
                    "File",
                    "only if needed",
                    files,
                    true,
                    theme::files(),
                    theme::ok_soft(),
                );
            });
        }
        ui.add_space(18.0);
        let button = egui::Button::new((
            egui::Atom::grow(),
            bold("Connect to the machine", 21.0).color(theme::on_accent()),
            egui::Atom::grow(),
        ))
        .fill(theme::accent())
        .stroke(egui::Stroke::NONE)
        .corner_radius(egui::CornerRadius::same(20))
        .min_size(egui::vec2(ui.available_width(), 52.0));
        let resp = ui.add_enabled(ok, button);
        if ok {
            let c = resp.rect.right_center() - egui::vec2(28.0, 0.0);
            art::paint_icon(
                ui.painter(),
                egui::Rect::from_center_size(c, egui::vec2(26.0, 26.0)),
                Icon::Arrow,
                Color32::WHITE,
            );
        }
        let send = resp.clicked() || enter;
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
            ui.label(bold(
                match step {
                    0 => "Signing in to the broker with your key...",
                    1 => "The broker is checking the code...",
                    2 => "The customer is deciding",
                    _ => "Opening the encrypted channel...",
                },
                30.0,
            ));
            ui.label(RichText::new("Waiting for Accept").color(theme::muted()));
        });
        ui.add_space(10.0);
        let m = if machine.is_empty() {
            "Machine".to_string()
        } else {
            machine.clone()
        };
        let win_h = ui.ctx().content_rect().height();
        let art_h = if win_h < 560.0 || theme::stacked(ui, 640.0) {
            120.0
        } else {
            180.0
        };
        let (r, _) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), art_h),
            egui::Sense::hover(),
        );
        let phase = ui.input(|i| i.time) as f32 * 24.0;
        path_art(
            ui.painter(),
            r,
            if art_h < 200.0 { 48.0 } else { 70.0 },
            [step >= 1, step >= 2, step >= 3],
            Some((["You · key ok", "Code verified", m.as_str()], phase)),
        );
        ui.add_space(14.0);
        ui.horizontal_wrapped(|ui| {
            let ring = if ui.ctx().content_rect().height() < 560.0 {
                96.0
            } else {
                140.0
            };
            let (r, _) = ui.allocate_exact_size(egui::vec2(ring, ring), egui::Sense::hover());
            let p = ui.painter();
            p.circle_filled(r.center(), ring * 0.47, theme::panel());
            art::ring(
                p,
                r.center(),
                ring * 0.43,
                12.0,
                left.as_secs_f32() / ANSWER_TIME.as_secs_f32(),
                theme::accent(),
                theme::line(),
            );
            p.text(
                r.center(),
                egui::Align2::CENTER_CENTER,
                clock(left),
                egui::FontId::new(30.0, egui::FontFamily::Name(ters_ui_common::BOLD.into())),
                theme::text(),
            );
            ui.add_space(20.0);
            ui.vertical(|ui| {
                ui.add_space(26.0);
                ui.horizontal_wrapped(|ui| {
                    chip(ui, Icon::Eye, "View", theme::info(), theme::info_soft());
                    if requested.control {
                        chip(
                            ui,
                            Icon::Cursor,
                            "Control",
                            theme::accent(),
                            theme::accent_soft(),
                        );
                    }
                    if requested.files {
                        chip(ui, Icon::Folder, "File", theme::files(), theme::ok_soft());
                    }
                });
                ui.add_space(6.0);
                let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
                if step < 3
                    && (ui
                        .add(
                            egui::Button::new((
                                egui::Atom::grow(),
                                bold("Cancel  (Esc)", 15.0),
                                egui::Atom::grow(),
                            ))
                            .fill(theme::panel())
                            .stroke(egui::Stroke::new(2.0, theme::line()))
                            .corner_radius(egui::CornerRadius::same(16))
                            .min_size(egui::vec2(220.0, 48.0)),
                        )
                        .clicked()
                        || esc)
                {
                    cancel.store(true, Ordering::Relaxed);
                }
            });
        });
        self.ctx.request_repaint_after(Duration::from_millis(50));
    }
}

/// Iniziali del nome (al massimo due).
fn initials(name: &str) -> String {
    name.split_whitespace()
        .filter_map(|w| w.chars().next())
        .take(2)
        .collect()
}

/// Disegno «tu → centralino → macchina»: `done` dice quali tratti sono già
/// verdi; con `labels` scrive i nomi sotto e anima l'ultimo tratto.
fn path_art(
    p: &egui::Painter,
    r: egui::Rect,
    radius: f32,
    done: [bool; 3],
    labels: Option<([&str; 3], f32)>,
) {
    let y = r.center().y - if labels.is_some() { 14.0 } else { 6.0 };
    let xs = [
        r.left() + r.width() * 0.13,
        r.center().x,
        r.right() - r.width() * 0.13,
    ];
    let a = egui::pos2(xs[0] + radius, y);
    let b = egui::pos2(xs[1] - radius * 0.8, y);
    let c = egui::pos2(xs[1] + radius * 0.8, y);
    let d = egui::pos2(xs[2] - radius, y);
    let phase = labels.map_or(0.0, |l| l.1);
    if done[1] {
        p.line_segment([a, b], egui::Stroke::new(radius * 0.09, theme::ok_bright()));
    } else {
        art::dashed(p, a, b, theme::line(), radius * 0.07, 0.0);
    }
    if done[2] {
        p.line_segment([c, d], egui::Stroke::new(radius * 0.09, theme::ok_bright()));
    } else if done[1] {
        art::dashed(p, c, d, theme::accent(), radius * 0.09, -phase);
    } else {
        art::dashed(p, c, d, theme::line(), radius * 0.07, 0.0);
    }
    art::person(p, egui::pos2(xs[0], y), radius, theme::accent_soft());
    art::vault(p, egui::pos2(xs[1], y), radius * 0.8, theme::info_soft());
    art::machine(p, egui::pos2(xs[2], y), radius, theme::ok_soft());
    let k = radius * 0.24;
    if done[0] {
        art::check_badge(
            p,
            egui::pos2(xs[0], y) + egui::vec2(radius * 0.75, -radius * 0.75),
            k,
        );
    }
    if done[1] {
        art::check_badge(
            p,
            egui::pos2(xs[1], y) + egui::vec2(radius * 0.6, -radius * 0.6),
            k,
        );
    }
    if done[2] {
        art::check_badge(
            p,
            egui::pos2(xs[2], y) + egui::vec2(radius * 0.75, -radius * 0.75),
            k,
        );
    } else if done[1] && labels.is_some() {
        let q = egui::pos2(xs[2], y) + egui::vec2(radius * 0.75, -radius * 0.75);
        p.circle_filled(q, k, theme::amber());
        for dx in [-0.4, 0.0, 0.4] {
            p.circle_filled(q + egui::vec2(dx * k, 0.0), k * 0.14, Color32::WHITE);
        }
    }
    let font = egui::FontId::new(
        if labels.is_some() { 16.0 } else { 13.0 },
        egui::FontFamily::Name(ters_ui_common::BOLD.into()),
    );
    let names = labels.map_or(["You", "TERS broker", "Customer's machine"], |l| l.0);
    for (i, n) in names.iter().enumerate() {
        p.text(
            egui::pos2(xs[i], y + radius + 12.0),
            egui::Align2::CENTER_TOP,
            *n,
            font.clone(),
            if labels.is_some() {
                theme::text()
            } else {
                theme::muted()
            },
        );
    }
}

/// Etichetta colorata con icona (permessi chiesti).
fn chip(ui: &mut egui::Ui, icon: Icon, text: &str, color: Color32, soft: Color32) {
    egui::Frame::new()
        .fill(soft)
        .corner_radius(egui::CornerRadius::same(14))
        .inner_margin(egui::Margin::symmetric(12, 7))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                art::icon(ui, icon, 17.0, color);
                ui.label(bold(text, 14.0).color(color));
            });
        });
}

/// Riquadro di un permesso: icona grande, testo, spunta.
#[allow(clippy::too_many_arguments)]
fn tile(
    ui: &mut egui::Ui,
    icon: Icon,
    title: &str,
    sub: &str,
    on: &mut bool,
    editable: bool,
    color: Color32,
    soft: Color32,
) {
    let lit = *on;
    let resp = egui::Frame::new()
        .fill(if lit { soft } else { theme::bg_deep() })
        .stroke(egui::Stroke::new(
            2.5,
            if lit { color } else { Color32::TRANSPARENT },
        ))
        .corner_radius(egui::CornerRadius::same(20))
        .inner_margin(egui::Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                art::badge(
                    ui,
                    icon,
                    52.0,
                    if lit {
                        color
                    } else {
                        Color32::from_rgb(0xC9, 0xD3, 0xE3)
                    },
                    Color32::WHITE,
                );
                ui.vertical(|ui| {
                    ui.add_space(4.0);
                    ui.label(bold(title, 16.0));
                    ui.label(RichText::new(sub).small().color(theme::muted()));
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (r, _) =
                        ui.allocate_exact_size(egui::vec2(26.0, 26.0), egui::Sense::hover());
                    ui.painter().circle_filled(
                        r.center(),
                        13.0,
                        if lit { color } else { theme::line() },
                    );
                    art::paint_icon(ui.painter(), r.shrink(6.0), Icon::Check, Color32::WHITE);
                });
            });
        })
        .response;
    let resp = resp.on_hover_text(if editable {
        "Click to ask for it or not"
    } else {
        "Viewing the screen is always needed"
    });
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
        (true, true) => "control, files".into(),
        (true, false) => "control".into(),
        (false, true) => "view, files".into(),
        (false, false) => "view only".into(),
    }
}

/// Ora attuale (secondi Unix).
fn rete_now() -> u64 {
    ters_transport::client_api::server_now(0)
}

impl eframe::App for TechApp {
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw: &mut egui::RawInput) {
        if let Phase::Session(v, _) = &mut self.phase {
            v.take_keys(raw);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.poll();
        self.scan_keys();
        self.maybe_ping();
        let ctx = ui.ctx().clone();
        for t in &mut self.tabs {
            t.viewer.background(&ctx);
        }
        self.exit_guard(&ctx);
        if matches!(self.phase, Phase::Session(..)) {
            let mut switch = None;
            let mut open_another = false;
            egui::Panel::top("schede-sessioni").show(ui, |ui| {
                ui.horizontal(|ui| {
                    for (i, tab) in self.tabs.iter().enumerate() {
                        if ui.selectable_label(false, tab.label()).clicked() {
                            switch = Some(i);
                        }
                    }
                    if let Phase::Session(v, _) = &self.phase
                        && ui.selectable_label(true, v.machine_name()).clicked()
                    {
                        // già visibile
                    }
                    if ui.button("Open another machine").clicked() {
                        open_another = true;
                    }
                });
            });
            if open_another {
                self.park_session();
                return;
            }
            if let Some(i) = switch
                && i < self.tabs.len()
            {
                let next = self.tabs.remove(i);
                self.park_session();
                self.show_session(next.viewer, next.session);
                return;
            }
            if let Phase::Session(v, _) = &mut self.phase {
                match v.draw(ui) {
                    Some(EndChoice::New) => {
                        self.ctx.send_viewport_cmd(egui::ViewportCommand::Title(
                            "TERS - Technician".into(),
                        ));
                        self.last_ping = None;
                        if let Some(tab) = self.tabs.pop() {
                            self.show_session(tab.viewer, tab.session);
                        } else {
                            self.phase = if self.identity.as_ref().is_some_and(|i| i.present()) {
                                self.ready_phase(None, String::new())
                            } else {
                                self.identity = None;
                                Self::key_phase(None)
                            };
                        }
                    }
                    Some(EndChoice::Exit) => {
                        self.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    None => {}
                }
            }
            return;
        }
        if !self.tabs.is_empty() {
            let mut resume = None;
            let waiting = matches!(self.phase, Phase::Waiting { .. });
            egui::Panel::top("schede-sessioni-parcheggio").show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Open sessions:");
                    for (i, tab) in self.tabs.iter().enumerate() {
                        // Durante una richiesta si resta qui: la risposta del
                        // cliente non saprebbe dove aprirsi.
                        if ui
                            .add_enabled(!waiting, egui::Button::selectable(false, tab.label()))
                            .clicked()
                        {
                            resume = Some(i);
                        }
                    }
                });
            });
            if let Some(i) = resume
                && i < self.tabs.len()
            {
                let tab = self.tabs.remove(i);
                self.show_session(tab.viewer, tab.session);
                return;
            }
        }
        if let Phase::Waiting { cancel, .. } = &self.phase
            && ui.ctx().input(|i| i.viewport().close_requested())
        {
            cancel.store(true, Ordering::Relaxed);
        }
        if !matches!(self.phase, Phase::Setup(_)) && ui.available_width() >= 640.0 {
            self.rail(ui);
        }
        egui::Panel::bottom("sviluppo")
            .frame(
                egui::Frame::new()
                    .fill(theme::bg())
                    .inner_margin(egui::Margin::symmetric(24, 4)),
            )
            .show(ui, |ui| {
                ui.label(
                    RichText::new("Development version: technician key simulated on a USB stick.")
                        .small()
                        .color(theme::accent()),
                );
            });
        let wide = ui.available_width() >= 1100.0;
        if wide && !matches!(self.phase, Phase::Setup(_)) {
            self.right(ui);
        }
        let compact = ui.available_width() < 800.0;
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(theme::bg())
                    .inner_margin(egui::Margin {
                        left: if compact { 12 } else { 30 },
                        right: if compact { 12 } else { 26 },
                        top: if compact { 12 } else { 24 },
                        bottom: 12,
                    }),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    brand::paint_lockup(ui, 28.0);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        theme::theme_toggle(ui);
                    });
                });
                ui.add_space(8.0);
                theme::page(ui, |ui| {
                    if !matches!(self.phase, Phase::Setup(_)) {
                        self.greeting(ui);
                        ui.add_space(if compact { 8.0 } else { 14.0 });
                    }
                    theme::sheet(if compact { 18 } else { 28 }, if compact { 16 } else { 30 })
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            let width = ui.available_width().min(900.0);
                            ui.horizontal(|ui| {
                                ui.add_space(((ui.available_width() - width) / 2.0).max(0.0));
                                ui.vertical(|ui| {
                                    ui.set_width(width);
                                    match &self.phase {
                                        Phase::Setup(e) => Self::draw_setup(ui, &e.clone()),
                                        Phase::Key { .. } => self.draw_key(ui),
                                        Phase::Ready { .. } => self.draw_ready(ui),
                                        Phase::Waiting { .. } => self.draw_waiting(ui),
                                        Phase::Session(..) => {}
                                    }
                                });
                            });
                        });
                });
            });
        ui.ctx().request_repaint_after(Duration::from_secs(1));
    }
}
