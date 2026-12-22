//! Prove della console, del registro firmato e del login amministratore.
#![allow(clippy::unwrap_used, missing_docs)]

use irss_core_crypto::{Domain, Signer, SoftKey};
use irss_proto::*;
use irss_server::*;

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
            organization: org.into(),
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
    let cert = cert(&ca, CertKind::Administrator, &admin, "Dima", "IRSS", 9);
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
    let cert = cert(&ca, CertKind::Administrator, &admin, "Dima", "IRSS", 9);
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
            organization: "Tecnico".into(),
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
    let qr = SignedQr::create("MAC-1", NOW, 600, &cliente).unwrap();
    let id = broker
        .request_session(&token, &qr, Profile::FULL, NOW)
        .unwrap();
    let decision = SignedDecision::sign(
        &DecisionBody {
            v: FORMAT_VERSION,
            request_id: id,
            machine: "MAC-1".into(),
            accept: true,
            profile: Profile::VIEW_ONLY,
            language: "en".into(),
            at: NOW + 1,
        },
        &cliente,
    )
    .unwrap();
    broker.decide(&decision, NOW + 1).unwrap();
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
            organization: org.into(),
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
        "irss-console-{}",
        irss_core_crypto::hex(&irss_core_crypto::random_nonce().unwrap())
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let key_pair = rcgen::KeyPair::generate().unwrap();
    let params = rcgen::CertificateParams::new(vec!["localhost".into()]).unwrap();
    let tls_cert = params.self_signed(&key_pair).unwrap();
    let cert_path = dir.join("console.pem");
    let key_path = dir.join("console.key");
    std::fs::write(&cert_path, pem("CERTIFICATE", tls_cert.der())).unwrap();
    std::fs::write(&key_path, pem("PRIVATE KEY", &key_pair.serialize_der())).unwrap();
    let tls =
        irss_server::web::tls_da_file(cert_path.to_str().unwrap(), key_path.to_str().unwrap())
            .unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let console = std::sync::Arc::new(irss_server::console::Console::new(
        std::sync::Arc::new(std::sync::Mutex::new(broker)),
        dir.clone(),
        dir.join("revoche.crl"),
        irss_transport::RelayHealth::default(),
        irss_transport::RelayLimits::default(),
    ));
    tokio::spawn(irss_server::console::serve(listener, tls, console));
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
    let admin_cert = live_cert(&ca, CertKind::Administrator, &admin, "Dima", "IRSS", 9);
    let mut challenge_bytes = [0u8; 16];
    for (i, slot) in challenge_bytes.iter_mut().enumerate() {
        *slot = u8::from_str_radix(&challenge[i * 2..i * 2 + 2], 16).unwrap();
    }
    let sig = admin.sign(Domain::AdminLogin, &challenge_bytes).unwrap();
    let body = format!(
        "sfida={challenge}&cert={}&firma={}",
        irss_core_crypto::hex(&admin_cert.to_bytes().unwrap()),
        irss_core_crypto::hex(&sig)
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
        .split("irss_console=")
        .nth(1)
        .unwrap()
        .split(';')
        .next()
        .unwrap();
    let health = https_exchange(
        addr,
        der,
        &format!(
            "GET /console HTTP/1.1\r\nHost: localhost\r\nCookie: irss_console={token}\r\nConnection: close\r\n\r\n"
        ),
    )
    .await;
    assert!(health.contains("Salute"), "{health}");
    assert!(health.contains("Non legge schermo, chat, file"), "{health}");
    let _ = std::fs::remove_dir_all(&dir);
}
