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

use crate::ponte::{Ponte, Richiesta};
use crate::schermo::Schermo;
#[cfg(feature = "sim-usb")]
use crate::schermo_durante_verifica;
#[cfg(feature = "sim-usb")]
use crate::sessione::{Contesto, assistenza};
#[cfg(feature = "sim-usb")]
use std::sync::Arc;
#[cfg(feature = "sim-usb")]
use ters_industry_core_crypto::random_bytes;
#[cfg(feature = "sim-usb")]
use ters_industry_hwkey_client::{HwKey, InstallIdentity};
#[cfg(feature = "sim-usb")]
use ters_industry_proto::{ApiRequest, ApiResponse, CertKind, CodePart, CodePolicy, ConsentGrant};
#[cfg(feature = "sim-usb")]
use ters_industry_transport::RelayClient;
#[cfg(feature = "sim-usb")]
use ters_industry_transport::client_api::{call, login_as};
use tokio::sync::mpsc;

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
    /// Proxy dell'azienda, se c'è.
    pub proxy: Option<String>,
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
                proxy: map.get("proxy").filter(|p| !p.is_empty()).cloned(),
                anchor,
                next_anchor,
                crl: LiveCrl::new(crl),
            },
            usb: match map.get("usb").map(String::as_str) {
                // La lettera della chiavetta cambia da presa a presa: la si cerca.
                None | Some("" | "auto") => ters_industry_sessione_nt::trova_chiavetta_macchina()
                    .ok_or("chiavetta della macchina non trovata")?,
                Some(p) => risolvi(p.to_string()),
            },
            revoche,
        })
    }
}

#[cfg(feature = "sim-usb")]
impl Net {
    fn client(&self) -> Result<RelayClient, String> {
        RelayClient::connect_to(&self.server, &self.cert_server, self.proxy.as_deref())
            .map_err(|e| e.to_string())
    }
}

#[cfg(feature = "sim-usb")]
pub(crate) struct Macchina {
    pub(crate) key: ters_industry_hwkey_client::ChiaveMacchina,
    pub(crate) cert: Certificate,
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
    let install = InstallIdentity::in_cartella(usb, &cartella_macchina())
        .map_err(|e| format!("identità di questo PC: {e}"))?;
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

/// Verifica il tecnico e ne dà nome e azienda, presi dal certificato già
/// verificato e non dal centralino.
#[cfg(feature = "sim-usb")]
pub(crate) fn verifica_e_nome(
    net: &Net,
    pending: &PendingConnectView,
    offset: i64,
    codice: &str,
) -> Result<(String, String), String> {
    let nome = {
        let mut nonce = nonces_processo().lock().unwrap_or_else(|e| e.into_inner());
        verifica_tecnico(net, pending, offset, codice, &mut nonce)?
    };
    let corpo = Certificate::from_bytes(&pending.cert)
        .map_err(|e| e.to_string())?
        .verify_con_prossima(
            &net.anchor,
            net.next_anchor.as_ref(),
            CertKind::Technician,
            &net.crl.snapshot(),
            server_now(offset),
        )
        .map_err(|e| e.to_string())?;
    let azienda = if corpo.company.trim().is_empty() {
        corpo.organization
    } else {
        corpo.company
    };
    Ok((nome, azienda))
}

/// Il consenso dato, mai più di quanto il tecnico ha chiesto. `None`: rifiutato.
#[cfg(feature = "sim-usb")]
fn concesso(
    risposta: ters_industry_sessione_nt::Risposta,
    chiesto: ters_industry_proto::Profile,
) -> Option<ConsentGrant> {
    use ters_industry_sessione_nt::Risposta;
    match risposta {
        Risposta::No => None,
        Risposta::SoloVista => Some(ConsentGrant::VIEW_ONLY),
        Risposta::Completo if chiesto.control && chiesto.files => Some(ConsentGrant::COMPLETE),
        Risposta::Completo => Some(ConsentGrant {
            complete: false,
            mouse: chiesto.control,
            keyboard: chiesto.control,
            files: chiesto.files,
        }),
    }
}

/// Avviso per la finestra, seguito dal codice di questo PC. Uguale a quello
/// del programma del cliente, che lo traduce.
#[cfg(feature = "sim-usb")]
const PC_DA_APPROVARE: &str = "This PC is waiting for IT approval. PC code: ";
#[cfg(feature = "sim-usb")]
const SENZA_CENTRALINO: &str = "Server not reachable. Check the network or contact IT.";

/// Dove la rete parla con gli altri programmi del PC.
pub struct Collegamenti<'a> {
    /// Programma del cliente.
    pub ponte: Ponte,
    /// Richieste del programma del cliente.
    pub richieste: mpsc::UnboundedReceiver<Richiesta>,
    /// Aiuto: schermo e comandi.
    pub schermo: Schermo,
    /// Finestra Consenti: nome da mostrare, e se il tecnico chiede solo di vedere.
    pub consenti: &'a (dyn Fn(&str, bool) -> ters_industry_sessione_nt::Risposta + Sync),
}

