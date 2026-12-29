//! Prove del login amministratore, dei file firmati e del blocco.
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
            &first,
            &second,
            &cert_b,
            &ephemeral,
            ters_industry_proto::Profile::FULL,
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
                requested: ters_industry_proto::Profile::FULL,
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
