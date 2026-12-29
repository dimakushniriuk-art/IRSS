//! Chiave del tecnico e sessione: usati dalla finestra e da `collega`.

use crate::config::Config;
use crate::viewer::Shared;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use ters_industry_hwkey_client::HwKey;
use ters_industry_hwkey_client::sim::{SIM_DIR, SimUsbKey, TECH_CERT_FILE};
use ters_industry_proto::{
    ApiRequest, CertBody, Certificate, Profile, RevocationList, TrustAnchor,
};
use ters_industry_transport::client_api::{call, server_now};
use ters_industry_transport::{
    CloseReason, Event, Outgoing, PeerIdentity, RelayClient, Role, establish_on_relay, run_session,
    while_disconnected,
};
use ters_industry_ui_common::{ChatLink, LinkConfig, Recorder};
use tokio::sync::mpsc;

/// Canale cifrato con la macchina.
pub type Channel = ters_industry_transport::SecureChannel<ters_industry_transport::RelayStream>;

/// Elenco di revoca condiviso: i cloni vedono l'aggiornamento a programma aperto.
#[derive(Debug, Clone)]
pub struct LiveCrl(Arc<Mutex<RevocationList>>);

impl LiveCrl {
    /// Nuovo elenco condiviso.
    pub fn new(crl: RevocationList) -> Self {
        Self(Arc::new(Mutex::new(crl)))
    }

    /// Copia attuale, da usare per una verifica.
    pub fn snapshot(&self) -> RevocationList {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Contenuto non verificato, solo per le prove.
    pub fn peek(
        &self,
    ) -> Result<ters_industry_proto::RevocationBody, ters_industry_proto::ProtoError> {
        self.snapshot().peek()
    }

    fn replace(&self, crl: RevocationList) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = crl;
    }
}

impl From<RevocationList> for LiveCrl {
    fn from(crl: RevocationList) -> Self {
        Self::new(crl)
    }
}

/// Centralino e fiducia: tutto quello che serve oltre alla chiave.
#[derive(Debug, Clone)]
pub struct Net {
    /// Centralino (`host:porta` o `IP:porta`).
    pub server: String,
    /// Certificato del centralino.
    pub cert_server: Vec<u8>,
    /// Proxy HTTP CONNECT in uscita (`host:porta`), se c'è.
    pub proxy: Option<String>,
    /// Radice di fiducia.
    pub anchor: TrustAnchor,
    /// Radice successiva, durante il passaggio.
    pub next_anchor: Option<TrustAnchor>,
    /// Elenco di revoca.
    pub crl: LiveCrl,
}

impl Net {
    /// Legge i file indicati.
    pub fn load(
        server: &str,
        cert_server: &Path,
        radice: &Path,
        revoche: &Path,
    ) -> Result<Self, String> {
        Self::load_proxy(server, cert_server, radice, revoche, None)
    }

    /// Come [`Self::load`], con proxy facoltativo.
    pub fn load_proxy(
        server: &str,
        cert_server: &Path,
        radice: &Path,
        revoche: &Path,
        proxy: Option<String>,
    ) -> Result<Self, String> {
        let read = |p: &Path| std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()));
        if server.rsplit_once(':').is_none() {
            return Err(format!("invalid broker address: {server}"));
        }
        Ok(Net {
            server: server.to_owned(),
            cert_server: read(cert_server)?,
            proxy,
            anchor: ters_industry_proto::radice_da_bytes(&read(radice)?)?,
            next_anchor: crate::rete::radice_prossima(radice)?,
            crl: LiveCrl::new(
                RevocationList::from_bytes(&read(revoche)?).map_err(|e| e.to_string())?,
            ),
        })
    }

    /// Dalla configurazione.
    pub fn from_config(c: &Config) -> Result<Self, String> {
        Self::load_proxy(
            &c.server,
            &c.cert_server,
            &c.radice,
            &c.revoche,
            c.proxy.clone(),
        )
    }

    /// Client verso il centralino (QUIC, poi TCP; proxy se impostato).
    pub fn client(&self) -> Result<RelayClient, String> {
        RelayClient::connect_to(&self.server, &self.cert_server, self.proxy.as_deref())
            .map_err(|e| e.to_string())
    }

    /// Ricarica l'elenco di revoca. Una copia più vecchia o non firmata si rifiuta.
    pub fn reload_crl(&mut self, path: &Path) -> Result<(), String> {
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let crl = RevocationList::from_bytes(&bytes).map_err(|e| e.to_string())?;
        let now = server_now(0);
        crl.verify_con_prossima(&self.anchor, self.next_anchor.as_ref(), now)
            .map_err(|e| e.to_string())?;
        let incoming = crl.peek().map_err(|e| e.to_string())?;
        let current = self.crl.peek().map_err(|e| e.to_string())?;
        if incoming.issued_at < current.issued_at {
            return Err("older revocation list refused".into());
        }
        self.crl.replace(crl);
        Ok(())
    }
}

