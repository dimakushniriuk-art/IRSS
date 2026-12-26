//! Chiave della macchina, codice di assistenza, attesa del tecnico e risposta
//! «Accetta / Rifiuta». La finestra usa il nuovo collegamento; questo flusso
//! resta per `attendi` e per le prove fino alla fase 7.
#![allow(dead_code)]
//!
//! Tutto parte dalla macchina e va verso il centralino: nessuna porta aperta.

use irss_hwkey_client::HwKey;
use irss_hwkey_client::sim::{CERT_FILE, SIM_DIR, SimUsbKey};
use irss_proto::{
    ApiRequest, ApiResponse, ApiState, CertBody, CertKind, Certificate, DecisionBody,
    FORMAT_VERSION, PendingView, Profile, RevocationList, SignedDecision, SignedQr, TrustAnchor,
};
use irss_transport::client_api::{call, login, send_pending_logs, server_now};
use irss_transport::{ApiClient, PeerIdentity, RelayClient, Role, establish_on_relay};
use irss_ui_common::testi::{EN, f1};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::sync::mpsc;

/// Validità del codice di assistenza (secondi).
pub const CODE_LIFETIME: u64 = 600;
/// Canale cifrato con il tecnico.
pub type Channel = irss_transport::SecureChannel<irss_transport::RelayStream>;

/// Centralino e fiducia.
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
    /// Elenco di revoca.
    pub crl: RevocationList,
}

impl Net {
    /// Dalla configurazione.
    pub fn from_config(c: &crate::config::Config) -> Result<Self, String> {
        let read = |p: &Path| std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()));
        Ok(Net {
            server: c.server.clone(),
            cert_server: read(&c.cert_server)?,
            proxy: c.proxy.clone(),
            anchor: TrustAnchor::from_bytes(&read(&c.radice)?).map_err(|e| e.to_string())?,
            crl: RevocationList::from_bytes(&read(&c.revoche)?).map_err(|e| e.to_string())?,
        })
    }

    /// Client verso il centralino (QUIC, poi TCP; proxy se impostato).
    pub fn client(&self) -> Result<RelayClient, String> {
        RelayClient::connect_to(&self.server, &self.cert_server, self.proxy.as_deref())
            .map_err(|e| e.to_string())
    }
}

/// Chiave della macchina aperta con il PIN e certificato verificato.
pub struct MachineIdentity {
    /// Chiave.
    pub key: SimUsbKey,
    /// Certificato della macchina.
    pub cert: Certificate,
    /// Contenuto verificato (macchina, cliente).
    pub body: CertBody,
}

impl MachineIdentity {
    /// Vero se la chiave è ancora inserita.
    pub fn present(&self) -> bool {
        self.key.is_present()
    }
}

impl irss_core_crypto::Signer for MachineIdentity {
    fn public_key(&self) -> irss_core_crypto::PublicKey {
        irss_core_crypto::Signer::public_key(&self.key)
    }

    fn sign_prehash(&self, digest: &[u8; 32]) -> Result<Vec<u8>, irss_core_crypto::CryptoError> {
        irss_core_crypto::Signer::sign_prehash(&self.key, digest)
    }
}

/// Chiavette che contengono la chiave di una macchina.
pub fn find_machine_keys(roots: &[PathBuf]) -> Vec<PathBuf> {
    roots
        .iter()
        .filter(|r| r.join(SIM_DIR).join(CERT_FILE).is_file())
        .cloned()
        .collect()
}

