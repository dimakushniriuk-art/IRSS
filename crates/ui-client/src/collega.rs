//! Nuovo collegamento da riga di comando: codice, consenso, canale cifrato.
//!
//! Le finestre restano quelle di oggi. Questo comando serve alle prove con
//! chiavi simulate, fino alla fase interfaccia.

use crate::rete::{Channel, MachineIdentity, Net};
use irss_core_crypto::{Signer, hex, random_bytes, sha256};
use irss_hwkey_client::sim::SimUsbKey;
use irss_hwkey_client::{HardwareKey, HwKey, InstallIdentity};
use irss_proto::{
    ApiRequest, ApiResponse, CertKind, Certificate, CodePart, CodePolicy, ConnectClaim,
    ConnectRole, ConsentGrant, PendingConnectView, SecretCode,
};
use irss_transport::client_api::{call, login, server_now};
use irss_transport::{
    CloseReason, PeerIdentity, RelayClient, Role, establish_on_relay, run_session,
};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::sync::mpsc;

/// Attesa massima della ripresa dopo una caduta di rete.
pub const RESUME_SECS: u64 = 120;

/// Identità aperta senza PIN, con installazione.
pub struct OpenCustomer {
    /// Chiave e certificato.
    pub id: Arc<MachineIdentity>,
    /// Installazione di questo PC.
    pub install: InstallIdentity,
}

