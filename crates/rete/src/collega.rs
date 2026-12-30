//! Collegamento al centralino, verifica del tecnico, canale cifrato, chat sul tubo.

use crate::tecnico::{AttesiTecnico, NonceUsati, RichiestaTecnico, nome_da_certificato};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use ters_industry_core_crypto::{hex, sha256};
use ters_industry_proto::{
    Certificate, ConnectClaim, ConnectRole, PendingConnectView, RevocationList, SecretCode,
    TrustAnchor,
};
use ters_industry_transport::client_api::server_now;

#[cfg(feature = "sim-usb")]
use crate::{chat_verso_cliente, schermo_durante_verifica};
#[cfg(feature = "sim-usb")]
use std::sync::Arc;
#[cfg(feature = "sim-usb")]
use ters_industry_core_crypto::random_bytes;
#[cfg(feature = "sim-usb")]
use ters_industry_hwkey_client::{HwKey, InstallIdentity};
#[cfg(feature = "sim-usb")]
use ters_industry_proto::{ApiRequest, ApiResponse, CertKind, CodePart, CodePolicy, ConsentGrant};
#[cfg(feature = "sim-usb")]
use ters_industry_transport::client_api::{call, login_as};
#[cfg(feature = "sim-usb")]
use ters_industry_transport::{
    Event, Outgoing, PeerIdentity, RelayClient, Role, establish_on_relay, run_session,
};
#[cfg(feature = "sim-usb")]
use tokio::sync::mpsc;

#[cfg(all(windows, feature = "sim-usb"))]
use ters_industry_sessione_nt::{TUBO_CHAT, crea_tubo_solo, sddl_ferma};

/// Elenco di revoca condiviso: i cloni vedono l'aggiornamento a programma aperto.
#[derive(Clone)]
pub struct LiveCrl(std::sync::Arc<std::sync::Mutex<RevocationList>>);

impl LiveCrl {
    /// Nuovo elenco condiviso.
    pub fn new(crl: RevocationList) -> Self {
        Self(std::sync::Arc::new(std::sync::Mutex::new(crl)))
    }

    /// Copia attuale, da usare per una verifica.
    pub fn snapshot(&self) -> RevocationList {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn peek(&self) -> Result<ters_industry_proto::RevocationBody, ters_industry_proto::ProtoError> {
        self.snapshot().peek()
    }

    fn replace(&self, crl: RevocationList) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = crl;
    }
}

/// Centralino e fiducia.
#[derive(Clone)]
pub struct Net {
    /// Indirizzo.
    pub server: String,
    /// Certificato del relay.
    pub cert_server: Vec<u8>,
    /// Radice.
    pub anchor: TrustAnchor,
    /// Radice successiva, durante il passaggio.
    pub next_anchor: Option<TrustAnchor>,
    /// Revoche.
    pub crl: LiveCrl,
}

impl Net {
    /// Ricarica l'elenco di revoca. Una copia più vecchia o non firmata si rifiuta.
    pub fn reload_crl(&self, path: &Path) -> Result<(), String> {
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

/// Configurazione letta da file `chiave = valore`.
pub struct ConfigRete {
    /// Rete.
    pub net: Net,
    /// Chiavetta della macchina.
    pub usb: PathBuf,
    /// File dell'elenco di revoca.
    pub revoche: PathBuf,
}

impl ConfigRete {
    /// Carica il file.
    pub fn load(path: &Path) -> Result<Self, String> {
        let testo = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        let mut map = std::collections::HashMap::new();
        for line in testo.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            map.insert(k.trim().to_string(), v.trim().to_string());
        }
        let get = |k: &str| {
            map.get(k)
                .cloned()
                .ok_or_else(|| format!("manca {k} nella configurazione"))
        };
        let base = path.parent().unwrap_or(Path::new("."));
        let risolvi = |p: String| {
            let pb = PathBuf::from(&p);
            if pb.is_absolute() { pb } else { base.join(pb) }
        };
        let cert = std::fs::read(risolvi(get("cert-server")?)).map_err(|e| e.to_string())?;
        let radice = risolvi(get("radice")?);
        let anchor = ters_industry_proto::radice_da_bytes(
            &std::fs::read(&radice).map_err(|e| e.to_string())?,
        )?;
        let next_path = radice
            .parent()
            .unwrap_or(Path::new("."))
            .join("radice-prossima.anchor");
        let next_anchor = if next_path.is_file() {
            Some(ters_industry_proto::radice_da_bytes(
                &std::fs::read(&next_path).map_err(|e| e.to_string())?,
            )?)
        } else {
            None
        };
        let revoche = risolvi(get("revoche")?);
        let crl = RevocationList::from_bytes(&std::fs::read(&revoche).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        Ok(Self {
            net: Net {
                server: get("server")?,
                cert_server: cert,
                anchor,
                next_anchor,
                crl: LiveCrl::new(crl),
            },
            usb: risolvi(get("usb")?),
            revoche,
        })
    }
}

#[cfg(feature = "sim-usb")]
impl Net {
    fn client(&self) -> Result<RelayClient, String> {
        RelayClient::connect_to(&self.server, &self.cert_server, None).map_err(|e| e.to_string())
    }
}

#[cfg(feature = "sim-usb")]
struct Macchina {
    key: ters_industry_hwkey_client::ChiaveMacchina,
    cert: Certificate,
    install: InstallIdentity,
    machine: String,
    master: bool,
}

/// Il certificato della macchina sta in ProgramData: Program Files non è
/// scrivibile dal servizio di rete.
#[cfg(feature = "sim-usb")]
fn machine_id_path() -> PathBuf {
    cartella_macchina().join("ters-industry-macchina.cert")
}

#[cfg(feature = "sim-usb")]
fn cartella_macchina() -> PathBuf {
    if let Some(base) = std::env::var_os("ProgramData") {
        return ters_industry_sessione_nt::dati_rete(Path::new(&base));
    }
    std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|d| d.join("TERS Industry")))
        .unwrap_or_else(|| PathBuf::from("TERS Industry"))
}

