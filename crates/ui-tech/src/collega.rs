//! Nuovo collegamento: codice, richiesta, canale cifrato.
//!
//! La finestra e il comando `collega` usano lo stesso flusso.

use crate::rete::{Accepted, Channel, Net, TechIdentity};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use ters_industry_core_crypto::{Signer, hex, random_bytes};
use ters_industry_hwkey_client::sim::SimUsbKey;
use ters_industry_hwkey_client::{HardwareKey, HwKey, InstallIdentity};
use ters_industry_proto::{
    ApiRequest, ApiResponse, CertKind, Certificate, CodePart, CodePolicy, ConnectClaim,
    ConnectRole, ConnectWait, SecretCode,
};
use ters_industry_transport::client_api::{call, login, server_now};
use ters_industry_transport::{
    CloseReason, PeerIdentity, RelayClient, Role, establish_on_relay, run_session,
};
use tokio::sync::mpsc;

/// Identità aperta senza PIN, con installazione.
pub struct OpenTech {
    /// Chiave e certificato.
    pub id: Arc<TechIdentity>,
    /// Installazione di questo PC.
    pub install: InstallIdentity,
}

/// Apre la chiave simulata senza PIN e verifica il certificato.
pub fn open_tech(usb: &Path, net: &Net) -> Result<OpenTech, String> {
    let key = SimUsbKey::open_without_pin(usb).map_err(|e| e.to_string())?;
    ters_industry_proto::chiave_di_prova_ammessa(key.is_simulated())?;
    ters_industry_hwkey_client::presence_check(&key).map_err(|e| e.to_string())?;
    let cert = Certificate::from_bytes(
        &std::fs::read(key.tech_cert_path())
            .map_err(|_| "the technician certificate is missing from the key")?,
    )
    .map_err(|e| e.to_string())?;
    let body = cert
        .verify_con_prossima(
            &net.anchor,
            net.next_anchor.as_ref(),
            CertKind::Technician,
            &net.crl.snapshot(),
            server_now(0),
        )
        .map_err(|e| format!("your certificate is not valid: {e}"))?;
    ters_industry_hwkey_client::duty_ok(body.kind, ters_industry_hwkey_client::KeyDuty::TechOpen)?;
    if body.public_key != Signer::public_key(&key).to_sec1() {
        return Err("the certificate on the key does not match the key".into());
    }
    let install = InstallIdentity::di_questo_pc(usb).map_err(|e| e.to_string())?;
    Ok(OpenTech {
        id: Arc::new(TechIdentity { key, cert, body }),
        install,
    })
}

/// Tipo di errore dopo Collegati. La lettura del codice resta generica.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FailKind {
    /// Il cliente ha rifiutato.
    Refused,
    /// Nessuna risposta entro il tempo.
    Expired,
    /// Centralino o rete non raggiungibili.
    Network,
    /// Configurazione o certificato locale.
    Config,
    /// Non si sa se la richiesta è arrivata o se il codice è ancora valido.
    Uncertain,
    /// Il tecnico ha annullato.
    Cancelled,
    /// Chiave tolta.
    KeyRemoved,
    /// Identità diversa da quella del codice.
    Identity,
}

/// Errore tipizzato: fase, richiesta e consumo del codice, senza segreti.
#[derive(Clone, Debug)]
pub struct ConnectFail {
    /// Tipo.
    pub kind: FailKind,
    /// Fase: login, offer, wait, channel.
    pub phase: &'static str,
    /// Richiesta, se già creata.
    pub request: Option<[u8; 16]>,
    /// `Some(true)` se il codice risulta consumato, `Some(false)` se risulta ancora libero.
    pub code_consumed: Option<bool>,
}

impl ConnectFail {
    fn new(
        kind: FailKind,
        phase: &'static str,
        request: Option<[u8; 16]>,
        code_consumed: Option<bool>,
    ) -> Self {
        Self {
            kind,
            phase,
            request,
            code_consumed,
        }
    }