/// Apre la chiave con il PIN e verifica il certificato della macchina
/// (scadenza, revoca, chiave corrispondente) prima di contattare il centralino.
pub fn open_key(root: &Path, pin: &str, net: &Net) -> Result<MachineIdentity, String> {
    let key = SimUsbKey::open(root, pin).map_err(|e| e.to_string())?;
    irss_hwkey_client::presence_check(&key).map_err(|e| e.to_string())?;
    let cert = Certificate::from_bytes(
        &std::fs::read(key.cert_path())
            .map_err(|_| "the machine certificate is missing from the key")?,
    )
    .map_err(|e| e.to_string())?;
    let body = cert
        .verify(&net.anchor, CertKind::Machine, &net.crl, server_now(0))
        .map_err(|e| format!("the machine certificate is not valid: {e}"))?;
    if body.public_key != irss_core_crypto::Signer::public_key(&key).to_sec1() {
        return Err("the certificate on the key does not match the key".into());
    }
    Ok(MachineIdentity { key, cert, body })
}

/// Codice di assistenza pronto da mostrare.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Code {
    /// Forma testo (`IRSS1-…`), da dettare o inviare per e-mail.
    pub text: String,
    /// Contenuto del QR (base45).
    pub qr: String,
    /// Scadenza (secondi Unix, ora del centralino).
    pub expires_at: u64,
    /// Differenza tra l'ora del centralino e quella di questo PC.
    pub offset: i64,
}

impl Code {
    /// Secondi alla scadenza.
    pub fn remaining(&self) -> u64 {
        self.expires_at.saturating_sub(server_now(self.offset))
    }
}

/// Sessione accettata e canale cifrato verificato.
pub struct Started {
    /// Canale.
    pub channel: Channel,
    /// Collegamento al centralino (serve ancora per il registro).
    pub client: RelayClient,
    /// Nome verificato del tecnico.
    pub technician: String,
    /// Ruolo o azienda del tecnico.
    pub technician_org: String,
    /// Profilo concesso.
    pub profile: Profile,
    /// ID della sessione.
    pub session_id: [u8; 16],
    /// Login della macchina (riconnessione e chiusura).
    pub token: [u8; 16],
    /// Differenza tra l'ora del centralino e quella di questo PC.
    pub offset: i64,
    /// Consenso firmato, riusato per i tecnici successivi.
    pub grant: irss_proto::ConsentGrant,
}

/// Novità per la finestra.
pub enum Update {
    /// Collegato al centralino.
    Online,
    /// Centralino non raggiungibile: si riprova da soli.
    Offline(String),
    /// Nuovo codice di assistenza.
    Code(Code),
    /// Un tecnico chiede di collegarsi: serve la risposta del cliente.
    Request(PendingView, i64),
    /// La richiesta si è chiusa senza sessione (rifiuto, tempo scaduto...).
    Closed(String),
    /// Sessione aperta.
    Session(Box<Started>),
    /// Chiave tolta: il programma torna inerte.
    KeyRemoved,
}

/// Risposta del cliente alla richiesta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    /// Accetta con questo profilo (mai più di quanto chiesto).
    Accept(Profile),
    /// Rifiuta.
    Reject,
}

/// Comandi della finestra all'attesa.
pub struct Control {
    /// Risposte alle richieste.
    pub answers: mpsc::Receiver<Answer>,
    /// Chiede un codice nuovo.
    pub new_code: Arc<AtomicBool>,
    /// Ferma tutto (finestra chiusa).
    pub stop: Arc<AtomicBool>,
}

/// Attesa crescente tra i tentativi: 1, 2, 4, 8 secondi (in quarti di secondo).
fn backoff_ticks(delay: &mut u32) -> u32 {
    let ticks = delay.saturating_mul(4).max(4);
    *delay = delay.saturating_mul(2).min(8);
    ticks
}

/// Attende un quarto di secondo; `false` se bisogna fermarsi.
async fn tick(id: &MachineIdentity, ctl: &Control, send: &(dyn Fn(Update) + Sync)) -> bool {
    tokio::time::sleep(Duration::from_millis(250)).await;
    if ctl.stop.load(Ordering::Relaxed) {
        return false;
    }
    if !id.present() {
        send(Update::KeyRemoved);
        return false;
    }
    true
}