/// Attende un tecnico, lo verifica, chiede il consenso e segue l'assistenza
/// fino alla fine. Senza centralino riprova da sola. `Ok`: assistenza finita.
#[cfg(feature = "sim-usb")]
pub async fn attendi_e_collega(
    cfg: &ConfigRete,
    stop: &AtomicBool,
    mut coll: Collegamenti<'_>,
) -> Result<(), String> {
    let in_corso = AtomicBool::new(false);
    // Uno stop non aspetta un server che non risponde. Con un'assistenza aperta
    // si lascia il tempo di salutare i tecnici.
    let fermato = async {
        while !stop.load(Ordering::Relaxed) {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let saluto = if in_corso.load(Ordering::Relaxed) {
            8
        } else {
            2
        };
        tokio::time::sleep(Duration::from_secs(saluto)).await;
    };
    let r = tokio::select! {
        r = attendi(cfg, stop, &mut coll, &in_corso) => r,
        () = fermato => Err("stopped".into()),
    };
    coll.schermo.finisci();
    match &r {
        Ok(m) => coll.ponte.fine(&m.to_string()),
        Err(e) => coll.ponte.fine(e),
    }
    r.map(|_| ())
}

#[cfg(feature = "sim-usb")]
async fn attendi(
    cfg: &ConfigRete,
    stop: &AtomicBool,
    coll: &mut Collegamenti<'_>,
    in_corso: &AtomicBool,
) -> Result<ters_industry_transport::CloseReason, String> {
    if schermo_durante_verifica() {
        return Err("schermo acceso durante la verifica".into());
    }
    let macchina = Arc::new(apri_macchina(&cfg.usb, &cfg.net)?);
    let fermo = || {
        if stop.load(Ordering::Relaxed) {
            Err("stopped".to_string())
        } else if !macchina.key.is_present() {
            Err("customer key removed".to_string())
        } else {
            Ok(())
        }
    };
    let ponte = coll.ponte.clone();
    'centralino: loop {
        fermo()?;
        let entrati = async {
            let client = cfg.net.client()?;
            let mut api = client.api().await.map_err(|e| e.to_string())?;
            let machine = macchina.master.then_some(macchina.machine.as_str());
            let (token, _, offset) = login_as(
                &mut api,
                &macchina.cert,
                &macchina.key,
                machine,
                server_now(0),
            )
            .await?;
            Ok::<_, String>((client, api, token, offset))
        }
        .await;
        let Ok((client, mut api, token, offset)) = entrati else {
            ponte.avviso(SENZA_CENTRALINO);
            tokio::time::sleep(RIPROVA).await;
            continue;
        };
        loop {
            fermo()?;
            match ters_industry_transport::client_api::pc_approvato(
                &mut api,
                token,
                ConnectRole::Customer,
                macchina.key.serial(),
                &macchina.install.id,
                &macchina.install,
            )
            .await
            {
                Ok(true) => break,
                Ok(false) => {
                    let codice = ters_industry_proto::connect::codice_pc(
                        &ters_industry_core_crypto::Signer::public_key(&macchina.install).to_sec1(),
                    );
                    ponte.avviso(&format!("{PC_DA_APPROVARE}{codice}"));
                    tokio::time::sleep(RIPROVA).await;
                }
                Err(e) => {
                    ponte.avviso(&e);
                    tokio::time::sleep(RIPROVA).await;
                    continue 'centralino;
                }
            }
        }
        ponte.in_linea();
        loop {
            // Un codice, una richiesta. Rifiuto, scadenza e «codice nuovo» lo cambiano.
            let codice = match registra(&mut api, token, &macchina).await {
                Ok(c) => c,
                Err(e) if e.contains("not authorized") => return Err(e),
                Err(e) => {
                    ponte.avviso(&e);
                    tokio::time::sleep(RIPROVA).await;
                    continue 'centralino;
                }
            };
            let vita = ters_industry_proto::connect::CODE_TTL_SECS;
            let nato = std::time::Instant::now();
            ponte.codice(&codice.grouped(), vita);
            let pending = loop {
                if let Err(e) = fermo() {
                    let _ = revoca(&mut api, token, &macchina, &codice).await;
                    return Err(e);
                }
                let _ = cfg.net.reload_crl(&cfg.revoche);
                let mut cambia = nato.elapsed().as_secs() >= vita;
                while let Ok(r) = coll.richieste.try_recv() {
                    match r {
                        Richiesta::NuovoCodice => cambia = true,
                        Richiesta::Basta => {
                            let _ = revoca(&mut api, token, &macchina, &codice).await;
                            return Err("stopped".into());
                        }
                        _ => {}
                    }
                }
                if cambia {
                    let _ = revoca(&mut api, token, &macchina, &codice).await;
                    break None;
                }
                match call(&mut api, &ApiRequest::PendingConnect { token }).await {
                    Ok(ApiResponse::PendingConnect(Some(v))) => break Some(v),
                    Ok(_) => tokio::time::sleep(Duration::from_millis(250)).await,
                    Err(_) => {
                        ponte.avviso(SENZA_CENTRALINO);
                        tokio::time::sleep(RIPROVA).await;
                        continue 'centralino;
                    }
                }
            };
            let Some(pending) = pending else {
                continue;
            };
            let Ok((nome, azienda)) =
                verifica_e_nome(&cfg.net, &pending, offset, codice.as_normalized())
            else {
                // Il codice è bruciato: se ne fa un altro.
                let _ = revoca(&mut api, token, &macchina, &codice).await;
                continue;
            };
            let chiesto = pending.requested;
            let risposta = if ripresa_ammessa(&pending.key_serial, macchina.key.serial()) {
                ters_industry_sessione_nt::Risposta::Completo
            } else {
                // La finestra aspetta una persona: gli altri lavori non si fermano.
                tokio::task::block_in_place(|| {
                    (coll.consenti)(
                        &nome_e_azienda(&nome, &azienda),
                        !chiesto.control && !chiesto.files,
                    )
                })
            };
            let dato = concesso(risposta, chiesto);
            fermo()?;
            let inviato = consenso(&mut api, token, &macchina, &pending, dato).await;
            let Some(dato) = dato else {
                let _ = revoca(&mut api, token, &macchina, &codice).await;
                continue;
            };
            // Il cliente ha detto sì ma il tecnico non c'è più. Il servizio ha già
            // acceso gli aiuti: uscendo tutto torna spento, e si riparte da capo.
            if inviato.is_err() {
                let _ = revoca(&mut api, token, &macchina, &codice).await;
                return Err("The request is no longer open.".into());
            }
            ricorda_ripresa(
                &hex(&pending.session_id),
                &pending.key_serial,
                macchina.key.serial(),
            );
            let (mouse, tastiera) = dato.devices();
            let ctx = Arc::new(Contesto {
                net: cfg.net.clone(),
                macchina: macchina.clone(),
                client,
                token,
                offset,
                consenso: dato,
                primo: pending.session_id,
                ponte: ponte.clone(),
                schermo: coll.schermo.clone(),
                filtro: std::sync::Mutex::new(ters_industry_input::InputGate::granted(
                    dato.profile(),
                    mouse,
                    tastiera,
                )),
                aperti: std::sync::Mutex::default(),
                chiedi: chiedi_al_servizio,
            });
            // Il consenso è già dato e gli aiuti sono accesi: se il canale non si
            // apre l'assistenza finisce qui e tutto torna spento.
            let canale = ctx.apri(pending.session_id, &nome).await?;
            let t = ters_industry_transport::tubo::Tecnico {
                sessione: pending.session_id,
                nome,
                azienda,
                consenso: dato,
            };
            in_corso.store(true, Ordering::Relaxed);
            return Ok(assistenza(ctx, t, canale, &mut coll.richieste, stop).await);
        }
    }
}