    /// Testo per la finestra, con il passo per ripartire.
    pub fn message(&self, lang: &str) -> String {
        let (en, it) = match self.kind {
            FailKind::Refused => (
                "The customer refused. Ask for a new code.",
                "Il cliente ha rifiutato. Chiedi un codice nuovo.",
            ),
            FailKind::Expired => (
                "The customer did not answer. Use the code now shown on the customer PC.",
                "Il cliente non ha risposto. Usa il codice ora mostrato sul PC del cliente.",
            ),
            FailKind::Network => (
                "Server not reachable. Check the network or contact IT. The code was not used.",
                "Server non raggiungibile. Controlla la rete o contatta l'IT. Il codice non è stato usato.",
            ),
            FailKind::Config => (
                "This program is not configured correctly. Check the settings file.",
                "Il programma non è configurato correttamente. Controlla il file di impostazioni.",
            ),
            FailKind::Uncertain => (
                "The result is uncertain. Check the network, then try again. Do not assume the code is unused.",
                "L'esito è incerto. Controlla la rete, poi riprova. Non dare per scontato che il codice sia ancora libero.",
            ),
            FailKind::Cancelled => ("cancelled", "annullata"),
            FailKind::KeyRemoved => ("Technician key removed.", "Chiave del tecnico tolta."),
            FailKind::Identity => (
                "The certificate does not match the name from the code. Ask for a new code.",
                "Il certificato non corrisponde al nome del codice. Chiedi un codice nuovo.",
            ),
        };
        if lang == "it" { it.into() } else { en.into() }
    }

    /// Dettagli tecnici copiabili, senza codice, token o PIN.
    pub fn technical(&self) -> String {
        let request = self
            .request
            .map(|s| format!("{:02x}{:02x}{:02x}{:02x}", s[0], s[1], s[2], s[3]))
            .unwrap_or_else(|| "-".into());
        let consumed = match self.code_consumed {
            Some(true) => "yes",
            Some(false) => "no",
            None => "unknown",
        };
        format!(
            "TERS Industry\nphase={}\nkind={:?}\nrequest={request}\ncode_consumed={consumed}",
            self.phase, self.kind
        )
    }
}

fn looks_like_config(err: &str) -> bool {
    let e = err.to_ascii_lowercase();
    e.contains("config") || e.contains("certificate") || e.contains("no such file")
}

/// Cliente e macchina dopo un codice valido.
pub struct Found {
    /// Nome del cliente.
    pub customer: String,
    /// Nome della macchina.
    pub machine: String,
    /// Scadenza del codice, ora del server.
    pub expires: u64,
    /// Scarto tra l'ora del server e quella di questo PC.
    pub offset: i64,
    /// Invito di un collega, non una nuova richiesta del cliente.
    pub colleague: bool,
    first: CodePart,
}

impl Found {
    /// Dati finti per le immagini dei documenti.
    #[cfg(debug_assertions)]
    pub(crate) fn vetrina(expires: u64) -> Option<Self> {
        Some(Found {
            customer: "Occhialeria Nord".into(),
            machine: "Linea 04".into(),
            expires,
            offset: 0,
            colleague: false,
            first: CodePart::generate(ters_industry_proto::CodePolicy::default()).ok()?,
        })
    }
}

/// Il nome letto dal codice coincide con quello del certificato.
pub(crate) fn identita_coincide(
    previsto_cliente: &str,
    prevista_macchina: &str,
    cliente: &str,
    macchina: &str,
) -> bool {
    previsto_cliente == cliente && prevista_macchina == macchina
}

