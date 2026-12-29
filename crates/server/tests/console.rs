//! Prove della console, del registro firmato e del login amministratore.
#![allow(clippy::unwrap_used, missing_docs)]

use ters_industry_core_crypto::{Domain, Signer, SoftKey};
use ters_industry_proto::*;
use ters_industry_server::*;

const NOW: u64 = 1_800_000_000;
const DAY: u64 = 86_400;

fn cert(
    ca: &SoftKey,
    kind: CertKind,
    key: &SoftKey,
    subject: &str,
    org: &str,
    serial: u8,
) -> Certificate {
    Certificate::issue(
        CertBody {
            v: FORMAT_VERSION,
            env: Env::Dev,
            kind,
            serial: [serial; 16],
            subject: subject.into(),
            person_id: "prs-stabile".into(),
            organization: org.into(),
            company: String::new(),
            customers: vec![],
            key_serial: "SIM".into(),
            public_key: key.public_key().to_sec1(),
            not_before: NOW - DAY,
            not_after: NOW + 365 * DAY,
            issuer: [0; 8],
        },
        ca,
    )
    .unwrap()
}

fn crl(ca: &SoftKey) -> RevocationList {
    RevocationList::issue(Env::Dev, vec![], NOW - 60, NOW + 7 * DAY, ca).unwrap()
}

#[test]
fn login_console_con_chiave_non_con_password() {
    let ca = SoftKey::generate().unwrap();
    let admin = SoftKey::generate().unwrap();
    let mut broker = Broker::new(TrustAnchor::new(Env::Dev, &ca.public_key()), crl(&ca));
    let cert = cert(
        &ca,
        CertKind::Administrator,
        &admin,
        "Dima",
        "TERS Industry",
        9,
    );
    let challenge = broker.login_challenge(NOW).unwrap();
    let sig = admin.sign(Domain::AdminLogin, &challenge).unwrap();
    assert_eq!(
        broker.admin_login(&cert, challenge, &sig, NOW).unwrap(),
        "Dima"
    );
    let challenge = broker.login_challenge(NOW).unwrap();
    let tech_sig = admin.sign(Domain::TechLogin, &challenge).unwrap();
    assert!(
        broker
            .admin_login(&cert, challenge, &tech_sig, NOW)
            .is_err()
    );
}

#[test]
fn certificato_tecnico_non_apre_la_console() {
    let ca = SoftKey::generate().unwrap();
    let tech = SoftKey::generate().unwrap();
    let mut broker = Broker::new(TrustAnchor::new(Env::Dev, &ca.public_key()), crl(&ca));
    let cert = cert(&ca, CertKind::Technician, &tech, "Mario", "Tecnico", 2);
    let challenge = broker.login_challenge(NOW).unwrap();
    let sig = tech.sign(Domain::AdminLogin, &challenge).unwrap();
    assert!(broker.admin_login(&cert, challenge, &sig, NOW).is_err());
}

#[test]
fn carico_solo_file_firmati() {
    let ca = SoftKey::generate().unwrap();
    let other = SoftKey::generate().unwrap();
    let machine = SoftKey::generate().unwrap();
    let mut broker = Broker::new(TrustAnchor::new(Env::Dev, &ca.public_key()), crl(&ca));
    let good = cert(&ca, CertKind::Machine, &machine, "MAC-1", "Cliente", 1);
    assert_eq!(broker.load_signed_cert(good, NOW).unwrap(), "MAC-1");
    let bad = cert(&other, CertKind::Machine, &machine, "MAC-2", "Cliente", 3);
    assert!(broker.load_signed_cert(bad, NOW).is_err());
}

#[test]
fn console_non_espone_il_contenuto_dei_registri() {
    let ca = SoftKey::generate().unwrap();
    let broker = Broker::new(TrustAnchor::new(Env::Dev, &ca.public_key()), crl(&ca));
    assert!(broker.session_logs_index().is_empty());
    let health = broker.health_view(NOW);
    assert!(health.iter().any(|(k, _)| k == "registro"));
    assert!(health.iter().any(|(k, _)| k == "errori"));
}

