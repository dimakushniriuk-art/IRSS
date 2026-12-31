//! Chiave della macchina, partecipanti e canale. La finestra usa il nuovo
//! collegamento. Il vecchio codice di assistenza è rifiutato.
#![allow(dead_code)]
//!
//! Tutto parte dalla macchina e va verso il centralino: nessuna porta aperta.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use ters_industry_hwkey_client::HwKey;
use ters_industry_hwkey_client::sim::{CERT_FILE, MASTER_CERT_FILE, SIM_DIR, SimUsbKey};
use ters_industry_proto::{
    ApiRequest, ApiResponse, ApiState, CertBody, CertKind, Certificate, DecisionBody,
    FORMAT_VERSION, PendingView, Profile, RevocationList, SignedDecision, TrustAnchor,
};
use ters_industry_transport::client_api::{call, login_as, server_now};
use ters_industry_transport::{ApiClient, PeerIdentity, RelayClient, Role, establish_on_relay};
use ters_industry_ui_common::testi::{EN, f1};
use tokio::sync::mpsc;

/// Validità del codice di assistenza (secondi).
pub const CODE_LIFETIME: u64 = 600;
/// Canale cifrato con il tecnico.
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
    /// Radice successiva, durante il passaggio.
    pub next_anchor: Option<TrustAnchor>,
    /// Elenco di revoca.
    pub crl: LiveCrl,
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

impl Net {
    /// Dalla configurazione.
    pub fn from_config(c: &crate::config::Config) -> Result<Self, String> {
        let read = |p: &Path| std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()));
        Ok(Net {
            server: c.server.clone(),
            cert_server: read(&c.cert_server)?,
            proxy: c.proxy.clone(),
            anchor: ters_industry_proto::radice_da_bytes(&read(&c.radice)?)?,
            next_anchor: radice_prossima(&c.radice)?,
            crl: LiveCrl::new(
                RevocationList::from_bytes(&read(&c.revoche)?).map_err(|e| e.to_string())?,
            ),
        })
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

/// Chiave della macchina aperta con il PIN e certificato verificato.
pub struct MachineIdentity {
    /// Chiave.
    pub key: SimUsbKey,
    /// Certificato inserito (macchina o master).
    pub cert: Certificate,
    /// Contenuto verificato del certificato inserito.
    pub body: CertBody,
    /// Macchina di questo PC.
    pub machine: String,
    /// Cliente di questo PC.
    pub customer: String,
}

impl MachineIdentity {
    /// Vero se la chiave è ancora inserita.
    pub fn present(&self) -> bool {
        self.key.is_present()
    }
}

impl ters_industry_core_crypto::Signer for MachineIdentity {
    fn public_key(&self) -> ters_industry_core_crypto::PublicKey {
        ters_industry_core_crypto::Signer::public_key(&self.key)
    }

    fn sign_prehash(
        &self,
        digest: &[u8; 32],
    ) -> Result<Vec<u8>, ters_industry_core_crypto::CryptoError> {
        ters_industry_core_crypto::Signer::sign_prehash(&self.key, digest)
    }
}

/// File locale con il certificato della macchina di questo PC.
pub const MACHINE_ID_FILE: &str = "ters-industry-macchina.cert";

/// Dove questo PC ricorda quale macchina è.
pub fn machine_id_path() -> PathBuf {
    crate::config::Config::default_path()
        .parent()
        .unwrap_or(Path::new("."))
        .join(MACHINE_ID_FILE)
}

/// Chiavette che contengono la chiave di una macchina o la master del cliente.
pub fn find_machine_keys(roots: &[PathBuf]) -> Vec<PathBuf> {
    roots
        .iter()
        .filter(|r| {
            let dir = r.join(SIM_DIR);
            dir.join(CERT_FILE).is_file() || dir.join(MASTER_CERT_FILE).is_file()
        })
        .cloned()
        .collect()
}

/// Apre la chiave senza PIN e verifica il certificato della macchina
/// oppure la master dello stesso cliente.
pub fn open_key(root: &Path, _pin: &str, net: &Net) -> Result<MachineIdentity, String> {
    crate::collega::open_identity(root, net)
}