async fn new_code(id: &MachineIdentity, offset: i64) -> Result<Code, String> {
    let now = server_now(offset);
    let qr = SignedQr::create(&id.body.subject, now, CODE_LIFETIME, &id.key)
        .map_err(|e| e.to_string())?;
    Ok(Code {
        text: qr.to_text().map_err(|e| e.to_string())?,
        qr: qr.to_qr_string().map_err(|e| e.to_string())?,
        expires_at: now + CODE_LIFETIME,
        offset,
    })
}

/// Collegamento al centralino, codice di assistenza e attesa del tecnico,
/// finché si apre una sessione, si toglie la chiave o la finestra si chiude.
/// Se il centralino cade si riprova da soli ogni pochi secondi.
pub async fn wait_for_technician(
    net: Net,
    id: Arc<MachineIdentity>,
    lang: String,
    logs_dir: PathBuf,
    mut ctl: Control,
    send: Box<dyn Fn(Update) + Send + Sync>,
) {
    let send = &*send;
    let mut delay = 1u32;
    loop {
        let client = match net.client() {
            Ok(c) => c,
            Err(e) => {
                send(Update::Offline(e));
                return;
            }
        };
        let r = async {
            let mut api = client
                .api()
                .await
                .map_err(|e| format!("broker unreachable ({e})"))?;
            let (token, _, offset) = login(&mut api, &id.cert, &id.key, server_now(0)).await?;
            Ok::<_, String>((api, token, offset))
        }
        .await;
        let (mut api, token, offset) = match r {
            Ok(x) => x,
            Err(e) => {
                send(Update::Offline(e));
                client.shutdown().await;
                let wait = backoff_ticks(&mut delay);
                for _ in 0..wait {
                    if !tick(&id, &ctl, send).await {
                        return;
                    }
                }
                continue;
            }
        };
        delay = 1;
        send(Update::Online);
        // Registri rimasti indietro dalle sessioni precedenti.
        let _ = send_pending_logs(&mut api, token, &logs_dir).await;
        match serve(
            &net, &id, &lang, &mut ctl, send, &client, &mut api, token, offset,
        )
        .await
        {
            Served::Session(channel, profile, session_id) => {
                send(Update::Session(Box::new(Started {
                    technician: channel.peer.subject.clone(),
                    technician_org: channel.peer.organization.clone(),
                    channel: *channel,
                    client,
                    profile,
                    session_id,
                    token,
                    offset,
                    grant: irss_proto::ConsentGrant {
                        complete: profile.control && profile.files,
                        mouse: profile.control,
                        keyboard: profile.control,
                        files: profile.files,
                    },
                })));
                return;
            }
            Served::Stop => {
                client.shutdown().await;
                return;
            }
            Served::Lost(e) => {
                send(Update::Offline(e));
                client.shutdown().await;
                let wait = backoff_ticks(&mut delay);
                for _ in 0..wait {
                    if !tick(&id, &ctl, send).await {
                        return;
                    }
                }
            }
        }
    }
}

enum Served {
    Session(Box<Channel>, Profile, [u8; 16]),
    Stop,
    Lost(String),
}

