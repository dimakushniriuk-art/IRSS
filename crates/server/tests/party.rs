//! Prove della sessione condivisa: invito, Accetta, gettone, caccia.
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
    customers: &[&str],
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
            customers: customers.iter().map(|s| s.to_string()).collect(),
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

fn login(b: &mut Broker, key: &SoftKey, cert: &Certificate) -> Id {
    let c = b.login_challenge(NOW).unwrap();
    let sig = key.sign(Domain::TechLogin, &c).unwrap();
    b.login(cert, c, &sig, NOW).unwrap()
}

fn accept(id: Id, key: &SoftKey, profile: Profile) -> SignedDecision {
    SignedDecision::sign(
        &DecisionBody {
            v: FORMAT_VERSION,
            request_id: id,
            machine: "MAC-0001".into(),
            accept: true,
            profile,
            language: "en".into(),
            at: NOW + 10,
        },
        key,
    )
    .unwrap()
}

struct Mondo {
    ca: SoftKey,
    broker: Broker,
    cliente: SoftKey,
    tecnico: SoftKey,
    collega: SoftKey,
    cert_m: Certificate,
    cert_t: Certificate,
    cert_c: Certificate,
}

fn mondo() -> Mondo {
    let ca = SoftKey::generate().unwrap();
    let anchor = TrustAnchor::new(Env::Dev, &ca.public_key());
    let crl = RevocationList::issue(Env::Dev, vec![], NOW - 60, NOW + 7 * DAY, &ca).unwrap();
    let mut broker = Broker::new(anchor, crl);
    let cliente = SoftKey::generate().unwrap();
    let tecnico = SoftKey::generate().unwrap();
    let collega = SoftKey::generate().unwrap();
    let cert_m = cert(
        &ca,
        CertKind::Machine,
        &cliente,
        "MAC-0001",
        "Cliente Srl",
        &[],
        1,
    );
    broker.register_machine(cert_m.clone(), NOW).unwrap();
    let cert_t = cert(
        &ca,
        CertKind::Technician,
        &tecnico,
        "Mario Rossi",
        "Tecnico TERS Industry",
        &["Cliente Srl"],
        2,
    );
    let cert_c = cert(
        &ca,
        CertKind::Technician,
        &collega,
        "Luca Bianchi",
        "Tecnico TERS Industry",
        &["Cliente Srl"],
        3,
    );
    Mondo {
        ca,
        broker,
        cliente,
        tecnico,
        collega,
        cert_m,
        cert_t,
        cert_c,
    }
}

fn sessione_aperta(m: &mut Mondo) -> (Id, Id, Id) {
    let t = login(&mut m.broker, &m.tecnico, &m.cert_t);
    let mt = login(&mut m.broker, &m.cliente, &m.cert_m);
    let qr = SignedQr::create("MAC-0001", NOW, 600, &m.cliente).unwrap();
    let id = m
        .broker
        .request_session(&t, &qr, Profile::FULL, NOW)
        .unwrap();
    m.broker
        .decide_with_login(&mt, &accept(id, &m.cliente, Profile::VIEW_ONLY), NOW + 1)
        .unwrap();
    (t, mt, id)
}