/// Codice di assistenza pronto da mostrare.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Code {
    /// Forma testo del vecchio codice, da dettare o inviare per e-mail.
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
    /// Canale, o la presa sul servizio di Windows.
    pub channel: crate::session::Canale,
    /// Collegamento al centralino. `None`: lo tiene il servizio.
    pub client: Option<RelayClient>,
    /// Colleghi e inviti dal servizio, se c'è.
    pub servizio: Option<mpsc::UnboundedReceiver<crate::servizio::DalServizio>>,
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
    pub grant: ters_industry_proto::ConsentGrant,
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

async fn new_code(_id: &MachineIdentity, _offset: i64) -> Result<Code, String> {
    Err("old code refused".into())
}

/// Collegamento al centralino, codice di assistenza e attesa del tecnico,
/// finché si apre una sessione, si toglie la chiave o la finestra si chiude.
/// Se il centralino cade si riprova da soli ogni pochi secondi.
pub async fn wait_for_technician(
    net: Net,
    id: Arc<MachineIdentity>,
    lang: String,
    _logs_dir: PathBuf,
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
            let machine = (id.body.kind == CertKind::Master).then_some(id.machine.as_str());
            let (token, _, offset) =
                login_as(&mut api, &id.cert, &id.key, machine, server_now(0)).await?;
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
        // I registri restano su questo PC: il centralino non li conserva più.
        match serve(
            &net, &id, &lang, &mut ctl, send, &client, &mut api, token, offset,
        )
        .await
        {
            Served::Session(channel, profile, session_id) => {
                send(Update::Session(Box::new(Started {
                    technician: channel.peer.subject.clone(),
                    technician_org: channel.peer.organization.clone(),
                    channel: crate::session::Canale::Diretto(channel),
                    client: Some(client),
                    servizio: None,
                    profile,
                    session_id,
                    token,
                    offset,
                    grant: ters_industry_proto::ConsentGrant {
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
            ters_industry_hwkey_client::presence_check(&id.key).map_err(|e| e.to_string())?;
            let decision = SignedDecision::sign(
                &DecisionBody {
                    v: FORMAT_VERSION,
                    request_id: view.id,
                    machine: id.machine.clone(),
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
            let crl_now = net.crl.snapshot();
            let me = PeerIdentity {
                anchor: &net.anchor,
                next_anchor: net.next_anchor.as_ref(),
                crl: &crl_now,
                my_cert: &id.cert,
                signer: &id.key,
                // Il nome che il cliente ha letto e accettato, non quello che
                // il centralino dice dopo.
                expect_subject: &view.technician,
                expect_org: None,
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
    /// Lingua della chat.
    pub lang: String,
    /// Lingua della finestra.
    pub ui_lang: String,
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
    rec: ters_industry_ui_common::Recorder,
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
    rec: &ters_industry_ui_common::Recorder,
    last_party: &mut String,
    orgs: &mut std::collections::HashMap<[u8; 16], String>,
) -> Result<(), String> {
    use ters_industry_ui_common::party::PartyClick;
    let (token, session_id) = (p.token, p.session_id);
    let say = |text: String| {
        rec.event(&text);
        if let Ok(mut s) = shared.lock() {
            s.log.push(ters_industry_ui_common::Line::System(text));
            s.repaint();
        }
    };

    // Prima ciò che ha premuto il cliente, poi l'elenco aggiornato.
    let (answer, clicks) = shared
        .lock()
        .map(|mut s| (s.invite_answer.take(), std::mem::take(&mut s.party_clicks)))
        .unwrap_or_default();
    if let Some((view, accept)) = answer {
        ters_industry_hwkey_client::presence_check(&p.id.key).map_err(|e| e.to_string())?;
        let decision = SignedDecision::sign(
            &DecisionBody {
                v: FORMAT_VERSION,
                request_id: view.id,
                machine: p.id.machine.clone(),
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
    #[cfg(feature = "sim-usb")]
    if !clicks.is_empty() && std::env::var_os("TERS_INDUSTRY_PROVA_PARTY_LENTA").is_some() {
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    }
    for click in clicks {
        let op = match click {
            PartyClick::Kick(session) => Some(ters_industry_proto::PartyOp::Kick { session }),
            // Il passaggio lo fa solo il tecnico responsabile.
            PartyClick::Handover(_) => None,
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
    }

    if let ApiResponse::Party(party) =
        call(api, &ApiRequest::ListParty { token, session_id }).await?
    {
        let line = riga_partecipanti(&party, &p.ui_lang);
        let open = p.hub.sync(&party);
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

/// Riga della chat con chi partecipa e chi è il responsabile.
pub fn riga_partecipanti(party: &ters_industry_proto::PartyView, ui_lang: &str) -> String {
    let names: Vec<String> = party
        .participants
        .iter()
        .map(|x| party.label(&x.session_id))
        .collect();
    let tx = ters_industry_ui_common::testi::ui(ui_lang);
    ters_industry_ui_common::testi::f2(
        tx.partecipanti_comando,
        names.join(", "),
        party
            .responsible
            .map(|r| party.label(&r))
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| tx.nessuno.into()),
    )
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
            let crl_now = net.crl.snapshot();
            let me = PeerIdentity {
                anchor: &net.anchor,
                next_anchor: net.next_anchor.as_ref(),
                crl: &crl_now,
                my_cert: &id.cert,
                signer: &id.key,
                expect_subject: &name,
                expect_org: None,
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
    rec: ters_industry_ui_common::Recorder,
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
            && ters_industry_ui_common::save_log(&log, &id.key, &id.cert, Some(&audit), &logs_dir)
                .is_ok()
        {
            saved = events;
        }
    }
}

fn read_audit(p: &Path) -> Result<ters_industry_core_crypto::PublicKey, String> {
    std::fs::read(p).map_err(|e| e.to_string()).and_then(|b| {
        ters_industry_core_crypto::PublicKey::from_sec1(&b).map_err(|e| e.to_string())
    })
}

/// Chiude il registro della sessione, lo salva (firmato e, con la chiave dei
/// registri, cifrato) e prova a consegnarlo al centralino. Restituisce i
/// messaggi da mostrare.
pub async fn finish_log(
    log: Option<ters_industry_proto::SessionLog>,
    id: &MachineIdentity,
    audit_key: Option<&Path>,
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
    match ters_industry_ui_common::save_log(&log, &id.key, &id.cert, audit.as_ref(), logs_dir) {
        Ok((p, msg)) => msgs.push(format!("{msg} ({})", p.display())),
        Err(_) if audit.is_some() && !id.present() => msgs.push(
            "Key removed: the session log is kept up to the last signed copy (every 10 seconds)."
                .into(),
        ),
        Err(e) => msgs.push(format!("Session log not saved: {e}")),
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

    #[test]
    fn elenco_bloccati_si_aggiorna_e_il_vecchio_si_rifiuta() {
        use ters_industry_core_crypto::{Signer, SoftKey};
        use ters_industry_proto::{Env, TrustAnchor};
        let dir = tempfile::tempdir().unwrap();
        let ca = SoftKey::generate().unwrap();
        let now = server_now(0);
        let first = RevocationList::issue(Env::Dev, vec![], now - 60, now + 3600, &ca).unwrap();
        let newer =
            RevocationList::issue(Env::Dev, vec![[1; 16]], now - 10, now + 3600, &ca).unwrap();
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
        assert_eq!(net.crl.peek().unwrap().revoked, vec![[1; 16]]);
        std::fs::write(&path, older.to_bytes().unwrap()).unwrap();
        assert!(net.reload_crl(&path).is_err());
        assert_eq!(net.crl.peek().unwrap().revoked, vec![[1; 16]]);
        let clone = net.clone();
        let newer2 =
            RevocationList::issue(Env::Dev, vec![[1; 16], [3; 16]], now, now + 3600, &ca).unwrap();
        std::fs::write(&path, newer2.to_bytes().unwrap()).unwrap();
        net.reload_crl(&path).unwrap();
        assert_eq!(clone.crl.peek().unwrap().revoked, vec![[1; 16], [3; 16]]);
        std::fs::write(&path, b"not a signed list").unwrap();
        assert!(net.reload_crl(&path).is_err());
        assert_eq!(net.crl.peek().unwrap().revoked, vec![[1; 16], [3; 16]]);
        let other = SoftKey::generate().unwrap();
        let forged = RevocationList::issue(Env::Dev, vec![], now + 5, now + 3600, &other).unwrap();
        std::fs::write(&path, forged.to_bytes().unwrap()).unwrap();
        assert!(net.reload_crl(&path).is_err());
        assert_eq!(net.crl.peek().unwrap().revoked, vec![[1; 16], [3; 16]]);
    }
}