#[cfg(feature = "sim-usb")]
fn apri_macchina(usb: &Path, net: &Net) -> Result<Macchina, String> {
    let key =
        ters_industry_hwkey_client::ChiaveMacchina::apri(Some(usb)).map_err(|e| e.to_string())?;
    ters_industry_proto::chiave_di_prova_ammessa(key.is_simulated())?;
    let master_path = key.master_cert_path();
    let (cert, kind) = if master_path.is_file() {
        (
            Certificate::from_bytes(
                &std::fs::read(&master_path).map_err(|_| "certificato master assente")?,
            )
            .map_err(|e| e.to_string())?,
            CertKind::Master,
        )
    } else {
        (
            Certificate::from_bytes(
                &std::fs::read(key.cert_path()).map_err(|_| "certificato macchina assente")?,
            )
            .map_err(|e| e.to_string())?,
            CertKind::Machine,
        )
    };
    let body = cert
        .verify_con_prossima(
            &net.anchor,
            net.next_anchor.as_ref(),
            kind,
            &net.crl.snapshot(),
            server_now(0),
        )
        .map_err(|e| e.to_string())?;
    let machine = if kind == CertKind::Machine {
        let path = machine_id_path();
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        std::fs::write(&path, cert.to_bytes().map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        body.subject
    } else {
        let local = Certificate::from_bytes(
            &std::fs::read(machine_id_path())
                .map_err(|_| "questo PC non conosce ancora la macchina")?,
        )
        .map_err(|e| e.to_string())?;
        let local_body = local
            .verify(
                &net.anchor,
                CertKind::Machine,
                &net.crl.snapshot(),
                server_now(0),
            )
            .map_err(|e| e.to_string())?;
        if local_body.organization != body.organization {
            return Err("chiave master di un altro cliente".into());
        }
        local_body.subject
    };
    let install = InstallIdentity::di_questo_pc(usb).map_err(|e| e.to_string())?;
    Ok(Macchina {
        key,
        cert,
        install,
        machine,
        master: kind == CertKind::Master,
    })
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

#[cfg(feature = "sim-usb")]
fn firma(m: &Macchina, claim: &ConnectClaim) -> Result<(Vec<u8>, Vec<u8>), String> {
    use ters_industry_hwkey_client::HardwareKey;
    let bytes = claim.encode();
    let hw = m.key.sign_approval(&bytes).map_err(|e| e.to_string())?;
    let inst = claim.sign(&m.install).map_err(|e| e.to_string())?;
    Ok((hw, inst))
}

#[cfg(feature = "sim-usb")]
async fn challenge(
    api: &mut ters_industry_transport::ApiClient,
    token: [u8; 16],
) -> Result<[u8; 32], String> {
    match call(api, &ApiRequest::ConnectChallenge { token }).await? {
        ApiResponse::ConnectChallenge { nonce, .. } => Ok(nonce),
        _ => Err("risposta del centralino inattesa".into()),
    }
}

#[cfg(feature = "sim-usb")]
fn nonces_processo() -> &'static std::sync::Mutex<NonceUsati> {
    static N: std::sync::OnceLock<std::sync::Mutex<NonceUsati>> = std::sync::OnceLock::new();
    N.get_or_init(|| std::sync::Mutex::new(NonceUsati::default()))
}

fn sessioni_viste() -> &'static std::sync::Mutex<std::collections::HashSet<[u8; 16]>> {
    static S: std::sync::OnceLock<std::sync::Mutex<std::collections::HashSet<[u8; 16]>>> =
        std::sync::OnceLock::new();
    S.get_or_init(|| std::sync::Mutex::new(std::collections::HashSet::new()))
}

