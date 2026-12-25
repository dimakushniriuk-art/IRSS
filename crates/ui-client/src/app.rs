//! Finestra completa del programma del cliente, senza riga di comando:
//! chiave TERS e PIN, codice di assistenza con immagine QR, richiesta del
//! tecnico con «Accetta / Rifiuta», sessione e riepilogo.

use crate::config::Config;
use crate::qr::QrMatrix;
use crate::rete::{self, Answer, Code, MachineIdentity, Net, Update};
use crate::session::{Front, ScreenMode, UserCmd, machine_session};
use crate::window::{ClientShared, EndChoice, SessionInfo, SessionView};
use eframe::egui;
use egui::RichText;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ters_hwkey_client::HwKey;
use ters_proto::{PendingView, Profile};
use ters_transport::client_api::server_now;
use ters_ui_common::art::{self, Icon};
use ters_ui_common::testi::{EN, Testi, f1};
use ters_ui_common::{Recorder, bold, brand, theme};
use tokio::sync::mpsc;

/// Messaggi dalle attività di rete alla finestra.
enum Msg {
    Update(Update),
    Notes(Vec<String>),
}

/// Richiesta del tecnico in attesa della risposta del cliente.
struct Request {
    view: PendingView,
    offset: i64,
    files: bool,
    /// Mouse e tastiera: predefinito spento (solo visualizzazione).
    control: bool,
    /// Risposta data: si attende l'apertura del canale.
    answered: bool,
}

/// Attesa del tecnico con il codice in vista.
struct Waiting {
    /// `None`: collegamento in corso; `Some(Err)`: centralino non raggiungibile.
    online: Option<Result<(), String>>,
    code: Option<Code>,
    qr: Option<egui::TextureHandle>,
    request: Option<Request>,
    notice: Option<String>,
    copied: Option<Instant>,
    answers: mpsc::Sender<Answer>,
    new_code: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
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
    /// Codice in vista, in attesa del tecnico.
    Waiting(Box<Waiting>),
    /// Sessione (anche chiusa, finché il cliente non sceglie).
    Session(Box<SessionView>),
}

/// Il programma.
pub struct ClientApp {
    rt: tokio::runtime::Handle,
    cfg: Option<Config>,
    net: Option<Net>,
    phase: Phase,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    ctx: egui::Context,
    identity: Option<Arc<MachineIdentity>>,
    last_scan: Instant,
    /// Testi nella lingua del cliente (italiano finché manca la configurazione).
    t: &'static Testi,
    /// Tenuto da ogni sessione finché il suo registro non è salvato.
    busy: Arc<()>,
}

fn key_phase(error: Option<String>) -> Phase {
    Phase::Key {
        found: Vec::new(),
        chosen: 0,
        pin: String::new(),
        error,
    }
}

