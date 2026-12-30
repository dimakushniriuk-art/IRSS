//! Finestra completa del programma del tecnico: chiave valida, codice breve,
//! cliente trovato, attesa del consenso, sessione e riepilogo.
//! Senza chiave valida la finestra non si apre.

use crate::collega::{self, Found, OpenTech};
use crate::config::Config;
use crate::cronologia::{self, Outcome};
use crate::rete::{self, Accepted, Net, TechIdentity};
use crate::viewer::{EndChoice, SessionInfo, Shared, Viewer, clock};
use eframe::egui;
use egui::{Color32, RichText};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ters_industry_hwkey_client::HwKey;
use ters_industry_proto::Profile;
use ters_industry_ui_common::art::{self, Icon};
use ters_industry_ui_common::lingua::{self, t, tm};
use ters_industry_ui_common::{bold, theme};

/// Tempo del cliente per rispondere (come il centralino).
const ANSWER_TIME: Duration = Duration::from_secs(120);
/// Ogni quanto si misura il centralino fuori dalle sessioni.
const PING_EVERY: Duration = Duration::from_secs(30);

/// Messaggi dalle attività di rete alla finestra.
enum Msg {
    KeyOpened(Result<collega::OpenTech, String>),
    LookedUp(Result<Found, String>),
    Requested(Result<Box<Accepted>, collega::ConnectFail>),
    Notes([u8; 16], Vec<String>),
    Ping(Result<u64, String>),
    /// Questo PC è approvato dall'IT?
    Pc(bool),
    QrRead(Result<String, String>),
    WaitId([u8; 16]),
}

/// Richiesta in corso mentre il tecnico lavora su un'altra macchina.
struct HeldWait {
    machine: String,
    customer: String,
    cancel: Arc<AtomicBool>,
    session: Option<[u8; 16]>,
    ready: bool,
    error: Option<String>,
    /// Scarto tra l'ora del server e quella di questo PC.
    offset: i64,
    /// Istante di invio, ora del server.
    sent_server: u64,
}

/// Una sessione aperta in una scheda.
struct LiveTab {
    machine: String,
    session: [u8; 16],
    viewer: Viewer,
    /// Consenso arrivato mentre si lavorava altrove.
    ready: bool,
    /// La chiusura nascosta è già stata segnalata.
    close_noted: bool,
}

impl LiveTab {
    fn base_name(&self) -> String {
        format!("{} · {}", self.viewer.customer_name(), self.machine)
    }

    fn label(&self, duplicate: bool) -> String {
        etichetta_scheda(
            &self.viewer.customer_name(),
            &self.machine,
            &self.session,
            SegniScheda {
                duplicate,
                closed: !self.viewer.is_open(),
                ready: self.ready,
                unread: self.viewer.tab_unread(),
                control: self.viewer.tab_control(),
                call: self.viewer.tab_call(),
                rec: self.viewer.tab_recording(),
                timer: crate::viewer::clock(self.viewer.tab_elapsed()),
            },
        )
    }
}

/// Segni di stato mostrati sulla scheda.
struct SegniScheda {
    duplicate: bool,
    closed: bool,
    ready: bool,
    unread: usize,
    control: bool,
    call: bool,
    rec: bool,
    timer: String,
}

/// Testo di una scheda: cliente, macchina, suffisso se il nome si ripete, stato.
fn etichetta_scheda(
    customer: &str,
    machine: &str,
    session: &[u8; 16],
    segni: SegniScheda,
) -> String {
    let SegniScheda {
        duplicate,
        closed,
        ready,
        unread,
        control,
        call,
        rec,
        timer,
    } = segni;
    let mut label = format!("{customer} · {machine}");
    if duplicate {
        label.push_str(&format!(" · {:02x}{:02x}", session[0], session[1]));
    }
    if closed {
        label.push_str(t(" (closed)"));
    }
    if ready {
        label.push_str(t(" · Ready"));
    }
    if unread > 0 {
        label.push_str(&format!(" · {unread}"));
    }
    if control {
        label.push_str(t(" · control"));
    }
    if call {
        label.push_str(t(" · call"));
    }
    if rec {
        label.push_str(" · REC");
    }
    if !timer.is_empty() {
        label.push_str(" · ");
        label.push_str(&timer);
    }
    label
}

/// Un solo avviso se una o più schede nascoste si chiudono.
fn avviso_schede_chiuse(chiusure: &[(String, bool)]) -> Option<String> {
    if chiusure.is_empty() {
        return None;
    }
    let mut parts = Vec::new();
    for (name, saved) in chiusure {
        if *saved {
            parts.push(tm(&format!("{name} closed. Recording saved.")));
        } else {
            parts.push(tm(&format!("{name} closed.")));
        }
    }
    Some(parts.join(" "))
}

fn nomi_doppi(names: &[String]) -> Vec<bool> {
    names
        .iter()
        .map(|name| names.iter().filter(|other| *other == name).count() > 1)
        .collect()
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
        /// Più chiavi: la persona ha già indicato quale aprire.
        picked: bool,
        /// Percorso congelato mentre l'apertura è in corso.
        opening: Option<PathBuf>,
    },
    /// Chiave aperta: scrivere il codice del cliente.
    Ready {
        code: String,
        error: Option<String>,
        looking: bool,
    },
    /// Codice valido: cliente e macchina in vista.
    Found { found: Found, error: Option<String> },
    /// Richiesta in corso.
    Waiting {
        machine: String,
        sent_at: Option<Instant>,
        cancel: Arc<AtomicBool>,
        customer: String,
        offset: i64,
        sent_server: u64,
    },
    /// Sessione (anche chiusa, finché il tecnico non sceglie).
    Session(Box<Viewer>, [u8; 16]),
}

/// Senza chiave il tecnico non vede cronologia né dati dei clienti.
pub(crate) fn dati_con_chiave(ha_chiave: bool) -> bool {
    ha_chiave
}

/// Una sola chiave si apre da sola. Con più chiavi serve la scelta.
pub(crate) fn apertura_automatica(quante: usize, scelta: bool) -> bool {
    quante == 1 || (quante > 1 && scelta)
}

/// Indice della chiave già scelta, anche se l'ordine cambia.
pub(crate) fn indice_chiave(found: &[PathBuf], path: &std::path::Path) -> Option<usize> {
    found.iter().position(|p| p == path)
}

/// D41: nessuna durata di inattività chiude la sessione.
pub(crate) fn inattivita_chiude(_secondi: u64) -> bool {
    false
}

/// Secondi rimasti per il consenso, con l'ora del server.
pub(crate) fn attesa_rimasta(sent_server: u64, local: u64, offset: i64) -> u64 {
    crate::codice::secondi_rimasti(
        sent_server.saturating_add(ANSWER_TIME.as_secs()),
        local,
        offset,
    )
}

/// Durante l'attesa si può tornare a una sessione già aperta.
pub(crate) fn ripresa_durante_attesa(_in_attesa: bool, schede: usize) -> bool {
    schede > 0
}

/// Con la console bloccata i dati del cliente non si mostrano.
pub(crate) fn dati_visibili(ha_chiave: bool, bloccata: bool) -> bool {
    ha_chiave && !bloccata
}

/// Il blocco manuale non chiude le sessioni.
pub(crate) fn blocco_chiude_sessione() -> bool {
    false
}

/// Ogni nuovo cliente riparte dalla sola visione.
pub(crate) fn permessi_nuova_richiesta() -> (bool, bool) {
    (false, false)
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
    open: Option<Arc<OpenTech>>,
    last_check: Instant,
    /// Lingua della finestra.
    ui_lang: String,
    history: Vec<cronologia::Entry>,
    ping: Option<Result<u64, String>>,
    last_ping: Option<Instant>,
    /// Falso: questo PC aspetta l'approvazione dell'IT.
    pc_ok: Option<bool>,
    /// Sessioni aperte (più macchine in schede).
    tabs: Vec<LiveTab>,
    /// Ultimo aggiornamento riuscito dell'elenco bloccati.
    last_crl: Instant,
    /// Da quando l'elenco non si aggiorna, se il ricarico è fallito.
    crl_stale_since: Option<u64>,
    /// Tenuto da chi sta ancora ritirando una richiesta o salvando un registro.
    busy: Arc<()>,
    /// Uscita chiesta con altre sessioni aperte.
    confirm_exit: bool,
    /// Chiede conferma: il rapporto scritto non è salvato.
    confirm_report: bool,
    /// Uscita senza rapporto già confermata.
    leave_report: bool,
    /// Blocco manuale: la finestra nasconde i dati, le sessioni restano aperte.
    console_locked: bool,
    /// Mouse e tastiera chiesti per il cliente attuale. Si spengono al cliente successivo.
    ask_control: bool,
    /// File chiesti per il cliente attuale. Si spengono al cliente successivo.
    ask_files: bool,
    /// Permessi dell'ultima richiesta, per confrontarli con quelli concessi.
    last_requested: Profile,
    /// Richiesta lasciata in corso mentre si guarda un'altra sessione.
    held: Option<HeldWait>,
    /// Sessione della richiesta ancora sulla schermata di attesa.
    wait_session: Option<[u8; 16]>,
    /// Ultimo errore dopo Collegati, per la copia tecnica.
    last_fail: Option<collega::ConnectFail>,
    /// Avviso di una scheda nascosta chiusa. Non cambia la sessione visibile.
    tab_notice: Option<String>,
}