#[allow(clippy::too_many_arguments)]
async fn serve(
    net: &Net,
    id: &MachineIdentity,
    lang: &str,
    ctl: &mut Control,
    send: &(dyn Fn(Update) + Sync),
    client: &RelayClient,
    api: &mut ApiClient,
    token: [u8; 16],
    offset: i64,
) -> Served {
    let t = &EN;
    let mut code: Option<Code> = None;
    let mut polls = 0u32;
    loop {
        // Codice nuovo: all'inizio, su richiesta, a pochi secondi dalla scadenza.
        if code.as_ref().is_none_or(|c| c.remaining() < 5)
            || ctl.new_code.swap(false, Ordering::Relaxed)
        {
            match new_code(id, offset).await {
                Ok(c) => {
                    send(Update::Code(c.clone()));
                    code = Some(c);
                }
                Err(e) => return Served::Lost(format!("code not created: {e}")),
            }
        }
        if !tick(id, ctl, send).await {
            return Served::Stop;
        }
        polls += 1;
        if !polls.is_multiple_of(4) {
            continue;
        }
        let view = match call(api, &ApiRequest::Pending { token }).await {
            Ok(ApiResponse::Pending(Some(v))) => v,
            Ok(ApiResponse::Pending(None)) => continue,
            Ok(_) => return Served::Lost("unexpected answer from the broker".into()),
            Err(e) => return Served::Lost(e),
        };
        // Il codice mostrato è stato usato dal tecnico: dopo la risposta ne serve uno nuovo.
        code = None;
        while ctl.answers.try_recv().is_ok() {}
        send(Update::Request(view.clone(), offset));
        let answer = loop {
            if server_now(offset) > view.answer_by {
                break None;
            }
            tokio::select! {
                a = ctl.answers.recv() => break a,
                () = tokio::time::sleep(Duration::from_millis(250)) => {
                    if ctl.stop.load(Ordering::Relaxed) {
                        return Served::Stop;
                    }
                    if !id.present() {
                        send(Update::KeyRemoved);
                        return Served::Stop;
                    }
                    if let Ok(ApiResponse::Pending(None)) =
                        call(api, &ApiRequest::Pending { token }).await
                    {
                        send(Update::Closed(
                            "The technician cancelled the request.".into(),
                        ));
                        break None;
                    }
                }
            }
        };
        let Some(answer) = answer else {
            send(Update::Closed(t.nessuna_risposta.into()));
            continue;
        };
        let (accept, profile) = match answer {
            // Mai più di quanto chiesto dal tecnico (il centralino lo controlla di nuovo).
            Answer::Accept(p) => (
                true,
                Profile {
                    view: true,
                    control: p.control && view.requested.control,
                    files: p.files && view.requested.files,
                },
            ),
            Answer::Reject => (false, Profile::VIEW_ONLY),
        };
        let decided = async {
            irss_hwkey_client::presence_check(&id.key).map_err(|e| e.to_string())?;
            let decision = SignedDecision::sign(
                &DecisionBody {
                    v: FORMAT_VERSION,
                    request_id: view.id,
                    machine: id.body.subject.clone(),
                    accept,
                    profile,
                    language: lang.to_string(),
                    at: server_now(offset),
                },
                &id.key,
            )
            .map_err(|e| e.to_string())?;
            call(
                api,
                &ApiRequest::Decide {
                    token,
                    decision: decision.to_bytes().map_err(|e| e.to_string())?,
                },
            )
            .await
        }
        .await;
        let session_id = match decided {
            Ok(ApiResponse::State(ApiState::Accepted { session_id, .. })) if accept => session_id,
            Ok(_) if !accept => {
                send(Update::Closed(f1(t.hai_rifiutato, &view.technician)));
                continue;
            }
            Ok(_) => {
                send(Update::Closed(t.non_valida.into()));
                continue;
            }
            Err(e) => {
                send(Update::Closed(f1(t.risposta_non_inviata, e)));
                continue;
            }
        };
        let opened = async {
            let io = client
                .open(session_id, Role::Machine.code(), token)
                .await
                .map_err(|e| e.to_string())?;
            let me = PeerIdentity {
                anchor: &net.anchor,
                crl: &net.crl,
                my_cert: &id.cert,
                signer: &id.key,
                // Il nome che il cliente ha letto e accettato, non quello che
                // il centralino dice dopo.
                expect_subject: &view.technician,
            };
            let ch = establish_on_relay(io, Role::Machine, session_id, &me, server_now(offset))
                .await
                .map_err(|e| e.to_string())?;
            check_person(&ch.peer, &view.technician_org, &id.body.organization)?;
            Ok::<_, String>(ch)
        }
        .await;
        match opened {
            Ok(channel) => return Served::Session(Box::new(channel), profile, session_id),
            Err(e) => send(Update::Closed(f1(t.canale_ko, e))),
        }
    }
}

