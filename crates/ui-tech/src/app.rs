//! Finestra completa del programma del tecnico: chiave valida, codice breve,
//! cliente trovato, attesa del consenso, sessione e riepilogo.
//! Senza chiave valida la finestra non si apre.

use crate::collega::{self, Found, OpenTech};
use crate::config::Config;
use crate::cronologia::{self, Outcome};
use crate::rete::{self, Accepted, Net, TechIdentity};
use crate::viewer::{EndChoice, SceltaBarra, Scheda, SessionInfo, Shared, Viewer, clock};
use eframe::egui;
use egui::RichText;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ters_industry_hwkey_client::HwKey;
use ters_industry_proto::Profile;
use ters_industry_ui_common::forma::{self, Comando};
use ters_industry_ui_common::lingua::{self, t, tm};
use ters_industry_ui_common::scena::{self, Anello};
use ters_industry_ui_common::{aspetto, bold, theme};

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
    /// Pagina fuori dalle sessioni.
    pagina: Pagina,
    /// Sessione appena aperta: si passa attraverso gli archi.
    entrata: Option<Instant>,
}

/// Pagina fuori dalle sessioni.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Pagina {
    Collega,
    Assistenze,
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
        aspetto::carica(&ctx, "tecnico");
        if aspetto::bordi() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(true));
        }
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
            pagina: Pagina::Collega,
            entrata: None,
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
        let testo = tm(&format!("Blocked-key list not updated since {when}."));
        striscia(ui, "crl-stale", theme::danger_text(), &testo, None);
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
        let testo = format!("{} · {id} · {state}", held.machine);
        let ritira = (!held.ready).then(|| t("Cancel request"));
        let cancel = held.cancel.clone();
        if striscia(ui, "richiesta-in-corso", theme::COMANDA, &testo, ritira) {
            cancel.store(true, Ordering::Relaxed);
        }
    }

    /// Macchine aperte per la barra: quella in vista per prima.
    fn schede(&self) -> Vec<Scheda> {
        let mut v = Vec::new();
        if let Phase::Session(w, session) = &self.phase {
            v.push(Scheda {
                nome: w.machine_name(),
                cliente: w.customer_name(),
                aiuto: etichetta_scheda(
                    &w.customer_name(),
                    &w.machine_name(),
                    session,
                    SegniScheda {
                        duplicate: false,
                        closed: !w.is_open(),
                        ready: false,
                        unread: 0,
                        control: w.tab_control(),
                        call: w.tab_call(),
                        rec: w.tab_recording(),
                        timer: String::new(),
                    },
                ),
                nuovi: 0,
                attiva: true,
            });
        }
        let names: Vec<String> = self.tabs.iter().map(LiveTab::base_name).collect();
        let doppi = nomi_doppi(&names);
        v.extend(self.tabs.iter().zip(doppi).map(|(t, doppio)| Scheda {
            nome: if doppio {
                format!("{} {:02x}{:02x}", t.machine, t.session[0], t.session[1])
            } else {
                t.machine.clone()
            },
            cliente: t.viewer.customer_name(),
            aiuto: t.label(doppio),
            nuovi: t.viewer.tab_unread(),
            attiva: false,
        }));
        v
    }

    /// Esegue ciò che si è scelto nella barra della sessione.
    fn scelta_barra(&mut self) {
        let Phase::Session(v, _) = &mut self.phase else {
            return;
        };
        match v.scelta.take() {
            Some(SceltaBarra::Nuova) => {
                self.pagina = Pagina::Collega;
                self.park_session();
            }
            Some(SceltaBarra::Blocca) => self.lock_console(),
            Some(SceltaBarra::Lingua) => self.cambia_lingua(),
            // Il primo posto è della sessione in vista.
            Some(SceltaBarra::Apri(i)) if i > 0 && i <= self.tabs.len() => {
                let next = self.tabs.remove(i - 1);
                if self
                    .held
                    .as_ref()
                    .is_some_and(|h| h.ready && h.session == Some(next.session))
                {
                    self.held = None;
                }
                self.park_session();
                self.show_session(next.viewer, next.session);
            }
            _ => {}
        }
    }

    /// Porta una sessione in primo piano, con il suo nome nel titolo.
    fn show_session(&mut self, viewer: Viewer, session: [u8; 16]) {
        self.ctx
            .send_viewport_cmd(egui::ViewportCommand::Title(viewer.title()));
        if !matches!(self.phase, Phase::Session(..)) {
            self.entrata = Some(Instant::now());
        }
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
                .frame(forma::foglio(20))
                .show(ctx, |ui| {
                    ui.set_width(theme::modal_width(ctx, 420.0));
                    ui.label(bold(t("The report is not saved"), 19.0));
                    ui.label(t("If you exit now, what you wrote is lost."));
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        if ui.add(forma::normale(t("Go back"), 32.0)).clicked() {
                            self.confirm_report = false;
                        }
                        if ui
                            .add(forma::normale(t("Exit without saving"), 32.0))
                            .clicked()
                        {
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
            .frame(forma::foglio(20))
            .show(ctx, |ui| {
                ui.set_width(theme::modal_width(ctx, 420.0));
                ui.label(bold(t("Other sessions are still open"), 19.0));
                for t in self.tabs.iter().filter(|t| t.viewer.is_open()) {
                    ui.label(&t.machine);
                }
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if ui.add(forma::normale(t("Go back"), 32.0)).clicked() {
                        self.confirm_exit = false;
                    }
                    if ui
                        .add(forma::normale(t("End them and exit"), 32.0))
                        .clicked()
                    {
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
        testata(ui, |_| {});
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::bg()))
            .show(ui, |ui| {
                self.archi(ui, 0.0, 1.0);
                al_centro(ui, 420.0, |ui| {
                    ui.label(bold(t("Console locked"), 24.0));
                    ui.label(
                        RichText::new(t("Sessions stay open. Customer data is hidden."))
                            .color(theme::muted()),
                    );
                    ui.add_space(12.0);
                    if ui.add(forma::primario(t("Unlock"), 46.0)).clicked() {
                        self.unlock_console();
                    }
                });
            });
    }

    /// I due archi dietro a ciò che si sta facendo.
    fn archi(&self, ui: &egui::Ui, distanza: f32, ampiezza: f32) {
        let r = ui.max_rect();
        let h = (r.height() * 0.86).min(620.0);
        scena::anello(
            ui,
            egui::Rect::from_center_size(
                egui::pos2(r.center().x, r.top() + r.height() * 0.46),
                egui::vec2(r.width(), h),
            ),
            "porta",
            Anello {
                distanza,
                ampiezza,
                via: 0.0,
            },
        );
    }

    /// Passaggio attraverso gli archi, sopra la sessione appena aperta.
    fn attraversa(&mut self, ctx: &egui::Context) {
        let Some(da) = self.entrata else {
            return;
        };
        let k = da.elapsed().as_secs_f32() / 0.95;
        if k >= 1.0 || !aspetto::effetti() {
            self.entrata = None;
            return;
        }
        egui::Area::new(egui::Id::unique("attraversa"))
            .order(egui::Order::Foreground)
            .interactable(false)
            .fixed_pos(ctx.content_rect().min)
            .show(ctx, |ui| {
                let r = ctx.content_rect();
                let velo = 1.0 - ((k - 0.45) / 0.5).clamp(0.0, 1.0);
                ui.painter()
                    .rect_filled(r, 0.0, theme::bg().gamma_multiply(velo));
                scena::anello(
                    ui,
                    egui::Rect::from_center_size(
                        r.center(),
                        egui::vec2(r.width(), (r.height() * 0.82).min(620.0)),
                    ),
                    "porta",
                    Anello {
                        distanza: 0.0,
                        ampiezza: 1.0,
                        via: k,
                    },
                );
            });
        ctx.request_repaint();
    }

    /// Schermata con dati finti, per le immagini dei documenti.
    #[cfg(debug_assertions)]
    pub(crate) fn vetrina(&mut self, fase: &str, schermo: &str) {
        self.ui_lang = "it".into();
        self.ping = Some(Ok(28));
        self.phase = match fase {
            "collega" => Phase::Ready {
                code: "K7P4".into(),
                error: None,
                looking: false,
            },
            "storico" => {
                let ora = rete_now();
                self.history = [
                    (
                        "Occhialeria Nord",
                        "Linea 04",
                        1500,
                        "control, files",
                        "ended by the technician",
                        Outcome::Ok,
                        7200,
                    ),
                    (
                        "Lenti Adriatica",
                        "Linea 01",
                        2400,
                        "control",
                        "ended by the customer",
                        Outcome::Ok,
                        90_000,
                    ),
                    (
                        "Ottica Tevere",
                        "Linea 02",
                        0,
                        "view only",
                        "refused by the customer",
                        Outcome::Failed,
                        400_000,
                    ),
                ]
                .into_iter()
                .map(|(c, m, s, p, r, o, fa)| cronologia::Entry {
                    when: ora - fa,
                    customer: c.into(),
                    machine: m.into(),
                    seconds: s,
                    perms: p.into(),
                    result: r.into(),
                    outcome: o,
                })
                .collect();
                self.pagina = Pagina::Assistenze;
                Phase::Ready {
                    code: String::new(),
                    error: None,
                    looking: false,
                }
            }
            "trovato" => match Found::vetrina(rete_now() + 540) {
                Some(found) => Phase::Found { found, error: None },
                None => return,
            },
            "richiesta" => Phase::Waiting {
                machine: "Linea 04".into(),
                sent_at: Some(Instant::now()),
                cancel: Arc::new(AtomicBool::new(false)),
                customer: "Occhialeria Nord".into(),
                offset: 0,
                sent_server: 0,
            },
            "chiave" => Self::key_phase(None),
            _ => {
                self.phase = Self::key_phase(None);
                self.show_session(crate::vetrina::sessione(schermo, fase), [1; 16]);
                if fase != "attraversa" {
                    self.entrata = None;
                }
                return;
            }
        };
    }

    fn cambia_lingua(&mut self) {
        let nuova = if self.ui_lang == "it" { "en" } else { "it" };
        lingua::imposta(nuova);
        self.ui_lang = nuova.into();
    }

    /// Testata fuori dalle sessioni: pagine e impostazioni.
    fn testata_porta(&mut self, ui: &mut egui::Ui) {
        let mut blocca = false;
        let mut cambia = false;
        testata(ui, |ui| {
            let voce = |ui: &mut egui::Ui, nome, on| {
                Comando {
                    nome,
                    scritta: true,
                    acceso: on,
                    ..Default::default()
                }
                .show(ui)
            };
            if dati_visibili(self.identity.is_some(), self.console_locked) {
                if voce(ui, t("Connect"), self.pagina == Pagina::Collega).clicked() {
                    self.pagina = Pagina::Collega;
                }
                if voce(ui, t("Past support"), self.pagina == Pagina::Assistenze).clicked() {
                    self.pagina = Pagina::Assistenze;
                }
            }
            let r = voce(ui, t("Settings"), false);
            egui::Popup::menu(&r)
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                .frame(forma::foglio(6).corner_radius(egui::CornerRadius::same(16)))
                .show(|ui| {
                    ui.set_width(270.0);
                    let scuro = theme::is_dark();
                    let nome = if scuro {
                        t("Light theme")
                    } else {
                        t("Dark theme")
                    };
                    if forma::voce(ui, false, nome, "") {
                        aspetto::metti_scuro(ui.ctx(), !scuro);
                    }
                    if forma::voce(
                        ui,
                        aspetto::effetti(),
                        t("3D effects"),
                        t("If the PC is slow, turn them off"),
                    ) {
                        aspetto::metti_effetti(!aspetto::effetti());
                    }
                    if forma::voce(
                        ui,
                        aspetto::bordi(),
                        t("Windows borders"),
                        t("Use the title bar of Windows"),
                    ) {
                        aspetto::metti_bordi(!aspetto::bordi());
                        ui.ctx()
                            .send_viewport_cmd(
                                egui::ViewportCommand::Decorations(aspetto::bordi()),
                            );
                    }
                    let altra = if self.ui_lang == "it" {
                        "English"
                    } else {
                        "Italiano"
                    };
                    cambia = forma::voce(ui, false, altra, "");
                    if self.identity.is_some() {
                        blocca =
                            forma::voce(ui, false, t("Lock the console"), t("Sessions stay open"));
                    }
                });
        });
        if cambia {
            self.cambia_lingua();
        }
        if blocca {
            self.lock_console();
        }
    }

    /// Chiave, server ed elenco dei bloccati, in basso.
    fn piede(&self, ui: &mut egui::Ui) {
        egui::Panel::bottom("piede")
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(theme::bg())
                    .inner_margin(egui::Margin::symmetric(20, 10)),
            )
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let mut stato = Vec::new();
                    if let Some(id) = &self.identity {
                        let giorni = id.days_left();
                        stato.push(tm(&format!(
                            "{}, certificate valid for {giorni} days",
                            id.body.subject
                        )));
                    }
                    let (testo, c) = match &self.ping {
                        Some(Ok(ms)) => (tm(&format!("server ready, {ms} ms")), theme::muted()),
                        Some(Err(_)) => {
                            (t("server not reachable").to_owned(), theme::danger_text())
                        }
                        None => (String::new(), theme::muted()),
                    };
                    if !testo.is_empty() {
                        stato.push(testo);
                    }
                    ui.label(RichText::new(stato.join(" · ")).size(13.0).color(c));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(t(
                                "Development version: technician key simulated on a USB stick.",
                            ))
                            .size(12.0)
                            .color(theme::warning()),
                        );
                        if let Some(vale) = self.crl_vale() {
                            ui.label(RichText::new(vale).size(12.0).color(theme::muted()));
                        }
                    });
                });
            });
    }

    /// Assistenze passate su questo PC.
    fn draw_storico(&self, ui: &mut egui::Ui) {
        theme::page(ui, |ui| {
            let largo = (ui.available_width() - 48.0).min(940.0);
            ui.horizontal(|ui| {
                ui.add_space((ui.available_width() - largo) / 2.0);
                ui.vertical(|ui| {
                    ui.set_width(largo);
                    ui.add_space(20.0);
                    ui.label(bold(t("Past support"), 32.0));
                    ui.add_space(12.0);
                    if self.history.is_empty() {
                        ui.label(
                            RichText::new(t("No support yet on this PC.")).color(theme::muted()),
                        );
                    }
                    let ora = rete_now();
                    for e in &self.history {
                        ui.horizontal(|ui| {
                            ui.set_height(42.0);
                            let col = |ui: &mut egui::Ui, w: f32, testo: egui::RichText| {
                                ui.allocate_ui_with_layout(
                                    egui::vec2(largo * w, 42.0),
                                    egui::Layout::left_to_right(egui::Align::Center),
                                    |ui| {
                                        ui.set_width(largo * w);
                                        ui.add(egui::Label::new(testo).truncate());
                                    },
                                );
                            };
                            let chi = if e.customer.is_empty() {
                                e.machine.clone()
                            } else {
                                format!("{} · {}", e.customer, e.machine)
                            };
                            col(ui, 0.32, bold(chi, 14.0));
                            col(
                                ui,
                                0.24,
                                RichText::new(if e.seconds > 0 {
                                    format!(
                                        "{} · {}",
                                        clock(Duration::from_secs(e.seconds)),
                                        tm(&e.perms)
                                    )
                                } else {
                                    tm(&e.perms)
                                }),
                            );
                            col(
                                ui,
                                0.16,
                                RichText::new(cronologia::ago(e.when, ora)).color(theme::muted()),
                            );
                            col(
                                ui,
                                0.24,
                                RichText::new(tm(&e.result)).color(match e.outcome {
                                    cronologia::Outcome::Ok => theme::ok_text(),
                                    cronologia::Outcome::Warning => theme::warning(),
                                    cronologia::Outcome::Failed => theme::danger_text(),
                                }),
                            );
                        });
                        ui.separator();
                    }
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(t("To connect again you always need a new code."))
                            .color(theme::muted()),
                    );
                    ui.add_space(24.0);
                });
            });
        });
    }

    fn draw_setup(ui: &mut egui::Ui, error: &str) {
        ui.label(bold(t("Program not configured"), 24.0));
        ui.label(RichText::new(tm(error)).color(theme::danger_text()));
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
        let many = found.len() > 1;
        let opening_now = opening.is_some();
        let keys = found.clone();
        if let Some(e) = error.clone() {
            ui.label(RichText::new(tm(&e)).color(theme::danger_text()));
        }
        ui.label(bold(
            if opening_now {
                t("Opening the key")
            } else {
                t("Insert the TERS Industry key")
            },
            24.0,
        ));
        if many && !opening_now {
            ui.label(
                RichText::new(t("More than one key is inserted. Choose which one to use."))
                    .color(theme::muted()),
            );
            ui.add_space(8.0);
            for (i, path) in keys.iter().enumerate() {
                let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("key");
                if ui
                    .add(forma::normale(
                        &format!("{} {name}", t("Use the key")),
                        40.0,
                    ))
                    .clicked()
                    && let Phase::Key { chosen, picked, .. } = &mut self.phase
                {
                    *chosen = i;
                    *picked = true;
                }
            }
            self.try_open();
        } else {
            ui.label(
                RichText::new(t("It is found by itself, without a PIN.")).color(theme::muted()),
            );
            ui.add_space(4.0);
            ui.spinner();
        }
        self.ctx.request_repaint_after(Duration::from_millis(500));
    }

    fn draw_ready(&mut self, ui: &mut egui::Ui) {
        let looking = matches!(self.phase, Phase::Ready { looking: true, .. });
        if self.pc_ok == Some(false)
            && let Some(open) = &self.open
        {
            ui.label(bold(t("This PC is waiting for IT approval"), 20.0));
            ui.label(
                RichText::new(collega::codice_pc(open))
                    .font(forma::forte(44.0))
                    .color(theme::text()),
            );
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
        ui.label(
            RichText::new(t("Customer's code"))
                .font(forma::medio(20.0))
                .color(theme::muted()),
        );
        let enter = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
        // Un codice di un collega o un invito è più lungo: il carattere si adatta.
        let lungo = code.chars().count();
        let corpo = if lungo <= 10 {
            60.0
        } else if lungo <= 18 {
            34.0
        } else {
            18.0
        };
        let prima = code.clone();
        let r = ui.add_enabled(
            !looking,
            egui::TextEdit::singleline(code)
                .font(forma::forte(corpo))
                .frame(egui::Frame::NONE)
                .align(egui::Align2::CENTER_CENTER)
                .desired_width(ui.available_width())
                .min_size(egui::vec2(0.0, 84.0))
                .hint_text("XXXX-XXXX"),
        );
        ters_industry_ui_common::art::accessibile(ui, &r, t("Customer's code"));
        if *code != prima {
            *code = in_bella(code, &prima);
            if let Some(mut st) = egui::TextEdit::load_state(ui.ctx(), r.id) {
                let fine = egui::text::CCursor::new(code.chars().count());
                st.cursor
                    .set_char_range(Some(egui::text::CCursorRange::one(fine)));
                st.store(ui.ctx(), r.id);
            }
        }
        if !r.has_focus() && ui.memory(|m| m.focused().is_none()) {
            r.request_focus();
        }
        let ok = !code.trim().is_empty() && !looking;
        let go = ui
            .add_enabled(
                ok,
                forma::primario(t("Connect"), 46.0).min_size(egui::vec2(150.0, 46.0)),
            )
            .clicked()
            || (ok && enter);
        ui.add_space(4.0);
        let open_image = ui
            .add_enabled(
                !looking,
                egui::Button::new(
                    RichText::new(t("Read the code from an image")).color(theme::accent_text()),
                )
                .fill(egui::Color32::TRANSPARENT),
            )
            .clicked();
        if looking {
            ui.horizontal(|ui| {
                ui.add_space((ui.available_width() - 190.0) / 2.0);
                ui.spinner();
                ui.label(t("Checking the code..."));
            });
        }
        if let Some(e) = error {
            ui.label(
                RichText::new(Self::window_error(lang.as_str(), e)).color(theme::danger_text()),
            );
            if let Some(fail) = &fail
                && ui
                    .add(forma::normale(t("Copy the technical details"), 28.0))
                    .clicked()
            {
                ui.ctx().copy_text(fail.technical());
            }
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
        let colleague = found.colleague;
        let err = error.clone();
        let local = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let left = crate::codice::secondi_rimasti(found.expires, local, found.offset);
        ui.label(
            RichText::new(if colleague {
                t("A colleague invites you to")
            } else {
                t("You are about to connect to")
            })
            .font(forma::medio(16.0))
            .color(theme::muted()),
        );
        ui.label(bold(&machine, 32.0));
        ui.label(RichText::new(&customer).size(16.0));
        ui.label(
            RichText::new(t(
                "Names read from the code. After the consent this PC checks the certificate: if they differ, nothing opens.",
            ))
            .size(12.0)
            .color(theme::muted()),
        );
        if let Some(e) = &err {
            ui.label(
                RichText::new(Self::window_error(self.ui_lang.as_str(), e))
                    .color(theme::danger_text()),
            );
        }
        ui.add_space(8.0);
        if left == 0 {
            ui.label(
                RichText::new(t("The code has expired. Ask for a new code."))
                    .color(theme::danger_text()),
            );
        } else if !colleague {
            ui.label(bold(t("What do you ask for?"), 14.0));
            for (v, nome) in [
                (&mut self.ask_control, t("Mouse and keyboard")),
                (&mut self.ask_files, t("File transfer")),
            ] {
                let on = *v;
                let b = egui::Button::new((
                    RichText::new(if on { "✔" } else { "  " }),
                    egui::Atom::grow(),
                    forma::scritta(nome, 14.0),
                    egui::Atom::grow(),
                    RichText::new(if on { t("asked") } else { t("no") })
                        .size(12.0)
                        .color(theme::muted()),
                ))
                .fill(if on {
                    theme::accent_soft()
                } else {
                    theme::fill()
                })
                .corner_radius(egui::CornerRadius::same(10))
                .min_size(egui::vec2(280.0, 36.0));
                if ui.add(b).clicked() {
                    *v = !on;
                }
            }
            ui.label(
                RichText::new(t("The screen is always asked. The customer can say less."))
                    .size(12.0)
                    .color(theme::muted()),
            );
        }
        ui.add_space(10.0);
        let mut connect = false;
        let mut cancel = false;
        ui.horizontal(|ui| {
            ui.add_space((ui.available_width() - 250.0).max(0.0) / 2.0);
            cancel = ui
                .add(forma::normale(t("Cancel"), 46.0).min_size(egui::vec2(100.0, 46.0)))
                .clicked();
            connect = ui
                .add_enabled(
                    left > 0,
                    forma::primario(t("Connect"), 46.0).min_size(egui::vec2(140.0, 46.0)),
                )
                .clicked();
        });
        if left > 0 {
            ui.label(
                RichText::new(tm(&format!(
                    "The code expires in {}:{:02}",
                    left / 60,
                    left % 60
                )))
                .size(12.0)
                .color(theme::muted()),
            );
        }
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
        ui.label(
            RichText::new(t("Waiting for the customer's permission..."))
                .font(forma::medio(16.0))
                .color(theme::muted()),
        );
        ui.label(bold(
            if machine.is_empty() {
                t("Machine")
            } else {
                machine.as_str()
            },
            32.0,
        ));
        ui.label(RichText::new(customer).size(16.0));
        ui.label(
            RichText::new(clock(left))
                .font(forma::forte(44.0))
                .color(theme::text()),
        );
        ui.label(
            RichText::new(t("Name from the code, not yet checked"))
                .size(12.0)
                .color(theme::muted()),
        );
        if let Some(id) = self.wait_session {
            ui.label(
                RichText::new(format!(
                    "{} {:02x}{:02x}{:02x}{:02x}",
                    t("Request"),
                    id[0],
                    id[1],
                    id[2],
                    id[3]
                ))
                .size(12.0)
                .color(theme::muted()),
            );
        }
        ui.add_space(8.0);
        let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
        if ui.add(forma::normale(t("Cancel  (Esc)"), 40.0)).clicked() || esc {
            cancel.store(true, Ordering::Relaxed);
        }
        self.ctx.request_repaint_after(Duration::from_millis(200));
    }
}

/// Codice scritto a mano: maiuscole e trattino dopo quattro caratteri. Un
/// codice incollato più lungo (invito di un collega) resta com'è.
fn in_bella(ora: &str, prima: &str) -> String {
    let soli: String = ora
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_ascii_uppercase();
    let corto = ora
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c.is_whitespace());
    if !corto || soli.len() > 8 {
        return ora.to_owned();
    }
    // Cancellando il trattino non deve ricomparire subito.
    if soli.len() < 4 || (soli.len() == 4 && prima.len() > ora.len()) {
        return soli;
    }
    format!("{}-{}", &soli[..4], &soli[4..])
}