impl ClientApp {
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
            Ok((c, n)) => (Some(c), Some(n), key_phase(None)),
            Err(e) => (None, None, Phase::Setup(e)),
        };
        let t = &EN;
        let mut app = ClientApp {
            t,
            busy,
            rt,
            cfg,
            net,
            phase,
            tx,
            rx,
            ctx,
            identity: None,
            last_scan: Instant::now() - Duration::from_secs(10),
        };
        app.scan_keys();
        app
    }

    /// Cerca la chiave (ogni secondo nella schermata della chiave).
    fn scan_keys(&mut self) {
        if self.last_scan.elapsed() < Duration::from_secs(1) {
            return;
        }
        self.last_scan = Instant::now();
        let Phase::Key { found, chosen, .. } = &mut self.phase else {
            return;
        };
        let roots = match self.cfg.as_ref().and_then(|c| c.chiave.clone()) {
            Some(p) => vec![p],
            None => ters_ui_common::removable_roots(),
        };
        let now = rete::find_machine_keys(&roots);
        if now != *found {
            *found = now;
            *chosen = 0;
        }
    }

    fn files_dir(&self) -> PathBuf {
        let configured = self
            .cfg
            .as_ref()
            .map_or_else(crate::config::default_files_dir, Config::files_dir);
        ters_ui_common::session_files_dir(configured)
    }

    /// Collegamento al centralino e codice di assistenza.
    fn start_waiting(&mut self, notice: Option<String>) {
        let (Some(net), Some(cfg), Some(id)) = (&self.net, &self.cfg, &self.identity) else {
            self.phase = key_phase(None);
            return;
        };
        let (answers, answers_rx) = mpsc::channel(4);
        let new_code = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(AtomicBool::new(false));
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        self.rt.spawn(rete::wait_for_technician(
            net.clone(),
            id.clone(),
            cfg.lingua.clone(),
            self.files_dir().join("registri-sessione"),
            rete::Control {
                answers: answers_rx,
                new_code: new_code.clone(),
                stop: stop.clone(),
            },
            Box::new(move |u| {
                let _ = tx.send(Msg::Update(u));
                ctx.request_repaint();
            }),
        ));
        self.phase = Phase::Waiting(Box::new(Waiting {
            online: None,
            code: None,
            qr: None,
            request: None,
            notice,
            copied: None,
            answers,
            new_code,
            stop,
        }));
    }

    fn poll(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Update(Update::Session(s)) => self.start_session(*s),
                Msg::Update(Update::KeyRemoved) => {
                    self.identity = None;
                    self.phase = key_phase(Some(self.t.chiave_tolta.into()));
                }
                Msg::Update(u) => {
                    let Phase::Waiting(w) = &mut self.phase else {
                        continue;
                    };
                    match u {
                        Update::Online => w.online = Some(Ok(())),
                        Update::Offline(e) => {
                            w.online = Some(Err(e));
                            w.code = None;
                            w.qr = None;
                            w.request = None;
                        }
                        Update::Code(c) => {
                            w.qr = QrMatrix::encode(&c.qr).ok().map(|m| {
                                self.ctx.load_texture(
                                    "codice-qr",
                                    m.image(8),
                                    egui::TextureOptions::NEAREST,
                                )
                            });
                            w.code = Some(c);
                            w.copied = None;
                        }
                        Update::Request(view, offset) => {
                            w.request = Some(Request {
                                view,
                                offset,
                                files: false,
                                control: false,
                                answered: false,
                            });
                            self.ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                            self.ctx.send_viewport_cmd(
                                egui::ViewportCommand::RequestUserAttention(
                                    egui::UserAttentionType::Critical,
                                ),
                            );
                        }
                        Update::Closed(m) => {
                            w.request = None;
                            w.notice = Some(m);
                        }
                        Update::Session(_) | Update::KeyRemoved => {}
                    }
                }
                Msg::Notes(n) => {
                    if let Phase::Session(v) = &mut self.phase {
                        v.notes = Some(n);
                    }
                }
            }
        }
    }

    /// Sessione accettata: schermo, mouse e tastiera (bloccati), chat e file.
    fn start_session(&mut self, s: rete::Started) {
        let (Some(cfg), Some(id)) = (&self.cfg, &self.identity) else {
            return;
        };
        let machine = id.body.subject.clone();
        let shared = Arc::new(Mutex::new(ClientShared {
            ctx: Some(self.ctx.clone()),
            ..Default::default()
        }));
        let (cmd_tx, cmds) = mpsc::channel::<UserCmd>(64);
        let rec = Recorder::new(s.session_id, "cliente", &machine, &s.technician);
        rec.event(&format!(
            "accepted {}: {}",
            s.technician,
            s.profile.describe()
        ));
        let show = {
            let sh = shared.clone();
            rec.wrap(Arc::new(move |l| {
                if let Ok(mut s) = sh.lock() {
                    s.log.push(l);
                    s.repaint();
                }
            }))
        };
        let presence: Box<dyn FnMut() -> bool + Send> = {
            let id = id.clone();
            Box::new(move || ters_hwkey_client::presence_check(&id.key).is_ok())
        };
        crate::session::LOSSLESS.store(cfg.senza_perdita, Ordering::Relaxed);
        let mode = if cfg!(windows) && !cfg.schermo_finto {
            ScreenMode::Real
        } else {
            ScreenMode::Synthetic
        };
        let info = SessionInfo {
            technician: s.technician.clone(),
            technician_org: s.technician_org.clone(),
            machine,
            profile: s.profile,
        };
        let files_dir = self.files_dir();
        let logs_dir = files_dir.join("registri-sessione");
        let audit = cfg.chiave_registri.clone();
        let lang = cfg.lingua.clone();
        let t = self.t;
        let files_ui = shared.lock().ok().map(|s| s.files.clone());
        let (id, tx, sh, ctx) = (
            id.clone(),
            self.tx.clone(),
            shared.clone(),
            self.ctx.clone(),
        );
        let rete::Started {
            channel,
            client,
            profile,
            session_id,
            token,
            offset,
            technician,
            ..
        } = s;
        // Rapporto PDF del tecnico: Documenti\Assistenza (o la cartella scelta).
        let report = ters_ui_common::report::ReportContext {
            dir: cfg.reports_dir(),
            lang: lang.clone(),
            customer: id.body.organization.clone(),
            machine: id.body.subject.clone(),
            technician: format!("{} ({})", technician, s.technician_org),
            perms: ters_ui_common::report::perms_text(
                &lang,
                profile.view,
                profile.control,
                profile.files,
            ),
            started: unix_now(),
        };
        let net = self.net.clone();
        let hub = crate::session::GuestHub::new();
        hub.set_host(session_id);
        if let Ok(mut s) = shared.lock() {
            s.hub = Some(hub.clone());
        }
        if let Some(net) = net.clone() {
            self.rt.spawn(rete::watch_party(
                rete::PartyLink {
                    net,
                    id: id.clone(),
                    client: client.clone(),
                    token,
                    session_id,
                    offset,
                    lang: lang.clone(),
                    hub: hub.clone(),
                    cmds: cmd_tx.clone(),
                },
                shared.clone(),
                rec.clone(),
            ));
        }
        let copies = self.rt.spawn(rete::keep_log(
            rec.clone(),
            id.clone(),
            audit.clone(),
            logs_dir.clone(),
        ));
        let busy = self.busy.clone();
        let session_shared = shared.clone();
        self.rt.spawn(async move {
            let rejoin = net.map(|n| crate::session::Rejoin {
                client: client.clone(),
                token,
                session_id,
                anchor: n.anchor,
                crl: n.crl,
                cert: id.cert.clone(),
                signer: id.clone() as Arc<dyn ters_core_crypto::Signer + Send + Sync>,
                expect_subject: technician.clone(),
                offset,
            });
            let session_ui = {
                let sh = shared.clone();
                Some(Arc::new(move |st| {
                    if let Ok(mut s) = sh.lock() {
                        s.session = st;
                        s.repaint();
                    }
                })
                    as Arc<dyn Fn(ters_screen::SessionWant) + Send + Sync>)
            };
            let front = Front {
                cmds,
                show,
                report: Some(report),
                files_ui,
                hub: Some(hub),
                session_ui,
            };
            let reason = if let Some(rejoin) = rejoin {
                crate::session::machine_session_rejoin(
                    channel, presence, profile, mode, files_dir, lang, front, rejoin,
                )
                .await
            } else {
                machine_session(channel, presence, profile, mode, files_dir, lang, front).await
            };
            if let Ok(mut s) = sh.lock() {
                s.closed = Some(close_text(t, &reason));
                s.repaint();
            }
            copies.abort();
            let _ = copies.await;
            let notes = rete::finish_log(
                rec.finish(&reason.to_string()),
                &id,
                audit.as_deref(),
                &client,
                &logs_dir,
            )
            .await;
            client.shutdown().await;
            drop(busy);
            let _ = tx.send(Msg::Notes(notes));
            ctx.request_repaint();
        });
        let mut view = SessionView::new(
            session_shared,
            cmd_tx,
            info,
            &self.cfg.as_ref().map_or("it".into(), |c| c.lingua.clone()),
        );
        view.offer_new = true;
        self.phase = Phase::Session(Box::new(view));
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
            "server = 203.0.113.10:4433\ncert-server = server.der\nradice = radice.anchor\nrevoche = revoche.crl\nchiave-registri = registri.pub\nlingua = en",
        );
    }

    fn draw_key(&mut self, ui: &mut egui::Ui) {
        let t = self.t;
        let Phase::Key {
            found,
            chosen,
            pin,
            error,
        } = &mut self.phase
        else {
            return;
        };
        let narrow = theme::stacked(ui, 560.0);
        ui.add_space(if narrow { 12.0 } else { 36.0 });
        ui.vertical_centered(|ui| {
            let side = if narrow { 56.0 } else { 72.0 };
            let (r, _) = ui.allocate_exact_size(egui::vec2(side, side), egui::Sense::hover());
            ui.painter().circle_filled(
                r.center(),
                side * 0.48,
                if found.is_empty() {
                    theme::bg_deep()
                } else {
                    theme::accent_soft()
                },
            );
            art::paint_icon(
                ui.painter(),
                r.shrink(side * 0.22),
                Icon::Key,
                theme::text(),
            );
            ui.add_space(16.0);
            ui.label(bold(
                if found.is_empty() {
                    t.inserisci_chiave
                } else {
                    t.scrivi_pin
                },
                if narrow { 26.0 } else { 32.0 },
            ));
        });
        ui.add_space(12.0);
        let mut go = false;
        ui.vertical_centered(|ui| {
            if let Some(e) = error {
                ui.label(RichText::new(e.as_str()).color(theme::danger_text()));
                ui.add_space(8.0);
            }
            if found.is_empty() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new(t.chiave_da_sola).color(theme::text_secondary()));
                });
                return;
            }
            if found.len() == 1 {
                let label = f1(t.chiave_trovata, found[0].display());
                let text_w = ui
                    .ctx()
                    .fonts_mut(|f| {
                        f.layout_no_wrap(
                            label.clone(),
                            egui::FontId::proportional(14.0),
                            theme::text_secondary(),
                        )
                    })
                    .size()
                    .x;
                let row_w = (20.0 + 6.0 + text_w).min(ui.available_width());
                ui.allocate_ui_with_layout(
                    egui::vec2(row_w, 24.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        art::icon(ui, Icon::Lock, 20.0, theme::text())
                            .on_hover_text(t.senza_chiave);
                        ui.add_space(6.0);
                        ui.label(RichText::new(label).color(theme::text_secondary()));
                    },
                );
            } else {
                ui.horizontal(|ui| {
                    art::icon(ui, Icon::Lock, 20.0, theme::text()).on_hover_text(t.senza_chiave);
                    ui.add_space(6.0);
                    egui::ComboBox::from_label(t.chiave)
                        .selected_text(found[*chosen].display().to_string())
                        .show_ui(ui, |ui| {
                            for (i, f) in found.iter().enumerate() {
                                ui.selectable_value(chosen, i, f.display().to_string());
                            }
                        });
                });
            }
            ui.add_space(10.0);
            let row_w = theme::fit_width(400.0, ui.available_width());
            ui.allocate_ui_with_layout(
                egui::vec2(row_w, 52.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    let pin_w = theme::fit_width(220.0, (ui.available_width() - 168.0).max(96.0));
                    let r = ui.add(
                        egui::TextEdit::singleline(pin)
                            .password(true)
                            .hint_text("PIN")
                            .font(egui::FontId::new(22.0, egui::FontFamily::Monospace))
                            .desired_width(pin_w)
                            .min_size(egui::vec2(0.0, 48.0)),
                    );
                    if !r.has_focus() && pin.is_empty() {
                        r.request_focus();
                    }
                    go = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    go |= ui
                        .add_enabled(
                            !pin.is_empty(),
                            theme::primary(t.sblocca, 17.0).min_size(egui::vec2(
                                theme::fit_width(160.0, ui.available_width()),
                                48.0,
                            )),
                        )
                        .clicked();
                },
            );
        });
        if found.is_empty() {
            self.ctx.request_repaint_after(Duration::from_millis(500));
            return;
        }
        if !go || pin.is_empty() {
            return;
        }
        let root = found[*chosen].clone();
        let pin_text = std::mem::take(pin);
        let Some(net) = &self.net else { return };
        match rete::open_key(&root, &pin_text, net) {
            Ok(id) => {
                if id.key.is_simulated() {
                    eprintln!("WARNING: simulated key, for development only.");
                }
                self.identity = Some(Arc::new(id));
                self.start_waiting(None);
            }
            Err(e) => *error = Some(f1(t.accesso_fallito, e)),
        }
    }

    fn draw_waiting(&mut self, ui: &mut egui::Ui) {
        let t = self.t;
        let machine = self
            .identity
            .as_ref()
            .map(|i| (i.body.subject.clone(), i.body.organization.clone()))
            .unwrap_or_default();
        let Phase::Waiting(w) = &mut self.phase else {
            return;
        };
        let left = w.code.as_ref().map_or(0, Code::remaining);
        ui.add_space(4.0);
        ui.vertical_centered(|ui| {
            let (dot, status) = match &w.online {
                None => (theme::accent(), t.mi_collego.to_string()),
                Some(Ok(())) => (theme::ok(), t.collegato.to_string()),
                Some(Err(e)) => (theme::danger(), f1(t.riprovo, e)),
            };
            let status_w = 14.0 + 8.0 + text_width(ui, &status, egui::FontId::proportional(15.0));
            center_cluster(ui, status_w, 28.0, |ui| {
                theme::dot(ui, dot, 7.0);
                ui.add_space(8.0);
                ui.label(RichText::new(status).color(theme::text()).size(15.0));
            });
            ui.add_space(8.0);
            ui.label(bold(t.dai_codice, 20.0))
                .on_hover_text(t.spiega_codice);
            ui.add_space(8.0);
            let side = theme::fit_side(
                248.0,
                ui.available_width() - 48.0,
                ui.ctx().content_rect().height(),
                0.32,
            );
            egui::Frame::new()
                .fill(egui::Color32::WHITE)
                .corner_radius(egui::CornerRadius::same(18))
                .inner_margin(egui::Margin::same(12))
                .show(ui, |ui| {
                    ui.set_max_width(side);
                    match (&w.qr, &w.online) {
                        (Some(_), _) if w.request.is_some() => {
                            ui.allocate_ui(egui::vec2(side, side), |ui| {
                                ui.centered_and_justified(|ui| {
                                    art::icon(ui, Icon::Lock, 56.0, theme::muted())
                                        .on_hover_text(t.codice_usato);
                                });
                            });
                        }
                        (Some(tex), _) => {
                            ui.add(egui::Image::new((tex.id(), egui::vec2(side, side))))
                                .on_hover_text(t.spiega_codice);
                        }
                        (None, Some(Err(_))) => {
                            ui.allocate_ui(egui::vec2(side, side), |ui| {
                                ui.centered_and_justified(|ui| {
                                    art::icon(ui, Icon::Alert, 48.0, theme::danger())
                                        .on_hover_text(t.centralino_ko);
                                });
                            });
                        }
                        (None, _) => {
                            ui.allocate_ui(egui::vec2(side, side), |ui| {
                                ui.centered_and_justified(|ui| ui.spinner());
                            });
                        }
                    }
                });
            if w.code.is_some() && w.request.is_none() {
                ui.add_space(8.0);
                let frac = left as f32 / rete::CODE_LIFETIME as f32;
                ui.add(
                    egui::ProgressBar::new(frac)
                        .desired_width(side)
                        .desired_height(6.0)
                        .fill(if left > 60 {
                            theme::ok()
                        } else {
                            theme::accent()
                        }),
                )
                .on_hover_text(f1(
                    t.valido_ancora,
                    format!("{}:{:02}", left / 60, left % 60),
                ));
                let time = if left == 0 {
                    "Expired".to_string()
                } else {
                    format!("{}:{:02}", left / 60, left % 60)
                };
                let time_w = 20.0 + 6.0 + text_width(ui, &time, egui::FontId::monospace(14.0));
                center_cluster(ui, time_w, 24.0, |ui| {
                    art::icon(ui, Icon::Clock, 20.0, theme::text());
                    ui.add_space(6.0);
                    ui.label(RichText::new(time).monospace().color(if left == 0 {
                        theme::danger()
                    } else {
                        theme::text_secondary()
                    }));
                });
            }
            ui.add_space(8.0);
            let machine_w = text_width(ui, "Machine", egui::FontId::proportional(14.0))
                + 8.0
                + text_width(
                    ui,
                    &machine.0,
                    egui::FontId::new(16.0, egui::FontFamily::Name(ters_ui_common::BOLD.into())),
                )
                + 6.0
                + 18.0;
            center_cluster(ui, machine_w, 26.0, |ui| {
                ui.label(
                    RichText::new("Machine")
                        .color(theme::text_secondary())
                        .size(14.0),
                );
                ui.add_space(8.0);
                ui.label(bold(machine.0.clone(), 16.0));
                ui.add_space(6.0);
                art::icon(ui, Icon::Check, 18.0, theme::ok()).on_hover_text(t.cert_verificato);
            });
            let key_w =
                20.0 + 6.0 + text_width(ui, "Key connected", egui::FontId::proportional(14.0));
            center_cluster(ui, key_w, 24.0, |ui| {
                art::icon(ui, Icon::Key, 20.0, theme::text());
                ui.add_space(6.0);
                ui.label(
                    RichText::new("Key connected")
                        .color(theme::text_secondary())
                        .size(14.0),
                )
                .on_hover_text(t.togli_chiave);
            });
            if let Some(code) = &w.code {
                ui.add_space(8.0);
                let gap = ui.spacing().item_spacing.x;
                center_cluster(ui, 40.0 * 3.0 + gap * 2.0, 44.0, |ui| {
                    let copied = w
                        .copied
                        .is_some_and(|c| c.elapsed() < Duration::from_secs(3));
                    if art::icon_button(
                        ui,
                        Icon::Copy,
                        theme::accent(),
                        theme::on_accent(),
                        if copied { t.copiato } else { t.copia_codice },
                    )
                    .clicked()
                    {
                        ui.ctx().copy_text(code.text.clone());
                        w.copied = Some(Instant::now());
                    }
                    if art::icon_button(
                        ui,
                        Icon::Mail,
                        theme::bg_deep(),
                        theme::text(),
                        t.invia_email,
                    )
                    .on_hover_text(t.invia_email_aiuto)
                    .clicked()
                        && let Err(e) = open_mail(t, &code.text, &machine.0)
                    {
                        w.notice = Some(f1(t.posta_ko, e));
                    }
                    if art::icon_button(
                        ui,
                        Icon::Refresh,
                        theme::bg_deep(),
                        theme::text(),
                        t.nuovo_codice,
                    )
                    .on_hover_text(t.nuovo_codice_aiuto)
                    .clicked()
                    {
                        w.new_code.store(true, Ordering::Relaxed);
                    }
                });
                ui.add_space(6.0);
                ui.set_max_width((side + 72.0).min(ui.available_width()));
                let cols = (((side + 72.0) / 7.2) as usize).clamp(22, 48);
                ui.label(
                    RichText::new(grouped(&code.text, cols))
                        .font(egui::FontId::new(12.0, egui::FontFamily::Monospace))
                        .color(theme::text_secondary()),
                );
            }
            if let Some(n) = &w.notice {
                ui.add_space(6.0);
                ui.label(RichText::new(n).color(theme::accent()));
            }
        });
        if w.request.is_some() {
            Self::request_modal(t, &self.ctx, w, &machine.0);
        }
        self.ctx.request_repaint_after(Duration::from_millis(500));
    }

    /// La richiesta del tecnico, in primo piano: «Accetta» o «Rifiuta».
    fn request_modal(t: &Testi, ctx: &egui::Context, w: &mut Waiting, machine: &str) {
        let Some(r) = &mut w.request else { return };
        let left = r.view.answer_by.saturating_sub(server_now(r.offset));
        let mut answer = None;
        egui::Modal::new(egui::Id::unique("richiesta-tecnico"))
            .frame(
                egui::Frame::new()
                    .fill(theme::panel())
                    .stroke(egui::Stroke::new(2.0, theme::accent()))
                    .corner_radius(egui::CornerRadius::same(18))
                    .inner_margin(egui::Margin::same(24)),
            )
            .show(ctx, |ui| {
                ui.set_width(theme::modal_width(ctx, 520.0));
                ui.set_max_height((ctx.content_rect().height() - 48.0).max(200.0));
                theme::modal_body(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        art::icon(ui, Icon::Shield, 28.0, theme::accent())
                            .on_hover_text(t.richiesta);
                        ui.label(bold(r.view.technician.clone(), 28.0));
                        center_row(ui, 180.0, 22.0, |ui| {
                            ui.label(RichText::new(&r.view.technician_org).color(theme::muted()));
                            art::icon(ui, Icon::Check, 16.0, theme::ok())
                                .on_hover_text(t.verificato);
                        });
                        ui.label(bold(machine, 16.0))
                            .on_hover_text(f1(t.vuole_collegarsi, machine));
                    });
                    ui.add_space(12.0);
                    ui.vertical_centered(|ui| {
                        ui.horizontal(|ui| {
                            perm_tile(ui, Icon::Eye, theme::ok(), true, t.vedere, t.vedere_schermo);
                            if r.view.requested.control {
                                let mut on = r.control;
                                if perm_tile(
                                    ui,
                                    Icon::Cursor,
                                    theme::accent(),
                                    on,
                                    t.comandare,
                                    t.dopo_consenso,
                                ) {
                                    on = !on;
                                }
                                r.control = on;
                            }
                            if r.view.requested.files {
                                let mut on = r.files;
                                if perm_tile(
                                    ui,
                                    Icon::Folder,
                                    theme::info(),
                                    on,
                                    t.file,
                                    t.permetti_file,
                                ) {
                                    on = !on;
                                }
                                r.files = on;
                            }
                        });
                    });
                    ui.add_space(10.0);
                    if r.answered {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(t.apro_canale);
                        });
                        return;
                    }
                    ui.vertical_centered(|ui| {
                        center_row(ui, 72.0, 22.0, |ui| {
                            art::icon(ui, Icon::Clock, 16.0, theme::muted()).on_hover_text(f1(
                                t.rifiutata_tra,
                                format!("{}:{:02}", left / 60, left % 60),
                            ));
                            ui.label(
                                RichText::new(format!("{}:{:02}", left / 60, left % 60))
                                    .monospace()
                                    .color(theme::muted()),
                            );
                        });
                    });
                    ui.add_space(6.0);
                    let accept = |ui: &mut egui::Ui, r: &Request| {
                        ui.add(
                            theme::primary(t.accetta, 18.0)
                                .min_size(egui::vec2(ui.available_width(), 52.0)),
                        )
                        .clicked()
                        .then_some(Answer::Accept(Profile {
                            view: true,
                            control: r.control && r.view.requested.control,
                            files: r.files,
                        }))
                    };
                    let refuse = |ui: &mut egui::Ui| {
                        ui.add(
                            egui::Button::new((
                                egui::Atom::grow(),
                                bold(t.rifiuta, 17.0).color(theme::danger_text()),
                                egui::Atom::grow(),
                            ))
                            .min_size(egui::vec2(ui.available_width(), 52.0)),
                        )
                        .clicked()
                    };
                    if theme::stacked(ui, 420.0) {
                        if refuse(ui) {
                            answer = Some(Answer::Reject);
                        }
                        ui.add_space(6.0);
                        if let Some(a) = accept(ui, r) {
                            answer = Some(a);
                        }
                    } else {
                        ui.columns(2, |c| {
                            if refuse(&mut c[0]) {
                                answer = Some(Answer::Reject);
                            }
                            if let Some(a) = accept(&mut c[1], r) {
                                answer = Some(a);
                            }
                        });
                    }
                });
            });
        if let Some(a) = answer {
            if w.answers.try_send(a).is_ok() {
                r.answered = true;
            }
            if a == Answer::Reject {
                w.request = None;
            }
        }
    }
}