impl TechApp {
    /// Nuovo programma; `cfg` è il risultato della lettura della configurazione.
    pub fn new(
        rt: tokio::runtime::Handle,
        cfg: Result<Config, String>,
        ctx: egui::Context,
        busy: Arc<()>,
    ) -> Self {
        theme::set_cliente(false);
        theme::apply(&ctx);
        let (tx, rx) = channel();
        let (cfg, net, phase) = match cfg.and_then(|c| Net::from_config(&c).map(|n| (c, n))) {
            Ok((c, n)) => {
                rete::set_resume_secs(c.resume_secs);
                (Some(c), Some(n), Self::key_phase(None))
            }
            Err(e) => (None, None, Phase::Setup(e)),
        };
        let history = Vec::new();
        let ui_lang = cfg
            .as_ref()
            .map(|c| c.lingua_ui.clone())
            .unwrap_or_else(|| "en".into());
        lingua::imposta(&ui_lang);
        let mut app = TechApp {
            rt,
            cfg,
            net,
            phase,
            tx,
            rx,
            ctx,
            identity: None,
            open: None,
            last_check: Instant::now() - Duration::from_secs(10),
            ui_lang,
            history,
            ping: None,
            last_ping: None,
            pc_ok: None,
            tabs: Vec::new(),
            last_crl: Instant::now(),
            crl_stale_since: None,
            busy,
            confirm_exit: false,
            confirm_report: false,
            leave_report: false,
            console_locked: false,
            ask_control: false,
            ask_files: false,
            last_requested: Profile::VIEW_ONLY,
            held: None,
            wait_session: None,
            last_fail: None,
            tab_notice: None,
        };
        app.scan_keys();
        app.try_open();
        app
    }

    fn tx_ui<'a>(&self, en: &'a str, it: &'a str) -> &'a str {
        if self.ui_lang == "it" { it } else { en }
    }

    /// Fino a quando vale l'elenco delle chiavi bloccate.
    fn crl_vale(&self) -> Option<String> {
        let net = self.net.as_ref()?;
        let when = utc_quando(net.crl.peek().ok()?.next_update);
        Some(if self.ui_lang == "it" {
            format!("L'elenco delle chiavi bloccate vale fino a {when}.")
        } else {
            format!("The blocked-key list is valid until {when}.")
        })
    }

