//! Prove della fase 3 sul centralino: inoltro, consenso, chiusura, scadenza.
#![allow(clippy::unwrap_used, missing_docs)]

use irss_core_crypto::{Signer, SoftKey, hex, random_bytes};
use irss_proto::*;
use irss_server::collegamento::{ConnectOffer, ConsentOffer, connect_fields, consent_fields};
use irss_server::*;

const NOW: u64 = 1_800_000_000;
const DAY: u64 = 86_400;
const FIRST: &str = "K7M4X9PR";
const SECOND: &str = "ABCDEFGH";

struct Mondo {
    broker: Broker,
    cliente: SoftKey,
    tecnico: SoftKey,
    inst_cliente: SoftKey,
    inst_tecnico: SoftKey,
    cert_cliente: Certificate,
    cert_tecnico: Certificate,
}

fn cert(
    ca: &SoftKey,
    kind: CertKind,
    key: &SoftKey,
    subject: &str,
    org: &str,
    serial: u8,
    key_serial: &str,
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
            key_serial: key_serial.into(),
            public_key: key.public_key().to_sec1(),
            not_before: NOW - DAY,
            not_after: NOW + 365 * DAY,
            issuer: [0; 8],
        },
        ca,
    )
    .unwrap()
}

fn mondo() -> Mondo {
    let ca = SoftKey::generate().unwrap();
    let anchor = TrustAnchor::new(Env::Dev, &ca.public_key());
    let crl = RevocationList::issue(Env::Dev, vec![], NOW - 60, NOW + 7 * DAY, &ca).unwrap();
    let mut broker = Broker::new(anchor, crl);
    let cliente = SoftKey::generate().unwrap();
    let tecnico = SoftKey::generate().unwrap();
    let inst_cliente = SoftKey::generate().unwrap();
    let inst_tecnico = SoftKey::generate().unwrap();
    let cert_cliente = cert(
        &ca,
        CertKind::Machine,
        &cliente,
        "MAC-0001",
        "Cliente Srl",
        1,
        "SIM-1",
    );
    let cert_tecnico = cert(
        &ca,
        CertKind::Technician,
        &tecnico,
        "Mario Rossi",
        "Tecnico IRSS",
        2,
        "SIM-T1",
    );
    broker.register_machine(cert_cliente.clone(), NOW).unwrap();
    broker
        .load_associazioni(&format!(
            "macchina|MAC-0001|SIM-1|inst-c|{}|approvata\ntecnico|Mario Rossi|SIM-T1|inst-t|{}|approvata\nautorizza|Mario Rossi|Cliente Srl\n",
            hex(&inst_cliente.public_key().to_sec1()),
            hex(&inst_tecnico.public_key().to_sec1())
        ))
        .unwrap();
    Mondo {
        broker,
        cliente,
        tecnico,
        inst_cliente,
        inst_tecnico,
        cert_cliente,
        cert_tecnico,
    }
}

fn login(b: &mut Broker, key: &SoftKey, cert: &Certificate, now: u64) -> Id {
    let c = b.login_challenge(now).unwrap();
    let sig = key.sign(irss_core_crypto::Domain::TechLogin, &c).unwrap();
    b.login(cert, c, &sig, now).unwrap()
}

fn firma(hw: &SoftKey, inst: &SoftKey, claim: &ConnectClaim) -> (Vec<u8>, Vec<u8>) {
    (claim.sign(hw).unwrap(), claim.sign(inst).unwrap())
}

fn registra(m: &mut Mondo, token: &Id, now: u64) {
    let nonce = m.broker.connect_challenge(token, now).unwrap();
    let claim = ConnectClaim {
        message: "RegisterCode".into(),
        version: 1,
        role: ConnectRole::Customer,
        key_serial: "SIM-1".into(),
        install_id: "inst-c".into(),
        session: String::new(),
        nonce,
        fields: vec![FIRST.into(), String::new()],
    };
    let (hw, inst) = firma(&m.cliente, &m.inst_cliente, &claim);
    m.broker
        .register_code(
            token,
            &SecretCode(FIRST.into()),
            "inst-c",
            &nonce,
            &hw,
            &inst,
            now,
        )
        .unwrap();
}