/// Chiave del tecnico aperta e certificato verificato.
pub struct TechIdentity {
    /// Chiave.
    pub key: SimUsbKey,
    /// Certificato.
    pub cert: Certificate,
    /// Contenuto verificato del certificato.
    pub body: CertBody,
}

impl TechIdentity {
    /// Vero se la chiave è ancora inserita.
    pub fn present(&self) -> bool {
        self.key.is_present()
    }

    /// Giorni di validità rimasti.
    pub fn days_left(&self) -> i64 {
        (i64::try_from(self.body.not_after).unwrap_or(0)
            - i64::try_from(server_now(0)).unwrap_or(0))
            / 86_400
    }
}

/// Cartelle in cui può trovarsi una chiavetta (unità rimovibili).
pub fn candidate_roots() -> Vec<PathBuf> {
    ters_industry_ui_common::removable_roots()
}

/// Carica la radice successiva se il file c'è accanto alla radice attuale.
pub fn radice_prossima(radice: &Path) -> Result<Option<TrustAnchor>, String> {
    let path = radice
        .parent()
        .unwrap_or(Path::new("."))
        .join("radice-prossima.anchor");
    if !path.is_file() {
        return Ok(None);
    }
    let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(Some(ters_industry_proto::radice_da_bytes(&bytes)?))
}

/// Chiavette che contengono una chiave di tecnico.
pub fn find_tech_keys(roots: &[PathBuf]) -> Vec<PathBuf> {
    roots
        .iter()
        .filter(|r| r.join(SIM_DIR).join(TECH_CERT_FILE).is_file())
        .cloned()
        .collect()
}

/// Sessione accettata e canale cifrato verificato.
pub struct Accepted {
    /// Canale.
    pub channel: Channel,
    /// Collegamento al centralino (serve ancora per il registro).
    pub client: RelayClient,
    /// Macchina.
    pub machine: String,
    /// Profilo concesso dal cliente.
    pub granted: Profile,
    /// Consenso completo: oscuramento, blocco locale, finestre di amministratore.
    pub complete: bool,
    /// ID della sessione.
    pub session_id: [u8; 16],
    /// Accesso del tecnico al centralino (per il cellulare del cliente).
    pub token: [u8; 16],
    /// Differenza tra l'ora del centralino e quella di questo PC (secondi).
    pub offset: i64,
    /// Nome verificato del tecnico.
    pub me: String,
    /// Lingua del cliente.
    pub language: String,
}

/// Ritardo di andata e ritorno verso il centralino (ms), misurato con una
/// richiesta di sfida (nessun login).
pub async fn ping(net: &Net) -> Result<u64, String> {
    let client = net.client()?;
    let mut api = client.api().await.map_err(|e| e.to_string())?;
    let t = std::time::Instant::now();
    call(&mut api, &ApiRequest::Challenge).await?;
    let ms = u64::try_from(t.elapsed().as_millis()).unwrap_or(u64::MAX);
    client.shutdown().await;
    Ok(ms)
}