/// Verifica il tecnico con il codice creato in locale, non con il solo pending.
pub fn verifica_tecnico(
    net: &Net,
    pending: &PendingConnectView,
    offset: i64,
    codice_locale: &str,
    nonce: &mut NonceUsati,
) -> Result<String, String> {
    if pending.first.0 != codice_locale {
        return Err("identità rifiutata".into());
    }
    {
        let viste = sessioni_viste().lock().unwrap_or_else(|e| e.into_inner());
        if viste.contains(&pending.session_id) {
            return Err("identità rifiutata".into());
        }
    }
    let cert = Certificate::from_bytes(&pending.cert).map_err(|e| e.to_string())?;
    let second = SecretCode(pending.second.0.clone());
    let fields = vec![
        codice_locale.to_string(),
        second.0.clone(),
        hex(&sha256(&pending.cert)),
        hex(&pending.ephemeral),
        pending.requested.claim_field(),
    ];
    let claim = claim(
        "ConnectRequest",
        ConnectRole::Technician,
        &pending.key_serial,
        &pending.install_id,
        &hex(&pending.session_id),
        pending.nonce,
        fields,
    );
    let req = RichiestaTecnico {
        cert,
        nome_dal_server: Some(pending.technician.clone()),
        claim,
        firma: pending.hw_sig.clone(),
    };
    let attesi = AttesiTecnico {
        message: "ConnectRequest".into(),
        version: 1,
        role: ConnectRole::Technician,
        key_serial: pending.key_serial.clone(),
        install_id: pending.install_id.clone(),
        session: hex(&pending.session_id),
        codice: codice_locale.to_string(),
        nonce: pending.nonce,
    };
    let nome = nome_da_certificato(
        &req,
        &net.anchor,
        net.next_anchor.as_ref(),
        &net.crl.snapshot(),
        server_now(offset),
        &attesi,
        nonce,
    )
    .map_err(|e| e.to_string())?;
    sessioni_viste()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(pending.session_id);
    Ok(nome)
}

/// Testo mostrato in Consenti: chi entra e per quale azienda.
#[cfg(feature = "sim-usb")]
fn nome_e_azienda(nome: &str, azienda: &str) -> String {
    let azienda = azienda.trim();
    if azienda.is_empty() {
        nome.to_string()
    } else {
        format!("{nome} · {azienda}")
    }
}