/// Apre la chiave simulata senza PIN e verifica il certificato.
pub fn open_customer(usb: &Path, net: &Net) -> Result<OpenCustomer, String> {
    let key = SimUsbKey::open_without_pin(usb).map_err(|e| e.to_string())?;
    irss_hwkey_client::presence_check(&key).map_err(|e| e.to_string())?;
    let cert = Certificate::from_bytes(
        &std::fs::read(key.cert_path())
            .map_err(|_| "the machine certificate is missing from the key")?,
    )
    .map_err(|e| e.to_string())?;
    let body = cert
        .verify(&net.anchor, CertKind::Machine, &net.crl, server_now(0))
        .map_err(|e| format!("the machine certificate is not valid: {e}"))?;
    if body.public_key != Signer::public_key(&key).to_sec1() {
        return Err("the certificate on the key does not match the key".into());
    }
    let install = InstallIdentity::load_or_create(&InstallIdentity::sim_dir(usb))
        .map_err(|e| e.to_string())?;
    Ok(OpenCustomer {
        id: Arc::new(MachineIdentity { key, cert, body }),
        install,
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
    /// Tecnico verificato.
    pub technician: String,
    /// Consenso.
    #[allow(dead_code)]
    pub grant: ConsentGrant,
    /// Differenza di orologio.
    pub offset: i64,
}

/// Registra un codice, attende il tecnico, verifica, consente e apre il canale.
pub async fn wait_and_link(
    net: &Net,
    open: &OpenCustomer,
    grant: ConsentGrant,
    auto: bool,
    stop: &AtomicBool,
    on_code: &(dyn Fn(&str) + Sync),
) -> Result<Linked, String> {
    let client = net.client()?;
    let mut api = client
        .api()
        .await
        .map_err(|e| format!("broker unreachable ({e})"))?;
    let (token, _, offset) = login(&mut api, &open.id.cert, &open.id.key, server_now(0)).await?;
    let first = register(&mut api, token, open).await?;
    on_code(first.as_normalized());
    println!("Support code: {}", first.grouped());
    println!("Give this code to the technician.");
    let pending = loop {
        if stop.load(Ordering::Relaxed) || !open.id.present() {
            let _ = revoke(&mut api, token, open, &first).await;
            return Err("customer key removed".into());
        }
        match call(&mut api, &ApiRequest::PendingConnect { token }).await? {
            ApiResponse::PendingConnect(Some(view)) => break view,
            ApiResponse::PendingConnect(None) => {
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
            _ => return Err("unexpected answer from the broker".into()),
        }
    };
    let tech_cert = verify_technician(net, open, &pending, offset)?;
    println!("{} wants to connect to this machine.", tech_cert.subject);
    if !auto {
        println!("Type yes to allow, anything else to refuse.");
        let mut line = String::new();
        let _ = std::io::stdin().read_line(&mut line);
        if line.trim() != "yes" {
            consent(
                &mut api,
                token,
                open,
                &pending,
                false,
                ConsentGrant::VIEW_ONLY,
            )
            .await?;
            return Err("The customer did not authorize the connection.".into());
        }
    }
    consent(&mut api, token, open, &pending, true, grant).await?;
    let io = client
        .open(pending.session_id, Role::Machine.code(), token)
        .await
        .map_err(|e| e.to_string())?;
    let me = PeerIdentity {
        anchor: &net.anchor,
        crl: &net.crl,
        my_cert: &open.id.cert,
        signer: &open.id.key,
        expect_subject: &tech_cert.subject,
    };
    let channel = establish_on_relay(
        io,
        Role::Machine,
        pending.session_id,
        &me,
        server_now(offset),
    )
    .await
    .map_err(|e| e.to_string())?;
    println!(
        "Connected: identities verified ({}, {}).",
        channel.peer.subject,
        grant.profile().describe()
    );
    Ok(Linked {
        channel,
        client,
        token,
        session_id: pending.session_id,
        technician: tech_cert.subject,
        grant,
        offset,
    })
}

/// Tiene il canale finché la chiave resta inserita. Una caduta di rete
/// riprende entro 2 minuti con chiavi nuove, se la chiave non è mai stata tolta.
pub async fn hold(net: &Net, open: &OpenCustomer, linked: Linked) -> Result<(), String> {
    let Linked {
        mut channel,
        client,
        token,
        session_id,
        technician,
        grant: _,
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
            irss_transport::Flow::default(),
        )
        .await;
        drop(out_tx);
        while ev_rx.try_recv().is_ok() {}
        match reason {
            CloseReason::KeyRemoved => return Err("customer key removed".into()),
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
                        technician: &technician,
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
    technician: &'a str,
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
    let net = Net {
        server: req("--server")?,
        cert_server: std::fs::read(req("--cert-server")?).map_err(|e| e.to_string())?,
        proxy: opt("--proxy"),
        anchor: irss_proto::TrustAnchor::from_bytes(
            &std::fs::read(req("--radice")?).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?,
        crl: irss_proto::RevocationList::from_bytes(
            &std::fs::read(req("--revoche")?).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?,
    };
    let usb = std::path::PathBuf::from(req("--usb")?);
    let open = open_customer(&usb, &net)?;
    if open.id.key.is_simulated() {
        eprintln!("WARNING: simulated key, for development only.");
    }
    let grant = match opt("--consenti").as_deref() {
        Some("completo") | None => ConsentGrant::COMPLETE,
        Some("parziale") => ConsentGrant {
            complete: false,
            mouse: args.iter().any(|a| a == "--mouse"),
            keyboard: args.iter().any(|a| a == "--tastiera"),
            files: args.iter().any(|a| a == "--file"),
        },
        Some(other) => return Err(format!("unknown consent: {other}")),
    };
    let auto = opt("--consenti").is_some() || args.iter().any(|a| a == "--si");
    let stop = AtomicBool::new(false);
    let linked = wait_and_link(&net, &open, grant, auto, &stop, &|_| {}).await?;
    hold(&net, &open, linked).await
}

/// Ripresa: chiavi nuove, nessun codice e nessun nuovo consenso.
async fn resume(net: &Net, open: &OpenCustomer, linked: &Resume<'_>) -> Result<Channel, String> {
    let start = std::time::Instant::now();
    loop {
        if !open.id.present() {
            return Err("customer key removed".into());
        }
        let attempt = async {
            let io = linked
                .client
                .open(linked.session_id, Role::Machine.code(), linked.token)
                .await
                .map_err(|e| e.to_string())?;
            let me = PeerIdentity {
                anchor: &net.anchor,
                crl: &net.crl,
                my_cert: &open.id.cert,
                signer: &open.id.key,
                expect_subject: linked.technician,
            };
            establish_on_relay(
                io,
                Role::Machine,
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
        if start.elapsed() > Duration::from_secs(RESUME_SECS) {
            return Err("reconnect failed".into());
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
}

async fn register(
    api: &mut irss_transport::ApiClient,
    token: [u8; 16],
    open: &OpenCustomer,
) -> Result<CodePart, String> {
    let policy = CodePolicy::default();
    for _ in 0..8 {
        let first = CodePart::generate(policy).map_err(|e| e.to_string())?;
        let nonce = challenge(api, token).await?;
        let claim = claim(
            "RegisterCode",
            ConnectRole::Customer,
            open.id.key.serial(),
            &open.install.id,
            "",
            nonce,
            vec![first.as_normalized().into(), String::new()],
        );
        let (hw, inst) = sign_claim(open, &claim)?;
        match call(
            api,
            &ApiRequest::RegisterCode {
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
            Ok(ApiResponse::CodeRegistered { .. }) => return Ok(first),
            Ok(_) => return Err("unexpected answer from the broker".into()),
            Err(e) if e.contains("already registered") => continue,
            Err(e) => return Err(e),
        }
    }
    Err("code not registered".into())
}

async fn revoke(
    api: &mut irss_transport::ApiClient,
    token: [u8; 16],
    open: &OpenCustomer,
    first: &CodePart,
) -> Result<(), String> {
    let nonce = challenge(api, token).await?;
    let claim = claim(
        "RevokeCode",
        ConnectRole::Customer,
        open.id.key.serial(),
        &open.install.id,
        "",
        nonce,
        vec![first.as_normalized().into(), String::new()],
    );
    let (hw, inst) = sign_claim(open, &claim)?;
    call(
        api,
        &ApiRequest::RevokeCode {
            token,
            code: SecretCode(first.as_normalized().into()),
            install_id: open.install.id.clone(),
            nonce,
            hw_sig: hw,
            install_sig: inst,
        },
    )
    .await?;
    Ok(())
}

fn verify_technician(
    net: &Net,
    open: &OpenCustomer,
    pending: &PendingConnectView,
    offset: i64,
) -> Result<irss_proto::CertBody, String> {
    let cert = Certificate::from_bytes(&pending.cert).map_err(|e| e.to_string())?;
    let body = cert
        .verify(
            &net.anchor,
            CertKind::Technician,
            &net.crl,
            server_now(offset),
        )
        .map_err(|_| "identity rejected".to_string())?;
    if body.subject != pending.technician {
        return Err("identity rejected".into());
    }
    let first = SecretCode(pending.first.0.clone());
    let second = SecretCode(pending.second.0.clone());
    let fields = irss_server_fields(&first, &second, &pending.cert, &pending.ephemeral);
    let claim = claim(
        "ConnectRequest",
        ConnectRole::Technician,
        &pending.key_serial,
        &pending.install_id,
        &hex(&pending.session_id),
        pending.nonce,
        fields,
    );
    let public =
        irss_core_crypto::PublicKey::from_sec1(&body.public_key).map_err(|e| e.to_string())?;
    claim
        .verify(&public, &pending.hw_sig)
        .map_err(|_| "identity rejected".to_string())?;
    let _ = open;
    Ok(body)
}

async fn consent(
    api: &mut irss_transport::ApiClient,
    token: [u8; 16],
    open: &OpenCustomer,
    pending: &PendingConnectView,
    accept: bool,
    grant: ConsentGrant,
) -> Result<(), String> {
    let nonce = challenge(api, token).await?;
    let cert = open.id.cert.to_bytes().map_err(|e| e.to_string())?;
    let mut ephemeral = [0u8; 32];
    random_bytes(&mut ephemeral).map_err(|e| e.to_string())?;
    let mut fields = vec![
        if accept { "1".into() } else { "0".into() },
        hex(&pending.ephemeral),
        hex(&ephemeral),
        hex(&sha256(&cert)),
    ];
    fields.extend(grant.fields());
    let claim = claim(
        "ConsentResponse",
        ConnectRole::Customer,
        open.id.key.serial(),
        &open.install.id,
        &hex(&pending.session_id),
        nonce,
        fields,
    );
    let (hw, inst) = sign_claim(open, &claim)?;
    call(
        api,
        &ApiRequest::ConsentResponse {
            token,
            session_id: pending.session_id,
            accept,
            grant,
            cert,
            ephemeral,
            install_id: open.install.id.clone(),
            nonce,
            hw_sig: hw,
            install_sig: inst,
        },
    )
    .await?;
    Ok(())
}

async fn challenge(
    api: &mut irss_transport::ApiClient,
    token: [u8; 16],
) -> Result<[u8; 32], String> {
    match call(api, &ApiRequest::ConnectChallenge { token }).await? {
        ApiResponse::ConnectChallenge { nonce, .. } => Ok(nonce),
        _ => Err("unexpected answer from the broker".into()),
    }
}

fn sign_claim(open: &OpenCustomer, claim: &ConnectClaim) -> Result<(Vec<u8>, Vec<u8>), String> {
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

fn irss_server_fields(
    first: &SecretCode,
    second: &SecretCode,
    cert: &[u8],
    ephemeral: &[u8; 32],
) -> Vec<String> {
    vec![
        first.0.clone(),
        second.0.clone(),
        hex(&sha256(cert)),
        hex(ephemeral),
    ]
}