/// Perché la sessione è finita, nella lingua del cliente.
pub(crate) fn close_text(t: &Testi, reason: &ters_transport::CloseReason) -> String {
    use ters_transport::CloseReason as R;
    match reason {
        R::LocalEnd => t.fine_locale.into(),
        R::PeerClosed(_) => t.fine_tecnico.into(),
        R::KeyRemoved => t.fine_chiave.into(),
        R::Timeout => t.fine_silenzio.into(),
        R::Error(e) => f1(t.fine_errore, e),
        R::BrokerClosed(r) => format!("Closed by the broker: {r}"),
    }
}

/// Riga centrata di larghezza fissa (icone e testi corti).
fn center_row(ui: &mut egui::Ui, width: f32, height: f32, add: impl FnOnce(&mut egui::Ui)) {
    ui.allocate_ui_with_layout(
        egui::vec2(width.min(ui.available_width()), height),
        egui::Layout::left_to_right(egui::Align::Center),
        add,
    );
}

/// Gruppo della larghezza misurata: `vertical_centered` lo mette in asse.
fn center_cluster(ui: &mut egui::Ui, width: f32, height: f32, add: impl FnOnce(&mut egui::Ui)) {
    ui.allocate_ui_with_layout(
        egui::vec2(width.min(ui.available_width()), height),
        egui::Layout::left_to_right(egui::Align::Center),
        add,
    );
}