#[cfg(feature = "sim-usb")]
const RIPROVA: Duration = Duration::from_secs(2);

/// Riavvio e Ctrl+Alt+Canc li fa solo il servizio, che ricontrolla tutto.
#[cfg(feature = "sim-usb")]
fn chiedi_al_servizio(
    c: &ters_industry_screen::ScreenCtrl,
) -> Option<ters_industry_screen::ScreenCtrl> {
    match c {
        ters_industry_screen::ScreenCtrl::Riavvio => Some(chiedi_riavvio_ora()),
        ters_industry_screen::ScreenCtrl::Sas => Some(chiedi_sas_ora()),
        _ => None,
    }
}

#[cfg(feature = "sim-usb")]
pub(crate) async fn revoca(
    api: &mut ters_industry_transport::ApiClient,
    token: [u8; 16],
    macchina: &Macchina,
    codice: &CodePart,
) -> Result<(), String> {
    let nonce = challenge(api, token).await?;
    let claim = claim(
        "RevokeCode",
        ConnectRole::Customer,
        macchina.key.serial(),
        &macchina.install.id,
        "",
        nonce,
        vec![codice.as_normalized().into(), String::new()],
    );
    let (hw, inst) = firma(macchina, &claim)?;
    call(
        api,
        &ApiRequest::RevokeCode {
            token,
            code: SecretCode(codice.as_normalized().into()),
            install_id: macchina.install.id.clone(),
            nonce,
            hw_sig: hw,
            install_sig: inst,
        },
    )
    .await
    .map(|_| ())
}

#[cfg(feature = "sim-usb")]
pub(crate) async fn registra(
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
pub(crate) async fn consenso(
    api: &mut ters_industry_transport::ApiClient,
    token: [u8; 16],
    macchina: &Macchina,
    pending: &PendingConnectView,
    dato: Option<ConsentGrant>,
) -> Result<(), String> {
    use ters_industry_hwkey_client::HwKey;
    let nonce = challenge(api, token).await?;
    let cert = macchina.cert.to_bytes().map_err(|e| e.to_string())?;
    let mut ephemeral = [0u8; 32];
    random_bytes(&mut ephemeral).map_err(|e| e.to_string())?;
    let accept = dato.is_some();
    let grant = dato.unwrap_or(ConsentGrant::VIEW_ONLY);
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
    coll: Collegamenti<'_>,
) -> Result<(), String> {
    let _ = coll.consenti;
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
            proxy: None,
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