/// Cerca il codice e prenota. Il tecnico vede sempre lo stesso errore.
pub async fn lookup_for_window(net: &Net, open: &OpenTech, code: &str) -> Result<Found, String> {
    let client = net.client()?;
    let mut api = client
        .api()
        .await
        .map_err(|_| "Server not reachable. Check the network or contact IT.".to_string())?;
    let (token, _, offset) = login(&mut api, &open.id.cert, &open.id.key, server_now(0))
        .await
        .map_err(|_| "Server not reachable. Check the network or contact IT.".to_string())?;
    if !pc_ok(&mut api, token, open).await.unwrap_or(true) {
        return Err(format!("{PC_DA_APPROVARE}{}", codice_pc(open)));
    }
    let cleaned = crate::codice::normalize(code);
    if crate::codice::invito_vecchio(&cleaned) {
        return Err("This is an old invite. Ask the colleague for the current code.".into());
    }
    let first = CodePart::parse(&cleaned, CodePolicy::default())
        .map_err(|_| "Invalid code. Check it or ask for a new one.".to_string())?;
    match lookup_info(&mut api, token, open, &first).await {
        Ok((customer, machine, expires, colleague)) => Ok(Found {
            customer,
            machine,
            expires,
            offset,
            colleague,
            first,
        }),
        Err(e) if e.contains("too many") => {
            Err("Too many attempts. Try again in 15 minutes.".into())
        }
        Err(e) if e.contains("not authorized") => {
            Err("This computer is not authorized yet. Contact support.".into())
        }
        Err(_) => Err("Invalid code. Check it or ask for a new one.".into()),
    }
}