fn text_width(ui: &egui::Ui, text: &str, font: egui::FontId) -> f32 {
    ui.ctx()
        .fonts_mut(|f| f.layout_no_wrap(text.to_owned(), font, theme::text()))
        .size()
        .x
}

/// Riquadro di un permesso: icona grande, clic per accendere o spegnere.
/// Restituisce `true` se è stato premuto. Il vedere resta sempre acceso.
fn perm_tile(
    ui: &mut egui::Ui,
    icon: Icon,
    color: egui::Color32,
    on: bool,
    title: &str,
    tip: &str,
) -> bool {
    let fill = if on { theme::panel() } else { theme::bg_deep() };
    let stroke = if on { color } else { theme::line() };
    let resp = ui
        .add(
            egui::Button::new("")
                .fill(fill)
                .stroke(egui::Stroke::new(if on { 2.0 } else { 1.0 }, stroke))
                .corner_radius(egui::CornerRadius::same(14))
                .min_size(egui::vec2(112.0, 84.0)),
        )
        .on_hover_text(tip)
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let rect = resp.rect;
    let icon_rect = egui::Rect::from_center_size(
        rect.center() - egui::vec2(0.0, 10.0),
        egui::vec2(28.0, 28.0),
    );
    art::paint_icon(
        ui.painter(),
        icon_rect,
        icon,
        if on { color } else { theme::muted() },
    );
    ui.painter().text(
        rect.center() + egui::vec2(0.0, 22.0),
        egui::Align2::CENTER_CENTER,
        title,
        egui::FontId::proportional(12.0),
        if on { theme::text() } else { theme::muted() },
    );
    resp.clicked()
}