/// Attende il tecnico, verifica, consente e apre il canale. Schermo e comandi restano spenti.
#[cfg(feature = "sim-usb")]
pub async fn attendi_e_collega(
    cfg: &ConfigRete,
    stop: &AtomicBool,
    on_code: &(dyn Fn(&str) + Sync),
    attendi_consenso: &(dyn Fn(&str) -> bool + Sync),
) -> Result<(), String> {
    if schermo_durante_verifica() {
        return Err("schermo acceso durante la verifica".into());
    }
    let macchina = apri_macchina(&cfg.usb, &cfg.net)?;
    let client = cfg.net.client()?;
    let mut api = client
        .api()
        .await
        .map_err(|e| format!("centralino irraggiungibile ({e})"))?;
    let machine = macchina.master.then_some(macchina.machine.as_str());
    let (token, _, offset) = login_as(
        &mut api,
        &macchina.cert,
        &macchina.key,
        machine,
        server_now(0),
    )
    .await?;
    #[cfg(windows)]
    avvia_ponte_chat(stop);
    if !ters_industry_transport::client_api::pc_approvato(
        &mut api,
        token,
        ConnectRole::Customer,
        macchina.key.serial(),
        &macchina.install.id,
        &macchina.install,
    )
    .await?
    {
        return Err(format!(
            "questo PC aspetta l'approvazione dell'IT, codice {}",
            ters_industry_proto::connect::codice_pc(
                &ters_industry_core_crypto::Signer::public_key(&macchina.install).to_sec1()
            )
        ));
    }
    let first = registra(&mut api, token, &macchina).await?;
    on_code(first.as_normalized());
    pubblica_codice(first.as_normalized());
    let pending = loop {
        if stop.load(Ordering::Relaxed) || !macchina.key.is_present() {
            return Err("chiave tolta o stop".into());
        }
        let _ = cfg.net.reload_crl(&cfg.revoche);
        match call(&mut api, &ApiRequest::PendingConnect { token }).await? {
            ApiResponse::PendingConnect(Some(view)) => break view,
            ApiResponse::PendingConnect(None) => {
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
            _ => return Err("risposta del centralino inattesa".into()),
        }
    };
    let nome = {
        let mut nonce = nonces_processo().lock().unwrap_or_else(|e| e.into_inner());
        verifica_tecnico(
            &cfg.net,
            &pending,
            offset,
            first.as_normalized(),
            &mut nonce,
        )?
    };
    // Nome e azienda vengono dal certificato già verificato, non dal centralino.
    let corpo = Certificate::from_bytes(&pending.cert)
        .map_err(|e| e.to_string())?
        .verify_con_prossima(
            &cfg.net.anchor,
            cfg.net.next_anchor.as_ref(),
            CertKind::Technician,
            &cfg.net.crl.snapshot(),
            server_now(offset),
        )
        .map_err(|e| e.to_string())?;
    let azienda = if corpo.company.trim().is_empty() {
        corpo.organization
    } else {
        corpo.company
    };
    pubblica_nome(&nome);
    ricorda_ripresa(
        &hex(&pending.session_id),
        &pending.key_serial,
        macchina.key.serial(),
    );
    let ripresa = ripresa_ammessa(&pending.key_serial, macchina.key.serial());
    if !ripresa && !attendi_consenso(&nome_e_azienda(&nome, &azienda)) {
        consenso(&mut api, token, &macchina, &pending, false).await?;
        return Err("consenso rifiutato".into());
    }
    // Anche in ripresa il centralino riceve la risposta firmata, dopo il biglietto
    // e senza una nuova finestra Consenti.
    consenso(&mut api, token, &macchina, &pending, true).await?;
    let io = client
        .open(pending.session_id, Role::Machine.code(), token)
        .await
        .map_err(|e| e.to_string())?;
    let crl_now = cfg.net.crl.snapshot();
    let me = PeerIdentity {
        anchor: &cfg.net.anchor,
        next_anchor: cfg.net.next_anchor.as_ref(),
        crl: &crl_now,
        my_cert: &macchina.cert,
        signer: &macchina.key,
        expect_subject: &nome,
        expect_org: None,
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
    tieni_chat(channel, stop, &cfg.usb).await
}

#[cfg(feature = "sim-usb")]
async fn registra(
    api: &mut ters_industry_transport::ApiClient,
    token: [u8; 16],
    macchina: &Macchina,
) -> Result<CodePart, String> {
    use ters_industry_hwkey_client::HwKey;
    let policy = CodePolicy::default();
    for _ in 0..8 {
        let first = CodePart::generate(policy).map_err(|e| e.to_string())?;
        let nonce = challenge(api, token).await?;
        let claim = claim(
            "RegisterCode",
            ConnectRole::Customer,
            macchina.key.serial(),
            &macchina.install.id,
            "",
            nonce,
            vec![first.as_normalized().into(), String::new()],
        );
        let (hw, inst) = firma(macchina, &claim)?;
        match call(
            api,
            &ApiRequest::RegisterCode {
                token,
                code: SecretCode(first.as_normalized().into()),
                install_id: macchina.install.id.clone(),
                nonce,
                hw_sig: hw,
                install_sig: inst,
            },
        )
        .await
        {
            Ok(ApiResponse::CodeRegistered { .. }) => return Ok(first),
            Ok(_) => return Err("risposta del centralino inattesa".into()),
            Err(e) if e.contains("already registered") => continue,
            Err(e) => return Err(e),
        }
    }
    Err("codice non registrato".into())
}

#[cfg(feature = "sim-usb")]
async fn consenso(
    api: &mut ters_industry_transport::ApiClient,
    token: [u8; 16],
    macchina: &Macchina,
    pending: &PendingConnectView,
    accept: bool,
) -> Result<(), String> {
    use ters_industry_hwkey_client::HwKey;
    let nonce = challenge(api, token).await?;
    let cert = macchina.cert.to_bytes().map_err(|e| e.to_string())?;
    let mut ephemeral = [0u8; 32];
    random_bytes(&mut ephemeral).map_err(|e| e.to_string())?;
    let grant = ConsentGrant::COMPLETE;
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
        macchina.key.serial(),
        &macchina.install.id,
        &hex(&pending.session_id),
        nonce,
        fields,
    );
    let (hw, inst) = firma(macchina, &claim)?;
    call(
        api,
        &ApiRequest::ConsentResponse {
            token,
            session_id: pending.session_id,
            accept,
            grant,
            cert,
            ephemeral,
            install_id: macchina.install.id.clone(),
            nonce,
            hw_sig: hw,
            install_sig: inst,
        },
    )
    .await?;
    Ok(())
}

#[cfg(feature = "sim-usb")]
async fn tieni_chat(
    channel: ters_industry_transport::SecureChannel<ters_industry_transport::RelayStream>,
    stop: &AtomicBool,
    usb: &Path,
) -> Result<(), String> {
    let (tx, mut rx) = mpsc::channel::<Outgoing>(32);
    let (ev_tx, mut ev_rx) = mpsc::channel::<Event>(32);
    let stop_chat = Arc::new(AtomicBool::new(false));
    #[cfg(windows)]
    {
        let mut g = CHAT_IN.lock().unwrap_or_else(|e| e.into_inner());
        *g = Some(tx.clone());
    }
    #[cfg(not(windows))]
    {
        let _ = &tx;
    }
    let usb_p = usb.to_path_buf();
    #[cfg(windows)]
    collega_aiuto(tx.clone());
    let sessione = run_session(
        channel,
        Some(Box::new(move || {
            usb_p
                .join(ters_industry_hwkey_client::sim_dir_name())
                .join("key.cbor")
                .is_file()
        })),
        &mut rx,
        ev_tx,
        ters_industry_transport::Flow::new(),
    );
    tokio::pin!(sessione);
    loop {
        tokio::select! {
            motivo = &mut sessione => {
                stop_chat.store(true, Ordering::SeqCst);
                drop(tx);
                return Err(format!("canale chiuso: {motivo:?}"));
            }
            ev = ev_rx.recv() => {
                match ev {
                    Some(Event::Chat(b)) => {
                        if chat_verso_cliente(&b).is_ok() {
                            #[cfg(windows)]
                            scrivi_chat(&b);
                        }
                    }
                    Some(Event::Input(b)) => {
                        #[cfg(windows)]
                        {
                            let _ = inoltra_comando(&b);
                        }
                        #[cfg(not(windows))]
                        {
                            let _ = b;
                        }
                    }
                    Some(Event::Ctrl(b)) => {
                        if ters_industry_screen::ScreenCtrl::from_bytes(&b)
                            == Some(ters_industry_screen::ScreenCtrl::Riavvio)
                        {
                            // Il servizio risponde con calma: su un filo a parte,
                            // così schermo, chat e stop non si fermano.
                            let tx = tx.clone();
                            tokio::task::spawn_blocking(move || {
                                let risposta = chiedi_riavvio_ora();
                                let _ = tx.blocking_send(Outgoing::Ctrl(risposta.to_bytes()));
                            });
                        } else if ters_industry_screen::ScreenCtrl::from_bytes(&b)
                            == Some(ters_industry_screen::ScreenCtrl::Sas)
                        {
                            let tx = tx.clone();
                            tokio::task::spawn_blocking(move || {
                                let risposta = chiedi_sas_ora();
                                let _ = tx.blocking_send(Outgoing::Ctrl(risposta.to_bytes()));
                            });
                        }
                    }
                    Some(Event::Screen(_)) => {}
                    Some(_) => {}
                    None => {
                        stop_chat.store(true, Ordering::SeqCst);
                        return Ok(());
                    }
                }
            }
            _ = tokio::time::sleep(Duration::from_millis(200)) => {
                let presente = usb
                    .join(ters_industry_hwkey_client::sim_dir_name())
                    .join("key.cbor")
                    .is_file();
                if stop.load(Ordering::Relaxed) || !presente {
                    stop_chat.store(true, Ordering::SeqCst);
                    return Err("stop o chiave tolta".into());
                }
            }
        }
    }
}

/// Messaggi del tecnico tenuti se la finestra del cliente non legge. Oltre si
/// scartano: il tecnico non può riempire la memoria del PC.
#[cfg(all(windows, feature = "sim-usb"))]
const CHAT_IN_ATTESA: usize = 256;
/// Comandi tenuti se l'aiuto non legge.
#[cfg(all(windows, feature = "sim-usb"))]
const COMANDI_IN_ATTESA: usize = 1024;
#[cfg(all(windows, feature = "sim-usb"))]
static CHAT_OUT: std::sync::Mutex<Option<std::sync::mpsc::SyncSender<Vec<u8>>>> =
    std::sync::Mutex::new(None);
#[cfg(all(windows, feature = "sim-usb"))]
static CODICE: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
#[cfg(all(windows, feature = "sim-usb"))]
static NOME: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
#[cfg(all(windows, feature = "sim-usb"))]
static PONTE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
#[cfg(all(windows, feature = "sim-usb"))]
static CHAT_IN: std::sync::Mutex<Option<mpsc::Sender<Outgoing>>> = std::sync::Mutex::new(None);
#[cfg(all(windows, feature = "sim-usb"))]
static AIUTO_CMD: std::sync::Mutex<Option<std::sync::mpsc::SyncSender<Vec<u8>>>> =
    std::sync::Mutex::new(None);

/// Codice creato dalla rete, da mostrare al cliente sul tubo chat.
pub fn pubblica_codice(code: &str) {
    #[cfg(all(windows, feature = "sim-usb"))]
    {
        let mut g = CODICE.lock().unwrap_or_else(|e| e.into_inner());
        *g = Some(code.to_string());
    }
    #[cfg(not(all(windows, feature = "sim-usb")))]
    {
        let _ = code;
    }
}

/// Toglie codice e nome a fine assistenza.
pub fn cancella_pubblicazioni() {
    #[cfg(all(windows, feature = "sim-usb"))]
    {
        *CODICE.lock().unwrap_or_else(|e| e.into_inner()) = None;
        *NOME.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

/// Nome verificato del tecnico, sul tubo chat come tipo a parte.
pub fn pubblica_nome(nome: &str) {
    #[cfg(all(windows, feature = "sim-usb"))]
    {
        let mut g = NOME.lock().unwrap_or_else(|e| e.into_inner());
        *g = Some(nome.to_string());
    }
    #[cfg(not(all(windows, feature = "sim-usb")))]
    {
        let _ = nome;
    }
}

#[cfg(all(windows, feature = "sim-usb"))]
fn avvia_ponte_chat(stop: &AtomicBool) {
    if PONTE.swap(true, Ordering::SeqCst) {
        return;
    }
    let (chat_out_tx, chat_out_rx) = std::sync::mpsc::sync_channel::<Vec<u8>>(CHAT_IN_ATTESA);
    {
        let mut g = CHAT_OUT.lock().unwrap_or_else(|e| e.into_inner());
        *g = Some(chat_out_tx);
    }
    let stop_c = Arc::new(AtomicBool::new(false));
    let _ = stop;
    std::thread::spawn(move || ponte_chat(chat_out_rx, stop_c));
}

#[cfg(all(windows, feature = "sim-usb"))]
fn ponte_chat(rx_out: std::sync::mpsc::Receiver<Vec<u8>>, stop: Arc<AtomicBool>) {
    while !stop.load(Ordering::SeqCst) {
        let sddl = sddl_ferma().unwrap_or_else(|_| "D:(A;;GA;;;AU)".into());
        let Ok(tubo) = crea_tubo_solo(&sddl, TUBO_CHAT) else {
            std::thread::sleep(Duration::from_millis(200));
            continue;
        };
        if tubo.accetta().is_err() {
            continue;
        }
        // Codice e chat solo a chi è davanti al PC, non a un altro utente collegato.
        if tubo.identita_cliente().ok() != Some(ters_industry_sessione_nt::Identita::Cliente)
            || !tubo.cliente_alla_console()
        {
            tubo.disconnetti();
            continue;
        }
        let mut codice_inviato = false;
        let mut nome_inviato = false;
        let mut assembla = ters_industry_sessione_nt::AssemblaTubo::default();
        'cliente: loop {
            if stop.load(Ordering::SeqCst) {
                break;
            }
            if !codice_inviato
                && let Some(code) = CODICE.lock().unwrap_or_else(|e| e.into_inner()).clone()
                && scrivi_tipo(
                    &tubo,
                    ters_industry_sessione_nt::MSG_CODICE,
                    code.as_bytes(),
                )
            {
                codice_inviato = true;
            }
            if !nome_inviato
                && let Some(nome) = NOME.lock().unwrap_or_else(|e| e.into_inner()).clone()
                && scrivi_tipo(&tubo, ters_industry_sessione_nt::MSG_NOME, nome.as_bytes())
            {
                nome_inviato = true;
            }
            while let Ok(bytes) = rx_out.try_recv() {
                if chat_verso_cliente(&bytes).is_ok() {
                    let _ = scrivi_tipo(&tubo, ters_industry_sessione_nt::MSG_CHAT, &bytes);
                }
            }
            match tubo.disponibili() {
                Ok(0) => std::thread::sleep(Duration::from_millis(20)),
                Ok(_) => {
                    let mut buf = [0u8; 4096];
                    match tubo.leggi(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            assembla.push(&buf[..n]);
                            loop {
                                match assembla.prossimo() {
                                    Ok(Some((tipo, payload)))
                                        if tipo == ters_industry_sessione_nt::MSG_CHAT
                                            && chat_verso_cliente(&payload).is_ok() =>
                                    {
                                        if let Some(tx) = CHAT_IN
                                            .lock()
                                            .unwrap_or_else(|e| e.into_inner())
                                            .as_ref()
                                        {
                                            let _ = tx.blocking_send(Outgoing::Chat(payload));
                                        }
                                    }
                                    Ok(Some(_)) => {}
                                    Ok(None) => break,
                                    Err(_) => break 'cliente,
                                }
                            }
                        }
                    }
                }
                Err(_) => break,
            }
        }
        tubo.disconnetti();
    }
}

#[cfg(all(windows, feature = "sim-usb"))]
fn scrivi_tipo(tubo: &ters_industry_sessione_nt::Tubo, tipo: u8, payload: &[u8]) -> bool {
    match ters_industry_sessione_nt::incornicia_tubo(tipo, payload) {
        Ok(frame) => tubo.scrivi(&frame).is_ok(),
        Err(_) => false,
    }
}

#[cfg(all(windows, feature = "sim-usb"))]
fn scrivi_chat(bytes: &[u8]) {
    let g = CHAT_OUT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(tx) = g.as_ref() {
        let _ = tx.try_send(bytes.to_vec());
    }
}

#[cfg(all(windows, feature = "sim-usb"))]
fn collega_aiuto(tx: mpsc::Sender<Outgoing>) {
    std::thread::spawn(move || {
        loop {
            let tubo = ters_industry_sessione_nt::connetti_tubo(
                ters_industry_sessione_nt::TUBO_AIUTO_WINLOGON,
            )
            .or_else(|_| {
                ters_industry_sessione_nt::connetti_tubo(ters_industry_sessione_nt::TUBO_AIUTO)
            });
            match tubo {
                Ok(tubo) => {
                    let (cmd_tx, cmd_rx) =
                        std::sync::mpsc::sync_channel::<Vec<u8>>(COMANDI_IN_ATTESA);
                    {
                        let mut g = AIUTO_CMD.lock().unwrap_or_else(|e| e.into_inner());
                        *g = Some(cmd_tx);
                    }
                    ciclo_aiuto(tubo, tx.clone(), cmd_rx);
                    let mut g = AIUTO_CMD.lock().unwrap_or_else(|e| e.into_inner());
                    *g = None;
                }
                Err(_) => std::thread::sleep(Duration::from_millis(200)),
            }
        }
    });
}

#[cfg(all(windows, feature = "sim-usb"))]
fn ciclo_aiuto(
    tubo: ters_industry_sessione_nt::Tubo,
    tx: mpsc::Sender<Outgoing>,
    cmd_rx: std::sync::mpsc::Receiver<Vec<u8>>,
) {
    let mut asm = ters_industry_sessione_nt::AssemblaTubo::aiuto();
    loop {
        loop {
            match cmd_rx.try_recv() {
                Ok(frame) if tubo.scrivi(&frame).is_err() => return,
                Ok(_) => {}
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => return,
            }
        }
        match tubo.disponibili() {
            Ok(n) if n > 0 => {
                let mut buf = vec![0u8; 16 * 1024];
                let Ok(k) = tubo.leggi(&mut buf) else {
                    return;
                };
                if k == 0 {
                    return;
                }
                asm.push(&buf[..k]);
                loop {
                    match asm.prossimo() {
                        Ok(Some((tipo, payload)))
                            if tipo == ters_industry_sessione_nt::MSG_SCHERMO =>
                        {
                            if tx.blocking_send(Outgoing::Screen(payload)).is_err() {
                                return;
                            }
                        }
                        Ok(Some(_)) => {}
                        Ok(None) => break,
                        Err(_) => return,
                    }
                }
            }
            Ok(_) => std::thread::sleep(Duration::from_millis(20)),
            Err(_) => return,
        }
    }
}

#[cfg(all(windows, feature = "sim-usb"))]
fn inoltra_comando(payload: &[u8]) -> Result<(), ()> {
    if ters_industry_aiuto::comando_da_tubo(ters_industry_sessione_nt::MSG_COMANDO, payload)
        .is_err()
    {
        return Err(());
    }
    let frame = ters_industry_sessione_nt::incornicia_aiuto(
        ters_industry_sessione_nt::MSG_COMANDO,
        payload,
    )
    .map_err(|_| ())?;
    let mut g = AIUTO_CMD.lock().unwrap_or_else(|e| e.into_inner());
    let Some(tx) = g.as_ref() else {
        return Err(());
    };
    if tx.try_send(frame).is_err() {
        // Perdere un rilascio lascerebbe un tasto premuto: si chiude il
        // collegamento con l'aiuto, che rilascia tutto, e se ne apre un altro.
        *g = None;
        return Err(());
    }
    Ok(())
}

#[cfg(feature = "sim-usb")]
fn ripresa_stato() -> &'static std::sync::Mutex<Option<(String, String, String)>> {
    static S: std::sync::OnceLock<std::sync::Mutex<Option<(String, String, String)>>> =
        std::sync::OnceLock::new();
    S.get_or_init(|| std::sync::Mutex::new(None))
}