/// Il certificato verificato dal canale dice le stesse cose mostrate al cliente,
/// e il tecnico può assistere questo cliente. Il centralino lo controlla già:
/// qui non ci si fida della sua parola.
pub fn check_person(peer: &CertBody, shown_org: &str, customer: &str) -> Result<(), String> {
    if peer.organization != shown_org {
        return Err(format!(
            "the certificate says \"{}\", the request said \"{shown_org}\"",
            peer.organization
        ));
    }
    if !peer.customers.iter().any(|c| c == customer) {
        return Err(format!("{} is not enabled for {customer}", peer.subject));
    }
    Ok(())
}

/// Tempo per aprire il canale di un invitato.
const GUEST_OPEN: Duration = Duration::from_secs(30);

/// Dati della sessione in corso, per seguire i partecipanti.
pub struct PartyLink {
    /// Centralino e fiducia.
    pub net: Net,
    /// Chiave della macchina.
    pub id: Arc<MachineIdentity>,
    /// Collegamento al centralino.
    pub client: RelayClient,
    /// Login della macchina.
    pub token: [u8; 16],
    /// Sessione del primo tecnico.
    pub session_id: [u8; 16],
    /// Differenza tra l'ora del centralino e quella di questo PC.
    pub offset: i64,
    /// Lingua del cliente.
    pub lang: String,
    /// Tecnici di questa sessione.
    pub hub: crate::session::GuestHub,
    /// Comandi verso la sessione.
    pub cmds: mpsc::Sender<crate::session::UserCmd>,
}

/// Durante la sessione: inviti, Accetta del collega, elenco, gettone, schermo
/// copiato verso ogni tecnico accettato.
pub async fn watch_party(
    p: PartyLink,
    shared: Arc<std::sync::Mutex<crate::window::ClientShared>>,
    rec: irss_ui_common::Recorder,
) {
    let mut last_party = String::new();
    // Azienda mostrata al cliente per ogni invitato accettato.
    let mut orgs = std::collections::HashMap::<[u8; 16], String>::new();
    let mut api = None;
    loop {
        tokio::time::sleep(Duration::from_secs(1)).await;
        if shared.lock().map_or(true, |s| s.closed.is_some()) {
            break;
        }
        if api.is_none() {
            api = p.client.api().await.ok();
        }
        let Some(mut open) = api.take() else {
            continue;
        };
        if party_round(&p, &mut open, &shared, &rec, &mut last_party, &mut orgs)
            .await
            .is_ok()
        {
            api = Some(open);
        }
    }
}