/// Lingua del tecnico e traduttore (se la cartella dei modelli esiste).
pub fn link_config(
    lang: &str,
    models: Option<PathBuf>,
    granted: &Profile,
    dest: PathBuf,
) -> LinkConfig {
    let models = models.or_else(|| {
        std::env::current_exe()
            .ok()
            .and_then(|e| e.parent().map(|d| d.join("modelli-traduzione")))
    });
    let translator = models.filter(|d| d.is_dir()).and_then(|d| {
        if let Err(e) = ters_industry_translate::verify_package(&d) {
            println!("Translation package refused: {e}");
            return None;
        }
        if let Err(e) = verify_model_signature(&d) {
            println!("Translation package refused: {e}");
            return None;
        }
        let glossary = std::fs::read_to_string(d.join("glossario.txt"))
            .map(|t| ters_industry_translate::Glossary::parse(&t))
            .unwrap_or_default();
        let store = ters_industry_translate::ModelStore::open(&d);
        println!(
            "Translation: {} models in {} ({} glossary entries).",
            store.models().len(),
            d.display(),
            glossary.len()
        );
        Some(ters_industry_translate::Translator::new(store, glossary))
    });
    LinkConfig {
        side: ters_industry_chat::Side::Technician,
        lang: lang.to_string(),
        files_allowed: granted.files,
        dest,
        translator,
        flow: Some(ters_industry_transport::Flow::new()),
        report: None,
        files_ui: None,
    }
}

/// Sessione in corso con la finestra.
pub struct Running {
    /// Stato condiviso con la finestra.
    pub shared: Arc<Mutex<Shared>>,
    /// Verso la macchina.
    pub out: mpsc::Sender<Outgoing>,
    /// Chat e file.
    pub link: Arc<ChatLink>,
    /// Fine della sessione.
    pub task: tokio::task::JoinHandle<CloseReason>,
}

/// Dati per rientrare nella sessione già accettata se cade la rete.
#[derive(Clone)]
pub struct TechRejoin {
    /// Collegamento al centralino.
    pub client: RelayClient,
    /// Login del tecnico.
    pub token: [u8; 16],
    /// Sessione.
    pub session_id: [u8; 16],
    /// Centralino e fiducia.
    pub net: Net,
    /// Identità del tecnico.
    pub id: Arc<TechIdentity>,
    /// Macchina attesa.
    pub machine: String,
    /// Cliente della macchina, per la chiave master.
    pub customer: String,
    /// Differenza tra l'ora del centralino e quella di questo PC (secondi).
    pub offset: i64,
}

/// Durata massima di un tentativo: l'altro capo può essere già rientrato e
/// caduto di nuovo, e il relay lo aspetterebbe due minuti.
const REJOIN_ATTEMPT: Duration = Duration::from_secs(15);
/// Attesa massima della ripresa, in secondi.
static RESUME_SECS: AtomicU64 = AtomicU64::new(120);

/// Imposta la finestra di ripresa (`resume-secs`, da 30 a 600).
pub fn set_resume_secs(secs: u64) {
    RESUME_SECS.store(secs.clamp(30, 600), Ordering::Relaxed);
}

pub(crate) fn resume_secs_pub() -> u64 {
    resume_secs()
}

fn resume_secs() -> u64 {
    RESUME_SECS.load(Ordering::Relaxed)
}
/// Attesa massima del centralino a fine sessione.
const BROKER_CLOSE: Duration = Duration::from_secs(3);

pub(crate) fn reconnectable(r: &CloseReason) -> bool {
    matches!(r, CloseReason::Timeout | CloseReason::Error(_))
}