#[test]
fn invito_accetta_sola_visione_e_gettone() {
    let mut m = mondo();
    let (t, mt, id) = sessione_aperta(&mut m);
    let (invite, _) = m.broker.create_invite(&t, &id, NOW + 2).unwrap();
    assert!(invite.starts_with(INVITE_PREFIX));
    let tc = login(&mut m.broker, &m.collega, &m.cert_c);
    let child = m.broker.join_invite(&tc, &invite, NOW + 3).unwrap();
    let pending = m.broker.pending_for("MAC-0001", NOW + 4).unwrap();
    assert_eq!(pending.technician, "Luca Bianchi");
    assert_eq!(pending.requested, Profile::VIEW_ONLY);
    m.broker
        .decide_with_login(&mt, &accept(child, &m.cliente, Profile::VIEW_ONLY), NOW + 5)
        .unwrap();
    let party = m.broker.list_party(&mt, &id, NOW + 6).unwrap();
    assert_eq!(party.participants.len(), 2);
    assert_eq!(party.commander.as_deref(), Some("Mario Rossi"));
    let luca = party
        .participants
        .iter()
        .find(|p| p.name == "Luca Bianchi")
        .unwrap();
    assert!(luca.view_only);
    assert!(!luca.command);

    m.broker
        .party_action(&tc, &id, PartyOp::RequestCommand, NOW + 7)
        .unwrap();
    let party = m
        .broker
        .party_action(
            &mt,
            &id,
            PartyOp::GrantCommand {
                to: "Luca Bianchi".into(),
            },
            NOW + 8,
        )
        .unwrap();
    assert_eq!(party.commander.as_deref(), Some("Luca Bianchi"));

    let party = m
        .broker
        .party_action(
            &tc,
            &id,
            PartyOp::PassCommand {
                to: "Mario Rossi".into(),
            },
            NOW + 9,
        )
        .unwrap();
    assert_eq!(party.commander.as_deref(), Some("Mario Rossi"));

    m.broker
        .party_action(&t, &id, PartyOp::ReleaseCommand, NOW + 10)
        .unwrap();
    let party = m.broker.list_party(&t, &id, NOW + 11).unwrap();
    assert!(party.commander.is_none());

    m.broker
        .party_action(
            &mt,
            &id,
            PartyOp::Kick {
                who: "Luca Bianchi".into(),
            },
            NOW + 12,
        )
        .unwrap();
    let party = m.broker.list_party(&mt, &id, NOW + 13).unwrap();
    assert_eq!(party.participants.len(), 1);
    assert_eq!(
        m.broker.authorize_join(&child, 2, &tc, NOW + 14),
        Err(BrokerError::JoinDenied)
    );
}

#[test]
fn passaggio_sessione_distingue_ospite_e_primo_tecnico() {
    let mut m = mondo();
    let (t, mt, id) = sessione_aperta(&mut m);
    let (invite, _) = m.broker.create_invite(&t, &id, NOW + 2).unwrap();
    let tc = login(&mut m.broker, &m.collega, &m.cert_c);
    let child = m.broker.join_invite(&tc, &invite, NOW + 3).unwrap();
    m.broker
        .decide_with_login(&mt, &accept(child, &m.cliente, Profile::VIEW_ONLY), NOW + 4)
        .unwrap();

    let party = m
        .broker
        .party_action(
            &t,
            &id,
            PartyOp::Handover {
                to: "Luca Bianchi".into(),
            },
            NOW + 5,
        )
        .unwrap();
    assert_eq!(party.commander.as_deref(), Some("Luca Bianchi"));
    assert_eq!(party.participants.len(), 2);
    assert!(
        m.broker.authorize_join(&id, 2, &t, NOW + 6).is_ok(),
        "il primo tecnico resta: tiene il canale con la macchina"
    );

    let party = m
        .broker
        .party_action(
            &tc,
            &child,
            PartyOp::Handover {
                to: "Mario Rossi".into(),
            },
            NOW + 7,
        )
        .unwrap();
    assert_eq!(party.commander.as_deref(), Some("Mario Rossi"));
    assert_eq!(party.participants.len(), 1);
    assert_eq!(
        m.broker.authorize_join(&child, 2, &tc, NOW + 8),
        Err(BrokerError::JoinDenied)
    );
}

#[test]
fn undicesimo_tecnico_rifiutato() {
    let mut m = mondo();
    let (t, mt, id) = sessione_aperta(&mut m);
    for i in 0..9u8 {
        let key = SoftKey::generate().unwrap();
        let name = format!("Tecnico {i}");
        let c = cert(
            &m.ca,
            CertKind::Technician,
            &key,
            &name,
            "T",
            &["Cliente Srl"],
            10 + i,
        );
        let tok = login(&mut m.broker, &key, &c);
        let (invite, _) = m.broker.create_invite(&t, &id, NOW + 2).unwrap();
        let child = m.broker.join_invite(&tok, &invite, NOW + 3).unwrap();
        m.broker
            .decide_with_login(&mt, &accept(child, &m.cliente, Profile::VIEW_ONLY), NOW + 4)
            .unwrap();
    }
    let party = m.broker.list_party(&mt, &id, NOW + 5).unwrap();
    assert_eq!(party.participants.len(), 10);
    assert_eq!(
        m.broker.create_invite(&t, &id, NOW + 6),
        Err(BrokerError::RoomFull)
    );
}

#[test]
fn codice_invito_andata_e_ritorno() {
    let id = [7u8; 16];
    let text = invite_to_text(&id);
    assert_eq!(invite_from_text(&text), Some(id));
    assert_eq!(invite_from_text("IRSS1-ABC"), None);
}