#[cfg(feature = "sim-usb")]
fn ricorda_ripresa(sessione: &str, tecnico: &str, macchina: &str) {
    let mut g = ripresa_stato().lock().unwrap_or_else(|e| e.into_inner());
    *g = Some((sessione.into(), tecnico.into(), macchina.into()));
}

#[cfg(feature = "sim-usb")]
fn ripresa_ammessa(tecnico: &str, macchina: &str) -> bool {
    #[cfg(windows)]
    {
        matches!(
            ters_industry_sessione_nt::chiedi_ripresa(tecnico, macchina),
            Ok("ok")
        )
    }
    #[cfg(not(windows))]
    {
        let _ = (tecnico, macchina);
        false
    }
}

#[cfg(feature = "sim-usb")]
fn chiedi_sas_ora() -> ters_industry_screen::ScreenCtrl {
    #[cfg(windows)]
    {
        match ters_industry_sessione_nt::chiedi_sas() {
            Ok("ok") => ters_industry_screen::ScreenCtrl::SasOk,
            Ok("vietato") => ters_industry_screen::ScreenCtrl::SasVietato,
            _ => ters_industry_screen::ScreenCtrl::SasNegato,
        }
    }
    #[cfg(not(windows))]
    {
        ters_industry_screen::ScreenCtrl::SasNegato
    }
}