async fn party_round(
    p: &PartyLink,
    api: &mut ApiClient,
    shared: &std::sync::Mutex<crate::window::ClientShared>,
    rec: &irss_ui_common::Recorder,
    last_party: &mut String,
    orgs: &mut std::collections::HashMap<[u8; 16], String>,
) -> Result<(), String> {
    use crate::session::UserCmd;
    use irss_ui_common::party::PartyClick;
    let (token, session_id) = (p.token, p.session_id);
    let say = |text: String| {
        rec.event(&text);
        if let Ok(mut s) = shared.lock() {
            s.log.push(irss_ui_common::Line::System(text));
            s.repaint();
        }
    };

    // Prima ciò che ha premuto il cliente, poi l'elenco aggiornato.
    let (answer, click) = shared
        .lock()
        .map(|mut s| (s.invite_answer.take(), s.party_click.take()))
        .unwrap_or_default();
    if let Some((view, accept)) = answer {
        irss_hwkey_client::presence_check(&p.id.key).map_err(|e| e.to_string())?;
        let decision = SignedDecision::sign(
            &DecisionBody {
                v: FORMAT_VERSION,
                request_id: view.id,
                machine: p.id.body.subject.clone(),
                accept,
                profile: Profile::VIEW_ONLY,
                language: p.lang.clone(),
                at: server_now(p.offset),
            },
            &p.id.key,
        )
        .and_then(|d| d.to_bytes())
        .map_err(|e| e.to_string())?;
        match call(api, &ApiRequest::Decide { token, decision }).await {
            Ok(ApiResponse::State(ApiState::Accepted { session_id, .. }))
                if accept && session_id == view.id =>
            {
                say(format!("accepted {}: view only", view.technician));
                orgs.insert(session_id, view.technician_org.clone());
                p.hub.accept(session_id, &view.technician);
            }
            Ok(_) if !accept => say(format!("rejected {}", view.technician)),
            Ok(_) => say(format!("{} did not join", view.technician)),
            Err(e) => say(format!("{} did not join: {e}", view.technician)),
        }
    }
    let op = match click {
        Some(PartyClick::Revoke) => Some(irss_proto::PartyOp::RevokeCommand),
        Some(PartyClick::Kick(who)) => Some(irss_proto::PartyOp::Kick { who }),
        Some(PartyClick::Grant(to)) => Some(irss_proto::PartyOp::GrantCommand { to }),
        _ => None,
    };
    if let Some(op) = op
        && let Err(e) = call(
            api,
            &ApiRequest::PartyAction {
                token,
                session_id,
                op,
            },
        )
        .await
    {
        say(format!("The broker did not apply the change: {e}"));
    }

    if let ApiResponse::Party(party) =
        call(api, &ApiRequest::ListParty { token, session_id }).await?
    {
        let names: Vec<String> = party.participants.iter().map(|x| x.name.clone()).collect();
        let line = format!(
            "participants: {}; command: {}",
            names.join(", "),
            party.commander.as_deref().unwrap_or("nobody")
        );
        let (changed, open) = p.hub.sync(&party);
        if changed && !party.together {
            // La chat e la finestra dicono «bloccato»: il filtro lo è già.
            let _ = p
                .cmds
                .send(UserCmd::Chat(irss_ui_common::ChatAction::Control(false)))
                .await;
        }
        let listed_orgs: std::collections::HashMap<[u8; 16], String> = party
            .participants
            .iter()
            .map(|x| (x.session_id, x.org.clone()))
            .collect();
        if let Ok(mut s) = shared.lock() {
            s.party = Some(party);
            s.repaint();
        }
        if line != *last_party {
            say(line.clone());
            *last_party = line;
        }
        for (sid, name) in open {
            // L'invito vecchio riempie `orgs` all'«Accetta». Il codice nuovo
            // accetta senza quel passaggio: l'azienda arriva dall'elenco.
            let org = orgs
                .get(&sid)
                .cloned()
                .or_else(|| listed_orgs.get(&sid).cloned())
                .unwrap_or_default();
            open_guest(p, sid, name, org);
        }
    }
    if let ApiResponse::Pending(view) = call(api, &ApiRequest::Pending { token }).await?
        && let Ok(mut s) = shared.lock()
        && s.pending != view
    {
        s.pending = view;
        s.repaint();
    }
    Ok(())
}

/// Apre il canale di un invitato in un compito a parte: chi non si presenta non
/// ferma l'elenco né gli altri.
fn open_guest(p: &PartyLink, sid: [u8; 16], name: String, org: String) {
    let (net, id, client, hub) = (p.net.clone(), p.id.clone(), p.client.clone(), p.hub.clone());
    let (token, offset) = (p.token, p.offset);
    tokio::spawn(async move {
        let opened = tokio::time::timeout(GUEST_OPEN, async {
            let io = client
                .open(sid, Role::Machine.code(), token)
                .await
                .map_err(|e| e.to_string())?;
            let me = PeerIdentity {
                anchor: &net.anchor,
                crl: &net.crl,
                my_cert: &id.cert,
                signer: &id.key,
                expect_subject: &name,
            };
            let ch = establish_on_relay(io, Role::Machine, sid, &me, server_now(offset))
                .await
                .map_err(|e| e.to_string())?;
            check_person(&ch.peer, &org, &id.body.organization)?;
            Ok::<_, String>(ch)
        })
        .await;
        if let Ok(Ok(channel)) = opened {
            crate::session::guest_session(channel, hub.clone(), sid, name).await;
        }
        hub.free(sid);
    });
}