pub(crate) async fn try_rejoin(r: &TechRejoin) -> Result<Channel, String> {
    let start = std::time::Instant::now();
    loop {
        let attempt = async {
            let io = r
                .client
                .open(r.session_id, Role::Technician.code(), r.token)
                .await
                .map_err(|e| e.to_string())?;
            let crl_now = r.net.crl.snapshot();
            let me = PeerIdentity {
                anchor: &r.net.anchor,
                next_anchor: r.net.next_anchor.as_ref(),
                crl: &crl_now,
                my_cert: &r.id.cert,
                signer: &r.id.key,
                expect_subject: &r.machine,
                expect_org: Some(r.customer.as_str()),
            };
            establish_on_relay(
                io,
                Role::Technician,
                r.session_id,
                &me,
                server_now(r.offset),
            )
            .await
            .map_err(|e| e.to_string())
        };
        if let Ok(Ok(ch)) = tokio::time::timeout(REJOIN_ATTEMPT, attempt).await {
            return Ok(ch);
        }
        if !r.id.present() {
            return Err("technician key removed".into());
        }
        if start.elapsed() > Duration::from_secs(resume_secs()) {
            return Err("reconnect failed".into());
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
}

pub(crate) async fn close_on_broker(r: &TechRejoin) {
    let tell = async {
        if let Ok(mut api) = r.client.api().await {
            let _ = call(
                &mut api,
                &ApiRequest::SessionClosed {
                    token: r.token,
                    session_id: r.session_id,
                },
            )
            .await;
        }
    };
    let _ = tokio::time::timeout(BROKER_CLOSE, tell).await;
}

/// Avvia la sessione nel runtime: la rete in un'attività, lo schermo e la chat
/// nello stato condiviso. Se `rejoin` è presente, una caduta di rete riprova
/// sulla sessione già accettata. `presence` chiude solo questo collegamento
/// quando la chiave del tecnico non c'è più.
pub fn start_session(
    rt: &tokio::runtime::Handle,
    channel: Channel,
    link_cfg: LinkConfig,
    rec: &Recorder,
    shared: Arc<Mutex<Shared>>,
    rejoin: Option<TechRejoin>,
    presence: Option<Arc<TechIdentity>>,
) -> Running {
    let (out_tx, mut out_rx) = mpsc::channel(256);
    let (ev_tx, mut ev_rx) = mpsc::channel(64);
    let flow = link_cfg.flow.clone().unwrap_or_default();
    if let Ok(mut s) = shared.lock() {
        let start = ters_industry_screen::SessionWant::start(link_cfg.files_allowed);
        s.session = start;
        s.session_sent = start;
    }
    let link = {
        let sh = shared.clone();
        let _guard = rt.enter();
        ChatLink::start(
            link_cfg,
            out_tx.clone(),
            rec.wrap(Arc::new(move |l| {
                if let Ok(mut s) = sh.lock() {
                    s.log.push(l);
                    s.repaint();
                }
            })),
        )
    };
    let sh = shared.clone();
    let lk = link.clone();
    let rec = rec.clone();
    let mut helpers = Vec::new();
    if let Some(r) = rejoin.as_ref() {
        let client = r.client.clone();
        let token = r.token;
        let session_id = r.session_id;
        let out = out_tx.clone();
        let sh_pulse = sh.clone();
        let rec_pulse = rec.clone();
        helpers.push(rt.spawn(async move {
            let mut open = None;
            loop {
                tokio::time::sleep(Duration::from_secs(2)).await;
                if open.is_none() {
                    open = client.api().await.ok();
                }
                let Some(mut api) = open.take() else {
                    continue;
                };
                match ters_industry_transport::client_api::session_pulse(
                    &mut api, token, session_id,
                )
                .await
                {
                    Ok(None) => {}
                    Ok(Some(reason)) => {
                        let _ = out.send(Outgoing::BrokerClosed(reason)).await;
                        break;
                    }
                    Err(_) => continue,
                }
                let party = ters_industry_transport::client_api::call(
                    &mut api,
                    &ters_industry_proto::ApiRequest::ListParty { token, session_id },
                )
                .await;
                open = Some(api);
                if let Ok(ters_industry_proto::ApiResponse::Party(p)) = party
                    && let Ok(mut s) = sh_pulse.lock()
                {
                    let names: Vec<String> =
                        p.participants.iter().map(|x| x.name.clone()).collect();
                    let line = format!(
                        "participants: {}; command: {}",
                        names.join(", "),
                        p.commander.as_deref().unwrap_or("nobody")
                    );
                    let changed = s.party.as_ref().is_none_or(|old| {
                        old.commander != p.commander
                            || old.participants.len() != p.participants.len()
                            || old
                                .participants
                                .iter()
                                .zip(p.participants.iter())
                                .any(|(a, b)| a.name != b.name)
                    });
                    if changed {
                        s.push_chat(line.clone());
                        rec_pulse.event(&line);
                    }
                    s.party = Some(p);
                    s.repaint();
                }
            }
        }));
        let client = r.client.clone();
        let token = r.token;
        let session_id = r.session_id;
        let sh_party = shared.clone();
        helpers.push(rt.spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_millis(500)).await;
                let invite = sh_party.lock().ok().is_some_and(|s| s.invite_wanted);
                let click = sh_party.lock().ok().and_then(|mut s| s.party_click.take());
                if !invite && click.is_none() {
                    continue;
                }
                let Ok(mut api) = client.api().await else {
                    continue;
                };
                if invite {
                    let together = sh_party
                        .lock()
                        .ok()
                        .and_then(|s| s.party.as_ref().map(|p| p.together))
                        .unwrap_or(false);
                    if let Ok(mut s) = sh_party.lock() {
                        s.invite_wanted = false;
                    }
                    // Nel nuovo collegamento il codice arriva già sul canale cifrato.
                    if !together
                        && let Ok(ters_industry_proto::ApiResponse::InviteCreated {
                            invite, ..
                        }) = ters_industry_transport::client_api::call(
                            &mut api,
                            &ters_industry_proto::ApiRequest::CreateInvite { token, session_id },
                        )
                        .await
                        && let Ok(mut s) = sh_party.lock()
                    {
                        s.invite = Some(invite);
                        s.repaint();
                    }
                }
                if let Some(click) = click {
                    let op = match click {
                        ters_industry_ui_common::party::PartyClick::RequestCommand => {
                            Some(ters_industry_proto::PartyOp::RequestCommand)
                        }
                        ters_industry_ui_common::party::PartyClick::ReleaseCommand => {
                            Some(ters_industry_proto::PartyOp::ReleaseCommand)
                        }
                        ters_industry_ui_common::party::PartyClick::Pass(to) => {
                            Some(ters_industry_proto::PartyOp::PassCommand { to })
                        }
                        ters_industry_ui_common::party::PartyClick::Handover(to) => {
                            Some(ters_industry_proto::PartyOp::Handover { to })
                        }
                        _ => None,
                    };
                    if let Some(op) = op {
                        let _ = ters_industry_transport::client_api::call(
                            &mut api,
                            &ters_industry_proto::ApiRequest::PartyAction {
                                token,
                                session_id,
                                op,
                            },
                        )
                        .await;
                    }
                }
            }
        }));
    }
    let resend = out_tx.clone();
    let out_events = out_tx.clone();
    let task = rt.spawn(async move {
        let events = tokio::spawn({
            let sh = sh.clone();
            let lk = lk.clone();
            let out = out_events;
            async move {
                while let Some(ev) = ev_rx.recv().await {
                    match ev {
                        Event::Chat(b) => lk.chat_in(&b),
                        Event::File(b) => lk.file_in(b),
                        Event::Screen(b) => {
                            let Ok(mut s) = sh.lock() else { break };
                            s.rx_bytes += b.len() as u64;
                            match s.decoder.apply(&b) {
                                Ok(true) => {
                                    s.version += 1;
                                    s.frame_ready = s.decoder.frame().is_some();
                                }
                                Ok(false) => {}
                                Err(e) => {
                                    s.decoder.reset();
                                    s.push_chat(format!("Screen: {e}"));
                                    let _ = out.try_send(Outgoing::Ctrl(b"need-full".to_vec()));
                                }
                            }
                            s.repaint();
                        }
                        Event::Ctrl(b) => {
                            let Ok(mut s) = sh.lock() else { break };
                            if let Some(code) = ters_industry_proto::invite_from_ctrl(&b) {
                                s.invite = Some(code);
                            } else if b == b"need-full" {
                                s.decoder.reset();
                            } else if let Some(ctrl) =
                                ters_industry_screen::ScreenCtrl::from_bytes(&b)
                            {
                                match ctrl {
                                    ters_industry_screen::ScreenCtrl::Monitors(list) => {
                                        s.monitors = list
                                    }
                                    ters_industry_screen::ScreenCtrl::SessionState(st) => {
                                        s.session = st;
                                        s.session_sent = st;
                                        lk.set_files_allowed(st.files);
                                        if st.video {
                                            s.decoder.reset();
                                        }
                                    }
                                    ters_industry_screen::ScreenCtrl::RecordShown => {
                                        s.record_acks = s.record_acks.saturating_add(1);
                                    }
                                    ters_industry_screen::ScreenCtrl::SasOk => {
                                        s.push_chat(
                                            "Ctrl+Alt+Canc inviato. / Ctrl+Alt+Del sent.".into(),
                                        );
                                    }
                                    ters_industry_screen::ScreenCtrl::SasVietato => {
                                        s.push_chat(
                                            "Windows non consente Ctrl+Alt+Canc da remoto. / Windows does not allow remote Ctrl+Alt+Del.".into(),
                                        );
                                    }
                                    ters_industry_screen::ScreenCtrl::SasNegato => {
                                        s.push_chat(
                                            "Ctrl+Alt+Canc non inviato. / Ctrl+Alt+Del not sent."
                                                .into(),
                                        );
                                    }
                                    ters_industry_screen::ScreenCtrl::RiavvioOk => {
                                        s.push_chat(
                                            "Riavvio chiesto. Ripresa una volta, entro 10 minuti. / Restart requested. Resume once, within 10 minutes.".into(),
                                        );
                                    }
                                    ters_industry_screen::ScreenCtrl::RiavvioNegato => {
                                        s.push_chat(
                                            "Riavvio non eseguito. / Restart not performed.".into(),
                                        );
                                    }
                                    ters_industry_screen::ScreenCtrl::InputDown => {
                                        s.input_down = true;
                                        s.push_chat(
                                            "Mouse e tastiera non disponibili su questo PC. Solo visione. / Mouse and keyboard are not available on this PC. View only.".into(),
                                        );
                                    }
                                    _ => {}
                                }
                            }
                            s.repaint();
                        }
                        Event::Input(_) => {}
                    }
                }
            }
        });
        let mut channel = channel;
        let reason = loop {
            let watch = presence
                .clone()
                .map(|id| Box::new(move || id.present()) as Box<dyn FnMut() -> bool + Send>);
            let reason =
                run_session(channel, watch, &mut out_rx, ev_tx.clone(), flow.clone()).await;
            if !reconnectable(&reason) {
                break reason;
            }
            let Some(r) = rejoin.as_ref() else {
                break reason;
            };
            lk.lost();
            if let Ok(mut s) = sh.lock() {
                s.decoder.reset();
                s.frame_ready = false;
                s.reconnecting = true;
                s.push_chat("Network lost: reconnecting to the same session…".into());
                s.repaint();
            }
            rec.event("Network lost: reconnecting to the same session…");
            let (again, held) = match while_disconnected(&mut out_rx, &flow, try_rejoin(r)).await {
                Ok(x) => x,
                Err(why) => break why,
            };
            match again {
                Ok(ch) => {
                    if let Ok(mut s) = sh.lock() {
                        s.reconnecting = false;
                        s.push_chat("Reconnected.".into());
                        s.repaint();
                    }
                    rec.event("Reconnected.");
                    channel = ch;
                    let lost = lk.resync();
                    let session = sh.lock().ok().map(|s| s.session);
                    let record = sh.lock().ok().map(|s| s.record_wanted).unwrap_or(false);
                    let out = resend.clone();
                    tokio::spawn(async move {
                        for m in held.into_iter().chain(lost) {
                            let _ = out.send(m).await;
                        }
                        if let Some(st) = session {
                            let _ = out
                                .send(Outgoing::Ctrl(
                                    ters_industry_screen::ScreenCtrl::Session(st).to_bytes(),
                                ))
                                .await;
                        }
                        let _ = out.send(record_after_resume(record)).await;
                    });
                }
                Err(_) => {
                    rec.event("Reconnect failed.");
                    break reason;
                }
            }
        };
        drop(ev_tx);
        for h in helpers {
            h.abort();
        }
        if let Some(r) = &rejoin {
            close_on_broker(r).await;
        }
        flow.close();
        let _ = events.await;
        if let Ok(mut s) = sh.lock() {
            s.closed = Some(reason.to_string());
            s.repaint();
        }
        let _ = tokio::task::spawn_blocking(move || lk.finish()).await;
        reason
    });
    Running {
        shared,
        out: out_tx,
        link,
        task,
    }
}