fn lookup(m: &mut Mondo, token: &Id, now: u64) {
    let nonce = m.broker.connect_challenge(token, now).unwrap();
    let claim = ConnectClaim {
        message: "LookupCode".into(),
        version: 1,
        role: ConnectRole::Technician,
        key_serial: "SIM-T1".into(),
        install_id: "inst-t".into(),
        session: String::new(),
        nonce,
        fields: vec![FIRST.into(), String::new()],
    };
    let (hw, inst) = firma(&m.tecnico, &m.inst_tecnico, &claim);
    m.broker
        .lookup_code(
            token,
            &SecretCode(FIRST.into()),
            "inst-t",
            &nonce,
            &hw,
            &inst,
            now,
        )
        .unwrap();
}

fn collega(m: &mut Mondo, token: &Id, now: u64) -> (Id, [u8; 32], Vec<u8>) {
    let mut session_id = [0u8; 16];
    random_bytes(&mut session_id).unwrap();
    let mut ephemeral = [0u8; 32];
    random_bytes(&mut ephemeral).unwrap();
    let cert = m.cert_tecnico.to_bytes().unwrap();
    let nonce = m.broker.connect_challenge(token, now).unwrap();
    let first = SecretCode(FIRST.into());
    let second = SecretCode(SECOND.into());
    let claim = ConnectClaim {
        message: "ConnectRequest".into(),
        version: 1,
        role: ConnectRole::Technician,
        key_serial: "SIM-T1".into(),
        install_id: "inst-t".into(),
        session: hex(&session_id),
        nonce,
        fields: connect_fields(&first, &second, &cert, &ephemeral),
    };
    let (hw, inst) = firma(&m.tecnico, &m.inst_tecnico, &claim);
    m.broker
        .connect_request(
            ConnectOffer {
                token,
                first: &first,
                second: &second,
                install_id: "inst-t",
                nonce: &nonce,
                hw_sig: &hw,
                install_sig: &inst,
                session_id,
                cert: &cert,
                ephemeral,
            },
            now,
        )
        .unwrap();
    (session_id, ephemeral, cert)
}

fn consenso(
    m: &mut Mondo,
    token: &Id,
    session_id: Id,
    tech_eph: [u8; 32],
    accept: bool,
    grant: ConsentGrant,
    now: u64,
) {
    let cert = m.cert_cliente.to_bytes().unwrap();
    let mut ephemeral = [0u8; 32];
    random_bytes(&mut ephemeral).unwrap();
    let nonce = m.broker.connect_challenge(token, now).unwrap();
    let claim = ConnectClaim {
        message: "ConsentResponse".into(),
        version: 1,
        role: ConnectRole::Customer,
        key_serial: "SIM-1".into(),
        install_id: "inst-c".into(),
        session: hex(&session_id),
        nonce,
        fields: consent_fields(accept, &tech_eph, &ephemeral, &cert, grant),
    };
    let (hw, inst) = firma(&m.cliente, &m.inst_cliente, &claim);
    m.broker
        .consent_response(
            ConsentOffer {
                token,
                session_id,
                accept,
                grant,
                cert: &cert,
                ephemeral,
                install_id: "inst-c",
                nonce: &nonce,
                hw_sig: &hw,
                install_sig: &inst,
            },
            now,
        )
        .unwrap();
}

#[test]
fn inoltro_consenso_e_relay() {
    let mut m = mondo();
    let tc = login(&mut m.broker, &m.cliente, &m.cert_cliente, NOW);
    let tt = login(&mut m.broker, &m.tecnico, &m.cert_tecnico, NOW);
    registra(&mut m, &tc, NOW);
    lookup(&mut m, &tt, NOW + 1);
    let (session, eph, _) = collega(&mut m, &tt, NOW + 2);
    let pending = m.broker.pending_connect(&tc, NOW + 2).unwrap().unwrap();
    assert_eq!(pending.session_id, session);
    assert_eq!(pending.technician, "Mario Rossi");
    consenso(
        &mut m,
        &tc,
        session,
        eph,
        true,
        ConsentGrant::COMPLETE,
        NOW + 3,
    );
    assert_eq!(m.broker.live_codes(), 0);
    match m.broker.connect_state(&tt, &session, NOW + 3).unwrap() {
        ConnectWait::Accepted {
            profile, machine, ..
        } => {
            assert_eq!(profile, Profile::FULL);
            assert_eq!(machine, "MAC-0001");
        }
        other => unreachable!("{other:?}"),
    }
    m.broker.authorize_join(&session, 1, &tc, NOW + 4).unwrap();
    m.broker.authorize_join(&session, 2, &tt, NOW + 4).unwrap();
}