/// Contenuto al centro degli archi, largo `w`.
fn al_centro(ui: &mut egui::Ui, w: f32, add: impl FnOnce(&mut egui::Ui)) {
    let r = ui.max_rect();
    let id = ui.scope_id().with("al-centro");
    let alto: f32 = ui.data(|d| d.get_temp(id)).unwrap_or(220.0);
    let w = w.min(r.width() - 24.0);
    let y = (r.top() + r.height() * 0.46 - alto / 2.0).max(r.top() + 4.0);
    let q = egui::Rect::from_min_max(
        egui::pos2(r.center().x - w / 2.0, y),
        egui::pos2(r.center().x + w / 2.0, r.bottom()),
    );
    let mut c = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(q)
            .layout(egui::Layout::top_down(egui::Align::Center)),
    );
    egui::ScrollArea::vertical()
        .id_salt("centro")
        .auto_shrink([false, true])
        .show(&mut c, |ui| {
            ui.vertical_centered(|ui| {
                add(ui);
                let h = ui.min_rect().height();
                if (h - alto).abs() > 0.5 {
                    ui.data_mut(|d| d.insert_temp(id, h));
                    ui.ctx().request_repaint();
                }
            });
        });
}

/// Testata del programma: marchio, voci e comandi della finestra.
pub(crate) fn testata(ui: &mut egui::Ui, voci: impl FnOnce(&mut egui::Ui)) {
    egui::Panel::top("testata")
        .exact_size(crate::viewer::barra::BARRA)
        .show_separator_line(false)
        .frame(
            egui::Frame::new()
                .fill(theme::bg())
                .inner_margin(egui::Margin {
                    left: 14,
                    right: 6,
                    top: 8,
                    bottom: 8,
                }),
        )
        .show(ui, |ui| {
            forma::trascina_finestra(ui, ui.max_rect().expand2(egui::vec2(6.0, 8.0)));
            ui.horizontal(|ui| {
                ui.set_height(36.0);
                let (r, _) = ui.allocate_exact_size(egui::vec2(28.0, 28.0), egui::Sense::hover());
                forma::segno(ui.painter(), r, 0.0);
                ui.label(bold("TERS Industry", 16.0));
                ui.add_space(12.0);
                voci(ui);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    forma::comandi_finestra_al_contrario(ui);
                });
            });
        });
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