/// Dopo Collegati: richiesta, consenso, canale. `cancel` interrompe l'attesa.
pub async fn connect_for_window(
    net: &Net,
    open: &OpenTech,
    found: &Found,
    cancel: &std::sync::atomic::AtomicBool,
    requested: ters_industry_proto::Profile,
    started: Option<std::sync::mpsc::Sender<[u8; 16]>>,
) -> Result<Accepted, ConnectFail> {
    let client = net.client().map_err(|e| {
        if looks_like_config(&e) {
            ConnectFail::new(FailKind::Config, "login", None, Some(false))
        } else {
            ConnectFail::new(FailKind::Network, "login", None, Some(false))
        }
    })?;
    let mut api = client
        .api()
        .await
        .map_err(|_| ConnectFail::new(FailKind::Network, "login", None, Some(false)))?;
    let (token, me, offset) = login(&mut api, &open.id.cert, &open.id.key, server_now(0))
        .await
        .map_err(|_| ConnectFail::new(FailKind::Network, "login", None, Some(false)))?;
    let second = CodePart::generate(CodePolicy::default())
        .map_err(|_| ConnectFail::new(FailKind::Config, "offer", None, Some(false)))?;
    let mut session_id = [0u8; 16];
    random_bytes(&mut session_id)
        .map_err(|_| ConnectFail::new(FailKind::Config, "offer", None, Some(false)))?;
    let mut ephemeral = [0u8; 32];
    random_bytes(&mut ephemeral)
        .map_err(|_| ConnectFail::new(FailKind::Config, "offer", None, Some(false)))?;
    if offer(
        &mut api,
        token,
        open,
        &found.first,
        &second,
        session_id,
        ephemeral,
        requested,
    )
    .await
    .is_err()
    {
        return Err(ConnectFail::new(
            FailKind::Uncertain,
            "offer",
            Some(session_id),
            None,
        ));
    }
    if let Some(tx) = &started {
        let _ = tx.send(session_id);
    }
    let (machine, grant) = loop {
        if cancel.load(std::sync::atomic::Ordering::Relaxed) {
            let _ = call(&mut api, &ApiRequest::ConnectCancel { token, session_id }).await;
            return Err(ConnectFail::new(
                FailKind::Cancelled,
                "wait",
                Some(session_id),
                Some(false),
            ));
        }
        if !open.id.present() {
            return Err(ConnectFail::new(
                FailKind::KeyRemoved,
                "wait",
                Some(session_id),
                Some(false),
            ));
        }
        match call(&mut api, &ApiRequest::ConnectState { token, session_id }).await {
            Err(_) => {
                return Err(ConnectFail::new(
                    FailKind::Uncertain,
                    "wait",
                    Some(session_id),
                    None,
                ));
            }
            Ok(ApiResponse::ConnectWait(ConnectWait::Pending)) => {
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
            Ok(ApiResponse::ConnectWait(ConnectWait::Accepted {
                cert,
                ephemeral: customer_eph,
                nonce,
                hw_sig,
                install_id,
                key_serial,
                machine,
                grant,
                ..
            })) => {
                if cancel.load(std::sync::atomic::Ordering::Relaxed) {
                    let _ = call(&mut api, &ApiRequest::ConnectCancel { token, session_id }).await;
                    return Err(ConnectFail::new(
                        FailKind::Cancelled,
                        "wait",
                        Some(session_id),
                        Some(true),
                    ));
                }
                if machine != found.machine {
                    return Err(ConnectFail::new(
                        FailKind::Identity,
                        "wait",
                        Some(session_id),
                        Some(true),
                    ));
                }
                verify_customer(
                    net,
                    &cert,
                    session_id,
                    ephemeral,
                    customer_eph,
                    nonce,
                    &hw_sig,
                    &install_id,
                    &key_serial,
                    grant,
                    offset,
                    &machine,
                    &found.customer,
                )
                .map_err(|_| {
                    ConnectFail::new(FailKind::Identity, "wait", Some(session_id), Some(true))
                })?;
                break (machine, grant);
            }
            Ok(ApiResponse::ConnectWait(ConnectWait::Rejected)) => {
                return Err(ConnectFail::new(
                    FailKind::Refused,
                    "wait",
                    Some(session_id),
                    Some(true),
                ));
            }
            Ok(ApiResponse::ConnectWait(ConnectWait::TimedOut)) => {
                return Err(ConnectFail::new(
                    FailKind::Expired,
                    "wait",
                    Some(session_id),
                    Some(false),
                ));
            }
            Ok(_) => {
                return Err(ConnectFail::new(
                    FailKind::Uncertain,
                    "wait",
                    Some(session_id),
                    None,
                ));
            }
        }
    };
    let io = client
        .open(session_id, Role::Technician.code(), token)
        .await
        .map_err(|_| {
            ConnectFail::new(FailKind::Network, "channel", Some(session_id), Some(true))
        })?;
    let crl_now = net.crl.snapshot();
    let me_id = PeerIdentity {
        anchor: &net.anchor,
        next_anchor: net.next_anchor.as_ref(),
        crl: &crl_now,
        my_cert: &open.id.cert,
        signer: &open.id.key,
        expect_subject: &machine,
        expect_org: Some(found.customer.as_str()),
    };
    let channel = establish_on_relay(io, Role::Technician, session_id, &me_id, server_now(offset))
        .await
        .map_err(|_| {
            ConnectFail::new(FailKind::Uncertain, "channel", Some(session_id), Some(true))
        })?;
    if !identita_coincide(
        &found.customer,
        &found.machine,
        &channel.peer.organization,
        &channel.peer.subject,
    ) {
        return Err(ConnectFail::new(
            FailKind::Identity,
            "channel",
            Some(session_id),
            Some(true),
        ));
    }
    Ok(Accepted {
        channel,
        client,
        machine,
        granted: grant.profile(),
        complete: grant.complete,
        session_id,
        token,
        offset,
        me,
    })
}

/// Sessione aperta con il nuovo collegamento.
pub struct Linked {
    /// Canale già verificato.
    pub channel: Channel,
    /// Collegamento al centralino.
    pub client: RelayClient,
    /// Token.
    pub token: [u8; 16],
    /// Sessione.
    pub session_id: [u8; 16],
    /// Macchina verificata.
    pub machine: String,
    /// Cliente della macchina.
    pub customer: String,
    /// Differenza di orologio.
    pub offset: i64,
}

/// Lookup, Collegati, attesa del consenso e canale cifrato.
pub async fn connect_with_code(net: &Net, open: &OpenTech, code: &str) -> Result<Linked, String> {
    let client = net.client()?;
    let mut api = client
        .api()
        .await
        .map_err(|e| format!("broker unreachable ({e})"))?;
    let (token, me, offset) = login(&mut api, &open.id.cert, &open.id.key, server_now(0)).await?;
    println!("Signed in as {me}.");
    let mut detto = false;
    while !pc_ok(&mut api, token, open).await? {
        if !open.id.present() {
            return Err("technician key removed".into());
        }
        if !detto {
            println!("{PC_DA_APPROVARE}{}", codice_pc(open));
            detto = true;
        }
        tokio::time::sleep(std::time::Duration::from_secs(3)).await;
    }
    let first = CodePart::parse(code, CodePolicy::default()).map_err(|_| "invalid code")?;
    let (customer, found_machine, _, _) = lookup_info(&mut api, token, open, &first).await?;
    let second = CodePart::generate(CodePolicy::default()).map_err(|e| e.to_string())?;
    let mut session_id = [0u8; 16];
    random_bytes(&mut session_id).map_err(|e| e.to_string())?;
    let mut ephemeral = [0u8; 32];
    random_bytes(&mut ephemeral).map_err(|e| e.to_string())?;
    offer(
        &mut api,
        token,
        open,
        &first,
        &second,
        session_id,
        ephemeral,
        ters_industry_proto::Profile::FULL,
    )
    .await?;
    println!("Waiting for the customer's permission...");
    let accepted = loop {
        if !open.id.present() {
            return Err("technician key removed".into());
        }
        match call(&mut api, &ApiRequest::ConnectState { token, session_id }).await? {
            ApiResponse::ConnectWait(ConnectWait::Pending) => {
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
            ApiResponse::ConnectWait(ConnectWait::Accepted {
                cert,
                ephemeral: customer_eph,
                nonce,
                hw_sig,
                install_id,
                key_serial,
                machine,
                grant,
                ..
            }) => {
                if machine != found_machine {
                    return Err("identity rejected".into());
                }
                verify_customer(
                    net,
                    &cert,
                    session_id,
                    ephemeral,
                    customer_eph,
                    nonce,
                    &hw_sig,
                    &install_id,
                    &key_serial,
                    grant,
                    offset,
                    &machine,
                    &customer,
                )?;
                break machine;
            }
            ApiResponse::ConnectWait(ConnectWait::Rejected) => {
                return Err("The customer did not authorize the connection.".into());
            }
            ApiResponse::ConnectWait(ConnectWait::TimedOut) => {
                return Err("No answer from the customer: request expired.".into());
            }
            _ => return Err("unexpected answer from the broker".into()),
        }
    };
    let io = client
        .open(session_id, Role::Technician.code(), token)
        .await
        .map_err(|e| e.to_string())?;
    let crl_now = net.crl.snapshot();
    let me_id = PeerIdentity {
        anchor: &net.anchor,
        next_anchor: net.next_anchor.as_ref(),
        crl: &crl_now,
        my_cert: &open.id.cert,
        signer: &open.id.key,
        expect_subject: &accepted,
        expect_org: Some(customer.as_str()),
    };
    let channel = establish_on_relay(io, Role::Technician, session_id, &me_id, server_now(offset))
        .await
        .map_err(|e| e.to_string())?;
    if !identita_coincide(
        &customer,
        &accepted,
        &channel.peer.organization,
        &channel.peer.subject,
    ) {
        return Err("identity rejected".into());
    }
    println!("Connected: identities verified ({}).", channel.peer.subject);
    Ok(Linked {
        channel,
        client,
        token,
        session_id,
        machine: accepted,
        customer,
        offset,
    })
}

/// Tiene il canale finché la chiave resta inserita. Una caduta di rete
/// riprende entro 2 minuti con chiavi nuove, se la chiave non è mai stata tolta.
pub async fn hold(net: &Net, open: &OpenTech, linked: Linked) -> Result<(), String> {
    let Linked {
        mut channel,
        client,
        token,
        session_id,
        machine,
        customer,
        offset,
    } = linked;
    loop {
        let (out_tx, mut out_rx) = mpsc::channel(8);
        let (ev_tx, mut ev_rx) = mpsc::channel(8);
        let present = open.id.clone();
        let presence = Some(Box::new(move || present.present()) as Box<dyn FnMut() -> bool + Send>);
        let reason = run_session(
            channel,
            presence,
            &mut out_rx,
            ev_tx,
            ters_industry_transport::Flow::default(),
        )
        .await;
        drop(out_tx);
        while ev_rx.try_recv().is_ok() {}
        match reason {
            CloseReason::KeyRemoved => return Err("technician key removed".into()),
            CloseReason::LocalEnd | CloseReason::PeerClosed(_) | CloseReason::BrokerClosed(_) => {
                return Ok(());
            }
            CloseReason::Timeout | CloseReason::Error(_) if open.id.present() => {
                println!("Connection lost. Resuming...");
                channel = resume(
                    net,
                    open,
                    &Resume {
                        client: &client,
                        token,
                        session_id,
                        machine: &machine,
                        customer: &customer,
                        offset,
                    },
                )
                .await?;
                println!("Reconnected with new session keys.");
            }
            other => return Err(other.to_string()),
        }
    }
}

struct Resume<'a> {
    client: &'a RelayClient,
    token: [u8; 16],
    session_id: [u8; 16],
    machine: &'a str,
    customer: &'a str,
    offset: i64,
}

/// Comando `collega`.
pub async fn cli(args: &[String]) -> Result<(), String> {
    let opt = |n: &str| {
        args.iter()
            .position(|a| a == n)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let req = |n: &str| opt(n).ok_or_else(|| format!("missing {n}"));
    let net = Net::load(
        &req("--server")?,
        Path::new(&req("--cert-server")?),
        Path::new(&req("--radice")?),
        Path::new(&req("--revoche")?),
    )?;
    let usb = std::path::PathBuf::from(req("--usb")?);
    let open = open_tech(&usb, &net)?;
    if open.id.key.is_simulated() {
        eprintln!("WARNING: simulated technician key, for development only.");
    }
    let linked = connect_with_code(&net, &open, &req("--codice")?).await?;
    hold(&net, &open, linked).await
}

/// Ripresa: chiavi nuove, nessun codice e nessun nuovo consenso.
async fn resume(net: &Net, open: &OpenTech, linked: &Resume<'_>) -> Result<Channel, String> {
    let start = std::time::Instant::now();
    loop {
        if !open.id.present() {
            return Err("technician key removed".into());
        }
        let attempt = async {
            let io = linked
                .client
                .open(linked.session_id, Role::Technician.code(), linked.token)
                .await
                .map_err(|e| e.to_string())?;
            let crl_now = net.crl.snapshot();
            let me = PeerIdentity {
                anchor: &net.anchor,
                next_anchor: net.next_anchor.as_ref(),
                crl: &crl_now,
                my_cert: &open.id.cert,
                signer: &open.id.key,
                expect_subject: linked.machine,
                expect_org: Some(linked.customer),
            };
            establish_on_relay(
                io,
                Role::Technician,
                linked.session_id,
                &me,
                server_now(linked.offset),
            )
            .await
            .map_err(|e| e.to_string())
        };
        if let Ok(Ok(ch)) = tokio::time::timeout(Duration::from_secs(15), attempt).await {
            return Ok(ch);
        }
        if start.elapsed() > Duration::from_secs(crate::rete::resume_secs_pub()) {
            return Err("reconnect failed".into());
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
}

/// Avviso per la finestra, seguito dal codice di questo PC.
pub const PC_DA_APPROVARE: &str = "This PC is waiting for IT approval. PC code: ";

/// Codice di questo PC, da dire all'IT.
pub fn codice_pc(open: &OpenTech) -> String {
    ters_industry_proto::connect::codice_pc(&open.install.public_key().to_sec1())
}

async fn pc_ok(
    api: &mut ters_industry_transport::ApiClient,
    token: [u8; 16],
    open: &OpenTech,
) -> Result<bool, String> {
    ters_industry_transport::client_api::pc_approvato(
        api,
        token,
        ConnectRole::Technician,
        open.id.key.serial(),
        &open.install.id,
        &open.install,
    )
    .await
}

/// Dopo l'apertura della chiave: chiede se questo PC è approvato e, se non lo è,
/// aspetta sullo stesso collegamento finché l'IT decide o la chiave esce.
pub async fn attendi_approvazione(
    net: &Net,
    open: &OpenTech,
    stato: impl Fn(bool),
) -> Result<(), String> {
    let client = net.client()?;
    let mut api = client.api().await.map_err(|e| e.to_string())?;
    let (token, _, _) = login(&mut api, &open.id.cert, &open.id.key, server_now(0)).await?;
    while open.id.present() {
        let ok = pc_ok(&mut api, token, open).await?;
        stato(ok);
        if ok {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_secs(3)).await;
    }
    client.shutdown().await;
    Ok(())
}

async fn lookup_info(
    api: &mut ters_industry_transport::ApiClient,
    token: [u8; 16],
    open: &OpenTech,
    first: &CodePart,
) -> Result<(String, String, u64, bool), String> {
    let nonce = challenge(api, token).await?;
    let claim = claim(
        "LookupCode",
        ConnectRole::Technician,
        open.id.key.serial(),
        &open.install.id,
        "",
        nonce,
        vec![first.as_normalized().into(), String::new()],
    );
    let (hw, inst) = sign_claim(open, &claim)?;
    match call(
        api,
        &ApiRequest::LookupCode {
            token,
            code: SecretCode(first.as_normalized().into()),
            install_id: open.install.id.clone(),
            nonce,
            hw_sig: hw,
            install_sig: inst,
        },
    )
    .await
    {
        Ok(ApiResponse::LookupResult {
            customer,
            machine,
            expires,
            colleague,
        }) => Ok((customer, machine, expires, colleague)),
        Ok(_) => Err("unexpected answer from the broker".into()),
        Err(e) => Err(e),
    }
}

#[allow(clippy::too_many_arguments)]
async fn offer(
    api: &mut ters_industry_transport::ApiClient,
    token: [u8; 16],
    open: &OpenTech,
    first: &CodePart,
    second: &CodePart,
    session_id: [u8; 16],
    ephemeral: [u8; 32],
    requested: ters_industry_proto::Profile,
) -> Result<(), String> {
    let nonce = challenge(api, token).await?;
    let cert = open.id.cert.to_bytes().map_err(|e| e.to_string())?;
    let first_s = SecretCode(first.as_normalized().into());
    let second_s = SecretCode(second.as_normalized().into());
    let fields = vec![
        first_s.0.clone(),
        second_s.0.clone(),
        hex(&ters_industry_core_crypto::sha256(&cert)),
        hex(&ephemeral),
        requested.claim_field(),
    ];
    let claim = claim(
        "ConnectRequest",
        ConnectRole::Technician,
        open.id.key.serial(),
        &open.install.id,
        &hex(&session_id),
        nonce,
        fields,
    );
    let (hw, inst) = sign_claim(open, &claim)?;
    match call(
        api,
        &ApiRequest::ConnectRequest {
            token,
            first: first_s,
            second: second_s,
            install_id: open.install.id.clone(),
            nonce,
            hw_sig: hw,
            install_sig: inst,
            session_id,
            cert,
            ephemeral,
            requested,
        },
    )
    .await
    {
        Ok(ApiResponse::ConnectOffered { .. }) => Ok(()),
        Ok(_) => Err("unexpected answer from the broker".into()),
        Err(_) => Err("invalid code".into()),
    }
}

#[allow(clippy::too_many_arguments)]
fn verify_customer(
    net: &Net,
    cert_bytes: &[u8],
    session_id: [u8; 16],
    tech_ephemeral: [u8; 32],
    customer_eph: [u8; 32],
    nonce: [u8; 32],
    hw_sig: &[u8],
    install_id: &str,
    key_serial: &str,
    grant: ters_industry_proto::ConsentGrant,
    offset: i64,
    machine: &str,
    customer: &str,
) -> Result<(), String> {
    let cert = Certificate::from_bytes(cert_bytes).map_err(|e| e.to_string())?;
    let peeked = cert.peek().map_err(|_| "identity rejected".to_string())?;
    let kind = if peeked.kind.opens_machine() {
        peeked.kind
    } else {
        return Err("identity rejected".into());
    };
    let body = cert
        .verify_con_prossima(
            &net.anchor,
            net.next_anchor.as_ref(),
            kind,
            &net.crl.snapshot(),
            server_now(offset),
        )
        .map_err(|_| "identity rejected".to_string())?;
    if body.kind == CertKind::Machine && body.subject != machine {
        return Err("identity rejected".into());
    }
    if body.organization != customer {
        return Err("identity rejected".into());
    }
    let mut fields = vec![
        "1".into(),
        hex(&tech_ephemeral),
        hex(&customer_eph),
        hex(&ters_industry_core_crypto::sha256(cert_bytes)),
    ];
    fields.extend(grant.fields());
    let claim = claim(
        "ConsentResponse",
        ConnectRole::Customer,
        key_serial,
        install_id,
        &hex(&session_id),
        nonce,
        fields,
    );
    let public = ters_industry_core_crypto::PublicKey::from_sec1(&body.public_key)
        .map_err(|e| e.to_string())?;
    if claim.verify(&public, hw_sig).is_err() && claim.verify_presence(&public, hw_sig).is_err() {
        return Err("identity rejected".into());
    }
    Ok(())
}

async fn challenge(
    api: &mut ters_industry_transport::ApiClient,
    token: [u8; 16],
) -> Result<[u8; 32], String> {
    match call(api, &ApiRequest::ConnectChallenge { token }).await? {
        ApiResponse::ConnectChallenge { nonce, .. } => Ok(nonce),
        _ => Err("unexpected answer from the broker".into()),
    }
}

fn sign_claim(open: &OpenTech, claim: &ConnectClaim) -> Result<(Vec<u8>, Vec<u8>), String> {
    ters_industry_hwkey_client::duty_ok(
        open.id.body.kind,
        ters_industry_hwkey_client::KeyDuty::TechConnect,
    )?;
    let bytes = claim.encode();
    let hw = open
        .id
        .key
        .sign_approval(&bytes)
        .map_err(|e| e.to_string())?;
    let inst = claim.sign(&open.install).map_err(|e| e.to_string())?;
    Ok((hw, inst))
}

fn claim(
    message: &str,
    role: ConnectRole,
    key_serial: &str,
    install_id: &str,
    session: &str,
    nonce: [u8; 32],
    fields: Vec<String>,
) -> ConnectClaim {
    ConnectClaim {
        message: message.into(),
        version: 1,
        role,
        key_serial: key_serial.into(),
        install_id: install_id.into(),
        session: session.into(),
        nonce,
        fields,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(kind: FailKind, consumed: Option<bool>) -> ConnectFail {
        ConnectFail::new(
            kind,
            "wait",
            Some([0x11, 0x22, 0x33, 0x44, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
            consumed,
        )
    }

    #[test]
    fn errori_dopo_invio_hanno_un_recupero_distinto() {
        let refused = sample(FailKind::Refused, Some(true));
        let expired = sample(FailKind::Expired, Some(false));
        let network = sample(FailKind::Network, Some(false));
        let config = sample(FailKind::Config, Some(false));
        let uncertain = sample(FailKind::Uncertain, None);
        assert!(refused.message("en").contains("new code"));
        assert!(expired.message("en").contains("customer PC"));
        assert!(!expired.message("en").contains("new code"));
        assert!(!network.message("en").contains("new code"));
        assert!(config.message("en").contains("settings"));
        assert!(uncertain.message("it").contains("incerto"));
        assert_ne!(refused.message("en"), expired.message("en"));
        assert_ne!(network.message("en"), config.message("en"));
    }

    #[test]
    fn copia_tecnica_senza_segreti() {
        let fail = sample(FailKind::Network, Some(false));
        let text = fail.technical();
        assert!(text.contains("phase=wait"));
        assert!(text.contains("request=11223344"));
        assert!(text.contains("code_consumed=no"));
        let lower = text.to_ascii_lowercase();
        assert!(!lower.contains("pin"));
        assert!(!lower.contains("token"));
        assert!(!text.contains("K7M4"));
    }
}