#[test]
fn amministratore_non_fa_login_da_tecnico() {
    let ca = SoftKey::generate().unwrap();
    let admin = SoftKey::generate().unwrap();
    let mut broker = Broker::new(TrustAnchor::new(Env::Dev, &ca.public_key()), crl(&ca));
    let cert = cert(
        &ca,
        CertKind::Administrator,
        &admin,
        "Dima",
        "TERS Industry",
        9,
    );
    let challenge = broker.login_challenge(NOW).unwrap();
    let sig = admin.sign(Domain::TechLogin, &challenge).unwrap();
    assert!(broker.login(&cert, challenge, &sig, NOW).is_err());
}

#[test]
fn blocco_chiude_la_sessione_aperta() {
    let ca = SoftKey::generate().unwrap();
    let cliente = SoftKey::generate().unwrap();
    let tecnico = SoftKey::generate().unwrap();
    let mut broker = Broker::new(TrustAnchor::new(Env::Dev, &ca.public_key()), crl(&ca));
    broker
        .register_machine(
            cert(&ca, CertKind::Machine, &cliente, "MAC-1", "Cliente", 1),
            NOW,
        )
        .unwrap();
    let tech_cert = Certificate::issue(
        CertBody {
            v: FORMAT_VERSION,
            env: Env::Dev,
            kind: CertKind::Technician,
            serial: [2; 16],
            subject: "Mario".into(),
            person_id: "prs-mario".into(),
            organization: "Tecnico".into(),
            company: String::new(),
            customers: vec!["Cliente".into()],
            key_serial: "SIM".into(),
            public_key: tecnico.public_key().to_sec1(),
            not_before: NOW - DAY,
            not_after: NOW + 365 * DAY,
            issuer: [0; 8],
        },
        &ca,
    )
    .unwrap();
    let ch = broker.login_challenge(NOW).unwrap();
    let token = broker
        .login(
            &tech_cert,
            ch,
            &tecnico.sign(Domain::TechLogin, &ch).unwrap(),
            NOW,
        )
        .unwrap();
    let inst_c = SoftKey::generate().unwrap();
    let inst_t = SoftKey::generate().unwrap();
    broker
        .load_associazioni(&format!(
            "macchina|MAC-1|SIM|inst-c|{}|approvata\ntecnico|Mario|SIM|inst-t|{}|approvata\nautorizza|Mario|Cliente\n",
            ters_industry_core_crypto::hex(&inst_c.public_key().to_sec1()),
            ters_industry_core_crypto::hex(&inst_t.public_key().to_sec1())
        ))
        .unwrap();
    let ch = broker.login_challenge(NOW).unwrap();
    let mt = broker
        .login(
            &cert(&ca, CertKind::Machine, &cliente, "MAC-1", "Cliente", 1),
            ch,
            &cliente.sign(Domain::TechLogin, &ch).unwrap(),
            NOW,
        )
        .unwrap();
    let nonce = broker.connect_challenge(&mt, NOW).unwrap();
    let claim = ConnectClaim {
        message: "RegisterCode".into(),
        version: 1,
        role: ConnectRole::Customer,
        key_serial: "SIM".into(),
        install_id: "inst-c".into(),
        session: String::new(),
        nonce,
        fields: vec!["K7M4X9PR".into(), String::new()],
    };
    broker
        .register_code(
            &mt,
            &SecretCode("K7M4X9PR".into()),
            "inst-c",
            &nonce,
            &claim.sign(&cliente).unwrap(),
            &claim.sign(&inst_c).unwrap(),
            NOW,
        )
        .unwrap();
    let nonce = broker.connect_challenge(&token, NOW).unwrap();
    let claim = ConnectClaim {
        message: "LookupCode".into(),
        version: 1,
        role: ConnectRole::Technician,
        key_serial: "SIM".into(),
        install_id: "inst-t".into(),
        session: String::new(),
        nonce,
        fields: vec!["K7M4X9PR".into(), String::new()],
    };
    broker
        .lookup_code(
            &token,
            &SecretCode("K7M4X9PR".into()),
            "inst-t",
            &nonce,
            &claim.sign(&tecnico).unwrap(),
            &claim.sign(&inst_t).unwrap(),
            NOW,
        )
        .unwrap();
    let mut id = [0u8; 16];
    ters_industry_core_crypto::random_bytes(&mut id).unwrap();
    let mut ephemeral = [0u8; 32];
    ters_industry_core_crypto::random_bytes(&mut ephemeral).unwrap();
    let cert_b = tech_cert.to_bytes().unwrap();
    let nonce = broker.connect_challenge(&token, NOW).unwrap();
    let first = SecretCode("K7M4X9PR".into());
    let second = SecretCode("ABCDEFGH".into());
    let claim = ConnectClaim {
        message: "ConnectRequest".into(),
        version: 1,
        role: ConnectRole::Technician,
        key_serial: "SIM".into(),
        install_id: "inst-t".into(),
        session: ters_industry_core_crypto::hex(&id),
        nonce,
        fields: ters_industry_server::collegamento::connect_fields(
            &first, &second, &cert_b, &ephemeral,
        ),
    };
    broker
        .connect_request(
            ters_industry_server::collegamento::ConnectOffer {
                token: &token,
                first: &first,
                second: &second,
                install_id: "inst-t",
                nonce: &nonce,
                hw_sig: &claim.sign(&tecnico).unwrap(),
                install_sig: &claim.sign(&inst_t).unwrap(),
                session_id: id,
                cert: &cert_b,
                ephemeral,
            },
            NOW,
        )
        .unwrap();
    let cert_c = cert(&ca, CertKind::Machine, &cliente, "MAC-1", "Cliente", 1)
        .to_bytes()
        .unwrap();
    let mut eph_c = [0u8; 32];
    ters_industry_core_crypto::random_bytes(&mut eph_c).unwrap();
    let nonce = broker.connect_challenge(&mt, NOW + 1).unwrap();
    let grant = ConsentGrant::COMPLETE;
    let claim = ConnectClaim {
        message: "ConsentResponse".into(),
        version: 1,
        role: ConnectRole::Customer,
        key_serial: "SIM".into(),
        install_id: "inst-c".into(),
        session: ters_industry_core_crypto::hex(&id),
        nonce,
        fields: ters_industry_server::collegamento::consent_fields(
            true, &ephemeral, &eph_c, &cert_c, grant,
        ),
    };
    broker
        .consent_response(
            ters_industry_server::collegamento::ConsentOffer {
                token: &mt,
                session_id: id,
                accept: true,
                grant,
                cert: &cert_c,
                ephemeral: eph_c,
                install_id: "inst-c",
                nonce: &nonce,
                hw_sig: &claim.sign(&cliente).unwrap(),
                install_sig: &claim.sign(&inst_c).unwrap(),
            },
            NOW + 1,
        )
        .unwrap();
    assert_eq!(broker.sessions_view().len(), 1);
    broker.block("Mario", "console", NOW + 2).unwrap();
    assert!(broker.sessions_view().is_empty());
}

fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

fn live_cert(
    ca: &SoftKey,
    kind: CertKind,
    key: &SoftKey,
    subject: &str,
    org: &str,
    serial: u8,
) -> Certificate {
    let now = now_unix();
    Certificate::issue(
        CertBody {
            v: FORMAT_VERSION,
            env: Env::Dev,
            kind,
            serial: [serial; 16],
            subject: subject.into(),
            person_id: "prs-stabile".into(),
            organization: org.into(),
            company: String::new(),
            customers: vec![],
            key_serial: "SIM".into(),
            public_key: key.public_key().to_sec1(),
            not_before: now - DAY,
            not_after: now + 365 * DAY,
            issuer: [0; 8],
        },
        ca,
    )
    .unwrap()
}

async fn https_exchange(
    addr: std::net::SocketAddr,
    der: rustls::pki_types::CertificateDer<'static>,
    request: &str,
) -> String {
    use rustls::pki_types::ServerName;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut roots = rustls::RootCertStore::empty();
    roots.add(der).unwrap();
    #[allow(deprecated)]
    let provider = std::sync::Arc::new(rustls::crypto::ring::default_provider());
    let cfg = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_root_certificates(roots)
        .with_no_client_auth();
    let connector = tokio_rustls::TlsConnector::from(std::sync::Arc::new(cfg));
    let tcp = tokio::net::TcpStream::connect(addr).await.unwrap();
    let name = ServerName::try_from("localhost").unwrap();
    let mut tls = connector.connect(name, tcp).await.unwrap();
    tls.write_all(request.as_bytes()).await.unwrap();
    let mut buf = Vec::new();
    tls.read_to_end(&mut buf).await.unwrap();
    String::from_utf8_lossy(&buf).into_owned()
}