/// Avviso a tutta larghezza sotto la testata. Vero se il pulsante è premuto.
fn striscia(
    ui: &mut egui::Ui,
    id: &'static str,
    colore: egui::Color32,
    testo: &str,
    azione: Option<&str>,
) -> bool {
    egui::Panel::top(id)
        .show_separator_line(false)
        .frame(
            egui::Frame::new()
                .fill(theme::bg())
                .inner_margin(egui::Margin::symmetric(20, 4)),
        )
        .show(ui, |ui| forma::avviso(ui, colore, testo, azione))
        .inner
}

impl eframe::App for TechApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        theme::bg().to_normalized_gamma_f32()
    }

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
        forma::bordi_ridimensiona(&ctx);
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
        let in_sessione = matches!(self.phase, Phase::Session(..));
        if !in_sessione {
            self.testata_porta(ui);
            if self.console_locked {
                return;
            }
        }
        if let Some(notice) = self.tab_notice.clone()
            && striscia(
                ui,
                "avviso-scheda-chiusa",
                theme::FERMO,
                &notice,
                Some("OK"),
            )
        {
            self.tab_notice = None;
        }
        if matches!(self.phase, Phase::Session(..)) {
            self.draw_crl_notice(ui);
            let schede = self.schede();
            self.draw_held(ui);
            if let Phase::Session(v, _) = &mut self.phase {
                match v.draw(ui, &schede) {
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
            self.attraversa(&ctx);
            self.scelta_barra();
            return;
        }
        if !self.tabs.is_empty() {
            let mut resume = None;
            let waiting = matches!(self.phase, Phase::Waiting { .. });
            let can_resume = ripresa_durante_attesa(waiting, self.tabs.len());
            egui::Panel::top("schede-sessioni-parcheggio")
                .show_separator_line(false)
                .frame(
                    egui::Frame::new()
                        .fill(theme::bg())
                        .inner_margin(egui::Margin::symmetric(20, 4)),
                )
                .show(ui, |ui| {
                    let names: Vec<String> = self.tabs.iter().map(LiveTab::base_name).collect();
                    let doppi = nomi_doppi(&names);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(t("Open sessions:")).color(theme::muted()));
                        for (i, tab) in self.tabs.iter().enumerate() {
                            let label = tab.label(doppi[i]);
                            if ui
                                .add_enabled(can_resume, forma::normale(&label, 32.0))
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
        self.draw_crl_notice(ui);
        self.piede(ui);
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::bg()))
            .show(ui, |ui| {
                if self.pagina == Pagina::Assistenze
                    && dati_visibili(self.identity.is_some(), self.console_locked)
                    && matches!(self.phase, Phase::Ready { .. } | Phase::Found { .. })
                {
                    self.draw_storico(ui);
                    return;
                }
                let (distanza, ampiezza) = match &self.phase {
                    Phase::Ready { code, looking, .. } => {
                        let n = code.chars().filter(char::is_ascii_alphanumeric).count();
                        (
                            0.72 - n.min(8) as f32 * if *looking { 0.08 } else { 0.05 },
                            1.0,
                        )
                    }
                    Phase::Found { .. } => (0.45, 1.0),
                    Phase::Waiting { .. } => (0.12, 1.0),
                    _ => (0.8, 1.0),
                };
                self.archi(ui, distanza, ampiezza);
                al_centro(ui, 440.0, |ui| match &self.phase {
                    Phase::Setup(e) => Self::draw_setup(ui, &e.clone()),
                    Phase::Key { .. } => self.draw_key(ui),
                    Phase::Ready { .. } => self.draw_ready(ui),
                    Phase::Found { .. } => self.draw_found(ui),
                    Phase::Waiting { .. } => self.draw_waiting(ui),
                    Phase::Session(..) => {}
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