/// Testo a righe di `width` caratteri.
fn grouped(text: &str, width: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    chars
        .chunks(width.max(1))
        .map(|c| c.iter().collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Apre il programma di posta con il codice già scritto (indirizzo da
/// completare a cura del cliente).
fn open_mail(t: &Testi, code: &str, machine: &str) -> Result<(), String> {
    fn enc(s: &str) -> String {
        s.bytes()
            .map(|b| {
                if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                    (b as char).to_string()
                } else {
                    format!("%{b:02X}")
                }
            })
            .collect()
    }
    let subject = f1(t.email_oggetto, machine);
    let body = format!("{}\r\n\r\n{code}\r\n", f1(t.email_testo, machine));
    let url = format!("mailto:?subject={}&body={}", enc(&subject), enc(&body));
    let mut cmd = if cfg!(windows) {
        let mut c = std::process::Command::new("rundll32.exe");
        c.arg("url.dll,FileProtocolHandler");
        c
    } else if cfg!(target_os = "macos") {
        std::process::Command::new("open")
    } else {
        std::process::Command::new("xdg-open")
    };
    cmd.arg(url).spawn().map(|_| ()).map_err(|e| e.to_string())
}

impl eframe::App for ClientApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.poll();
        self.scan_keys();
        if self.ctx.input(|i| i.viewport().close_requested())
            && let Phase::Waiting(w) = &self.phase
        {
            w.stop.store(true, Ordering::Relaxed);
        }
        if let Phase::Session(v) = &mut self.phase {
            match v.draw(ui) {
                Some(EndChoice::New) => {
                    if self.identity.as_ref().is_some_and(|i| i.present()) {
                        self.start_waiting(None);
                    } else {
                        self.identity = None;
                        self.phase = key_phase(None);
                    }
                }
                Some(EndChoice::Exit) => self.ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                None => {}
            }
            return;
        }
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(theme::bg())
                    .inner_margin(egui::Margin::same(20)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    brand::paint_lockup(ui, 28.0);
                    ui.add_space(12.0);
                    ui.label(
                        RichText::new("Operator")
                            .color(theme::text_secondary())
                            .size(14.0),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        theme::theme_toggle(ui);
                    });
                });
                ui.add_space(8.0);
                theme::page(ui, |ui| match &self.phase {
                    Phase::Setup(e) => Self::draw_setup(ui, e),
                    Phase::Key { .. } => self.draw_key(ui),
                    Phase::Waiting(_) => self.draw_waiting(ui),
                    Phase::Session(_) => {}
                });
            });
    }
}

/// Ora attuale (secondi Unix).
fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0))
}

#[cfg(test)]
mod tests {
    use super::grouped;

    #[test]
    fn codice_a_righe_senza_perdere_caratteri() {
        let code = "TERS1-ABCDEFGHIJ";
        let g = grouped(code, 6);
        assert_eq!(g, "TERS1-\nABCDEF\nGHIJ");
        assert_eq!(g.replace('\n', ""), code);
    }
}