#[cfg(feature = "sim-usb")]
fn chiedi_riavvio_ora() -> ters_industry_screen::ScreenCtrl {
    let g = ripresa_stato().lock().unwrap_or_else(|e| e.into_inner());
    let Some((sessione, tecnico, macchina)) = g.as_ref() else {
        return ters_industry_screen::ScreenCtrl::RiavvioNegato;
    };
    #[cfg(windows)]
    {
        match ters_industry_sessione_nt::chiedi_riavvio(sessione, tecnico, macchina) {
            Ok("ok") => ters_industry_screen::ScreenCtrl::RiavvioOk,
            _ => ters_industry_screen::ScreenCtrl::RiavvioNegato,
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (sessione, tecnico, macchina);
        ters_industry_screen::ScreenCtrl::RiavvioNegato
    }
}

/// Senza simulazione la rete resta inerte: niente chiave di produzione ancora.
#[cfg(not(feature = "sim-usb"))]
pub async fn attendi_e_collega(
    _cfg: &ConfigRete,
    stop: &AtomicBool,
    _on_code: &(dyn Fn(&str) + Sync),
    _attendi_consenso: &(dyn Fn(&str) -> bool + Sync),
) -> Result<(), String> {
    let aperta = ters_industry_hwkey_client::ChiaveMacchina::apri(None);
    while !stop.load(Ordering::Relaxed) {
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    match aperta {
        Ok(_) => Err("chiave di produzione non collegata in questo blocco".into()),
        Err(e) => Err(e.to_string()),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use ters_industry_core_crypto::{Signer, SoftKey};
    use ters_industry_proto::{Env, TrustAnchor};

    #[test]
    fn elenco_bloccati_si_aggiorna_e_il_vecchio_si_rifiuta() {
        let dir = tempfile::tempdir().unwrap();
        let ca = SoftKey::generate().unwrap();
        let now = server_now(0);
        let first = RevocationList::issue(Env::Dev, vec![], now - 60, now + 3600, &ca).unwrap();
        let newer =
            RevocationList::issue(Env::Dev, vec![[5; 16]], now - 10, now + 3600, &ca).unwrap();
        let older = RevocationList::issue(Env::Dev, vec![], now - 120, now + 3600, &ca).unwrap();
        let path = dir.path().join("revoche.crl");
        let net = Net {
            server: "127.0.0.1:1".into(),
            cert_server: vec![],
            anchor: TrustAnchor::new(Env::Dev, &ca.public_key()),
            next_anchor: None,
            crl: LiveCrl::new(first),
        };
        std::fs::write(&path, newer.to_bytes().unwrap()).unwrap();
        net.reload_crl(&path).unwrap();
        assert_eq!(net.crl.snapshot().peek().unwrap().revoked, vec![[5; 16]]);
        let clone = net.clone();
        std::fs::write(&path, older.to_bytes().unwrap()).unwrap();
        assert!(net.reload_crl(&path).is_err());
        assert_eq!(clone.crl.snapshot().peek().unwrap().revoked, vec![[5; 16]]);
        std::fs::write(&path, b"not a signed list").unwrap();
        assert!(net.reload_crl(&path).is_err());
        assert_eq!(net.crl.snapshot().peek().unwrap().revoked, vec![[5; 16]]);
    }

    #[cfg(feature = "sim-usb")]
    #[test]
    fn certificato_macchina_sta_in_programdata() {
        let path = machine_id_path();
        assert_eq!(
            path.file_name().and_then(|n| n.to_str()),
            Some("ters-industry-macchina.cert")
        );
        let testo = path.to_string_lossy().to_ascii_lowercase();
        assert!(
            !testo.contains("program files"),
            "Program Files non è scrivibile dal servizio: {testo}"
        );
        if std::env::var_os("ProgramData").is_some() {
            assert!(
                testo.contains("ters industry"),
                "manca la cartella di sistema: {testo}"
            );
        }
    }
}
