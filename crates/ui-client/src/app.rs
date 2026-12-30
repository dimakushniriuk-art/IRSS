//! Finestra completa del programma del cliente, senza riga di comando:
//! chiave valida, codice breve, consenso completo o parziale, sessione e
//! riepilogo. Senza chiave valida la finestra non si apre.

use crate::collega::{self, OpenCustomer, OpeningStep, WindowAnswer, WindowControl, WindowUpdate};
use crate::config::Config;
use crate::rete::{self, MachineIdentity, Net};
use crate::session::{Front, ScreenMode, UserCmd, machine_session};
use crate::window::{ClientShared, EndChoice, SessionInfo, SessionView};
use eframe::egui;
use egui::RichText;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ters_industry_hwkey_client::HwKey;
use ters_industry_proto::ConsentGrant;
use ters_industry_transport::client_api::server_now;
use ters_industry_ui_common::art::{self, Icon};
use ters_industry_ui_common::testi::{self, Testi, f1};
use ters_industry_ui_common::{Recorder, bold, theme};
use tokio::sync::mpsc;

fn testo_chiesto(lang: &str, p: ters_industry_proto::Profile) -> String {
    let mut parts = Vec::new();
    if lang == "it" {
        parts.push("schermo");
        if p.control {
            parts.push("mouse e tastiera");
        }
        if p.files {
            parts.push("file");
        }
    } else {
        parts.push("screen");
        if p.control {
            parts.push("mouse and keyboard");
        }
        if p.files {
            parts.push("files");
        }
    }
    parts.join(", ")
}

/// Traduce gli avvisi della finestra, che arrivano in inglese dal collegamento.
fn window_text(t: &Testi, s: &str) -> String {
    match s {
        "No answer within 2 minutes: the request was refused." => t.tempo_scaduto.into(),
        "The request is no longer open." => t.richiesta_non_disponibile.into(),
        "You refused the connection." => t.collegamento_rifiutato.into(),
        "The code has expired. Here is a new one." => t.codice_scaduto.into(),
        "Time expired. The request closed." => t.tempo_scaduto.into(),
        "This computer is not authorized yet. Contact support." => t.non_autorizzato.into(),
        "Server not reachable. Check the network or contact IT." => t.server_ko_aiuto.into(),
        "identity rejected" => t.identita_rifiutata.into(),
        "Session ended." => t.sessione_finita.into(),
        "this computer is not authorized yet" => t.non_autorizzato.into(),
        other if other.starts_with(crate::collega::PC_DA_APPROVARE) => {
            ters_industry_ui_common::testi::f1(
                t.pc_da_approvare,
                &other[crate::collega::PC_DA_APPROVARE.len()..],
            )
        }
        other if other.starts_with("Ferma: ") => {
            ters_industry_ui_common::testi::f1(t.ferma_errore, &other["Ferma: ".len()..])
        }
        "code revoked" => {
            if t.lang == "it" {
                "Codice revocato. Il precedente non vale più.".into()
            } else {
                "Code revoked. The previous one no longer works.".into()
            }
        }
        "email draft opened" => {
            if t.lang == "it" {
                "Bozza email aperta. Controllare destinatario e invio.".into()
            } else {
                "E-mail draft opened. Check the recipient and send it yourself.".into()
            }
        }
        other => other.into(),
    }
}

/// Messaggi dalle attività di rete alla finestra.
enum Msg {
    Win(WindowUpdate),
    Started(Box<rete::Started>),
    Fail(String),
    Notes(Vec<String>),
    /// Coda comandi della sessione sul percorso servizio.
    ServizioCmds(mpsc::Sender<crate::session::UserCmd>),
}

/// Richiesta del tecnico in attesa della risposta del cliente.
struct Request {
    technician: String,
    org: String,
    company: String,
    customers: Vec<String>,
    answer_by: u64,
    offset: i64,
    request: [u8; 16],
    /// Permessi chiesti dal tecnico. Il cliente può solo ridurli.
    requested: ters_industry_proto::Profile,
    /// Consenso parziale: mouse, tastiera e file si accendono con un clic.
    partial: bool,
    mouse: bool,
    keyboard: bool,
    files: bool,
    /// Risposta data: si attende l'apertura del canale.
    answered: bool,
    /// Passo mostrato mentre le scelte restano ferme.
    opening: OpeningStep,
}

/// Attesa del tecnico con il codice in vista.
struct Waiting {
    /// `None`: collegamento in corso; `Some(Err)`: centralino non raggiungibile.
    online: Option<Result<(), String>>,
    shown: Option<String>,
    left: u64,
    request: Option<Request>,
    /// Il dialogo si apre solo dopo un gesto locale. La richiesta non ruba il fuoco.
    request_open: bool,
    /// Da quando il dialogo è aperto: ignora il gesto che l'ha aperto.
    request_opened: Option<Instant>,
    /// Vero solo dopo che mouse e tasti del gesto di apertura sono rilasciati.
    request_armed: bool,
    notice: Option<String>,
    copied: Option<Instant>,
    /// Codice visibile solo dopo «Mostra codice».
    reveal: bool,
    answers: mpsc::Sender<WindowAnswer>,
    refuse: Arc<Mutex<Option<[u8; 16]>>>,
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
    cfg_path: PathBuf,
    net: Option<Net>,
    /// Apertura della chiave fuori dal disegno della finestra.
    opening: Option<Receiver<Result<OpenCustomer, String>>>,
    phase: Phase,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    ctx: egui::Context,
    identity: Option<Arc<MachineIdentity>>,
    open: Option<Arc<OpenCustomer>>,
    last_scan: Instant,
    /// Testi della finestra (`it` o `en`).
    t: &'static Testi,
    /// Lingua della finestra.
    ui_lang: String,
    /// Tenuto da ogni sessione finché il suo registro non è salvato.
    busy: Arc<()>,
    /// Comandi verso il tubo chat del servizio, se quel percorso è attivo.
    servizio_cmds: Option<mpsc::Sender<crate::session::UserCmd>>,
    /// Ultimo aggiornamento riuscito dell'elenco bloccati.
    last_crl: Instant,
    /// Da quando l'elenco non si aggiorna, se il ricarico è fallito.
    crl_stale_since: Option<u64>,
}