#[test]
fn rifiuto_brucia_il_codice() {
    let mut m = mondo();
    let tc = login(&mut m.broker, &m.cliente, &m.cert_cliente, NOW);
    let tt = login(&mut m.broker, &m.tecnico, &m.cert_tecnico, NOW);
    registra(&mut m, &tc, NOW);
    lookup(&mut m, &tt, NOW + 1);
    let (session, eph, _) = collega(&mut m, &tt, NOW + 2);
    consenso(
        &mut m,
        &tc,
        session,
        eph,
        false,
        ConsentGrant::VIEW_ONLY,
        NOW + 3,
    );
    assert_eq!(m.broker.live_codes(), 0);
    assert_eq!(
        m.broker.connect_state(&tt, &session, NOW + 3).unwrap(),
        ConnectWait::Rejected
    );
}

#[test]
fn consenso_parziale_e_campo_cambiato() {
    let mut m = mondo();
    let tc = login(&mut m.broker, &m.cliente, &m.cert_cliente, NOW);
    let tt = login(&mut m.broker, &m.tecnico, &m.cert_tecnico, NOW);
    registra(&mut m, &tc, NOW);
    lookup(&mut m, &tt, NOW + 1);
    let (session, eph, cert) = collega(&mut m, &tt, NOW + 2);
    let grant = ConsentGrant {
        complete: false,
        mouse: true,
        keyboard: false,
        files: false,
    };
    consenso(&mut m, &tc, session, eph, true, grant, NOW + 3);
    match m.broker.connect_state(&tt, &session, NOW + 3).unwrap() {
        ConnectWait::Accepted {
            profile, grant: g, ..
        } => {
            assert_eq!(g, grant);
            assert!(profile.view && profile.control && !profile.files);
        }
        other => unreachable!("{other:?}"),
    }

    let mut m = mondo();
    let tc = login(&mut m.broker, &m.cliente, &m.cert_cliente, NOW);
    let tt = login(&mut m.broker, &m.tecnico, &m.cert_tecnico, NOW);
    registra(&mut m, &tc, NOW);
    lookup(&mut m, &tt, NOW + 1);
    let mut session_id = [0u8; 16];
    random_bytes(&mut session_id).unwrap();
    let mut ephemeral = [0u8; 32];
    random_bytes(&mut ephemeral).unwrap();
    let nonce = m.broker.connect_challenge(&tt, NOW + 2).unwrap();
    let first = SecretCode(FIRST.into());
    let second = SecretCode(SECOND.into());
    let claim = ConnectClaim {
        message: "ConnectRequest".into(),
        version: 1,
        role: ConnectRole::Technician,
        key_serial: "SIM-T1".into(),
        install_id: "inst-t".into(),
        session: hex(&session_id),
        nonce,
        fields: connect_fields(&first, &second, &cert, &ephemeral),
    };
    let (hw, inst) = firma(&m.tecnico, &m.inst_tecnico, &claim);
    ephemeral[0] ^= 1;
    let err = m
        .broker
        .connect_request(
            ConnectOffer {
                token: &tt,
                first: &first,
                second: &second,
                install_id: "inst-t",
                nonce: &nonce,
                hw_sig: &hw,
                install_sig: &inst,
                session_id,
                cert: &cert,
                ephemeral,
            },
            NOW + 2,
        )
        .unwrap_err();
    assert_eq!(err, BrokerError::InvalidCode);
}