/// Ogni quanto si mette al sicuro il registro della sessione in corso.
const LOG_EVERY: Duration = Duration::from_secs(10);

/// Durante la sessione salva copie firmate del registro: tolta la chiave non si
/// firma più e il registro andrebbe perso.
pub async fn keep_log(
    rec: Recorder,
    id: Arc<TechIdentity>,
    audit_key: Option<PathBuf>,
    files_dir: PathBuf,
) {
    let Some(audit) = audit_key
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|b| ters_industry_core_crypto::PublicKey::from_sec1(&b).ok())
    else {
        return;
    };
    let dir = files_dir.join("registri-sessione");
    let mut saved = 0;
    loop {
        tokio::time::sleep(LOG_EVERY).await;
        let events = rec.len();
        if events == saved || !id.present() {
            continue;
        }
        if let Some(log) = rec.snapshot("interrupted: last copy saved during the session")
            && ters_industry_ui_common::save_log(&log, &id.key, &id.cert, Some(&audit), &dir)
                .is_ok()
        {
            saved = events;
        }
    }
}

/// Chiude il registro, lo salva e prova a consegnarlo (anche quelli rimasti
/// indietro dalle sessioni precedenti). Restituisce i messaggi per il tecnico.
pub async fn finish_log(
    audit_key: Option<&Path>,
    rec: &Recorder,
    id: &TechIdentity,
    client: &RelayClient,
    files_dir: &Path,
    reason: &str,
) -> Vec<String> {
    let mut msgs = Vec::new();
    let Some(log) = rec.finish(reason) else {
        return msgs;
    };
    let audit = match audit_key {
        Some(p) => match std::fs::read(p).map_err(|e| e.to_string()).and_then(|b| {
            ters_industry_core_crypto::PublicKey::from_sec1(&b).map_err(|e| e.to_string())
        }) {
            Ok(k) => Some(k),
            Err(e) => {
                msgs.push(format!("Invalid log key ({}: {e}).", p.display()));
                None
            }
        },
        None => None,
    };
    let dir = files_dir.join("registri-sessione");
    match ters_industry_ui_common::save_log(&log, &id.key, &id.cert, audit.as_ref(), &dir) {
        Ok((p, msg)) => msgs.push(format!("{msg} ({})", p.display())),
        Err(e) => msgs.push(format!("Session log not saved: {e}")),
    }
    let _ = (client, audit);
    msgs
}