fn key_phase(error: Option<String>) -> Phase {
    Phase::Key {
        found: Vec::new(),
        chosen: 0,
        error,
    }
}

impl ClientApp {
    /// Nuovo programma; `cfg` è il risultato della lettura della configurazione.
    pub fn new(
        rt: tokio::runtime::Handle,
        cfg: Result<Config, String>,
        cfg_path: PathBuf,
        ctx: egui::Context,
        busy: Arc<()>,
    ) -> Self {
        theme::set_cliente(true);
        theme::apply(&ctx);
        let (tx, rx) = channel();
        let (cfg, net, phase) = match cfg.and_then(|c| Net::from_config(&c).map(|n| (c, n))) {
            Ok((c, n)) => {
                crate::session::set_resume_secs(c.resume_secs);
                (Some(c), Some(n), key_phase(None))
            }
            Err(e) => (None, None, Phase::Setup(e)),
        };
        let ui_lang = cfg
            .as_ref()
            .map(|c| c.lingua_ui.clone())
            .unwrap_or_else(|| "en".into());
        ters_industry_ui_common::lingua::imposta(&ui_lang);
        let t = testi::ui(&ui_lang);
        let mut app = ClientApp {
            t,
            ui_lang,
            busy,
            rt,
            cfg,
            cfg_path,
            net,
            opening: None,
            phase,
            tx,
            rx,
            ctx,
            identity: None,
            open: None,
            last_scan: Instant::now() - Duration::from_secs(10),
            servizio_cmds: None,
            last_crl: Instant::now(),
            crl_stale_since: None,
        };
        app.scan_keys();
        app.try_open();
        app
    }