fn pem(label: &str, der: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut b64 = String::new();
    for chunk in der.chunks(3) {
        let n = (u32::from(chunk[0]) << 16)
            | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8)
            | u32::from(*chunk.get(2).unwrap_or(&0));
        b64.push(T[((n >> 18) & 63) as usize] as char);
        b64.push(T[((n >> 12) & 63) as usize] as char);
        b64.push(if chunk.len() > 1 {
            T[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        b64.push(if chunk.len() > 2 {
            T[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    let mut out = format!("-----BEGIN {label}-----\n");
    for line in b64.as_bytes().chunks(64) {
        out.push_str(std::str::from_utf8(line).unwrap());
        out.push('\n');
    }
    out.push_str(&format!("-----END {label}-----\n"));
    out
}

fn html_field(page: &str, marker: &str) -> String {
    let start = page.find(marker).unwrap() + marker.len();
    let rest = &page[start..];
    let end = rest
        .find(|c: char| !c.is_ascii_hexdigit())
        .unwrap_or(rest.len());
    rest[..end].to_owned()
}

#[tokio::test]
async fn console_https_login_con_chiave() {
    let ca = SoftKey::generate().unwrap();
    let admin = SoftKey::generate().unwrap();
    let now = now_unix();
    let crl = RevocationList::issue(Env::Dev, vec![], now - 60, now + 7 * DAY, &ca).unwrap();
    let broker = Broker::new(TrustAnchor::new(Env::Dev, &ca.public_key()), crl);
    let dir = std::env::temp_dir().join(format!(
        "ters-industry-console-{}",
        ters_industry_core_crypto::hex(&ters_industry_core_crypto::random_nonce().unwrap())
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let key_pair = rcgen::KeyPair::generate().unwrap();
    let params = rcgen::CertificateParams::new(vec!["localhost".into()]).unwrap();
    let tls_cert = params.self_signed(&key_pair).unwrap();
    let cert_path = dir.join("console.pem");
    let key_path = dir.join("console.key");
    std::fs::write(&cert_path, pem("CERTIFICATE", tls_cert.der())).unwrap();
    std::fs::write(&key_path, pem("PRIVATE KEY", &key_pair.serialize_der())).unwrap();
    let tls = ters_industry_server::web::tls_da_file(
        cert_path.to_str().unwrap(),
        key_path.to_str().unwrap(),
    )
    .unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let console = std::sync::Arc::new(ters_industry_server::console::Console::new(
        std::sync::Arc::new(std::sync::Mutex::new(broker)),
        dir.clone(),
        dir.join("revoche.crl"),
        ters_industry_transport::RelayHealth::default(),
        ters_industry_transport::RelayLimits::default(),
    ));
    tokio::spawn(ters_industry_server::console::serve(listener, tls, console));
    let der = tls_cert.der().clone();
    let login = https_exchange(
        addr,
        der.clone(),
        "GET /console HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
    )
    .await;
    assert!(login.contains("Accesso con la chiave"), "{login}");
    assert!(!login.contains("password semplice"));
    let challenge = html_field(&login, "Sfida (valida 60 secondi): <code>");
    let admin_cert = live_cert(
        &ca,
        CertKind::Administrator,
        &admin,
        "Dima",
        "TERS Industry",
        9,
    );
    let mut challenge_bytes = [0u8; 16];
    for (i, slot) in challenge_bytes.iter_mut().enumerate() {
        *slot = u8::from_str_radix(&challenge[i * 2..i * 2 + 2], 16).unwrap();
    }
    let sig = admin.sign(Domain::AdminLogin, &challenge_bytes).unwrap();
    let body = format!(
        "sfida={challenge}&cert={}&firma={}",
        ters_industry_core_crypto::hex(&admin_cert.to_bytes().unwrap()),
        ters_industry_core_crypto::hex(&sig)
    );
    let posted = https_exchange(
        addr,
        der.clone(),
        &format!(
            "POST /console/accedi HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/x-www-form-urlencoded\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        ),
    )
    .await;
    assert!(posted.contains("303"), "{posted}");
    let cookie = posted
        .lines()
        .find(|l| l.to_ascii_lowercase().starts_with("set-cookie:"))
        .unwrap();
    let token = cookie
        .split("ters_industry_console=")
        .nth(1)
        .unwrap()
        .split(';')
        .next()
        .unwrap();
    let health = https_exchange(
        addr,
        der,
        &format!(
            "GET /console HTTP/1.1\r\nHost: localhost\r\nCookie: ters_industry_console={token}\r\nConnection: close\r\n\r\n"
        ),
    )
    .await;
    assert!(health.contains("Salute"), "{health}");
    assert!(health.contains("Non legge schermo, chat, file"), "{health}");
    let _ = std::fs::remove_dir_all(&dir);
}

type Condiviso = std::sync::Arc<std::sync::Mutex<Broker>>;

async fn console_di_prova(
    broker: Broker,
) -> (
    std::net::SocketAddr,
    rustls::pki_types::CertificateDer<'static>,
    Condiviso,
    std::path::PathBuf,
) {
    let dir = std::env::temp_dir().join(format!(
        "ters-industry-console-{}",
        ters_industry_core_crypto::hex(&ters_industry_core_crypto::random_nonce().unwrap())
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let key_pair = rcgen::KeyPair::generate().unwrap();
    let params = rcgen::CertificateParams::new(vec!["localhost".into()]).unwrap();
    let tls_cert = params.self_signed(&key_pair).unwrap();
    let (c, k) = (dir.join("console.pem"), dir.join("console.key"));
    std::fs::write(&c, pem("CERTIFICATE", tls_cert.der())).unwrap();
    std::fs::write(&k, pem("PRIVATE KEY", &key_pair.serialize_der())).unwrap();
    let tls =
        ters_industry_server::web::tls_da_file(c.to_str().unwrap(), k.to_str().unwrap()).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let broker = std::sync::Arc::new(std::sync::Mutex::new(broker));
    let console = std::sync::Arc::new(ters_industry_server::console::Console::new(
        broker.clone(),
        dir.clone(),
        dir.join("revoche.crl"),
        ters_industry_transport::RelayHealth::default(),
        ters_industry_transport::RelayLimits::default(),
    ));
    tokio::spawn(ters_industry_server::console::serve(listener, tls, console));
    (addr, tls_cert.der().clone(), broker, dir)
}

fn post(path: &str, token: &str, body: &str) -> String {
    format!(
        "POST {path} HTTP/1.1\r\nHost: localhost\r\nCookie: ters_industry_console={token}\r\nContent-Type: application/x-www-form-urlencoded\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

/// Manda la richiesta e controlla che il centralino resti utilizzabile. Un filo
/// bloccato sul lucchetto non si può fermare, e può essere quello che serve i
/// timer di tokio: il guardiano è un thread vero che chiude il processo.
async fn risponde(
    addr: std::net::SocketAddr,
    der: rustls::pki_types::CertificateDer<'static>,
    broker: &Condiviso,
    request: &str,
) -> String {
    let (finito, attesa) = std::sync::mpsc::channel::<()>();
    let titolo = request.lines().next().unwrap_or_default().to_string();
    let guardiano = std::thread::spawn(move || {
        if attesa
            .recv_timeout(std::time::Duration::from_secs(10))
            .is_err()
        {
            eprintln!("BLOCCO: il centralino non risponde più dopo: {titolo}");
            std::process::abort();
        }
    });
    let r = https_exchange(addr, der, request).await;
    drop(broker.lock().unwrap());
    finito.send(()).unwrap();
    guardiano.join().unwrap();
    r
}

async fn entra(
    addr: std::net::SocketAddr,
    der: rustls::pki_types::CertificateDer<'static>,
    broker: &Condiviso,
    ca: &SoftKey,
) -> String {
    let admin = SoftKey::generate().unwrap();
    let cert = live_cert(
        ca,
        CertKind::Administrator,
        &admin,
        "Dima",
        "TERS Industry",
        9,
    );
    let ch = broker.lock().unwrap().login_challenge(now_unix()).unwrap();
    let sig = admin.sign(Domain::AdminLogin, &ch).unwrap();
    let body = format!(
        "sfida={}&cert={}&firma={}",
        ters_industry_core_crypto::hex(&ch),
        ters_industry_core_crypto::hex(&cert.to_bytes().unwrap()),
        ters_industry_core_crypto::hex(&sig)
    );
    let r = risponde(addr, der, broker, &post("/console/accedi", "", &body)).await;
    r.split("ters_industry_console=")
        .nth(1)
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned()
}

fn broker_vivo(ca: &SoftKey) -> Broker {
    let now = now_unix();
    let crl = RevocationList::issue(Env::Dev, vec![], now - 60, now + 7 * DAY, ca).unwrap();
    Broker::new(TrustAnchor::new(Env::Dev, &ca.public_key()), crl)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn accesso_fallito_non_blocca_il_centralino() {
    let ca = SoftKey::generate().unwrap();
    let (addr, der, broker, dir) = console_di_prova(broker_vivo(&ca)).await;
    // Nessuna chiave valida: certificato di una CA qualsiasi e sfida inventata.
    let estraneo = SoftKey::generate().unwrap();
    let cert = live_cert(&estraneo, CertKind::Administrator, &estraneo, "X", "X", 1);
    let body = format!(
        "sfida={}&cert={}&firma={}",
        "00".repeat(16),
        ters_industry_core_crypto::hex(&cert.to_bytes().unwrap()),
        "00".repeat(64)
    );
    let r = risponde(addr, der, &broker, &post("/console/accedi", "", &body)).await;
    assert!(r.contains("login challenge invalid"), "{r}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn caricare_un_certificato_non_blocca_il_centralino() {
    let ca = SoftKey::generate().unwrap();
    let (addr, der, broker, dir) = console_di_prova(broker_vivo(&ca)).await;
    let token = entra(addr, der.clone(), &broker, &ca).await;
    let k = SoftKey::generate().unwrap();
    let cert = live_cert(&ca, CertKind::Machine, &k, "MAC-7", "Cliente", 7);
    let body = format!(
        "cert={}",
        ters_industry_core_crypto::hex(&cert.to_bytes().unwrap())
    );
    let r = risponde(
        addr,
        der,
        &broker,
        &post("/console/carica-cert", &token, &body),
    )
    .await;
    assert!(r.contains("Caricato: MAC-7"), "{r}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn caricare_le_revoche_non_blocca_il_centralino_e_chiude_la_console_del_revocato() {
    let ca = SoftKey::generate().unwrap();
    let (addr, der, broker, dir) = console_di_prova(broker_vivo(&ca)).await;
    let token = entra(addr, der.clone(), &broker, &ca).await;
    let now = now_unix();
    // Il seriale 9 è quello dell'amministratore appena entrato.
    let nuovo = RevocationList::issue(Env::Dev, vec![[9; 16]], now, now + DAY, &ca).unwrap();
    let body = format!(
        "crl={}",
        ters_industry_core_crypto::hex(&nuovo.to_bytes().unwrap())
    );
    let r = risponde(
        addr,
        der.clone(),
        &broker,
        &post("/console/carica-revoche", &token, &body),
    )
    .await;
    assert!(r.contains("Elenco di revoca caricato"), "{r}");
    let r = risponde(
        addr,
        der,
        &broker,
        &format!("GET /console/tecnici HTTP/1.1\r\nHost: localhost\r\nCookie: ters_industry_console={token}\r\nConnection: close\r\n\r\n"),
    )
    .await;
    assert!(
        r.starts_with("HTTP/1.1 303"),
        "l'amministratore revocato è ancora dentro: {r}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