fn verify_model_signature(dir: &Path) -> Result<(), String> {
    let manifesto = dir.join("PACCHETTO.sha256");
    let has_models = std::fs::read_dir(dir)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .any(|e| e.path().join("MANIFEST.sha256").is_file());
    if !manifesto.is_file() {
        if has_models {
            return Err("package manifest missing".into());
        }
        return Ok(());
    }
    let pub_path = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|d| d.join("aggiornamenti.pub")))
        .filter(|p| p.is_file());
    let Some(pub_path) = pub_path else {
        return Ok(());
    };
    let sig_path = dir.join("PACCHETTO.sig");
    let bytes = std::fs::read(&manifesto).map_err(|e| e.to_string())?;
    let sig = std::fs::read(&sig_path).map_err(|_| "package signature missing".to_string())?;
    let key = ters_industry_core_crypto::PublicKey::from_sec1(
        &std::fs::read(&pub_path).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    key.verify(
        ters_industry_core_crypto::Domain::ModelPackage,
        &bytes,
        &sig,
    )
    .map_err(|_| "package signature not valid".to_string())
}

/// Dopo una ripresa lo stato REC va riallineato, anche se Record(false) si era perso.
pub(crate) fn record_after_resume(wanted: bool) -> Outgoing {
    Outgoing::Ctrl(ters_industry_screen::ScreenCtrl::Record(wanted).to_bytes())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn dopo_la_ripresa_rec_si_riallinea() {
        assert_eq!(
            record_after_resume(false),
            Outgoing::Ctrl(ters_industry_screen::ScreenCtrl::Record(false).to_bytes())
        );
        assert_eq!(
            record_after_resume(true),
            Outgoing::Ctrl(ters_industry_screen::ScreenCtrl::Record(true).to_bytes())
        );
    }

    #[test]
    fn chiavetta_del_tecnico_trovata_solo_con_il_certificato() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(a.path().join(SIM_DIR)).unwrap();
        std::fs::write(a.path().join(SIM_DIR).join(TECH_CERT_FILE), b"x").unwrap();
        std::fs::create_dir_all(b.path().join(SIM_DIR)).unwrap();
        let roots = vec![a.path().into(), b.path().into(), "/non/esiste".into()];
        assert_eq!(find_tech_keys(&roots), vec![a.path().to_path_buf()]);
    }

    #[test]
    fn elenco_bloccati_si_aggiorna_e_il_vecchio_si_rifiuta() {
        use ters_industry_core_crypto::{Signer, SoftKey};
        use ters_industry_proto::{Env, TrustAnchor};
        let dir = tempfile::tempdir().unwrap();
        let ca = SoftKey::generate().unwrap();
        let now = server_now(0);
        let first = RevocationList::issue(Env::Dev, vec![], now - 60, now + 3600, &ca).unwrap();
        let newer =
            RevocationList::issue(Env::Dev, vec![[2; 16]], now - 10, now + 3600, &ca).unwrap();
        let older = RevocationList::issue(Env::Dev, vec![], now - 120, now + 3600, &ca).unwrap();
        let path = dir.path().join("revoche.crl");
        std::fs::write(&path, first.to_bytes().unwrap()).unwrap();
        let mut net = Net {
            server: "127.0.0.1:1".into(),
            cert_server: vec![],
            proxy: None,
            anchor: TrustAnchor::new(Env::Dev, &ca.public_key()),
            next_anchor: None,
            crl: first.into(),
        };
        std::fs::write(&path, newer.to_bytes().unwrap()).unwrap();
        net.reload_crl(&path).unwrap();
        assert_eq!(net.crl.peek().unwrap().revoked, vec![[2; 16]]);
        std::fs::write(&path, older.to_bytes().unwrap()).unwrap();
        assert!(net.reload_crl(&path).is_err());
        assert_eq!(net.crl.peek().unwrap().revoked, vec![[2; 16]]);
        let clone = net.clone();
        let newer2 =
            RevocationList::issue(Env::Dev, vec![[2; 16], [4; 16]], now, now + 3600, &ca).unwrap();
        std::fs::write(&path, newer2.to_bytes().unwrap()).unwrap();
        net.reload_crl(&path).unwrap();
        assert_eq!(clone.crl.peek().unwrap().revoked, vec![[2; 16], [4; 16]]);
        std::fs::write(&path, b"not a signed list").unwrap();
        assert!(net.reload_crl(&path).is_err());
        assert_eq!(net.crl.peek().unwrap().revoked, vec![[2; 16], [4; 16]]);
        let other = SoftKey::generate().unwrap();
        let forged = RevocationList::issue(Env::Dev, vec![], now + 5, now + 3600, &other).unwrap();
        std::fs::write(&path, forged.to_bytes().unwrap()).unwrap();
        assert!(net.reload_crl(&path).is_err());
        assert_eq!(net.crl.peek().unwrap().revoked, vec![[2; 16], [4; 16]]);
    }

    #[test]
    fn senza_cartella_modelli_il_traduttore_resta_spento() {
        let dest = tempfile::tempdir().unwrap();
        let missing = dest.path().join("modelli-traduzione-assenti");
        let cfg = link_config(
            "it",
            Some(missing),
            &Profile::VIEW_ONLY,
            dest.path().to_path_buf(),
        );
        assert!(cfg.translator.is_none());
    }
}