    /// Apre la chiave senza PIN appena è presente, fuori dal disegno.
    fn try_open(&mut self) {
        if self.open.is_some() {
            return;
        }
        if let Some(rx) = &self.opening {
            match rx.try_recv() {
                Ok(Ok(open)) => {
                    self.opening = None;
                    let many = matches!(&self.phase, Phase::Key { found, .. } if found.len() > 1);
                    if many {
                        if let Phase::Key { error, .. } = &mut self.phase {
                            *error = Some(
                                "TERS Industry: ci sono più chiavi inserite. Lasciane una sola. / TERS Industry: more than one key is inserted. Leave only one."
                                    .into(),
                            );
                        }
                        return;
                    }
                    if open.id.key.is_simulated() {
                        eprintln!("WARNING: simulated key, for development only.");
                    }
                    self.identity = Some(open.id.clone());
                    self.open = Some(Arc::new(open));
                    self.start_waiting(None);
                }
                Ok(Err(e)) => {
                    self.opening = None;
                    if let Phase::Key { error, .. } = &mut self.phase {
                        *error = Some(e);
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    if let Phase::Key { error, .. } = &mut self.phase {
                        *error = Some(
                            "TERS Industry: apertura della chiave in corso. / TERS Industry: opening the key."
                                .into(),
                        );
                    }
                    self.ctx.request_repaint();
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.opening = None;
                }
            }
            return;
        }
        let Phase::Key { found, chosen, .. } = &self.phase else {
            return;
        };
        if found.len() > 1 {
            if let Phase::Key { error, .. } = &mut self.phase {
                *error = Some(
                    "TERS Industry: ci sono più chiavi inserite. Lasciane una sola. / TERS Industry: more than one key is inserted. Leave only one."
                        .into(),
                );
            }
            return;
        }
        let Some(root) = found.get(*chosen).cloned() else {
            return;
        };
        let Some(net) = self.net.clone() else {
            return;
        };
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let _ = tx.send(collega::open_customer(&root, &net));
        });
        self.opening = Some(rx);
        if let Phase::Key { error, .. } = &mut self.phase {
            *error = Some(
                "TERS Industry: apertura della chiave in corso. / TERS Industry: opening the key."
                    .into(),
            );
        }
        self.ctx.request_repaint();
    }

    fn riprova_config(&mut self) {
        let cfg = Config::load(&self.cfg_path);
        match cfg.and_then(|c| Net::from_config(&c).map(|n| (c, n))) {
            Ok((c, n)) => {
                crate::session::set_resume_secs(c.resume_secs);
                self.ui_lang = c.lingua_ui.clone();
                ters_industry_ui_common::lingua::imposta(&self.ui_lang);
                self.t = testi::ui(&self.ui_lang);
                self.cfg = Some(c);
                self.net = Some(n);
                self.phase = key_phase(None);
                self.scan_keys();
                self.try_open();
            }
            Err(e) => self.phase = Phase::Setup(e),
        }
    }

    fn draw_crl_notice(&self, ui: &mut egui::Ui) {
        if let Some(net) = &self.net
            && let Ok(body) = net.crl.peek()
        {
            let when = utc_quando(body.next_update);
            let testo = if self.ui_lang == "it" {
                format!("TERS Industry: elenco bloccati valido fino a {when}")
            } else {
                format!("TERS Industry: blocked-key list valid until {when}")
            };
            egui::Panel::top("crl-valid").show(ui, |ui| {
                ui.label(RichText::new(testo).color(theme::MUTED()));
            });
        }
        let Some(since) = self.crl_stale_since else {
            return;
        };
        let when = utc_quando(since);
        egui::Panel::top("crl-stale").show(ui, |ui| {
            ui.label(
                RichText::new(if self.ui_lang == "it" {
                    format!("TERS Industry: elenco delle chiavi bloccate non aggiornato da {when}.")
                } else {
                    format!("TERS Industry: blocked-key list not updated since {when}.")
                })
                .color(theme::DANGER_TEXT()),
            );
        });
    }

    /// Rilegge l'elenco delle chiavi bloccate mentre il programma è aperto.
    fn refresh_crl(&mut self) {
        if self.last_crl.elapsed() < Duration::from_secs(2) {
            return;
        }
        self.last_crl = Instant::now();
        let (Some(net), Some(cfg)) = (self.net.as_mut(), self.cfg.as_ref()) else {
            return;
        };
        match net.reload_crl(&cfg.revoche) {
            Ok(()) => self.crl_stale_since = None,
            Err(_) => {
                if self.crl_stale_since.is_none() {
                    self.crl_stale_since = Some(
                        std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map(|d| d.as_secs())
                            .unwrap_or(0),
                    );
                }
            }
        }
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
            None => ters_industry_ui_common::removable_roots(),
        };
        let now = rete::find_machine_keys(&roots);
        if now != *found {
            let previous = found.get(*chosen).cloned();
            *found = now;
            *chosen = previous
                .and_then(|p| found.iter().position(|x| x == &p))
                .unwrap_or(0);
        }
    }

    fn files_dir(&self) -> PathBuf {
        let configured = self
            .cfg
            .as_ref()
            .map_or_else(crate::config::default_files_dir, Config::files_dir);
        ters_industry_ui_common::session_files_dir(configured)
    }

    /// Stop del cliente sul percorso servizio: Ferma, poi chiude l'attesa o la sessione.
    fn ferma_dal_cliente(&mut self) {
        match crate::servizio::ferma_se_pronto() {
            Ok(()) => {}
            Err(e) => {
                if let Phase::Waiting(w) = &mut self.phase {
                    w.notice = Some(format!("Ferma: {e}"));
                } else if let Phase::Session(v) = &mut self.phase {
                    v.mostra_ferma_errore(e);
                }
            }
        }
        if let Phase::Waiting(w) = &self.phase {
            w.stop.store(true, Ordering::Relaxed);
        } else if let Phase::Session(v) = &mut self.phase {
            v.chiudi_da_fuori();
        }
    }

    /// Collegamento al centralino e codice di assistenza.
    fn start_waiting(&mut self, notice: Option<String>) {
        let (Some(net), Some(open)) = (&self.net, &self.open) else {
            self.phase = key_phase(None);
            return;
        };
        let (answers, answers_rx) = mpsc::channel(4);
        let refuse = Arc::new(Mutex::new(None));
        let new_code = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(AtomicBool::new(false));
        ters_industry_input::watch_local_pointer();
        if crate::servizio::percorso_servizio() {
            ters_industry_input::arm_operator_stop(Duration::from_millis(
                self.cfg.as_ref().map_or(2000, |c| c.stop_hold_ms),
            ));
        }
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        let net = net.clone();
        let open = open.clone();
        let new_code_task = new_code.clone();
        let stop_task = stop.clone();
        let refuse_task = refuse.clone();
        self.rt.spawn(async move {
            let send = {
                let tx = tx.clone();
                let ctx = ctx.clone();
                Box::new(move |u: WindowUpdate| {
                    let _ = tx.send(Msg::Win(u));
                    ctx.request_repaint();
                }) as Box<dyn Fn(WindowUpdate) + Send + Sync>
            };
            if crate::servizio::percorso_servizio() {
                let send_ref = send;
                let stop_b = stop_task.clone();
                let (cmd_tx, mut cmd_rx) = mpsc::channel(64);
                let _ = tx.send(Msg::ServizioCmds(cmd_tx));
                let esito = tokio::task::spawn_blocking(move || {
                    crate::servizio::attendi_codice_e_chat(&stop_b, &*send_ref, &mut cmd_rx)
                })
                .await
                .unwrap_or_else(|e| Err(e.to_string()));
                match esito {
                    Ok(()) => {
                        let _ = tx.send(Msg::Win(WindowUpdate::Closed("Session ended.".into())));
                    }
                    Err(e) if e.contains("key removed") => {
                        let _ = tx.send(Msg::Win(WindowUpdate::KeyRemoved));
                    }
                    Err(e) if e == "stopped" => {}
                    Err(e) => {
                        let _ = tx.send(Msg::Fail(e));
                    }
                }
                ctx.request_repaint();
                return;
            }
            match collega::wait_for_window(
                net,
                open,
                WindowControl {
                    answers: answers_rx,
                    refuse: refuse_task,
                    new_code: new_code_task,
                    stop: stop_task,
                },
                send,
            )
            .await
            {
                Ok(s) => {
                    let _ = tx.send(Msg::Started(Box::new(s)));
                }
                Err(e) if e.contains("key removed") => {
                    let _ = tx.send(Msg::Win(WindowUpdate::KeyRemoved));
                }
                Err(e) if e == "stopped" => {}
                Err(e) => {
                    let _ = tx.send(Msg::Fail(e));
                }
            }
            ctx.request_repaint();
        });
        self.phase = Phase::Waiting(Box::new(Waiting {
            online: None,
            shown: None,
            left: 0,
            request: None,
            request_open: false,
            request_opened: None,
            request_armed: false,
            notice,
            copied: None,
            reveal: false,
            answers,
            refuse,
            new_code,
            stop,
        }));
    }

    fn poll(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Started(s) => {
                    let blocked = matches!(&self.phase, Phase::Waiting(w) if w
                        .refuse
                        .lock()
                        .map(|slot| *slot == Some(s.session_id))
                        .unwrap_or(false));
                    if blocked {
                        self.start_waiting(Some("You refused the connection.".into()));
                    } else {
                        self.start_session(*s);
                    }
                }
                Msg::ServizioCmds(tx) => self.servizio_cmds = Some(tx),
                Msg::Win(WindowUpdate::KeyRemoved) => {
                    self.identity = None;
                    self.open = None;
                    self.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                Msg::Fail(e) => {
                    if let Phase::Waiting(w) = &mut self.phase {
                        w.notice = Some(e);
                    } else if let Phase::Session(v) = &mut self.phase {
                        v.mostra_chiusura(e);
                    }
                }
                Msg::Win(WindowUpdate::Sessione { technician }) => {
                    self.start_session_servizio(technician);
                }
                Msg::Win(WindowUpdate::ChatLine(t)) => {
                    if let Phase::Session(v) = &self.phase {
                        v.push_chat(t);
                    }
                }
                Msg::Win(WindowUpdate::Closed(m)) => {
                    if let Phase::Waiting(w) = &mut self.phase {
                        w.request = None;
                        w.request_open = false;
                        w.request_opened = None;
                        w.request_armed = false;
                        w.notice = Some(window_text(self.t, &m));
                    } else if let Phase::Session(v) = &mut self.phase {
                        v.mostra_chiusura(window_text(self.t, &m));
                    }
                }
                Msg::Win(u) => {
                    let Phase::Waiting(w) = &mut self.phase else {
                        continue;
                    };
                    match u {
                        WindowUpdate::Online => w.online = Some(Ok(())),
                        WindowUpdate::Offline(e) => {
                            w.online = Some(Err(e));
                            w.shown = None;
                            w.request = None;
                            w.request_open = false;
                            w.request_opened = None;
                            w.request_armed = false;
                        }
                        WindowUpdate::Code { shown, left } => {
                            if w.shown.as_ref() != Some(&shown) {
                                w.copied = None;
                            }
                            w.shown = Some(shown);
                            w.left = left;
                        }
                        WindowUpdate::Request {
                            technician,
                            org,
                            company,
                            customers,
                            answer_by,
                            offset,
                            request,
                            requested,
                        } => {
                            w.request = Some(Request {
                                technician,
                                org,
                                company,
                                customers,
                                answer_by,
                                offset,
                                request,
                                requested,
                                partial: !requested.control || !requested.files,
                                mouse: false,
                                keyboard: false,
                                files: false,
                                answered: false,
                                opening: OpeningStep::Sending,
                            });
                            w.request_open = false;
                            w.request_opened = None;
                            w.request_armed = false;
                            w.notice = None;
                            // Avvisa senza portare la finestra davanti a chi sta scrivendo.
                            self.ctx.send_viewport_cmd(
                                egui::ViewportCommand::RequestUserAttention(
                                    egui::UserAttentionType::Informational,
                                ),
                            );
                        }
                        WindowUpdate::Opening { request, step } => {
                            if let Some(r) = w.request.as_mut()
                                && r.request == request
                            {
                                r.opening = step;
                            }
                        }
                        WindowUpdate::Closed(_)
                        | WindowUpdate::KeyRemoved
                        | WindowUpdate::Sessione { .. }
                        | WindowUpdate::ChatLine(_) => {}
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

    /// Sessione sul percorso servizio: chat, nome del tecnico, End. Schermo spento.
    fn start_session_servizio(&mut self, technician: String) {
        let Some(cmds) = self.servizio_cmds.clone() else {
            return;
        };
        let machine = self
            .identity
            .as_ref()
            .map(|i| i.machine.clone())
            .unwrap_or_default();
        let shared = Arc::new(Mutex::new(ClientShared {
            ctx: Some(self.ctx.clone()),
            ..Default::default()
        }));
        let info = SessionInfo {
            technician,
            technician_org: String::new(),
            machine,
            profile: ters_industry_proto::Profile {
                view: false,
                control: false,
                files: false,
            },
        };
        let mut view = SessionView::new(shared, cmds, info, &self.ui_lang);
        view.offer_new = true;
        self.phase = Phase::Session(Box::new(view));
    }

    /// Sessione accettata: schermo, mouse e tastiera (bloccati), chat e file.
    fn start_session(&mut self, s: rete::Started) {
        let (Some(cfg), Some(id)) = (&self.cfg, &self.identity) else {
            return;
        };
        let machine = id.machine.clone();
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
            Box::new(move || ters_industry_hwkey_client::presence_check(&id.key).is_ok())
        };
        crate::session::LOSSLESS.store(cfg.senza_perdita, Ordering::Relaxed);
        ters_industry_input::configure_hold(std::time::Duration::from_millis(cfg.stop_hold_ms));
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
            grant,
            ..
        } = s;
        // Rapporto PDF del tecnico: Documenti\Assistenza (o la cartella scelta).
        let report = ters_industry_ui_common::report::ReportContext {
            dir: cfg.reports_dir(),
            lang: lang.clone(),
            customer: id.customer.clone(),
            machine: id.machine.clone(),
            technician: format!("{} ({})", technician, s.technician_org),
            perms: ters_industry_ui_common::report::perms_text(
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
        hub.set_host_name(&technician);
        if let Ok(mut s) = shared.lock() {
            s.hub = Some(hub.clone());
        }
        if let (Some(net_inv), Some(open)) = (net.clone(), self.open.clone()) {
            self.rt.spawn(collega::watch_invites(
                collega::InviteLink {
                    net: net_inv,
                    open,
                    client: client.clone(),
                    token,
                    grant,
                    offset,
                    hub: hub.clone(),
                },
                shared.clone(),
            ));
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
                    ui_lang: self.ui_lang.clone(),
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
                next_anchor: n.next_anchor,
                crl: n.crl.snapshot(),
                cert: id.cert.clone(),
                signer: id.clone() as Arc<dyn ters_industry_core_crypto::Signer + Send + Sync>,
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
                    as Arc<
                        dyn Fn(ters_industry_screen::SessionWant) + Send + Sync,
                    >)
            };
            let front = Front {
                cmds,
                show,
                report: Some(report),
                files_ui,
                hub: Some(hub),
                session_ui,
                grant: Some(grant),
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
        let mut view = SessionView::new(session_shared, cmd_tx, info, &self.ui_lang);
        view.offer_new = true;
        self.phase = Phase::Session(Box::new(view));
    }

    fn draw_setup(&mut self, ui: &mut egui::Ui, error: &str) {
        let it = self.ui_lang == "it";
        ui.horizontal(|ui| {
            art::icon(ui, Icon::Alert, 28.0, theme::ACCENT());
            ui.vertical(|ui| {
                ui.label(theme::kicker(
                    if it {
                        "Configurazione"
                    } else {
                        "Configuration"
                    },
                    theme::ACCENT_TEXT(),
                ));
                ui.label(bold(
                    if it {
                        "Assistenza non configurata"
                    } else {
                        "Support is not configured"
                    },
                    28.0,
                ));
            });
        });
        ui.add_space(8.0);
        ui.label(RichText::new(error).color(theme::DANGER_TEXT()));
        ui.add_space(8.0);
        ui.label(if it {
            format!(
                "Mettere {} accanto al programma. Esempio:",
                crate::config::FILE_NAME
            )
        } else {
            format!(
                "Put {} next to the program. Example:",
                crate::config::FILE_NAME
            )
        });
        ui.code(
            "server = 203.0.113.10:4433\ncert-server = server.der\nradice = radice.anchor\nrevoche = revoche.crl\nchiave-registri = registri.pub\nlingua = en",
        );
        ui.add_space(8.0);
        if ui.button(if it { "Riprova" } else { "Retry" }).clicked() {
            self.riprova_config();
        }
    }

    fn draw_key(&mut self, ui: &mut egui::Ui) {
        let t = self.t;
        let Phase::Key { found, error, .. } = &self.phase else {
            return;
        };
        let found_empty = found.is_empty();
        let err = error.clone();
        let narrow = theme::stacked(ui, 560.0);
        ui.add_space(if narrow { 8.0 } else { 24.0 });
        ui.vertical_centered(|ui| {
            let side = if narrow { 88.0 } else { 120.0 };
            let (r, _) = ui.allocate_exact_size(egui::vec2(side, side), egui::Sense::hover());
            ui.painter().circle_filled(
                r.center(),
                side * 0.46,
                if found_empty {
                    theme::BG_DEEP()
                } else {
                    theme::ACCENT_SOFT()
                },
            );
            art::paint_icon(
                ui.painter(),
                r.shrink(side * 0.28),
                Icon::Key,
                if found_empty {
                    theme::MUTED()
                } else {
                    theme::ACCENT()
                },
            );
            ui.label(theme::kicker(t.assistenza_remota, theme::ACCENT_TEXT()));
            ui.label(bold(t.inserisci_chiave, if narrow { 26.0 } else { 34.0 }));
            art::icon(ui, Icon::Lock, 16.0, theme::MUTED()).on_hover_text(t.senza_chiave);
        });
        ui.add_space(8.0);
        ui.vertical_centered(|ui| {
            if let Some(e) = &err {
                ui.label(RichText::new(e).color(theme::DANGER_TEXT()));
            }
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new(t.chiave_da_sola).color(theme::MUTED()));
            });
        });
        self.try_open();
        self.ctx.request_repaint_after(Duration::from_millis(500));
    }

    fn draw_waiting(&mut self, ui: &mut egui::Ui) {
        let t = self.t;
        let machine = self
            .identity
            .as_ref()
            .map(|i| (i.machine.clone(), i.customer.clone()))
            .unwrap_or_default();
        let Phase::Waiting(w) = &mut self.phase else {
            return;
        };
        let left = w.left;
        ui.add_space(4.0);
        ui.vertical_centered(|ui| {
            let (dot, tip) = match &w.online {
                None => (theme::ACCENT(), t.mi_collego.to_string()),
                Some(Ok(())) => (theme::OK(), t.collegato.to_string()),
                Some(Err(e)) if e.starts_with(crate::collega::PC_DA_APPROVARE) => {
                    (theme::ACCENT(), t.pc_in_attesa.to_string())
                }
                Some(Err(e)) => (theme::DANGER(), window_text(t, e)),
            };
            center_row(ui, 56.0, 28.0, |ui| {
                theme::dot(ui, dot, 7.0);
                ui.label(RichText::new(tip).color(theme::MUTED()));
            });
            ui.add_space(16.0);
            match (&w.shown, &w.online) {
                (Some(_), _) if w.request.is_some() => {
                    art::icon(ui, Icon::Lock, 56.0, theme::MUTED()).on_hover_text(t.codice_usato);
                }
                (Some(_), _) if !w.reveal => {
                    ui.label(bold(t.macchina_pronta, 18.0));
                    ui.add_space(8.0);
                    if ui.button(t.mostra_codice).clicked() {
                        w.reveal = true;
                    }
                }
                (Some(code), _) => {
                    ui.label(theme::kicker(t.tuo_codice, theme::ACCENT_TEXT()));
                    ui.label(
                        RichText::new(code)
                            .font(egui::FontId::new(48.0, egui::FontFamily::Monospace))
                            .color(theme::TEXT()),
                    );
                    ui.add_space(8.0);
                    ui.label(bold(t.comunica_codice, 18.0));
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(f1(t.scade_tra, format!("{}:{:02}", left / 60, left % 60)))
                            .monospace()
                            .color(theme::MUTED()),
                    );
                }
                (None, Some(Err(e))) if e.starts_with(crate::collega::PC_DA_APPROVARE) => {
                    let codice = &e[crate::collega::PC_DA_APPROVARE.len()..];
                    ui.label(theme::kicker(t.codice_pc, theme::ACCENT_TEXT()));
                    ui.label(
                        RichText::new(codice)
                            .font(egui::FontId::new(36.0, egui::FontFamily::Monospace))
                            .color(theme::TEXT()),
                    );
                    ui.add_space(8.0);
                    ui.label(t.pc_da_approvare_aiuto);
                }
                (None, Some(Err(e))) => {
                    art::icon(ui, Icon::Alert, 48.0, theme::DANGER());
                    ui.label(RichText::new(window_text(t, e)).color(theme::DANGER_TEXT()));
                    ui.label(RichText::new(t.riprovo.replace(" ({})", "")).color(theme::MUTED()));
                }
                (None, _) => {
                    ui.spinner();
                    ui.label(t.mi_collego);
                }
            }
            ui.add_space(6.0);
            center_row(ui, 140.0, 24.0, |ui| {
                ui.label(bold(machine.0.clone(), 16.0));
                art::icon(ui, Icon::Check, 16.0, theme::OK()).on_hover_text(t.cert_verificato);
            });
            if let Some(code) = w.shown.clone()
                && w.request.is_none()
                && w.reveal
            {
                ui.add_space(8.0);
                center_row(ui, 136.0, 44.0, |ui| {
                    let copied = w
                        .copied
                        .is_some_and(|c| c.elapsed() < Duration::from_secs(3));
                    if art::icon_button(
                        ui,
                        Icon::Copy,
                        theme::ACCENT(),
                        theme::ON_ACCENT(),
                        if copied { t.copiato } else { t.copia_codice },
                    )
                    .clicked()
                    {
                        ui.ctx().copy_text(code.clone());
                        w.copied = Some(Instant::now());
                    }
                    if art::icon_button(
                        ui,
                        Icon::Refresh,
                        theme::BG_DEEP(),
                        theme::TEXT(),
                        t.nuovo_codice,
                    )
                    .on_hover_text(t.nuovo_codice_aiuto)
                    .clicked()
                    {
                        w.new_code.store(true, Ordering::Relaxed);
                    }
                });
                ui.add_space(6.0);
                center_row(ui, 220.0, 36.0, |ui| {
                    if ui.button(t.nascondi_codice).clicked() {
                        w.reveal = false;
                    }
                    if ui.button(t.revoca_codice).clicked() {
                        w.new_code.store(true, Ordering::Relaxed);
                        w.reveal = false;
                        w.shown = None;
                        w.notice = Some("code revoked".into());
                    }
                    if ui
                        .button(t.bozza_email)
                        .on_hover_text(t.invia_email_aiuto)
                        .clicked()
                    {
                        match open_mail(t, &code, &machine.0) {
                            Ok(()) => {
                                w.notice = Some("email draft opened".into());
                            }
                            Err(e) => w.notice = Some(f1(t.posta_ko, e)),
                        }
                    }
                });
                ui.label(
                    RichText::new(t.nascondi_non_revoca)
                        .small()
                        .color(theme::MUTED()),
                );
            }
            if let Some(n) = &w.notice {
                ui.add_space(6.0);
                ui.label(RichText::new(window_text(t, n)).color(theme::ACCENT_TEXT()));
            }
            if crate::servizio::percorso_servizio() {
                ui.add_space(8.0);
                let annulla = ui.add(
                    egui::Button::new(bold(t.annulla, 16.0)).min_size(egui::vec2(140.0, 36.0)),
                );
                if ters_industry_input::local_activation(
                    annulla.clicked(),
                    annulla.clicked_by(egui::PointerButton::Primary),
                ) {
                    if let Err(e) = crate::servizio::ferma_se_pronto() {
                        w.notice = Some(format!("Ferma: {e}"));
                    }
                    w.stop.store(true, Ordering::Relaxed);
                }
            }
            ui.add_space(8.0);
            art::icon(ui, Icon::Key, 18.0, theme::MUTED()).on_hover_text(t.togli_chiave);
        });
        if w.request.is_some() && !w.request_open {
            ui.add_space(10.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(t.richiesta).color(theme::ACCENT_TEXT()));
                if ui.button(t.apri_richiesta).clicked() {
                    w.request_open = true;
                    w.request_opened = Some(Instant::now());
                    w.request_armed = false;
                }
            });
        }
        if w.request.is_some() && w.request_open {
            Self::request_modal(t, &self.ctx, w, &machine.0);
        }
        self.ctx.request_repaint_after(Duration::from_millis(500));
    }

    /// La richiesta del tecnico, in primo piano: «Accetta» o «Rifiuta».
    fn request_modal(t: &Testi, ctx: &egui::Context, w: &mut Waiting, machine: &str) {
        let Some(r) = &mut w.request else { return };
        let left = r.answer_by.saturating_sub(server_now(r.offset));
        let mut answer = None;
        if !w.request_armed
            && w.request_opened
                .is_some_and(|at| at.elapsed() >= Duration::from_millis(300))
            && !ctx.input(|i| {
                i.pointer.any_down() || i.key_down(egui::Key::Enter) || i.key_down(egui::Key::Space)
            })
        {
            w.request_armed = true;
        }
        egui::Modal::new(egui::Id::unique("richiesta-tecnico"))
            .frame(
                egui::Frame::new()
                    .fill(theme::PANEL())
                    .stroke(egui::Stroke::new(2.0, theme::ACCENT()))
                    .corner_radius(egui::CornerRadius::same(18))
                    .inner_margin(egui::Margin::same(24)),
            )
            .show(ctx, |ui| {
                ui.set_width(theme::modal_width(ctx, 520.0));
                ui.set_max_height((ctx.content_rect().height() - 48.0).max(200.0));
                theme::modal_body(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        art::icon(ui, Icon::Shield, 28.0, theme::ACCENT())
                            .on_hover_text(t.richiesta);
                        ui.label(bold(r.technician.clone(), 28.0));
                        ui.label(
                            RichText::new(ters_industry_ui_common::testi::f2(
                                t.richiesta_da,
                                &r.technician,
                                machine,
                            ))
                            .color(theme::TEXT()),
                        );
                        center_row(ui, 180.0, 22.0, |ui| {
                            ui.label(RichText::new(&r.org).color(theme::MUTED()));
                            if r.company.is_empty() {
                                ui.label(
                                    RichText::new(t.azienda_non_verificata).color(theme::MUTED()),
                                );
                            } else {
                                ui.label(RichText::new(&r.company).color(theme::MUTED()));
                            }
                            if !r.customers.is_empty() {
                                ui.label(
                                    RichText::new(ters_industry_ui_common::testi::f1(
                                        t.clienti_tecnico,
                                        r.customers.join(", "),
                                    ))
                                    .color(theme::MUTED()),
                                );
                            }
                            art::icon(ui, Icon::Check, 16.0, theme::OK())
                                .on_hover_text(t.verificato);
                        });
                        ui.label(RichText::new(t.identita_presentata).color(theme::MUTED()));
                        ui.label(
                            RichText::new(format!(
                                "{}: {}",
                                if t.lang == "it" {
                                    "Il tecnico chiede"
                                } else {
                                    "The technician asks for"
                                },
                                testo_chiesto(t.lang, r.requested)
                            ))
                            .color(theme::MUTED()),
                        );
                        ui.label(RichText::new(t.non_riconosci).color(theme::MUTED()));
                    });
                    ui.add_space(12.0);
                    if r.answered {
                        ui.vertical_centered(|ui| {
                            ui.label(RichText::new(t.scelte_inviate).color(theme::MUTED()));
                            let mouse = if r.mouse { t.concessi } else { t.non_concessi };
                            let keyboard = if r.keyboard {
                                t.concessi
                            } else {
                                t.non_concessi
                            };
                            let files = if r.files { t.concessi } else { t.non_concessi };
                            let mut summary = t.riepilogo_scelte.to_string();
                            summary = summary.replacen("{}", mouse, 1);
                            summary = summary.replacen("{}", keyboard, 1);
                            summary = summary.replacen("{}", files, 1);
                            ui.label(RichText::new(summary).color(theme::MUTED()));
                            ui.spinner();
                            ui.label(match r.opening {
                                OpeningStep::Sending => t.invio_scelte,
                                OpeningStep::Verifying => t.verifica_canale,
                                OpeningStep::Ready => t.canale_pronto,
                            });
                            ui.add_space(8.0);
                            let stop = ui.add(
                                egui::Button::new(
                                    bold(t.rifiuta, 17.0).color(theme::DANGER_TEXT()),
                                )
                                .min_size(egui::vec2(ui.available_width(), 52.0)),
                            );
                            if w.request_armed
                                && ters_industry_input::local_activation(
                                    stop.clicked(),
                                    stop.clicked_by(egui::PointerButton::Primary),
                                )
                            {
                                answer = Some(WindowAnswer::Reject { request: r.request });
                            }
                        });
                        return;
                    }
                    if r.partial {
                        ui.vertical_centered(|ui| {
                            ui.label(RichText::new(t.solo_schermo_premessa).color(theme::MUTED()));
                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                perm_tile(
                                    ui,
                                    Icon::Eye,
                                    theme::OK(),
                                    true,
                                    t.vedere,
                                    t.vedere_schermo,
                                );
                                if r.requested.control
                                    && perm_tile(
                                        ui,
                                        Icon::Cursor,
                                        theme::ACCENT(),
                                        r.mouse,
                                        t.mouse,
                                        t.mouse,
                                    )
                                {
                                    r.mouse = !r.mouse;
                                }
                                if r.requested.control
                                    && perm_tile(
                                        ui,
                                        Icon::Cursor,
                                        theme::ACCENT(),
                                        r.keyboard,
                                        t.tastiera,
                                        t.tastiera,
                                    )
                                {
                                    r.keyboard = !r.keyboard;
                                }
                                if r.requested.files
                                    && perm_tile(
                                        ui,
                                        Icon::Folder,
                                        theme::INFO(),
                                        r.files,
                                        t.file,
                                        t.trasferimento_file,
                                    )
                                {
                                    r.files = !r.files;
                                }
                            });
                        });
                    } else {
                        ui.vertical_centered(|ui| {
                            ui.label(
                                RichText::new(t.consenti_completo_aiuto).color(theme::MUTED()),
                            );
                        });
                    }
                    ui.add_space(10.0);
                    ui.vertical_centered(|ui| {
                        center_row(ui, 72.0, 22.0, |ui| {
                            art::icon(ui, Icon::Clock, 16.0, theme::MUTED()).on_hover_text(f1(
                                t.rifiutata_tra,
                                format!("{}:{:02}", left / 60, left % 60),
                            ));
                            ui.label(
                                RichText::new(format!("{}:{:02}", left / 60, left % 60))
                                    .monospace()
                                    .color(theme::MUTED()),
                            );
                        });
                    });
                    ui.add_space(6.0);
                    let consenso_label = if !r.partial {
                        t.consenti_completo
                    } else if !r.mouse && !r.keyboard && !r.files {
                        t.condividi_solo_schermo
                    } else if r.files && !r.mouse && !r.keyboard {
                        t.condividi_schermo_file
                    } else {
                        t.condividi_scelte
                    };
                    let consenti = ui.add(
                        theme::primary(consenso_label, 18.0)
                            .min_size(egui::vec2(ui.available_width(), 52.0)),
                    );
                    if w.request_armed
                        && ters_industry_input::local_activation(
                            consenti.clicked(),
                            consenti.clicked_by(egui::PointerButton::Primary),
                        )
                    {
                        let grant = crate::collega::riduci_al_chiesto(
                            if r.partial || !crate::servizio::completo_ammesso() {
                                ConsentGrant {
                                    complete: false,
                                    mouse: r.mouse,
                                    keyboard: r.keyboard,
                                    files: r.files,
                                }
                            } else {
                                ConsentGrant::COMPLETE
                            },
                            r.requested,
                        );
                        answer = Some(WindowAnswer::Accept {
                            request: r.request,
                            grant,
                        });
                    }
                    ui.add_space(6.0);
                    if r.requested.control || r.requested.files {
                        let parziale = ui.add(
                            egui::Button::new(bold(t.parziale, 16.0))
                                .min_size(egui::vec2(ui.available_width(), 44.0)),
                        );
                        if w.request_armed
                            && ters_industry_input::local_activation(
                                parziale.clicked(),
                                parziale.clicked_by(egui::PointerButton::Primary),
                            )
                        {
                            r.partial = !r.partial;
                        }
                    }
                    ui.add_space(6.0);
                    let rifiuta = ui.add(
                        egui::Button::new(bold(t.rifiuta, 17.0).color(theme::DANGER_TEXT()))
                            .min_size(egui::vec2(ui.available_width(), 52.0)),
                    );
                    if w.request_armed
                        && ters_industry_input::local_activation(
                            rifiuta.clicked(),
                            rifiuta.clicked_by(egui::PointerButton::Primary),
                        )
                    {
                        answer = Some(WindowAnswer::Reject { request: r.request });
                    }
                });
            });
        if let Some(a) = answer {
            if matches!(a, WindowAnswer::Reject { .. }) {
                if let Ok(mut slot) = w.refuse.lock() {
                    *slot = Some(a.request());
                }
                w.request = None;
                w.request_open = false;
                w.request_opened = None;
                w.request_armed = false;
            } else if w.answers.try_send(a).is_ok() {
                r.answered = true;
                r.opening = OpeningStep::Sending;
            }
        }
    }
}