/// Ogni quanto si mette al sicuro il registro della sessione in corso.
const LOG_EVERY: Duration = Duration::from_secs(10);

/// Durante la sessione salva copie firmate del registro: tolta la chiave non si
/// firma più, e chi toglie la chiave per chiudere perderebbe tutto.
pub async fn keep_log(
    rec: irss_ui_common::Recorder,
    id: Arc<MachineIdentity>,
    audit_key: Option<PathBuf>,
    logs_dir: PathBuf,
) {
    let Some(audit) = audit_key.and_then(|p| read_audit(&p).ok()) else {
        return;
    };
    let mut saved = 0;
    loop {
        tokio::time::sleep(LOG_EVERY).await;
        let events = rec.len();
        if events == saved || !id.present() {
            continue;
        }
        if let Some(log) = rec.snapshot("interrupted: last copy saved during the session")
            && irss_ui_common::save_log(&log, &id.key, &id.cert, Some(&audit), &logs_dir).is_ok()
        {
            saved = events;
        }
    }
}

fn read_audit(p: &Path) -> Result<irss_core_crypto::PublicKey, String> {
    std::fs::read(p)
        .map_err(|e| e.to_string())
        .and_then(|b| irss_core_crypto::PublicKey::from_sec1(&b).map_err(|e| e.to_string()))
}

/// Chiude il registro della sessione, lo salva (firmato e, con la chiave dei
/// registri, cifrato) e prova a consegnarlo al centralino. Restituisce i
/// messaggi da mostrare.
pub async fn finish_log(
    log: Option<irss_proto::SessionLog>,
    id: &MachineIdentity,
    audit_key: Option<&Path>,
    client: &RelayClient,
    logs_dir: &Path,
) -> Vec<String> {
    let mut msgs = Vec::new();
    let Some(log) = log else {
        return msgs;
    };
    let audit = match audit_key {
        Some(p) => match read_audit(p) {
            Ok(k) => Some(k),
            Err(e) => {
                msgs.push(format!("Invalid log key ({}: {e}).", p.display()));
                None
            }
        },
        None => None,
    };
    match irss_ui_common::save_log(&log, &id.key, &id.cert, audit.as_ref(), logs_dir) {
        Ok((p, msg)) => msgs.push(format!("{msg} ({})", p.display())),
        Err(_) if audit.is_some() && !id.present() => msgs.push(
            "Key removed: the session log is kept up to the last signed copy (every 10 seconds)."
                .into(),
        ),
        Err(e) => msgs.push(format!("Session log not saved: {e}")),
    }
    if audit.is_none() {
        return msgs;
    }
    let sent = async {
        let mut api = client.api().await.map_err(|e| e.to_string())?;
        let (token, _, _) = login(&mut api, &id.cert, &id.key, server_now(0)).await?;
        Ok::<_, String>(send_pending_logs(&mut api, token, logs_dir).await)
    }
    .await;
    match sent {
        Ok(m) => msgs.extend(m),
        Err(e) => msgs.push(format!(
            "Log not delivered now ({e}): retrying at the next session."
        )),
    }
    msgs
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn chiavetta_della_macchina_trovata_solo_con_il_certificato() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(a.path().join(SIM_DIR)).unwrap();
        std::fs::write(a.path().join(SIM_DIR).join(CERT_FILE), b"x").unwrap();
        std::fs::create_dir_all(b.path().join(SIM_DIR)).unwrap();
        let roots = vec![a.path().into(), b.path().into(), "/non/esiste".into()];
        assert_eq!(find_machine_keys(&roots), vec![a.path().to_path_buf()]);
    }
}