#[test]
fn consenso_scade_con_orologio_finto() {
    let mut m = mondo();
    let tc = login(&mut m.broker, &m.cliente, &m.cert_cliente, NOW);
    let tt = login(&mut m.broker, &m.tecnico, &m.cert_tecnico, NOW);
    registra(&mut m, &tc, NOW);
    lookup(&mut m, &tt, NOW + 1);
    let (session, _, _) = collega(&mut m, &tt, NOW + 2);
    assert!(m.broker.pending_connect(&tc, NOW + 2).unwrap().is_some());
    assert!(
        m.broker
            .pending_connect(&tc, NOW + 2 + DECISION_TIMEOUT + 1)
            .unwrap()
            .is_none()
    );
    assert_eq!(
        m.broker
            .connect_state(&tt, &session, NOW + 2 + DECISION_TIMEOUT + 1)
            .unwrap(),
        ConnectWait::TimedOut
    );
    assert_eq!(m.broker.live_codes(), 1);
}

#[test]
fn certificato_falso_non_passa() {
    let mut m = mondo();
    let tc = login(&mut m.broker, &m.cliente, &m.cert_cliente, NOW);
    let tt = login(&mut m.broker, &m.tecnico, &m.cert_tecnico, NOW);
    registra(&mut m, &tc, NOW);
    lookup(&mut m, &tt, NOW + 1);
    let other = SoftKey::generate().unwrap();
    let fake = cert(
        &SoftKey::generate().unwrap(),
        CertKind::Technician,
        &other,
        "Falso",
        "X",
        9,
        "SIM-X",
    );
    let cert = fake.to_bytes().unwrap();
    let mut session_id = [0u8; 16];
    random_bytes(&mut session_id).unwrap();
    let ephemeral = [7u8; 32];
    let nonce = m.broker.connect_challenge(&tt, NOW + 2).unwrap();
    let first = SecretCode(FIRST.into());
    let second = SecretCode(SECOND.into());
    let claim = ConnectClaim {
        message: "ConnectRequest".into(),
        version: 1,
        role: ConnectRole::Technician,
        key_serial: "SIM-T1".into(),
        install_id: "inst-t".into(),
        session: hex(&session_id),
        nonce,
        fields: connect_fields(&first, &second, &cert, &ephemeral),
    };
    let (hw, inst) = firma(&m.tecnico, &m.inst_tecnico, &claim);
    let err = m.broker.handle_api(
        ApiRequest::ConnectRequest {
            token: tt,
            first,
            second,
            install_id: "inst-t".into(),
            nonce,
            hw_sig: hw,
            install_sig: inst,
            session_id,
            cert,
            ephemeral,
        },
        NOW + 2,
    );
    assert_eq!(err, ApiResponse::Error("invalid code".into()));
}

#[test]
fn richiesta_ripetuta_rifiutata() {
    let mut m = mondo();
    let tc = login(&mut m.broker, &m.cliente, &m.cert_cliente, NOW);
    let tt = login(&mut m.broker, &m.tecnico, &m.cert_tecnico, NOW);
    registra(&mut m, &tc, NOW);
    lookup(&mut m, &tt, NOW + 1);
    let (_, _, cert) = collega(&mut m, &tt, NOW + 2);
    let mut session_id = [1u8; 16];
    random_bytes(&mut session_id).unwrap();
    let ephemeral = [3u8; 32];
    let nonce = m.broker.connect_challenge(&tt, NOW + 3).unwrap();
    let first = SecretCode(FIRST.into());
    let second = SecretCode(SECOND.into());
    let claim = ConnectClaim {
        message: "ConnectRequest".into(),
        version: 1,
        role: ConnectRole::Technician,
        key_serial: "SIM-T1".into(),
        install_id: "inst-t".into(),
        session: hex(&session_id),
        nonce,
        fields: connect_fields(&first, &second, &cert, &ephemeral),
    };
    let (hw, inst) = firma(&m.tecnico, &m.inst_tecnico, &claim);
    let offer = || ConnectOffer {
        token: &tt,
        first: &first,
        second: &second,
        install_id: "inst-t",
        nonce: &nonce,
        hw_sig: &hw,
        install_sig: &inst,
        session_id,
        cert: &cert,
        ephemeral,
    };
    assert!(m.broker.connect_request(offer(), NOW + 3).is_err());
    assert!(m.broker.connect_request(offer(), NOW + 3).is_err());
}