/// Perché la sessione è finita, nella lingua del cliente.
pub(crate) fn close_text(t: &Testi, reason: &ters_industry_transport::CloseReason) -> String {
    use ters_industry_transport::CloseReason as R;
    match reason {
        R::LocalEnd => t.fine_locale.into(),
        R::PeerClosed(_) => t.fine_tecnico.into(),
        R::KeyRemoved => t.fine_chiave.into(),
        R::Timeout => t.fine_silenzio.into(),
        R::Error(e) => f1(t.fine_errore, e),
        R::BrokerClosed(r) => f1(t.fine_centralino, r),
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
    let fill = if on { theme::PANEL() } else { theme::BG_DEEP() };
    let stroke = if on { color } else { theme::LINE() };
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
        if on { color } else { theme::MUTED() },
    );
    ui.painter().text(
        rect.center() + egui::vec2(0.0, 22.0),
        egui::Align2::CENTER_CENTER,
        title,
        egui::FontId::proportional(12.0),
        if on { theme::TEXT() } else { theme::MUTED() },
    );
    resp.clicked()
}

/// Testo a righe di `width` caratteri.
#[allow(dead_code)]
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
#[allow(dead_code)]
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
        self.refresh_crl();
        if crate::servizio::percorso_servizio() {
            ters_industry_input::poll_operator_stop();
            if ters_industry_input::operator_stop_requested() {
                self.ferma_dal_cliente();
                ters_industry_input::clear_operator_stop();
            }
        }
        if self.ctx.input(|i| i.viewport().close_requested()) {
            let servizio = crate::servizio::percorso_servizio();
            if let Phase::Waiting(w) = &mut self.phase {
                if servizio && let Err(e) = crate::servizio::ferma_se_pronto() {
                    w.notice = Some(format!("Ferma: {e}"));
                }
                w.stop.store(true, Ordering::Relaxed);
            }
        }
        self.draw_crl_notice(ui);
        if let Phase::Session(v) = &mut self.phase {
            match v.draw(ui) {
                Some(EndChoice::New) => {
                    if self.identity.as_ref().is_some_and(|i| i.present()) {
                        self.start_waiting(None);
                    } else {
                        self.identity = None;
                        self.open = None;
                        self.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
                Some(EndChoice::Exit) => self.ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                None => {}
            }
            self.ctx.request_repaint_after(Duration::from_secs(2));
            return;
        }
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(theme::BG())
                    .inner_margin(egui::Margin::same(20)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    art::icon(ui, Icon::Logo, 28.0, theme::TEXT());
                    ui.label(bold("TERS Industry", 20.0));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        theme::theme_toggle(ui);
                        let mut lang = self.ui_lang.clone();
                        egui::ComboBox::from_id_salt("lingua-ui")
                            .selected_text(if lang == "it" { "Italiano" } else { "English" })
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut lang, "en".into(), "English");
                                ui.selectable_value(&mut lang, "it".into(), "Italiano");
                            });
                        if lang != self.ui_lang {
                            self.ui_lang = lang;
                            ters_industry_ui_common::lingua::imposta(&self.ui_lang);
                            self.t = testi::ui(&self.ui_lang);
                        }
                    });
                });
                ui.add_space(8.0);
                let setup = match &self.phase {
                    Phase::Setup(e) => Some(e.clone()),
                    _ => None,
                };
                theme::page(ui, |ui| {
                    if let Some(e) = setup {
                        self.draw_setup(ui, &e);
                        return;
                    }
                    match &self.phase {
                        Phase::Setup(_) => {}
                        Phase::Key { .. } => self.draw_key(ui),
                        Phase::Waiting(_) => self.draw_waiting(ui),
                        Phase::Session(_) => {}
                    }
                });
            });
        self.ctx.request_repaint_after(Duration::from_secs(2));
    }
}