    fn draw_crl_notice(&self, ui: &mut egui::Ui) {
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

    fn window_error(lang: &str, s: &str) -> String {
        if s == "identity rejected" {
            return if lang == "it" {
                "Il certificato non corrisponde al nome del codice. Chiedi un codice nuovo.".into()
            } else {
                "The certificate does not match the name from the code. Ask for a new code.".into()
            };
        }
        if lang == "it" {
            lingua::traduci(s)
        } else {
            s.to_string()
        }
    }

    fn try_open(&mut self) {
        if self.open.is_some() {
            return;
        }
        let Phase::Key {
            found,
            chosen,
            picked,
            opening,
            ..
        } = &self.phase
        else {
            return;
        };
        if opening.is_some() {
            return;
        }
        if !apertura_automatica(found.len(), *picked) {
            return;
        }
        let Some(root) = found.get(*chosen).cloned() else {
            return;
        };
        let Some(net) = self.net.clone() else {
            return;
        };
        if let Phase::Key { opening, error, .. } = &mut self.phase {
            *opening = Some(root.clone());
            *error = None;
        }
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let result = collega::open_tech(&root, &net);
            let _ = tx.send(Msg::KeyOpened(result));
            ctx.request_repaint();
        });
    }

    fn finish_open(&mut self, result: Result<collega::OpenTech, String>) {
        let Phase::Key { opening, found, .. } = &self.phase else {
            return;
        };
        let Some(path) = opening.clone() else {
            return;
        };
        if !found.iter().any(|p| p == &path) {
            let msg = self
                .tx_ui(
                    "The chosen key is no longer inserted.",
                    "La chiave scelta non è più inserita.",
                )
                .to_string();
            if let Phase::Key {
                opening,
                error,
                picked,
                ..
            } = &mut self.phase
            {
                *opening = None;
                *picked = false;
                *error = Some(msg);
            }
            return;
        }
        match result {
            Ok(open) => {
                if open.id.key.is_simulated() {
                    eprintln!("WARNING: simulated technician key, for development only.");
                }
                self.identity = Some(open.id.clone());
                self.open = Some(Arc::new(open));
                self.chiedi_approvazione();
                self.reload_history();
                self.phase = self.ready_phase(None, String::new());
            }
            Err(e) => {
                if let Phase::Key {
                    error,
                    opening,
                    picked,
                    ..
                } = &mut self.phase
                {
                    *error = Some(e);
                    *opening = None;
                    *picked = false;
                }
            }
        }
    }

    fn key_phase(error: Option<String>) -> Phase {
        Phase::Key {
            found: Vec::new(),
            chosen: 0,
            error,
            picked: false,
            opening: None,
        }
    }

    fn ready_phase(&mut self, error: Option<String>, code: String) -> Phase {
        let (control, files) = permessi_nuova_richiesta();
        self.ask_control = control;
        self.ask_files = files;
        Phase::Ready {
            code,
            error,
            looking: false,
        }
    }

    fn reload_history(&mut self) {
        if !dati_con_chiave(self.identity.is_some()) {
            self.history.clear();
            return;
        }
        if let (Some(c), Some(who)) = (&self.cfg, self.persona()) {
            self.history = cronologia::recent(&c.files_dir(), &who, 6);
        }
    }

    /// Persona della chiave inserita: l'identificativo stabile del certificato,
    /// oppure la chiave se il certificato è vecchio e non lo ha.
    fn persona(&self) -> Option<String> {
        let body = &self.identity.as_ref()?.body;
        Some(if body.person_id.is_empty() {
            body.key_serial.clone()
        } else {
            body.person_id.clone()
        })
    }

    fn remember(&mut self, e: &cronologia::Entry) {
        if let (Some(c), Some(who)) = (&self.cfg, self.persona()) {
            cronologia::append(&c.files_dir(), &who, e);
        }
        self.reload_history();
    }

    /// Chiede in sottofondo se l'IT ha approvato questo PC per la chiave aperta.
    fn chiedi_approvazione(&mut self) {
        self.pc_ok = None;
        let (Some(net), Some(open)) = (self.net.clone(), self.open.clone()) else {
            return;
        };
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        self.rt.spawn(async move {
            while open.id.present() {
                let avvisa = |ok| {
                    let _ = tx.send(Msg::Pc(ok));
                    ctx.request_repaint();
                };
                if collega::attendi_approvazione(&net, &open, avvisa)
                    .await
                    .is_ok()
                {
                    return;
                }
                tokio::time::sleep(Duration::from_secs(5)).await;
            }
        });
    }

    /// Misura il centralino ogni 30 secondi fuori dalle sessioni.
    fn maybe_ping(&mut self) {
        if matches!(
            self.phase,
            Phase::Session(..) | Phase::Waiting { .. } | Phase::Found { .. }
        ) || !self.tabs.is_empty()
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
                .unwrap_or_else(|_| Err(t("no answer").into()));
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
            && !matches!(self.phase, Phase::Setup(_))
        {
            if let Phase::Session(v, _) = &mut self.phase {
                v.end();
            }
            for tab in &mut self.tabs {
                tab.viewer.end();
            }
            if !matches!(self.phase, Phase::Session(..)) && self.tabs.is_empty() {
                self.identity = None;
                self.open = None;
                self.history.clear();
                self.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        if let Phase::Key {
            found,
            chosen,
            opening,
            picked,
            ..
        } = &mut self.phase
        {
            let roots = match self.cfg.as_ref().and_then(|c| c.chiave.clone()) {
                Some(p) => vec![p],
                None => rete::candidate_roots(),
            };
            let frozen = opening.clone();
            let previous = frozen.clone().or_else(|| found.get(*chosen).cloned());
            *found = rete::find_tech_keys(&roots);
            if let Some(path) = previous {
                if let Some(i) = indice_chiave(found, &path) {
                    *chosen = i;
                } else if frozen.is_none() {
                    *chosen = 0;
                    *picked = false;
                }
            } else {
                *chosen = 0;
            }
        }
    }

    fn poll(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::KeyOpened(result) => self.finish_open(result),
                Msg::LookedUp(r) => match r {
                    Ok(found) => {
                        self.phase = Phase::Found { found, error: None };
                    }
                    Err(e) => {
                        let code = match &self.phase {
                            Phase::Ready { code, .. } => code.clone(),
                            _ => String::new(),
                        };
                        self.phase = self.ready_phase(Some(e), code);
                    }
                },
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
                Msg::Pc(ok) => {
                    self.pc_ok = Some(ok);
                    if !ok {
                        self.last_ping = Some(Instant::now() - PING_EVERY + Duration::from_secs(5));
                    }
                }
                Msg::QrRead(r) => self.qr_read(r),
                Msg::WaitId(id) => {
                    if let Phase::Waiting { .. } = self.phase {
                        self.wait_session = Some(id);
                    }
                    if let Some(held) = &mut self.held {
                        held.session = Some(id);
                    }
                }
            }
        }
    }

    /// Fine della richiesta: sessione aperta oppure ritorno al codice.
    fn requested(&mut self, r: Result<Box<Accepted>, collega::ConnectFail>) {
        let (machine, customer) = if let Phase::Waiting {
            machine, customer, ..
        } = &self.phase
        {
            (machine.clone(), customer.clone())
        } else if let Some(held) = &self.held {
            (held.machine.clone(), held.customer.clone())
        } else {
            return;
        };
        let (acc, id, cfg) = match (r, self.identity.clone(), self.cfg.clone()) {
            (Ok(acc), Some(id), Some(cfg)) => (acc, id, cfg),
            (Err(e), _, _) => {
                let text = e.message(&self.ui_lang);
                if e.kind != collega::FailKind::Cancelled {
                    self.remember(&cronologia::Entry {
                        when: rete_now(),
                        customer,
                        machine,
                        seconds: 0,
                        perms: String::new(),
                        result: text.trim_end_matches('.').to_string(),
                        outcome: Outcome::Failed,
                    });
                }
                self.last_fail = Some(e);
                if self.held.is_some() && matches!(self.phase, Phase::Session(..)) {
                    if let Some(held) = &mut self.held {
                        held.error = Some(text);
                        held.ready = false;
                    }
                } else {
                    self.held = None;
                    self.phase = self.ready_phase(Some(text), String::new());
                }
                return;
            }
            _ => return,
        };
        let acc = *acc;
        let info = SessionInfo {
            machine: acc.channel.peer.subject.clone(),
            customer: acc.channel.peer.organization.clone(),
            granted: acc.granted,
            complete: acc.complete,
            requested: self.last_requested,
        };
        let files_dir = ters_industry_ui_common::session_files_dir(cfg.files_dir());
        // La cronologia resta dove la si rilegge, anche se la cartella dei file cambia.
        let history_dir = cfg.files_dir();
        let persona = self.persona().unwrap_or_default();
        let rec = ters_industry_ui_common::Recorder::new(
            acc.session_id,
            "tecnico",
            &acc.me,
            &acc.machine,
        );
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
        link_cfg.report = Some(ters_industry_ui_common::report::ReportContext {
            dir: cfg
                .reports_dir()
                .join(ters_industry_ui_common::report::safe_name(&info.customer)),
            lang: "it".into(),
            customer: info.customer.clone(),
            machine: info.machine.clone(),
            technician: acc.me.clone(),
            perms: ters_industry_ui_common::report::perms_text(
                "it",
                acc.granted.view,
                acc.granted.control,
                acc.granted.files,
            ),
            started: rete_now().try_into().unwrap_or_default(),
        });
        let mut sh = Shared::default();
        sh.me = acc.session_id;
        sh.me_name = acc.me.clone();
        sh.ctx = Some(self.ctx.clone());
        let shared = Arc::new(Mutex::new(sh));
        let customer = acc.channel.peer.organization.clone();
        let machine = acc.machine.clone();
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
            machine,
            customer,
            offset,
        });
        let client = Arc::new(client);
        let running = rete::start_session(
            &self.rt,
            channel,
            link_cfg,
            &rec,
            shared,
            rejoin,
            Some(id.clone()),
        );
        let release = self
            .cfg
            .as_ref()
            .map(|c| c.rilascia.clone())
            .unwrap_or_else(|| "ctrl+shift+f9".into());
        let mut viewer = Viewer::new(running.shared, running.out, info.clone(), running.link)
            .with_recorder(rec.clone())
            .with_save_dir(files_dir.clone())
            .with_release(&release)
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
                        ters_industry_transport::CloseReason::LocalEnd
                        | ters_industry_transport::CloseReason::PeerClosed(_) => Outcome::Ok,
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
            cronologia::append(&history_dir, &persona, &entry);
            drop(busy);
            let _ = tx.send(Msg::Notes(session_id, notes));
            ctx.request_repaint();
        });
        if self.held.is_some() && !matches!(self.phase, Phase::Waiting { .. }) {
            viewer.park();
            self.tabs.push(LiveTab {
                machine: viewer.machine_name(),
                session: session_id,
                viewer,
                ready: true,
                close_noted: false,
            });
            if let Some(held) = &mut self.held {
                held.ready = true;
                held.session = Some(session_id);
            }
        } else {
            self.held = None;
            self.wait_session = None;
            self.show_session(viewer, session_id);
        }
    }

    fn draw_held(&mut self, ui: &mut egui::Ui) {
        let Some(held) = &self.held else {
            return;
        };
        let left = Duration::from_secs(attesa_rimasta(
            held.sent_server,
            ters_industry_transport::client_api::server_now(0),
            held.offset,
        ));
        let id = held
            .session
            .map(|s| format!("{:02x}{:02x}{:02x}{:02x}", s[0], s[1], s[2], s[3]))
            .unwrap_or_else(|| "…".into());
        let state = if let Some(err) = &held.error {
            err.clone()
        } else if held.ready {
            self.tx_ui(
                "Ready. Open it from the tab.",
                "Pronta. Aprilo dalla scheda.",
            )
            .to_string()
        } else {
            format!("{} {}", self.tx_ui("Waiting", "In attesa"), clock(left))
        };
        let machine = held.machine.clone();
        let cancel = held.cancel.clone();
        let ready = held.ready;
        egui::Panel::top("richiesta-in-corso").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(format!("{machine} · {id} · {state}"));
                if !ready
                    && ui
                        .button(self.tx_ui("Cancel request", "Annulla richiesta"))
                        .clicked()
                {
                    cancel.store(true, Ordering::Relaxed);
                }
            });
        });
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
        // Riepilogo con un rapporto scritto e non salvato: chiudendo si perderebbe.
        if ctx.input(|i| i.viewport().close_requested())
            && open == 0
            && !self.leave_report
            && matches!(&self.phase, Phase::Session(v, _) if v.report_pending())
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.confirm_report = true;
        }
        if self.confirm_report {
            let m = egui::Modal::new(egui::Id::unique("rapporto-non-salvato"))
                .frame(theme::sheet(24, 26))
                .show(ctx, |ui| {
                    ui.set_width(theme::modal_width(ctx, 420.0));
                    ui.label(bold(t("The report is not saved"), 19.0));
                    ui.label(t("If you exit now, what you wrote is lost."));
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        if ui.button(t("Go back")).clicked() {
                            self.confirm_report = false;
                        }
                        if ui.button(t("Exit without saving")).clicked() {
                            self.confirm_report = false;
                            self.leave_report = true;
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    });
                });
            if m.should_close() {
                self.confirm_report = false;
            }
        }
        if !self.confirm_exit {
            return;
        }
        let m = egui::Modal::new(egui::Id::unique("conferma-uscita"))
            .frame(theme::sheet(24, 26))
            .show(ctx, |ui| {
                ui.set_width(theme::modal_width(ctx, 420.0));
                ui.label(bold(t("Other sessions are still open"), 19.0));
                for t in self.tabs.iter().filter(|t| t.viewer.is_open()) {
                    ui.label(&t.machine);
                }
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if ui.button(t("Go back")).clicked() {
                        self.confirm_exit = false;
                    }
                    if ui.button(t("End them and exit")).clicked() {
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
                ready: false,
                close_noted: false,
            });
            self.ctx.send_viewport_cmd(egui::ViewportCommand::Title(
                "TERS Industry Technician".into(),
            ));
        }
    }

    fn qr_read(&mut self, r: Result<String, String>) {
        match r {
            Ok(text) => {
                if let Phase::Ready {
                    code,
                    error,
                    looking,
                } = &mut self.phase
                {
                    *code = text;
                    *error = None;
                    *looking = false;
                }
            }
            Err(e) if e == "no image selected" => {
                if let Phase::Ready { looking, .. } = &mut self.phase {
                    *looking = false;
                }
            }
            Err(_) => {
                let code = match &self.phase {
                    Phase::Ready { code, .. } => code.clone(),
                    _ => String::new(),
                };
                self.phase = self.ready_phase(
                    Some(
                        t("The image has no readable code. Choose another image or paste the text.")
                            .into(),
                    ),
                    code,
                );
            }
        }
    }

    fn read_qr_image(&mut self) {
        if let Phase::Ready { looking, error, .. } = &mut self.phase {
            *looking = true;
            *error = None;
        }
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let r = crate::qrimg::pick_and_decode();
            let _ = tx.send(Msg::QrRead(r));
            ctx.request_repaint();
        });
    }

    /// Cerca il codice e mostra il cliente.
    fn lookup_code(&mut self, code: String) {
        let (Some(open), Some(net), Some(cfg)) =
            (self.open.clone(), self.net.as_mut(), self.cfg.as_ref())
        else {
            return;
        };
        let _ = net.reload_crl(&cfg.revoche);
        let net = net.clone();
        if let Phase::Ready { looking, error, .. } = &mut self.phase {
            *looking = true;
            *error = None;
        }
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        self.rt.spawn(async move {
            let r = collega::lookup_for_window(&net, &open, &code).await;
            let _ = tx.send(Msg::LookedUp(r));
            ctx.request_repaint();
        });
    }

    /// Invia la richiesta dopo Collegati.
    fn send_connect(&mut self) {
        let (Some(open), Some(net), Some(cfg)) =
            (self.open.clone(), self.net.as_mut(), self.cfg.as_ref())
        else {
            return;
        };
        let _ = net.reload_crl(&cfg.revoche);
        let net = net.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        self.wait_session = None;
        self.held = None;
        let offset = match &self.phase {
            Phase::Found { found, .. } => found.offset,
            _ => return,
        };
        let Phase::Found { found, .. } = std::mem::replace(
            &mut self.phase,
            Phase::Waiting {
                machine: String::new(),
                sent_at: Some(Instant::now()),
                cancel: cancel.clone(),
                customer: String::new(),
                offset,
                sent_server: ters_industry_transport::client_api::server_now(offset),
            },
        ) else {
            return;
        };
        if let Phase::Waiting {
            machine, customer, ..
        } = &mut self.phase
        {
            *machine = found.machine.clone();
            *customer = found.customer.clone();
        }
        let requested = Profile {
            view: true,
            control: self.ask_control,
            files: self.ask_files,
        };
        self.last_requested = requested;
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        let busy = self.busy.clone();
        self.rt.spawn(async move {
            let (id_tx, id_rx) = std::sync::mpsc::channel();
            let tx_id = tx.clone();
            let ctx_id = ctx.clone();
            std::thread::spawn(move || {
                if let Ok(id) = id_rx.recv() {
                    let _ = tx_id.send(Msg::WaitId(id));
                    ctx_id.request_repaint();
                }
            });
            let r =
                collega::connect_for_window(&net, &open, &found, &cancel, requested, Some(id_tx))
                    .await;
            drop(busy);
            let _ = tx.send(Msg::Requested(r.map(Box::new)));
            ctx.request_repaint();
        });
    }

    /// Colonna laterale TERS: marchio, schermata attuale, tecnico.
    fn rail(&self, ui: &mut egui::Ui) {
        egui::Panel::left("menu")
            .resizable(false)
            .exact_size(84.0)
            .frame(
                egui::Frame::new()
                    .fill(theme::SIDE())
                    .stroke(egui::Stroke::new(1.0, theme::LINE()))
                    .inner_margin(egui::Margin::symmetric(0, 22)),
            )
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    let (r, _) =
                        ui.allocate_exact_size(egui::vec2(48.0, 48.0), egui::Sense::hover());
                    ters_industry_ui_common::marchio::dipingi_simbolo(ui, r.shrink(4.0));
                    ui.add_space(26.0);
                    let (r, _) =
                        ui.allocate_exact_size(egui::vec2(54.0, 54.0), egui::Sense::hover());
                    ui.painter()
                        .rect_filled(r, egui::CornerRadius::same(12), theme::hi());
                    art::paint_icon(ui.painter(), r.shrink(15.0), Icon::Home, theme::TEXT());
                    ui.add_space(10.0);
                    let key_on = self.identity.is_some();
                    let (r, resp) =
                        ui.allocate_exact_size(egui::vec2(54.0, 54.0), egui::Sense::hover());
                    art::paint_icon(
                        ui.painter(),
                        r.shrink(15.0),
                        Icon::Key,
                        if key_on { theme::OK() } else { theme::MUTED() },
                    );
                    resp.on_hover_text(if key_on {
                        t("TERS Industry key unlocked")
                    } else {
                        t("Key not unlocked")
                    });
                });
                if let Some(id) = &self.identity {
                    ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
                        let (r, resp) =
                            ui.allocate_exact_size(egui::vec2(48.0, 48.0), egui::Sense::hover());
                        ui.painter()
                            .circle_filled(r.center(), 24.0, theme::avatar());
                        ui.painter().text(
                            r.center(),
                            egui::Align2::CENTER_CENTER,
                            initials(&id.body.subject),
                            egui::FontId::new(
                                16.0,
                                egui::FontFamily::Name(ters_industry_ui_common::BOLD.into()),
                            ),
                            theme::on_fill(theme::avatar()),
                        );
                        resp.on_hover_text(format!(
                            "{}\n{}\nCustomers: {}\nRemove the key and TERS Industry locks.",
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
                    .fill(theme::BG())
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
                                            theme::ACCENT()
                                        } else {
                                            theme::OK_BRIGHT()
                                        };
                                        art::ring(
                                            p,
                                            r.center(),
                                            26.0,
                                            7.0,
                                            days as f32 / total,
                                            c,
                                            theme::LINE(),
                                        );
                                        p.text(
                                            r.center(),
                                            egui::Align2::CENTER_CENTER,
                                            days.to_string(),
                                            egui::FontId::new(
                                                18.0,
                                                egui::FontFamily::Name(
                                                    ters_industry_ui_common::BOLD.into(),
                                                ),
                                            ),
                                            theme::TEXT(),
                                        );
                                    }
                                    None => {
                                        art::ring(
                                            p,
                                            r.center(),
                                            26.0,
                                            7.0,
                                            0.0,
                                            theme::LINE(),
                                            theme::LINE(),
                                        );
                                        art::paint_icon(
                                            p,
                                            r.shrink(20.0),
                                            Icon::Key,
                                            theme::MUTED(),
                                        );
                                    }
                                }
                                ui.label(
                                    RichText::new(if self.identity.is_some() {
                                        t("days of certificate")
                                    } else {
                                        t("key to unlock")
                                    })
                                    .small()
                                    .color(theme::MUTED()),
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
                                    None => (0, "broker...".to_string(), theme::MUTED()),
                                    Some(Ok(ms)) => (
                                        if *ms < 80 {
                                            4
                                        } else if *ms < 200 {
                                            3
                                        } else {
                                            2
                                        },
                                        tm(&format!("broker · {ms} ms")),
                                        theme::MUTED(),
                                    ),
                                    Some(Err(_)) => {
                                        (0, t("broker unreachable").into(), theme::DANGER_TEXT())
                                    }
                                };
                                art::signal(
                                    ui.painter(),
                                    r.shrink(8.0),
                                    on,
                                    theme::OK_BRIGHT(),
                                    theme::LINE(),
                                );
                                ui.label(RichText::new(text).small().color(color));
                            });
                        });
                    });
                    ui.add_space(8.0);
                    theme::sheet(22, 16).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            art::icon(ui, Icon::Clock, 18.0, theme::TEXT());
                            ui.label(bold(t("Recent sessions"), 15.5));
                        });
                        ui.add_space(4.0);
                        if self.history.is_empty() {
                            ui.label(
                                RichText::new(t("No support sessions on this PC yet."))
                                    .color(theme::MUTED()),
                            );
                        }
                        let now = rete_now();
                        for e in &self.history {
                            egui::Frame::new()
                                .fill(theme::BG_DEEP())
                                .corner_radius(egui::CornerRadius::same(16))
                                .inner_margin(egui::Margin::same(10))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        let (tile, dot) = match e.outcome {
                                            Outcome::Ok => (theme::OK_SOFT(), theme::OK_BRIGHT()),
                                            Outcome::Warning => {
                                                (theme::ACCENT_SOFT(), theme::ACCENT())
                                            }
                                            Outcome::Failed => {
                                                (theme::ACCENT_SOFT(), theme::DANGER())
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
                                                    tm(&e.result)
                                                )
                                            };
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(detail)
                                                        .small()
                                                        .color(theme::MUTED()),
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
                                        .on_hover_text(tm(&e.result));
                                    });
                                });
                        }
                        ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                            ui.label(
                                RichText::new(t("New code needed to reconnect."))
                                    .small()
                                    .color(theme::MUTED()),
                            );
                        });
                    });
                });
            });
    }

    fn lock_console(&mut self) {
        if self.identity.is_none() {
            return;
        }
        if let Phase::Session(v, _) = &mut self.phase {
            v.release_held();
        }
        for tab in &mut self.tabs {
            tab.viewer.release_held();
        }
        self.console_locked = true;
        debug_assert!(!blocco_chiude_sessione());
    }

    fn unlock_console(&mut self) {
        if self.identity.as_ref().is_some_and(|i| i.present()) {
            self.console_locked = false;
        }
    }

    fn draw_locked(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::BG()))
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(80.0);
                    ui.label(
                        bold(self.tx_ui("Console locked", "Console bloccata"), 28.0)
                            .color(theme::TEXT()),
                    );
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(self.tx_ui(
                            "Sessions stay open. Customer data is hidden.",
                            "Le sessioni restano aperte. I dati dei clienti sono nascosti.",
                        ))
                        .color(theme::TEXT()),
                    );
                    ui.add_space(16.0);
                    if ui.button(self.tx_ui("Unlock", "Sblocca")).clicked() {
                        self.unlock_console();
                    }
                });
            });
    }

    /// Saluto e stato della chiave sopra la scheda centrale.
    fn greeting(&mut self, ui: &mut egui::Ui) {
        let name = self
            .identity
            .as_ref()
            .and_then(|i| i.body.subject.split_whitespace().next().map(String::from));
        let hello = match name {
            Some(n) => tm(&format!("Hello, {n}")),
            None => t("Technician").into(),
        };
        let title = match &self.phase {
            Phase::Key { .. } | Phase::Setup(_) => t("Your key"),
            Phase::Waiting { .. } => t("Connecting"),
            _ => t("New session"),
        };
        let (text, soft, color) = match (&self.identity, &self.phase) {
            (Some(_), _) => (t("Key unlocked"), theme::OK_SOFT(), theme::OK()),
            (None, Phase::Key { found, .. }) if !found.is_empty() => {
                (t("Opening the key"), theme::ACCENT_SOFT(), theme::ACCENT())
            }
            _ => (t("Insert the key"), theme::BG_DEEP(), theme::MUTED()),
        };
        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                ters_industry_ui_common::marchio::simbolo(ui, 28.0);
                ui.label(bold("TERS Industry", 16.0));
                ui.label(RichText::new(hello).color(theme::MUTED()));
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
                        lingua::imposta(&lang);
                        self.ui_lang = lang;
                    }
                    if self.identity.is_some()
                        && ui
                            .button(self.tx_ui("Lock console", "Blocca console"))
                            .clicked()
                    {
                        self.lock_console();
                    }
                });
            });
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(bold(
                title,
                if theme::stacked(ui, 700.0) {
                    24.0
                } else {
                    32.0
                },
            ));
            ui.add_space(12.0);
            egui::Frame::new()
                .fill(theme::PANEL())
                .corner_radius(egui::CornerRadius::same(30))
                .inner_margin(egui::Margin {
                    left: 7,
                    right: 16,
                    top: 7,
                    bottom: 7,
                })
                .shadow(theme::SHADOW())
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
            art::icon(ui, Icon::Alert, 28.0, theme::ACCENT());
            ui.vertical(|ui| {
                ui.label(theme::kicker(t("Configuration"), theme::ACCENT()));
                ui.label(bold(t("Program not configured"), 28.0));
            });
        });
        ui.add_space(8.0);
        ui.label(RichText::new(tm(error)).color(theme::DANGER_TEXT()));
        ui.add_space(8.0);
        ui.label(tm(&format!(
            "Put {} next to the program. Example:",
            crate::config::FILE_NAME
        )));
        ui.code(
            "server = 203.0.113.10:4433\ncert-server = server.der\nradice = radice.anchor\nrevoche = revoche.crl\nchiave-registri = registri.pub\nlingua = it",
        );
    }

    fn draw_key(&mut self, ui: &mut egui::Ui) {
        self.try_open();
        let Phase::Key {
            found,
            error,
            opening,
            ..
        } = &self.phase
        else {
            return;
        };
        let found_empty = found.is_empty();
        let many = found.len() > 1;
        let opening_now = opening.is_some();
        let keys = found.clone();
        let err = error.clone();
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
                if found_empty {
                    theme::BG_DEEP()
                } else {
                    theme::ACCENT_SOFT()
                },
            );
            let stick = egui::Rect::from_center_size(
                c + egui::vec2(0.0, side * 0.08),
                egui::vec2(side * 0.36, side * 0.49),
            );
            p.rect_filled(stick, egui::CornerRadius::same(14), theme::NAVY());
            p.rect_filled(
                egui::Rect::from_center_size(
                    stick.center_top() - egui::vec2(0.0, 12.0),
                    egui::vec2(34.0, 26.0),
                ),
                egui::CornerRadius::same(4),
                theme::LINE(),
            );
            art::paint_icon(
                p,
                egui::Rect::from_center_size(
                    stick.center() + egui::vec2(0.0, 8.0),
                    egui::vec2(36.0, 36.0),
                ),
                Icon::Key,
                if found_empty {
                    theme::MUTED()
                } else {
                    theme::TEXT()
                },
            );
            if !found_empty {
                art::check_badge(p, c + egui::vec2(side * 0.32, -side * 0.32), side * 0.1);
            }
            ui.add_space(8.0);
            ui.label(bold(
                self.tx_ui(
                    "Insert your TERS Industry key",
                    "Inserisci la chiave TERS Industry",
                ),
                30.0,
            ));
            if let Some(e) = &err {
                ui.add_space(4.0);
                ui.label(RichText::new(e).color(theme::DANGER_TEXT()));
            }
            ui.add_space(6.0);
            if many && !opening_now {
                ui.label(
                    RichText::new(self.tx_ui(
                        "More than one key is inserted. Choose which one to use.",
                        "Ci sono più chiavi inserite. Scegli quale usare.",
                    ))
                    .color(theme::MUTED()),
                );
            } else {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(
                        RichText::new(if opening_now {
                            self.tx_ui("Opening the key…", "Apertura della chiave…")
                        } else {
                            self.tx_ui(
                                "Insert the key: it is found automatically.",
                                "Inserisci la chiave: si trova da sola.",
                            )
                        })
                        .color(theme::MUTED()),
                    );
                });
            }
        });
        if many && !opening_now {
            ui.add_space(12.0);
            ui.vertical_centered(|ui| {
                for (i, path) in keys.iter().enumerate() {
                    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("key");
                    let label = format!("{} {}", self.tx_ui("Use key", "Usa la chiave"), name);
                    if ui.button(label).clicked()
                        && let Phase::Key { chosen, picked, .. } = &mut self.phase
                    {
                        *chosen = i;
                        *picked = true;
                    }
                }
            });
            self.try_open();
        }
        self.ctx.request_repaint_after(Duration::from_millis(500));
    }

    fn draw_ready(&mut self, ui: &mut egui::Ui) {
        let looking = matches!(self.phase, Phase::Ready { looking: true, .. });
        if self.pc_ok == Some(false)
            && let Some(open) = &self.open
        {
            ui.label(bold(t("This PC is waiting for IT approval"), 22.0));
            ui.add_space(8.0);
            ui.label(
                RichText::new(collega::codice_pc(open))
                    .font(egui::FontId::new(36.0, egui::FontFamily::Monospace))
                    .color(theme::TEXT()),
            );
            ui.add_space(8.0);
            ui.label(t(
                "New PC for this key. Read this code to IT, who approves it on the server. The window updates by itself.",
            ));
            return;
        }
        let fail = self.last_fail.clone();
        let lang = self.ui_lang.clone();
        let Phase::Ready { code, error, .. } = &mut self.phase else {
            return;
        };
        ui.label(bold(
            if lang == "it" {
                "Incolla il codice o apri un'immagine"
            } else {
                "Paste the code or open an image"
            },
            22.0,
        ));
        ui.add_space(8.0);
        if let Some(e) = error {
            ui.label(
                RichText::new(Self::window_error(lang.as_str(), e)).color(theme::DANGER_TEXT()),
            );
            if let Some(fail) = &fail
                && ui
                    .button(if lang == "it" {
                        "Copia i dettagli tecnici"
                    } else {
                        "Copy technical details"
                    })
                    .clicked()
            {
                ui.ctx().copy_text(fail.technical());
            }
        }
        let enter = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
        let r = ui.add(
            egui::TextEdit::multiline(code)
                .font(egui::FontId::new(22.0, egui::FontFamily::Monospace))
                .desired_width(ui.available_width())
                .desired_rows(2)
                .hint_text("K7M4-X9PR"),
        );
        if code.is_empty() && !r.has_focus() {
            r.request_focus();
        }
        ui.add_space(8.0);
        let open_image = ui
            .add_enabled(
                !looking,
                egui::Button::new(if self.ui_lang == "it" {
                    "Apri un'immagine"
                } else {
                    "Open an image"
                }),
            )
            .clicked();
        ui.add_space(16.0);
        let ok = !code.trim().is_empty() && !looking;
        let go = ui
            .add_enabled(
                ok,
                theme::primary(
                    if self.ui_lang == "it" {
                        "Continua"
                    } else {
                        t("Continue")
                    },
                    18.0,
                )
                .min_size(egui::vec2(ui.available_width(), 52.0)),
            )
            .clicked()
            || (ok && enter);
        if looking {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(if self.ui_lang == "it" {
                    "Controllo del codice..."
                } else {
                    "Checking the code..."
                });
            });
        }
        let typed = code.clone();
        if open_image {
            self.read_qr_image();
        } else if go {
            self.lookup_code(typed);
        }
    }

    fn draw_found(&mut self, ui: &mut egui::Ui) {
        let Phase::Found { found, error } = &self.phase else {
            return;
        };
        let customer = found.customer.clone();
        let machine = found.machine.clone();
        let expires = found.expires;
        let offset = found.offset;
        let colleague = found.colleague;
        let err = error.clone();
        let local = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let left = crate::codice::secondi_rimasti(expires, local, offset);
        ui.vertical_centered(|ui| {
            ui.label(
                RichText::new(if colleague {
                    self.tx_ui(
                        "Colleague invite. The name is not yet checked.",
                        "Invito di un collega. Il nome non è ancora controllato.",
                    )
                } else {
                    self.tx_ui(
                        "Customer request. Name from the code, not yet checked.",
                        "Richiesta del cliente. Nome letto dal codice, non ancora controllato.",
                    )
                })
                .small()
                .color(theme::MUTED()),
            );
            ui.label(bold(&customer, 28.0));
            ui.label(RichText::new(&machine).color(theme::MUTED()));
            let mins = left / 60;
            let secs = left % 60;
            ui.label(
                RichText::new(if self.ui_lang == "it" {
                    format!("Il codice scade tra {mins}:{secs:02}")
                } else {
                    format!("The code expires in {mins}:{secs:02}")
                })
                .color(theme::MUTED()),
            );
            ui.label(
                RichText::new(self.tx_ui(
                    "After the customer allows access, this PC checks the certificate. If the name differs, the session does not open.",
                    "Dopo il consenso, questo PC controlla il certificato. Se il nome è diverso, la sessione non si apre.",
                ))
                .small()
                .color(theme::MUTED()),
            );
            if let Some(e) = &err {
                ui.label(
                    RichText::new(Self::window_error(self.ui_lang.as_str(), e))
                        .color(theme::DANGER_TEXT()),
                );
            }
        });
        ui.add_space(12.0);
        if left == 0 {
            ui.label(
                RichText::new(self.tx_ui(
                    "The code has expired. Ask for a new code.",
                    "Il codice è scaduto. Chiedi un codice nuovo.",
                ))
                .color(theme::DANGER_TEXT()),
            );
        } else if !colleague {
            ui.label(
                RichText::new(self.tx_ui(
                    "View only is the starting point. Ask for mouse and keyboard, or files, only for this customer.",
                    "Si parte dalla sola visione. Mouse e tastiera, o i file, si chiedono solo per questo cliente.",
                ))
                .small()
                .color(theme::MUTED()),
            );
            let ask_control = self.tx_ui("Ask for mouse and keyboard", "Chiedi mouse e tastiera");
            let ask_files = self.tx_ui("Ask for file transfer", "Chiedi il trasferimento file");
            ui.checkbox(&mut self.ask_control, ask_control);
            ui.checkbox(&mut self.ask_files, ask_files);
        }
        ui.add_space(18.0);
        let connect = left > 0
            && ui
                .add(
                    theme::primary(
                        if self.ui_lang == "it" {
                            "Collegati"
                        } else {
                            "Connect"
                        },
                        18.0,
                    )
                    .min_size(egui::vec2(ui.available_width(), 52.0)),
                )
                .clicked();
        ui.add_space(8.0);
        let cancel = ui
            .button(if self.ui_lang == "it" {
                "Annulla"
            } else {
                "Cancel"
            })
            .clicked();
        if connect {
            self.send_connect();
        } else if cancel {
            self.phase = self.ready_phase(None, String::new());
        }
    }

    fn draw_waiting(&mut self, ui: &mut egui::Ui) {
        let Phase::Waiting {
            machine,
            sent_at,
            cancel,
            customer,
            offset,
            sent_server,
            ..
        } = &self.phase
        else {
            return;
        };
        let left = if *sent_server == 0 {
            sent_at.map_or(ANSWER_TIME, |t| ANSWER_TIME.saturating_sub(t.elapsed()))
        } else {
            Duration::from_secs(attesa_rimasta(
                *sent_server,
                ters_industry_transport::client_api::server_now(0),
                *offset,
            ))
        };
        ui.vertical_centered(|ui| {
            ui.label(bold(
                if self.ui_lang == "it" {
                    "In attesa del permesso del cliente..."
                } else {
                    t("Waiting for the customer's permission...")
                },
                30.0,
            ));
            ui.label(
                RichText::new(self.tx_ui(
                    "Name from the code, not yet checked",
                    "Nome letto dal codice, non ancora controllato",
                ))
                .small()
                .color(theme::MUTED()),
            );
            ui.label(RichText::new(customer).color(theme::MUTED()));
            ui.label(RichText::new(machine).color(theme::MUTED()));
            if let Some(id) = self.wait_session {
                ui.label(
                    RichText::new(format!(
                        "{} {:02x}{:02x}{:02x}{:02x}",
                        self.tx_ui("Request", "Richiesta"),
                        id[0],
                        id[1],
                        id[2],
                        id[3]
                    ))
                    .small()
                    .color(theme::MUTED()),
                );
            }
        });
        ui.add_space(10.0);
        let m = if machine.is_empty() {
            t("Machine").to_string()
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
            [true, true, false],
            Some(([t("You · key ok"), t("Code verified"), m.as_str()], phase)),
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
            p.circle_filled(r.center(), ring * 0.47, theme::PANEL());
            art::ring(
                p,
                r.center(),
                ring * 0.43,
                12.0,
                left.as_secs_f32() / ANSWER_TIME.as_secs_f32(),
                theme::ACCENT(),
                theme::LINE(),
            );
            p.text(
                r.center(),
                egui::Align2::CENTER_CENTER,
                clock(left),
                egui::FontId::new(
                    30.0,
                    egui::FontFamily::Name(ters_industry_ui_common::BOLD.into()),
                ),
                theme::TEXT(),
            );
            ui.add_space(20.0);
            ui.vertical(|ui| {
                ui.add_space(26.0);
                ui.add_space(6.0);
                let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
                if ui
                    .add(
                        egui::Button::new((
                            egui::Atom::grow(),
                            bold(t("Cancel  (Esc)"), 15.0),
                            egui::Atom::grow(),
                        ))
                        .fill(theme::PANEL())
                        .stroke(egui::Stroke::new(2.0, theme::LINE()))
                        .corner_radius(egui::CornerRadius::same(16))
                        .min_size(egui::vec2(220.0, 48.0)),
                    )
                    .clicked()
                    || esc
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
    let inset = (r.width() * 0.18).max(radius + 78.0).min(r.width() * 0.28);
    let xs = [r.left() + inset, r.center().x, r.right() - inset];
    let a = egui::pos2(xs[0] + radius, y);
    let b = egui::pos2(xs[1] - radius * 0.8, y);
    let c = egui::pos2(xs[1] + radius * 0.8, y);
    let d = egui::pos2(xs[2] - radius, y);
    let phase = labels.map_or(0.0, |l| l.1);
    if done[1] {
        p.line_segment([a, b], egui::Stroke::new(radius * 0.09, theme::OK_BRIGHT()));
    } else {
        art::dashed(p, a, b, theme::LINE(), radius * 0.07, 0.0);
    }
    if done[2] {
        p.line_segment([c, d], egui::Stroke::new(radius * 0.09, theme::OK_BRIGHT()));
    } else if done[1] {
        art::dashed(p, c, d, theme::ACCENT(), radius * 0.09, -phase);
    } else {
        art::dashed(p, c, d, theme::LINE(), radius * 0.07, 0.0);
    }
    art::person(p, egui::pos2(xs[0], y), radius, theme::ACCENT_SOFT());
    art::vault(p, egui::pos2(xs[1], y), radius * 0.8, theme::INFO_SOFT());
    art::machine(p, egui::pos2(xs[2], y), radius, theme::OK_SOFT());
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
        p.circle_filled(q, k, theme::warning());
        for dx in [-0.4, 0.0, 0.4] {
            p.circle_filled(q + egui::vec2(dx * k, 0.0), k * 0.14, Color32::WHITE);
        }
    }
    let font = egui::FontId::new(
        if labels.is_some() { 16.0 } else { 13.0 },
        egui::FontFamily::Name(ters_industry_ui_common::BOLD.into()),
    );
    let names = labels.map_or(
        [t("You"), t("TERS Industry broker"), t("Customer's machine")],
        |l| l.0,
    );
    for (i, n) in names.iter().enumerate() {
        p.text(
            egui::pos2(xs[i], y + radius + 12.0),
            egui::Align2::CENTER_TOP,
            *n,
            font.clone(),
            if labels.is_some() {
                theme::TEXT()
            } else {
                theme::MUTED()
            },
        );
    }
}

/// Etichetta colorata con icona (permessi chiesti).
#[allow(dead_code)]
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
#[allow(dead_code, clippy::too_many_arguments)]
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
        .fill(if lit { soft } else { theme::BG_DEEP() })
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
                    if lit { color } else { theme::LINE() },
                    if lit {
                        theme::ON_ACCENT()
                    } else {
                        theme::TEXT()
                    },
                );
                ui.vertical(|ui| {
                    ui.add_space(4.0);
                    ui.label(bold(title, 16.0));
                    ui.label(RichText::new(sub).small().color(theme::MUTED()));
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (r, _) =
                        ui.allocate_exact_size(egui::vec2(26.0, 26.0), egui::Sense::hover());
                    let fill = if lit { color } else { theme::LINE() };
                    ui.painter().circle_filled(r.center(), 13.0, fill);
                    art::paint_icon(
                        ui.painter(),
                        r.shrink(6.0),
                        Icon::Check,
                        theme::on_fill(fill),
                    );
                });
            });
        })
        .response;
    let resp = resp.on_hover_text(if editable {
        t("Click to ask for it or not")
    } else {
        t("Viewing the screen is always needed")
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
    ters_industry_transport::client_api::server_now(0)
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

impl eframe::App for TechApp {
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw: &mut egui::RawInput) {
        if self.console_locked {
            return;
        }
        if let Phase::Session(v, _) = &mut self.phase {
            v.take_keys(raw);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.poll();
        // D41: il tempo passato non chiude le sessioni.
        let _ = inattivita_chiude(self.last_check.elapsed().as_secs());
        self.scan_keys();
        self.refresh_crl();
        self.maybe_ping();
        let ctx = ui.ctx().clone();
        let mut chiusure = Vec::new();
        for t in &mut self.tabs {
            let was_rec = t.viewer.tab_recording();
            t.viewer.background(&ctx);
            // La chiusura arriva tra due fotogrammi: si segnala la prima volta
            // che la scheda risulta chiusa, non solo il passaggio nello stesso fotogramma.
            if !t.viewer.is_open() && !t.close_noted {
                t.close_noted = true;
                chiusure.push((t.base_name(), was_rec || t.viewer.record_saved()));
            }
        }
        if let Some(notice) = avviso_schede_chiuse(&chiusure) {
            self.tab_notice = Some(notice);
        }
        self.exit_guard(&ctx);
        if self.console_locked {
            self.draw_locked(ui);
            ui.ctx().request_repaint_after(Duration::from_secs(1));
            return;
        }
        self.draw_crl_notice(ui);
        if let Some(notice) = self.tab_notice.clone() {
            egui::Panel::top("avviso-scheda-chiusa").show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&notice).color(theme::TEXT()));
                    if ui.button("OK").clicked() {
                        self.tab_notice = None;
                    }
                });
            });
        }
        if matches!(self.phase, Phase::Session(..)) {
            let mut switch = None;
            let mut open_another = false;
            egui::Panel::top("schede-sessioni").show(ui, |ui| {
                let current = if let Phase::Session(v, session) = &self.phase {
                    Some(etichetta_scheda(
                        &v.customer_name(),
                        &v.machine_name(),
                        session,
                        SegniScheda {
                            duplicate: self.tabs.iter().any(|t| {
                                t.viewer.customer_name() == v.customer_name()
                                    && t.machine == v.machine_name()
                            }),
                            closed: !v.is_open(),
                            ready: false,
                            unread: v.tab_unread(),
                            control: v.tab_control(),
                            call: v.tab_call(),
                            rec: v.tab_recording(),
                            timer: clock(v.tab_elapsed()),
                        },
                    ))
                } else {
                    None
                };
                let names: Vec<String> = self.tabs.iter().map(LiveTab::base_name).collect();
                let doppi = nomi_doppi(&names);
                let vertical = ui.available_width() < 900.0 || self.tabs.len() >= 4;
                let draw = |ui: &mut egui::Ui| {
                    for (i, tab) in self.tabs.iter().enumerate() {
                        let label = tab.label(doppi[i]);
                        let resp = ui.selectable_label(false, label.clone());
                        if resp.clicked() {
                            switch = Some(i);
                        }
                        resp.on_hover_text(label);
                    }
                    if let Some(label) = &current {
                        ui.selectable_label(true, label.clone())
                            .on_hover_text(label.clone());
                    }
                    if ui.button(t("Open another machine")).clicked() {
                        open_another = true;
                    }
                    if ui
                        .button(self.tx_ui("Lock console", "Blocca console"))
                        .clicked()
                    {
                        self.lock_console();
                    }
                };
                if vertical {
                    ui.vertical(draw);
                } else {
                    ui.horizontal_wrapped(draw);
                }
            });
            if open_another {
                self.park_session();
                return;
            }
            if let Some(i) = switch
                && i < self.tabs.len()
            {
                let next = self.tabs.remove(i);
                if self
                    .held
                    .as_ref()
                    .is_some_and(|h| h.ready && h.session == Some(next.session))
                {
                    self.held = None;
                }
                self.park_session();
                self.show_session(next.viewer, next.session);
                return;
            }
            self.draw_held(ui);
            if let Phase::Session(v, _) = &mut self.phase {
                match v.draw(ui) {
                    Some(EndChoice::New) => {
                        self.ctx.send_viewport_cmd(egui::ViewportCommand::Title(
                            "TERS Industry Technician".into(),
                        ));
                        self.last_ping = None;
                        if let Some(tab) = self.tabs.pop() {
                            self.show_session(tab.viewer, tab.session);
                        } else {
                            let present = self.identity.as_ref().is_some_and(|i| i.present());
                            self.phase = if present {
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
            let can_resume = ripresa_durante_attesa(waiting, self.tabs.len());
            egui::Panel::top("schede-sessioni-parcheggio").show(ui, |ui| {
                let names: Vec<String> = self.tabs.iter().map(LiveTab::base_name).collect();
                let doppi = nomi_doppi(&names);
                let vertical = ui.available_width() < 900.0 || self.tabs.len() >= 4;
                let draw = |ui: &mut egui::Ui| {
                    ui.label(t("Open sessions:"));
                    for (i, tab) in self.tabs.iter().enumerate() {
                        let label = tab.label(doppi[i]);
                        let resp = ui.add_enabled(
                            can_resume,
                            egui::Button::selectable(false, label.clone()),
                        );
                        if resp.clicked() {
                            resume = Some(i);
                        }
                        resp.on_hover_text(label);
                    }
                };
                if vertical {
                    ui.vertical(draw);
                } else {
                    ui.horizontal_wrapped(draw);
                }
            });
            if let Some(i) = resume
                && i < self.tabs.len()
            {
                if let Phase::Waiting {
                    machine,
                    cancel,
                    customer,
                    offset,
                    sent_server,
                    ..
                } = &self.phase
                {
                    self.held = Some(HeldWait {
                        machine: machine.clone(),
                        customer: customer.clone(),
                        cancel: cancel.clone(),
                        session: self.wait_session,
                        ready: false,
                        error: None,
                        offset: *offset,
                        sent_server: *sent_server,
                    });
                }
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
        if self.held.is_some() && !matches!(self.phase, Phase::Session(..)) {
            self.draw_held(ui);
        }
        if !matches!(self.phase, Phase::Setup(_)) && ui.available_width() >= 640.0 {
            self.rail(ui);
        }
        egui::Panel::bottom("sviluppo")
            .frame(
                egui::Frame::new()
                    .fill(theme::BG())
                    .inner_margin(egui::Margin::symmetric(24, 4)),
            )
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(t(
                            "Development version: technician key simulated on a USB stick.",
                        ))
                        .small()
                        .color(theme::ACCENT()),
                    );
                    if let Some(vale) = self.crl_vale() {
                        ui.label(RichText::new(vale).small().color(theme::MUTED()));
                    }
                });
            });
        let wide = ui.available_width() >= 1100.0;
        if wide
            && dati_visibili(self.identity.is_some(), self.console_locked)
            && !matches!(self.phase, Phase::Setup(_))
        {
            self.right(ui);
        }
        let compact = ui.available_width() < 800.0;
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(theme::BG())
                    .inner_margin(egui::Margin {
                        left: if compact { 12 } else { 30 },
                        right: if compact { 12 } else { 26 },
                        top: if compact { 12 } else { 24 },
                        bottom: 12,
                    }),
            )
            .show(ui, |ui| {
                theme::page(ui, |ui| {
                    let page_w = ui.available_width();
                    ui.set_max_width(page_w);
                    if !matches!(self.phase, Phase::Setup(_)) {
                        self.greeting(ui);
                        ui.add_space(if compact { 8.0 } else { 14.0 });
                    }
                    let margin = if compact { 16 } else { 30 };
                    theme::sheet(if compact { 18 } else { 28 }, margin).show(ui, |ui| {
                        // Il margine del riquadro conta due volte, più il bordo.
                        let page_w = (page_w - 2.0 * f32::from(margin) - 2.0).max(0.0);
                        ui.set_max_width(page_w);
                        let width = ui.available_width().min(900.0).min(page_w);
                        ui.horizontal(|ui| {
                            ui.add_space(((ui.available_width() - width) / 2.0).max(0.0));
                            ui.vertical(|ui| {
                                ui.set_max_width(width);
                                ui.set_width(width);
                                match &self.phase {
                                    Phase::Setup(e) => Self::draw_setup(ui, &e.clone()),
                                    Phase::Key { .. } => self.draw_key(ui),
                                    Phase::Ready { .. } => self.draw_ready(ui),
                                    Phase::Found { .. } => self.draw_found(ui),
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

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::dati_con_chiave;

    #[test]
    fn senza_chiave_niente_cronologia_ne_schede() {
        assert!(!dati_con_chiave(false));
        assert!(dati_con_chiave(true));
    }

    #[test]
    fn avviso_elenco_mostra_da_quando() {
        assert_eq!(super::utc_quando(0), "1970-01-01 00:00 UTC");
        assert_eq!(super::utc_quando(1_767_000_000), "2025-12-29 09:20 UTC");
    }

    #[test]
    fn piu_chiavi_chiedono_una_scelta() {
        assert!(!super::apertura_automatica(0, false));
        assert!(super::apertura_automatica(1, false));
        assert!(!super::apertura_automatica(2, false));
        assert!(super::apertura_automatica(2, true));
    }

    #[test]
    fn scelta_resta_sulla_stessa_chiave_se_cambia_ordine() {
        let a = std::path::PathBuf::from("/chiavi/a");
        let b = std::path::PathBuf::from("/chiavi/b");
        let found = vec![b.clone(), a.clone()];
        assert_eq!(super::indice_chiave(&found, &a), Some(1));
        assert_eq!(super::indice_chiave(&found, &b), Some(0));
        assert_eq!(
            super::indice_chiave(&found, std::path::Path::new("/chiavi/c")),
            None
        );
    }

    #[test]
    fn inattivita_non_chiude_la_sessione() {
        assert!(!super::inattivita_chiude(0));
        assert!(!super::inattivita_chiude(86_400));
    }

    #[test]
    fn chiusura_nascosta_da_un_solo_avviso() {
        let uno = super::avviso_schede_chiuse(&[("Cliente C07 · MAC-C07".into(), true)]).unwrap();
        assert_eq!(uno, "Cliente C07 · MAC-C07 closed. Recording saved.");
        assert!(super::avviso_schede_chiuse(&[]).is_none());
        let due = super::avviso_schede_chiuse(&[("A · M1".into(), false), ("B · M2".into(), true)])
            .unwrap();
        assert_eq!(due.matches("closed.").count(), 2);
    }

    #[test]
    fn schede_distinguono_nomi_uguali_e_cliente_lungo() {
        let mut a = [0u8; 16];
        a[0] = 0xab;
        a[1] = 0xcd;
        let mut b = [0u8; 16];
        b[0] = 0x11;
        b[1] = 0x22;
        let long = "Cliente con un nome molto lungo che non deve sparire dalla scheda";
        let names = vec![
            format!("{long} · MAC-1"),
            "Rossi · MAC-2".into(),
            "Rossi · MAC-2".into(),
        ];
        let doppi = super::nomi_doppi(&names);
        assert_eq!(doppi, vec![false, true, true]);
        let uno = super::etichetta_scheda(
            long,
            "MAC-1",
            &a,
            super::SegniScheda {
                duplicate: false,
                closed: false,
                ready: false,
                unread: 2,
                control: true,
                call: false,
                rec: true,
                timer: "1:02".into(),
            },
        );
        assert!(uno.starts_with(long));
        assert!(uno.contains("MAC-1"));
        assert!(uno.contains(" · 2"));
        assert!(uno.contains("control"));
        assert!(uno.contains("REC"));
        assert!(uno.contains("1:02"));
        let due = super::etichetta_scheda(
            "Rossi",
            "MAC-2",
            &a,
            super::SegniScheda {
                duplicate: true,
                closed: false,
                ready: true,
                unread: 0,
                control: false,
                call: true,
                rec: false,
                timer: "0:10".into(),
            },
        );
        let tre = super::etichetta_scheda(
            "Rossi",
            "MAC-2",
            &b,
            super::SegniScheda {
                duplicate: true,
                closed: true,
                ready: false,
                unread: 0,
                control: false,
                call: false,
                rec: false,
                timer: String::new(),
            },
        );
        assert_ne!(due, tre);
        assert!(due.contains("abcd"));
        assert!(tre.contains("1122"));
        assert!(due.contains("Ready"));
        assert!(due.contains("call"));
        assert!(tre.contains("(closed)"));
        // Dieci schede restano tutte etichettate.
        let mut labels = Vec::new();
        for i in 0..10u8 {
            let mut session = [0u8; 16];
            session[0] = i;
            let customer = if i < 2 { "Stesso" } else { "Cliente" };
            labels.push(super::etichetta_scheda(
                customer,
                "MAC",
                &session,
                super::SegniScheda {
                    duplicate: i < 2,
                    closed: false,
                    ready: false,
                    unread: 0,
                    control: false,
                    call: false,
                    rec: false,
                    timer: String::new(),
                },
            ));
        }
        assert_eq!(labels.len(), 10);
        assert_ne!(labels[0], labels[1]);
    }

    #[test]
    fn permessi_del_cliente_successivo_ripartono_spenti() {
        let (control, files) = super::permessi_nuova_richiesta();
        assert!(!control && !files);
        let asked = ters_industry_proto::Profile::VIEW_ONLY;
        assert!(ters_industry_proto::Profile::VIEW_ONLY.is_within(&asked));
        assert!(!ters_industry_proto::Profile::FULL.is_within(&asked));
    }

    #[test]
    fn nome_previsto_e_verificato_devono_coincidere() {
        assert!(crate::collega::identita_coincide(
            "Cliente Srl",
            "PC-1",
            "Cliente Srl",
            "PC-1"
        ));
        assert!(!crate::collega::identita_coincide(
            "Cliente Srl",
            "PC-1",
            "Altro Cliente",
            "PC-1"
        ));
        assert!(!crate::collega::identita_coincide(
            "Cliente Srl",
            "PC-1",
            "Cliente Srl",
            "PC-2"
        ));
    }

    #[test]
    fn nome_rifiutato_chiede_un_codice_nuovo() {
        let en = super::TechApp::window_error("en", "identity rejected");
        let it = super::TechApp::window_error("it", "identity rejected");
        assert!(en.contains("new code"));
        assert!(it.contains("codice nuovo"));
        assert!(!en.contains("identity rejected"));
    }

    #[test]
    fn blocco_nasconde_i_dati_e_non_chiude() {
        assert!(!super::dati_visibili(true, true));
        assert!(super::dati_visibili(true, false));
        assert!(!super::dati_visibili(false, false));
        assert!(!super::blocco_chiude_sessione());
    }

    #[test]
    fn attesa_usa_ora_del_server() {
        // Il PC è avanti o indietro: conta solo l'ora del server.
        assert_eq!(super::attesa_rimasta(1_000, 1_030, -30), 120);
        assert_eq!(super::attesa_rimasta(1_000, 970, 30), 120);
        assert_eq!(super::attesa_rimasta(1_000, 1_090, 0), 30);
        assert_eq!(super::attesa_rimasta(1_000, 1_200, 0), 0);
    }

    #[test]
    fn attesa_non_blocca_le_altre_sessioni() {
        assert!(super::ripresa_durante_attesa(true, 1));
        assert!(!super::ripresa_durante_attesa(true, 0));
    }
}
