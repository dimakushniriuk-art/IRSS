//! Finestra completa del programma del cliente, senza riga di comando:
//! chiave valida, codice breve, consenso completo o parziale, sessione e
//! riepilogo. Senza chiave valida la finestra non si apre.

use crate::collega::{self, OpenCustomer, OpeningStep, WindowAnswer, WindowControl, WindowUpdate};
use crate::config::Config;
use crate::finestre::{self, Modo};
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
use ters_industry_ui_common::forma;
use ters_industry_ui_common::lingua::t as tr;
use ters_industry_ui_common::scena::{self, Anello};
use ters_industry_ui_common::testi::{self, Testi, f1};
use ters_industry_ui_common::{Recorder, art, aspetto, bold, theme};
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
        aspetto::carica(&ctx, "cliente");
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
            last_crl: Instant::now(),
            crl_stale_since: None,
        };
        app.scan_keys();
        app.try_open();
        app
    }

    /// Schermata di prova per la vetrina, senza chiave né rete.
    #[cfg(debug_assertions)]
    pub(crate) fn vetrina(&mut self, fase: &str, vista: Option<SessionView>) {
        self.ui_lang = "it".into();
        self.t = testi::ui("it");
        if let Some(v) = vista {
            self.phase = Phase::Session(Box::new(v));
            return;
        }
        if fase == "chiave" {
            self.phase = key_phase(None);
            return;
        }
        let (answers, _) = mpsc::channel(4);
        let chiede = matches!(fase, "arriva" | "consenti" | "parziale");
        self.phase = Phase::Waiting(Box::new(Waiting {
            online: Some(if fase == "rete" {
                Err("Server not reachable. Check the network or contact IT.".into())
            } else {
                Ok(())
            }),
            shown: (fase != "rete").then(|| "K7P4M2QX".into()),
            left: 552,
            request: chiede.then(|| Request {
                technician: "Dima Kushniriuk".into(),
                org: "Assistenza tecnica".into(),
                company: "Azienda Esempio".into(),
                customers: Vec::new(),
                answer_by: u64::try_from(unix_now()).unwrap_or(0) + 108,
                offset: 0,
                request: [0; 16],
                requested: ters_industry_proto::Profile::FULL,
                partial: fase == "parziale",
                mouse: false,
                keyboard: false,
                files: true,
                answered: false,
                opening: OpeningStep::Sending,
            }),
            request_open: fase != "arriva",
            request_opened: Some(Instant::now()),
            request_armed: false,
            notice: None,
            copied: None,
            reveal: fase == "codice",
            answers,
            refuse: Arc::new(Mutex::new(None)),
            new_code: Arc::new(AtomicBool::new(false)),
            stop: Arc::new(AtomicBool::new(false)),
        }));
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

    /// Elenco delle chiavi bloccate: scadenza, o da quando non si aggiorna.
    fn draw_crl_notice(&self, ui: &mut egui::Ui) {
        let it = self.ui_lang == "it";
        if let Some(since) = self.crl_stale_since {
            let when = utc_quando(since);
            ui.label(
                RichText::new(if it {
                    format!("Elenco delle chiavi bloccate non aggiornato da {when}.")
                } else {
                    format!("Blocked-key list not updated since {when}.")
                })
                .size(12.0)
                .color(theme::danger_text()),
            );
        } else if let Some(net) = &self.net
            && let Ok(body) = net.crl.peek()
        {
            let when = utc_quando(body.next_update);
            ui.label(
                RichText::new(if it {
                    format!("Elenco bloccati valido fino a {when}")
                } else {
                    format!("Blocked-key list valid until {when}")
                })
                .size(12.0)
                .color(theme::muted()),
            );
        }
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
                let aperta = {
                    let tx = tx.clone();
                    let ctx = ctx.clone();
                    move |a: crate::servizio::Aperta| {
                        let t = a.presa.tecnico.clone();
                        let _ = tx.send(Msg::Started(Box::new(rete::Started {
                            technician: t.nome,
                            technician_org: t.azienda,
                            channel: a.presa.into(),
                            client: None,
                            servizio: Some(a.novita),
                            profile: t.consenso.profile(),
                            session_id: t.sessione,
                            token: [0; 16],
                            offset: 0,
                            grant: t.consenso,
                        })));
                        ctx.request_repaint();
                    }
                };
                while !stop_task.load(Ordering::Relaxed) {
                    let s = stop_task.clone();
                    let linea =
                        tokio::task::spawn_blocking(move || crate::servizio::collega(&s)).await;
                    let esito = match linea.unwrap_or_else(|e| Err(e.to_string())) {
                        Ok(l) => {
                            crate::servizio::segui(l, &stop_task, &new_code_task, &*send, &aperta)
                                .await
                        }
                        Err(e) => Err(e),
                    };
                    match esito {
                        // La sessione mostra da sé com'è finita.
                        Ok(()) => return,
                        Err(e) if e == "stopped" => return,
                        Err(e) if e.contains("key removed") => {
                            send(WindowUpdate::KeyRemoved);
                            return;
                        }
                        Err(e) => {
                            send(WindowUpdate::Offline(e));
                            tokio::time::sleep(Duration::from_secs(2)).await;
                        }
                    }
                }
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
                                partial: false,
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
                        WindowUpdate::Closed(_) | WindowUpdate::KeyRemoved => {}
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
            servizio,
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
        if let (Some(novita), crate::session::Canale::Servizio(p)) = (servizio, &channel) {
            self.rt.spawn(crate::servizio::segui_colleghi(
                novita,
                p.uscita().clone(),
                hub.clone(),
                self.ui_lang.clone(),
                shared.clone(),
                rec.clone(),
            ));
        }
        if let (Some(net_inv), Some(open), Some(client)) =
            (net.clone(), self.open.clone(), client.clone())
        {
            self.rt.spawn(collega::watch_invites(
                collega::InviteLink {
                    net: net_inv,
                    open,
                    client,
                    token,
                    grant,
                    offset,
                    hub: hub.clone(),
                },
                shared.clone(),
            ));
        }
        if let (Some(net), Some(client)) = (net.clone(), client.clone()) {
            self.rt.spawn(rete::watch_party(
                rete::PartyLink {
                    net,
                    id: id.clone(),
                    client,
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
            // Col servizio il rientro lo fa la rete.
            let rejoin = net
                .zip(client.clone())
                .map(|(n, client)| crate::session::Rejoin {
                    client,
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
                &logs_dir,
            )
            .await;
            if let Some(c) = client {
                c.shutdown().await;
            }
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
        ui.label(bold(
            if it {
                "Assistenza non configurata"
            } else {
                "Support is not configured"
            },
            20.0,
        ));
        ui.label(RichText::new(error).color(theme::danger_text()));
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
        ui.add_space(12.0);
        if ui
            .add(forma::primario(if it { "Riprova" } else { "Retry" }, 40.0))
            .clicked()
        {
            self.riprova_config();
        }
    }

    fn draw_key(&mut self, ui: &mut egui::Ui) {
        let t = self.t;
        let Phase::Key { found, error, .. } = &self.phase else {
            return;
        };
        let vuota = found.is_empty();
        let err = error.clone();
        ui.vertical_centered(|ui| {
            ui.label(bold(t.inserisci_chiave, 24.0));
            ui.label(RichText::new(t.assistenza_remota).color(theme::muted()));
            let r = archi(ui, if vuota { 2.36 } else { 1.7 });
            chiave(
                ui.painter(),
                r.center(),
                if vuota {
                    theme::muted()
                } else {
                    theme::accent()
                },
            );
            if let Some(e) = &err {
                ui.label(RichText::new(e).color(theme::danger_text()));
            }
            ui.label(RichText::new(t.chiave_da_sola).color(theme::muted()));
            ui.label(
                RichText::new(t.senza_chiave)
                    .size(12.0)
                    .color(theme::muted()),
            );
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
        if w.request.is_some() && w.request_open {
            Self::richiesta(t, ui, w, &machine.0);
            self.ctx.request_repaint_after(Duration::from_millis(250));
            return;
        }
        let left = w.left;
        ui.vertical_centered(|ui| {
            let approvare =
                matches!(&w.online, Some(Err(e)) if e.starts_with(crate::collega::PC_DA_APPROVARE));
            let titolo = if let Some(r) = &w.request {
                testi::f1(tr("{} wants to help you"), &r.technician)
            } else if approvare {
                t.pc_in_attesa.to_owned()
            } else if matches!(&w.online, Some(Err(_))) {
                tr("The server does not answer").to_owned()
            } else if w.shown.is_some() && w.reveal {
                tr("Read this code to the technician").to_owned()
            } else if w.shown.is_some() {
                tr("Ready for support").to_owned()
            } else {
                t.mi_collego.to_owned()
            };
            ui.label(bold(titolo, 24.0));
            ui.label(RichText::new(format!("{} · {}", machine.1, machine.0)).color(theme::muted()))
                .on_hover_text(t.cert_verificato);
            ui.add_space(8.0);
            let r = archi(ui, if w.shown.is_some() { 2.36 } else { 1.2 });
            let grande = |testo: &str, size: f32| {
                ui.painter().text(
                    r.center(),
                    egui::Align2::CENTER_CENTER,
                    testo,
                    forma::forte(size),
                    theme::text(),
                )
            };
            if let Some(q) = &w.request {
                grande(&iniziali(&q.technician), 44.0);
            } else if let (Some(code), true) = (&w.shown, w.reveal) {
                let q = grande(&in_bella(code), 44.0);
                let resp = ui.interact(q, ui.scope_id().with("codice"), egui::Sense::hover());
                art::accessibile(ui, &resp, code);
            } else if w.shown.is_some() {
                let q = egui::Rect::from_center_size(r.center(), egui::vec2(170.0, 44.0));
                if ui.put(q, forma::primario(t.mostra_codice, 44.0)).clicked() {
                    w.reveal = true;
                }
            } else if approvare && let Some(Err(e)) = &w.online {
                grande(&e[crate::collega::PC_DA_APPROVARE.len()..], 32.0);
            }
            ui.add_space(12.0);
            if w.request.is_some() {
                let apri = ui
                    .add(forma::primario(t.apri_richiesta, 46.0).min_size(egui::vec2(220.0, 46.0)));
                if apri.clicked() {
                    w.request_open = true;
                    w.request_opened = Some(Instant::now());
                    w.request_armed = false;
                }
            } else if let Some(code) = w.shown.clone()
                && w.reveal
            {
                riga_centrata(ui, "azioni-codice", |ui| {
                    let copied = w
                        .copied
                        .is_some_and(|c| c.elapsed() < Duration::from_secs(3));
                    let nome = if copied { t.copiato } else { tr("Copy code") };
                    if ui.add(forma::primario(nome, 40.0)).clicked() {
                        ui.ctx().copy_text(code.clone());
                        w.copied = Some(Instant::now());
                    }
                    if ui
                        .add(forma::normale(tr("New code"), 40.0))
                        .on_hover_text(t.nuovo_codice_aiuto)
                        .clicked()
                    {
                        w.new_code.store(true, Ordering::Relaxed);
                    }
                });
                ui.add_space(4.0);
                riga_centrata(ui, "altre-azioni-codice", |ui| {
                    let piatto = |s: &str| {
                        egui::Button::new(RichText::new(s).size(13.0).color(theme::accent_text()))
                            .frame(false)
                    };
                    if ui
                        .add(piatto(t.nascondi_codice))
                        .on_hover_text(t.nascondi_non_revoca)
                        .clicked()
                    {
                        w.reveal = false;
                    }
                    if ui.add(piatto(t.revoca_codice)).clicked() {
                        w.new_code.store(true, Ordering::Relaxed);
                        w.reveal = false;
                        w.shown = None;
                        w.notice = Some("code revoked".into());
                    }
                    if ui
                        .add(piatto(t.bozza_email))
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
                    RichText::new(f1(t.scade_tra, format!("{}:{:02}", left / 60, left % 60)))
                        .color(theme::muted()),
                );
            }
            ui.add_space(12.0);
            match &w.online {
                Some(Err(_)) if approvare => {
                    ui.label(RichText::new(t.pc_da_approvare_aiuto).color(theme::muted()));
                }
                Some(Err(e)) => {
                    ui.label(RichText::new(window_text(t, e)).color(theme::danger_text()));
                    ui.label(RichText::new(t.riprovo.replace(" ({})", "")).color(theme::muted()));
                }
                _ => {
                    riga_centrata(ui, "nessuno-vede", |ui| {
                        theme::dot(ui, theme::ok(), 4.0);
                        ui.label(bold(tr("Nobody sees your screen"), 14.0).color(theme::ok_text()));
                    });
                    ui.label(
                        RichText::new(tr(
                            "When the technician connects we ask for your permission.",
                        ))
                        .color(theme::muted()),
                    );
                }
            }
            if let Some(n) = &w.notice {
                ui.add_space(6.0);
                ui.label(RichText::new(window_text(t, n)).color(theme::accent_text()));
            }
            ui.add_space(8.0);
            ui.label(
                RichText::new(t.togli_chiave)
                    .size(12.0)
                    .color(theme::muted()),
            );
        });
        self.ctx.request_repaint_after(Duration::from_millis(500));
    }

    /// La richiesta del tecnico: tre scelte con lo stesso peso, e la scelta fine.
    fn richiesta(t: &Testi, ui: &mut egui::Ui, w: &mut Waiting, machine: &str) {
        let ctx = ui.ctx().clone();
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
        let armata = w.request_armed;
        let vale = |resp: &egui::Response| {
            armata
                && ters_industry_input::local_activation(
                    resp.clicked(),
                    resp.clicked_by(egui::PointerButton::Primary),
                )
        };
        ui.horizontal(|ui| {
            let (q, _) = ui.allocate_exact_size(egui::vec2(84.0, 72.0), egui::Sense::hover());
            forma::segno(ui.painter(), q.expand(8.0), 5.0);
            ui.painter().text(
                q.center(),
                egui::Align2::CENTER_CENTER,
                iniziali(&r.technician),
                forma::forte(18.0),
                theme::text(),
            );
            ui.add_space(8.0);
            ui.vertical(|ui| {
                ui.label(bold(
                    testi::f1(tr("{} wants to help you"), &r.technician),
                    20.0,
                ));
                let azienda = if r.company.is_empty() {
                    t.azienda_non_verificata
                } else {
                    &r.company
                };
                ui.label(format!("{} · {azienda}", r.org));
                if !r.customers.is_empty() {
                    ui.label(
                        RichText::new(f1(t.clienti_tecnico, r.customers.join(", ")))
                            .size(12.0)
                            .color(theme::muted()),
                    );
                }
            });
        });
        ui.add_space(4.0);
        ui.label(
            RichText::new(t.identita_presentata)
                .size(12.0)
                .color(theme::muted()),
        );
        ui.add_space(12.0);
        if r.answered {
            let si = |b: bool| if b { t.concessi } else { t.non_concessi };
            let mut summary = t.riepilogo_scelte.to_string();
            for v in [si(r.mouse), si(r.keyboard), si(r.files)] {
                summary = summary.replacen("{}", v, 1);
            }
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(match r.opening {
                    OpeningStep::Sending => t.invio_scelte,
                    OpeningStep::Verifying => t.verifica_canale,
                    OpeningStep::Ready => t.canale_pronto,
                });
            });
            ui.label(RichText::new(summary).color(theme::muted()));
            ui.add_space(12.0);
            if vale(&scelta(ui, t.rifiuta, tr("They see nothing"))) {
                answer = Some(WindowAnswer::Reject { request: r.request });
            }
        } else {
            ui.label(bold(
                testi::f1(tr("What can they do on {}?"), machine),
                14.0,
            ));
            ui.add_space(4.0);
            ui.spacing_mut().item_spacing.y = 8.0;
            let di_piu = r.requested.control || r.requested.files;
            let mut concede = None;
            if r.partial {
                ui.label(RichText::new(t.solo_schermo_premessa).color(theme::muted()));
                if r.requested.control {
                    forma::spunta(ui, &mut r.mouse, t.mouse);
                    forma::spunta(ui, &mut r.keyboard, t.tastiera);
                }
                if r.requested.files {
                    forma::spunta(ui, &mut r.files, t.trasferimento_file);
                }
                let nome = if !r.mouse && !r.keyboard && !r.files {
                    t.condividi_solo_schermo
                } else if r.files && !r.mouse && !r.keyboard {
                    t.condividi_schermo_file
                } else {
                    t.condividi_scelte
                };
                let cosa = testo_chiesto(
                    t.lang,
                    ters_industry_proto::Profile {
                        view: true,
                        control: r.mouse || r.keyboard,
                        files: r.files,
                    },
                );
                if vale(&scelta(ui, nome, &cosa)) {
                    concede = Some(ConsentGrant {
                        complete: false,
                        mouse: r.mouse,
                        keyboard: r.keyboard,
                        files: r.files,
                    });
                }
            } else {
                if di_piu
                    && crate::servizio::completo_ammesso()
                    && vale(&scelta(
                        ui,
                        tr("Allow everything"),
                        tr("They see the screen, use mouse and keyboard, exchange files"),
                    ))
                {
                    (r.mouse, r.keyboard, r.files) =
                        (r.requested.control, r.requested.control, r.requested.files);
                    concede = Some(ConsentGrant::COMPLETE);
                }
                if vale(&scelta(
                    ui,
                    tr("Only see the screen"),
                    tr("They see the screen, only you use the PC"),
                )) {
                    concede = Some(ConsentGrant {
                        complete: false,
                        mouse: false,
                        keyboard: false,
                        files: false,
                    });
                }
            }
            if let Some(g) = concede {
                answer = Some(WindowAnswer::Accept {
                    request: r.request,
                    grant: crate::collega::riduci_al_chiesto(g, r.requested),
                });
            }
            if vale(&scelta(ui, t.rifiuta, tr("They see nothing"))) {
                answer = Some(WindowAnswer::Reject { request: r.request });
            }
            if di_piu {
                let nome = if r.partial {
                    tr("Back to the three choices")
                } else {
                    tr("I choose what they can do")
                };
                let altro = ui.add(
                    egui::Button::new(RichText::new(nome).size(13.0).color(theme::accent_text()))
                        .frame(false),
                );
                if vale(&altro) {
                    r.partial = !r.partial;
                }
            }
        }
        ui.label(
            RichText::new(format!(
                "{} {}",
                t.non_riconosci,
                f1(t.rifiutata_tra, format!("{}:{:02}", left / 60, left % 60))
            ))
            .size(12.0)
            .color(theme::muted()),
        );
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

/// Archi del marchio in rilievo, con il contenuto al centro.
fn archi(ui: &mut egui::Ui, distanza: f32) -> egui::Rect {
    let (r, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), 124.0),
        egui::Sense::hover(),
    );
    scena::anello(
        ui,
        r,
        "codice",
        Anello {
            distanza,
            ampiezza: 0.45,
            via: 0.0,
        },
    );
    r
}

/// Chiavetta disegnata al centro degli archi.
fn chiave(p: &egui::Painter, c: egui::Pos2, colore: egui::Color32) {
    let s = egui::Stroke::new(3.0, colore);
    let corpo = egui::Rect::from_center_size(c + egui::vec2(-10.0, 0.0), egui::vec2(50.0, 26.0));
    p.rect_stroke(
        corpo,
        egui::CornerRadius::same(6),
        s,
        egui::StrokeKind::Inside,
    );
    let punta =
        egui::Rect::from_min_size(egui::pos2(corpo.right(), c.y - 8.0), egui::vec2(18.0, 16.0));
    p.rect_stroke(
        punta,
        egui::CornerRadius::same(2),
        s,
        egui::StrokeKind::Inside,
    );
    p.circle_filled(corpo.left_center() + egui::vec2(13.0, 0.0), 3.5, colore);
}

/// Una risposta possibile: titolo e che cosa comporta, tutte con lo stesso peso.
fn scelta(ui: &mut egui::Ui, titolo: &str, spiega: &str) -> egui::Response {
    let largo = ui.available_width();
    let p = ui.painter().clone();
    let a = p.layout(
        titolo.to_owned(),
        forma::forte(14.0),
        theme::text(),
        largo - 32.0,
    );
    let b = p.layout(
        spiega.to_owned(),
        egui::FontId::proportional(13.0),
        theme::text(),
        largo - 32.0,
    );
    let alto = a.size().y + b.size().y + 26.0;
    let (r, resp) = ui.allocate_exact_size(egui::vec2(largo, alto), egui::Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    p.rect_filled(
        r,
        egui::CornerRadius::same(12),
        if resp.hovered() {
            theme::fill2()
        } else {
            theme::fill()
        },
    );
    forma::fuoco(ui, &resp, r);
    let y = r.top() + 12.0;
    let sotto = y + a.size().y + 2.0;
    p.galley(egui::pos2(r.left() + 16.0, y), a, theme::text());
    p.galley(egui::pos2(r.left() + 16.0, sotto), b, theme::text());
    art::accessibile(ui, &resp, titolo);
    resp
}

/// Riga orizzontale centrata sulla sua larghezza vera.
fn riga_centrata(ui: &mut egui::Ui, id: &str, add: impl FnOnce(&mut egui::Ui)) {
    let id = ui.scope_id().with(id);
    let largo: f32 = ui.data(|d| d.get_temp(id)).unwrap_or(0.0);
    let vuoto = ((ui.available_width() - largo) / 2.0).max(0.0);
    ui.horizontal(|ui| {
        ui.add_space(vuoto);
        let r = ui.scope(|ui| ui.horizontal(add)).response.rect;
        if (r.width() - largo).abs() > 0.5 {
            ui.data_mut(|d| d.insert_temp(id, r.width()));
            ui.ctx().request_discard("riga centrata");
        }
    });
}

/// Codice a due gruppi, più facile da leggere a voce.
fn in_bella(code: &str) -> String {
    if code.len() == 8 && code.is_ascii() {
        format!("{}-{}", &code[..4], &code[4..])
    } else {
        code.to_owned()
    }
}

fn iniziali(nome: &str) -> String {
    nome.split_whitespace()
        .filter_map(|p| p.chars().next())
        .take(2)
        .collect::<String>()
        .to_uppercase()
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
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        // Attorno ai fogli si vede il lavoro del cliente.
        [0.0; 4]
    }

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
        finestre::modo(&self.ctx, Modo::Finestra);
        let setup = match &self.phase {
            Phase::Setup(e) => Some(e.clone()),
            _ => None,
        };
        let mut lang = self.ui_lang.clone();
        finestre::pagina_con(ui, Some(&mut lang), |ui| {
            match (&self.phase, setup) {
                (_, Some(e)) => self.draw_setup(ui, &e),
                (Phase::Key { .. }, _) => self.draw_key(ui),
                (Phase::Waiting(_), _) => self.draw_waiting(ui),
                _ => {}
            }
            ui.vertical_centered(|ui| self.draw_crl_notice(ui));
        });
        if lang != self.ui_lang {
            self.ui_lang = lang;
            ters_industry_ui_common::lingua::imposta(&self.ui_lang);
            self.t = testi::ui(&self.ui_lang);
        }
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