/// Ora attuale (secondi Unix).
fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0))
}

/// Data e ora UTC, senza dipendenze in più.
fn utc_quando(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let tod = secs % 86_400;
    let h = tod / 3_600;
    let m = (tod % 3_600) / 60;
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if mo <= 2 { y + 1 } else { y };
    format!("{y:04}-{mo:02}-{d:02} {h:02}:{m:02} UTC")
}

#[cfg(test)]
mod tests {
    use super::grouped;
    use ters_industry_proto::ConsentGrant;

    #[test]
    fn codice_a_righe_senza_perdere_caratteri() {
        let code = "K7M4X9PR";
        let g = grouped(code, 4);
        assert_eq!(g, "K7M4\nX9PR");
        assert_eq!(g.replace('\n', ""), code);
    }

    #[test]
    fn avviso_elenco_mostra_da_quando() {
        assert_eq!(super::utc_quando(0), "1970-01-01 00:00 UTC");
        assert_eq!(super::utc_quando(1_767_000_000), "2025-12-29 09:20 UTC");
    }

    #[test]
    fn consenso_non_supera_quanto_chiesto() {
        let asked = ters_industry_proto::Profile::VIEW_ONLY;
        let grant = crate::collega::riduci_al_chiesto(ConsentGrant::COMPLETE, asked);
        assert!(!grant.complete && !grant.mouse && !grant.keyboard && !grant.files);
        let asked = ters_industry_proto::Profile {
            view: true,
            control: true,
            files: false,
        };
        let grant = crate::collega::riduci_al_chiesto(ConsentGrant::COMPLETE, asked);
        assert!(!grant.files);
        assert!(grant.mouse && grant.keyboard);
    }
}
