//! Prove della fase 3 sul centralino: inoltro, consenso, chiusura, scadenza.
#![allow(clippy::unwrap_used, clippy::panic, missing_docs)]

use ters_industry_core_crypto::{Signer, SoftKey, hex, random_bytes};
use ters_industry_proto::*;
use ters_industry_server::collegamento::{
    ConnectOffer, ConsentOffer, connect_fields, consent_fields,
};
use ters_industry_server::*;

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
            person_id: "prs-stabile".into(),
            organization: org.into(),
            company: String::new(),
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
        "Tecnico TERS Industry",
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
    let sig = key
        .sign(ters_industry_core_crypto::Domain::TechLogin, &c)
        .unwrap();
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
        fields: connect_fields(
            &first,
            &second,
            &cert,
            &ephemeral,
            ters_industry_proto::Profile::FULL,
        ),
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
                requested: ters_industry_proto::Profile::FULL,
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
        fields: connect_fields(
            &first,
            &second,
            &cert,
            &ephemeral,
            ters_industry_proto::Profile::FULL,
        ),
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
                requested: ters_industry_proto::Profile::FULL,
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
        fields: connect_fields(
            &first,
            &second,
            &cert,
            &ephemeral,
            ters_industry_proto::Profile::FULL,
        ),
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
            requested: ters_industry_proto::Profile::FULL,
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
        fields: connect_fields(
            &first,
            &second,
            &cert,
            &ephemeral,
            ters_industry_proto::Profile::FULL,
        ),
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
        requested: ters_industry_proto::Profile::FULL,
    };
    assert!(m.broker.connect_request(offer(), NOW + 3).is_err());
    assert!(m.broker.connect_request(offer(), NOW + 3).is_err());
}

#[test]
fn due_tecnici_sulla_stessa_macchina() {
    let ca = SoftKey::generate().unwrap();
    let anchor = TrustAnchor::new(Env::Dev, &ca.public_key());
    let crl = RevocationList::issue(Env::Dev, vec![], NOW - 60, NOW + 7 * DAY, &ca).unwrap();
    let mut broker = Broker::new(anchor, crl);
    let cliente = SoftKey::generate().unwrap();
    let tecnico = SoftKey::generate().unwrap();
    let tecnico2 = SoftKey::generate().unwrap();
    let inst_cliente = SoftKey::generate().unwrap();
    let inst_tecnico = SoftKey::generate().unwrap();
    let inst_tecnico2 = SoftKey::generate().unwrap();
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
        "Tecnico TERS Industry",
        2,
        "SIM-T1",
    );
    let cert_tecnico2 = cert(
        &ca,
        CertKind::Technician,
        &tecnico2,
        "Anna Bianchi",
        "Tecnico TERS Industry",
        3,
        "SIM-T2",
    );
    broker.register_machine(cert_cliente.clone(), NOW).unwrap();
    broker
        .load_associazioni(&format!(
            "macchina|MAC-0001|SIM-1|inst-c|{}|approvata\ntecnico|Mario Rossi|SIM-T1|inst-t|{}|approvata\ntecnico|Anna Bianchi|SIM-T2|inst-t2|{}|approvata\nautorizza|Mario Rossi|Cliente Srl\nautorizza|Anna Bianchi|Cliente Srl\n",
            hex(&inst_cliente.public_key().to_sec1()),
            hex(&inst_tecnico.public_key().to_sec1()),
            hex(&inst_tecnico2.public_key().to_sec1())
        ))
        .unwrap();
    let tc = login(&mut broker, &cliente, &cert_cliente, NOW);
    let tt = login(&mut broker, &tecnico, &cert_tecnico, NOW);
    let tt2 = login(&mut broker, &tecnico2, &cert_tecnico2, NOW);

    let registra = |broker: &mut Broker, code: &str, now: u64| {
        let nonce = broker.connect_challenge(&tc, now).unwrap();
        let claim = ConnectClaim {
            message: "RegisterCode".into(),
            version: 1,
            role: ConnectRole::Customer,
            key_serial: "SIM-1".into(),
            install_id: "inst-c".into(),
            session: String::new(),
            nonce,
            fields: vec![code.into(), String::new()],
        };
        let (hw, inst) = firma(&cliente, &inst_cliente, &claim);
        broker
            .register_code(
                &tc,
                &SecretCode(code.into()),
                "inst-c",
                &nonce,
                &hw,
                &inst,
                now,
            )
            .unwrap();
    };
    registra(&mut broker, FIRST, NOW);

    let lookup = |broker: &mut Broker,
                  token: &Id,
                  key: &SoftKey,
                  inst: &SoftKey,
                  serial: &str,
                  install: &str,
                  code: &str,
                  now: u64| {
        let nonce = broker.connect_challenge(token, now).unwrap();
        let claim = ConnectClaim {
            message: "LookupCode".into(),
            version: 1,
            role: ConnectRole::Technician,
            key_serial: serial.into(),
            install_id: install.into(),
            session: String::new(),
            nonce,
            fields: vec![code.into(), String::new()],
        };
        let (hw, inst_sig) = firma(key, inst, &claim);
        broker
            .lookup_code(
                token,
                &SecretCode(code.into()),
                install,
                &nonce,
                &hw,
                &inst_sig,
                now,
            )
            .unwrap();
    };
    lookup(
        &mut broker,
        &tt,
        &tecnico,
        &inst_tecnico,
        "SIM-T1",
        "inst-t",
        FIRST,
        NOW + 1,
    );

    let collega = |broker: &mut Broker,
                   token: &Id,
                   key: &SoftKey,
                   inst: &SoftKey,
                   cert: &Certificate,
                   serial: &str,
                   install: &str,
                   first: &str,
                   second: &str,
                   now: u64|
     -> (Id, [u8; 32]) {
        let mut session_id = [0u8; 16];
        random_bytes(&mut session_id).unwrap();
        let mut ephemeral = [0u8; 32];
        random_bytes(&mut ephemeral).unwrap();
        let cert_b = cert.to_bytes().unwrap();
        let nonce = broker.connect_challenge(token, now).unwrap();
        let first_c = SecretCode(first.into());
        let second_c = SecretCode(second.into());
        let claim = ConnectClaim {
            message: "ConnectRequest".into(),
            version: 1,
            role: ConnectRole::Technician,
            key_serial: serial.into(),
            install_id: install.into(),
            session: hex(&session_id),
            nonce,
            fields: connect_fields(
                &first_c,
                &second_c,
                &cert_b,
                &ephemeral,
                ters_industry_proto::Profile::FULL,
            ),
        };
        let (hw, inst_sig) = firma(key, inst, &claim);
        broker
            .connect_request(
                ConnectOffer {
                    token,
                    first: &first_c,
                    second: &second_c,
                    install_id: install,
                    nonce: &nonce,
                    hw_sig: &hw,
                    install_sig: &inst_sig,
                    session_id,
                    cert: &cert_b,
                    ephemeral,
                    requested: ters_industry_proto::Profile::FULL,
                },
                now,
            )
            .unwrap();
        (session_id, ephemeral)
    };
    let (sid1, eph1) = collega(
        &mut broker,
        &tt,
        &tecnico,
        &inst_tecnico,
        &cert_tecnico,
        "SIM-T1",
        "inst-t",
        FIRST,
        SECOND,
        NOW + 2,
    );
    let cert_c = cert_cliente.to_bytes().unwrap();
    let mut eph_c = [0u8; 32];
    random_bytes(&mut eph_c).unwrap();
    let nonce = broker.connect_challenge(&tc, NOW + 3).unwrap();
    let grant = ConsentGrant::COMPLETE;
    let claim = ConnectClaim {
        message: "ConsentResponse".into(),
        version: 1,
        role: ConnectRole::Customer,
        key_serial: "SIM-1".into(),
        install_id: "inst-c".into(),
        session: hex(&sid1),
        nonce,
        fields: consent_fields(true, &eph1, &eph_c, &cert_c, grant),
    };
    let (hw, inst) = firma(&cliente, &inst_cliente, &claim);
    broker
        .consent_response(
            ConsentOffer {
                token: &tc,
                session_id: sid1,
                accept: true,
                grant,
                cert: &cert_c,
                ephemeral: eph_c,
                install_id: "inst-c",
                nonce: &nonce,
                hw_sig: &hw,
                install_sig: &inst,
            },
            NOW + 3,
        )
        .unwrap();

    const FIRST2: &str = "MNPQRSTU";
    const SECOND2: &str = "WXYZ2345";
    registra(&mut broker, FIRST2, NOW + 4);
    lookup(
        &mut broker,
        &tt2,
        &tecnico2,
        &inst_tecnico2,
        "SIM-T2",
        "inst-t2",
        FIRST2,
        NOW + 5,
    );
    let (sid2, eph2) = collega(
        &mut broker,
        &tt2,
        &tecnico2,
        &inst_tecnico2,
        &cert_tecnico2,
        "SIM-T2",
        "inst-t2",
        FIRST2,
        SECOND2,
        NOW + 6,
    );
    let mut eph_c2 = [0u8; 32];
    random_bytes(&mut eph_c2).unwrap();
    let nonce = broker.connect_challenge(&tc, NOW + 7).unwrap();
    let claim = ConnectClaim {
        message: "ConsentResponse".into(),
        version: 1,
        role: ConnectRole::Customer,
        key_serial: "SIM-1".into(),
        install_id: "inst-c".into(),
        session: hex(&sid2),
        nonce,
        fields: consent_fields(true, &eph2, &eph_c2, &cert_c, grant),
    };
    let hw = cliente
        .sign(
            ters_industry_core_crypto::Domain::PresenceChallenge,
            &claim.encode(),
        )
        .unwrap();
    let inst = claim.sign(&inst_cliente).unwrap();
    broker
        .consent_response(
            ConsentOffer {
                token: &tc,
                session_id: sid2,
                accept: true,
                grant,
                cert: &cert_c,
                ephemeral: eph_c2,
                install_id: "inst-c",
                nonce: &nonce,
                hw_sig: &hw,
                install_sig: &inst,
            },
            NOW + 7,
        )
        .unwrap();
    let party = broker.list_party(&tc, &sid1, NOW + 8).unwrap();
    assert_eq!(party.participants.len(), 2);
    let names: Vec<_> = party.participants.iter().map(|p| p.name.as_str()).collect();
    assert!(names.contains(&"Mario Rossi"));
    assert!(names.contains(&"Anna Bianchi"));
    assert_eq!(party.responsible, Some(sid1));
}

#[test]
fn annulla_prima_del_consenso_rifiuta_il_consenso() {
    let mut m = mondo();
    let tc = login(&mut m.broker, &m.cliente, &m.cert_cliente, NOW);
    let tt = login(&mut m.broker, &m.tecnico, &m.cert_tecnico, NOW);
    registra(&mut m, &tc, NOW);
    lookup(&mut m, &tt, NOW + 1);
    let (session, eph, _) = collega(&mut m, &tt, NOW + 2);
    m.broker.connect_cancel(&tt, &session, NOW + 3).unwrap();
    let cert = m.cert_cliente.to_bytes().unwrap();
    let mut ephemeral = [0u8; 32];
    random_bytes(&mut ephemeral).unwrap();
    let nonce = m.broker.connect_challenge(&tc, NOW + 3).unwrap();
    let grant = ConsentGrant::COMPLETE;
    let claim = ConnectClaim {
        message: "ConsentResponse".into(),
        version: 1,
        role: ConnectRole::Customer,
        key_serial: "SIM-1".into(),
        install_id: "inst-c".into(),
        session: hex(&session),
        nonce,
        fields: consent_fields(true, &eph, &ephemeral, &cert, grant),
    };
    let (hw, inst) = firma(&m.cliente, &m.inst_cliente, &claim);
    assert!(
        m.broker
            .consent_response(
                ConsentOffer {
                    token: &tc,
                    session_id: session,
                    accept: true,
                    grant,
                    cert: &cert,
                    ephemeral,
                    install_id: "inst-c",
                    nonce: &nonce,
                    hw_sig: &hw,
                    install_sig: &inst,
                },
                NOW + 3,
            )
            .is_err()
    );
    assert!(matches!(
        m.broker.connect_state(&tt, &session, NOW + 3).unwrap(),
        ConnectWait::Rejected
    ));
}

#[test]
fn annulla_dopo_consenso_vince_se_il_tecnico_non_e_entrato() {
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
        true,
        ConsentGrant::COMPLETE,
        NOW + 3,
    );
    m.broker.connect_cancel(&tt, &session, NOW + 4).unwrap();
    assert!(matches!(
        m.broker.connect_state(&tt, &session, NOW + 4).unwrap(),
        ConnectWait::Rejected
    ));
    assert_eq!(
        m.broker.authorize_join(&session, 2, &tt, NOW + 4),
        Err(BrokerError::JoinDenied)
    );
    m.broker
        .authorize_join(&session, 1, &tc, NOW + 4)
        .unwrap_err();
}

#[test]
fn manutenzione_rifiuta_nuova_assistenza_e_lascia_chiudere() {
    let mut m = mondo();
    let tc = login(&mut m.broker, &m.cliente, &m.cert_cliente, NOW);
    registra(&mut m, &tc, NOW);
    m.broker.set_manutenzione(true);
    let ch = m.broker.login_challenge(NOW + 1).unwrap();
    let sig = m
        .tecnico
        .sign(ters_industry_core_crypto::Domain::TechLogin, &ch)
        .unwrap();
    let refused = m.broker.handle_api(
        ApiRequest::Login {
            cert: m.cert_tecnico.to_bytes().unwrap(),
            challenge: ch,
            sig,
            machine: None,
        },
        NOW + 1,
    );
    match refused {
        ApiResponse::Error(e) => assert!(e.contains("TERS Industry"), "{e}"),
        other => panic!("atteso rifiuto, trovato {other:?}"),
    }
    m.broker.set_manutenzione(false);
    let tt = login(&mut m.broker, &m.tecnico, &m.cert_tecnico, NOW + 2);
    lookup(&mut m, &tt, NOW + 2);
}

fn consenso_esito(
    m: &mut Mondo,
    token: &Id,
    session_id: Id,
    tech_eph: [u8; 32],
    now: u64,
) -> Result<(), BrokerError> {
    let cert = m.cert_cliente.to_bytes().unwrap();
    let mut ephemeral = [0u8; 32];
    random_bytes(&mut ephemeral).unwrap();
    let nonce = m.broker.connect_challenge(token, now).unwrap();
    let grant = ConsentGrant::COMPLETE;
    let claim = ConnectClaim {
        message: "ConsentResponse".into(),
        version: 1,
        role: ConnectRole::Customer,
        key_serial: "SIM-1".into(),
        install_id: "inst-c".into(),
        session: hex(&session_id),
        nonce,
        fields: consent_fields(true, &tech_eph, &ephemeral, &cert, grant),
    };
    let (hw, inst) = firma(&m.cliente, &m.inst_cliente, &claim);
    m.broker.consent_response(
        ConsentOffer {
            token,
            session_id,
            accept: true,
            grant,
            cert: &cert,
            ephemeral,
            install_id: "inst-c",
            nonce: &nonce,
            hw_sig: &hw,
            install_sig: &inst,
        },
        now,
    )?;
    Ok(())
}

#[test]
fn ripresa_riuscita_chiede_ancora_la_risposta_firmata() {
    let mut m = mondo();
    let tc = login(&mut m.broker, &m.cliente, &m.cert_cliente, NOW);
    let tt = login(&mut m.broker, &m.tecnico, &m.cert_tecnico, NOW);
    registra(&mut m, &tc, NOW);
    lookup(&mut m, &tt, NOW + 1);
    let (session, eph, _) = collega(&mut m, &tt, NOW + 2);
    assert_eq!(
        m.broker.authorize_join(&session, 1, &tc, NOW + 2),
        Err(BrokerError::JoinDenied)
    );
    consenso_esito(&mut m, &tc, session, eph, NOW + 3).unwrap();
    m.broker.authorize_join(&session, 1, &tc, NOW + 4).unwrap();
    m.broker.close_session(&tt, &session, NOW + 5).unwrap();

    let nonce = m.broker.connect_challenge(&tc, NOW + 6).unwrap();
    let claim = ConnectClaim {
        message: "RegisterCode".into(),
        version: 1,
        role: ConnectRole::Customer,
        key_serial: "SIM-1".into(),
        install_id: "inst-c".into(),
        session: String::new(),
        nonce,
        fields: vec!["K7M4X9PS".into(), String::new()],
    };
    let (hw, inst) = firma(&m.cliente, &m.inst_cliente, &claim);
    m.broker
        .register_code(
            &tc,
            &SecretCode("K7M4X9PS".into()),
            "inst-c",
            &nonce,
            &hw,
            &inst,
            NOW + 6,
        )
        .unwrap();
    let nonce = m.broker.connect_challenge(&tt, NOW + 7).unwrap();
    let claim = ConnectClaim {
        message: "LookupCode".into(),
        version: 1,
        role: ConnectRole::Technician,
        key_serial: "SIM-T1".into(),
        install_id: "inst-t".into(),
        session: String::new(),
        nonce,
        fields: vec!["K7M4X9PS".into(), String::new()],
    };
    let (hw, inst) = firma(&m.tecnico, &m.inst_tecnico, &claim);
    m.broker
        .lookup_code(
            &tt,
            &SecretCode("K7M4X9PS".into()),
            "inst-t",
            &nonce,
            &hw,
            &inst,
            NOW + 7,
        )
        .unwrap();
    let mut session2 = [0u8; 16];
    random_bytes(&mut session2).unwrap();
    let mut ephemeral = [0u8; 32];
    random_bytes(&mut ephemeral).unwrap();
    let cert = m.cert_tecnico.to_bytes().unwrap();
    let nonce = m.broker.connect_challenge(&tt, NOW + 8).unwrap();
    let first = SecretCode("K7M4X9PS".into());
    let second = SecretCode("ABCDEFGJ".into());
    let claim = ConnectClaim {
        message: "ConnectRequest".into(),
        version: 1,
        role: ConnectRole::Technician,
        key_serial: "SIM-T1".into(),
        install_id: "inst-t".into(),
        session: hex(&session2),
        nonce,
        fields: connect_fields(
            &first,
            &second,
            &cert,
            &ephemeral,
            ters_industry_proto::Profile::FULL,
        ),
    };
    let (hw, inst) = firma(&m.tecnico, &m.inst_tecnico, &claim);
    m.broker
        .connect_request(
            ConnectOffer {
                token: &tt,
                first: &first,
                second: &second,
                install_id: "inst-t",
                nonce: &nonce,
                hw_sig: &hw,
                install_sig: &inst,
                session_id: session2,
                cert: &cert,
                ephemeral,
                requested: ters_industry_proto::Profile::FULL,
            },
            NOW + 8,
        )
        .unwrap();
    assert_eq!(
        m.broker.authorize_join(&session2, 1, &tc, NOW + 8),
        Err(BrokerError::JoinDenied)
    );
    consenso_esito(&mut m, &tc, session2, ephemeral, NOW + 9).unwrap();
    m.broker
        .authorize_join(&session2, 1, &tc, NOW + 10)
        .unwrap();
}

#[test]
fn ripresa_con_disco_non_scrivibile_si_rifiuta() {
    let mut m = mondo();
    let tc = login(&mut m.broker, &m.cliente, &m.cert_cliente, NOW);
    let tt = login(&mut m.broker, &m.tecnico, &m.cert_tecnico, NOW);
    registra(&mut m, &tc, NOW);
    lookup(&mut m, &tt, NOW + 1);
    let (session, eph, _) = collega(&mut m, &tt, NOW + 2);
    m.broker.segna_disco_guasto();
    let err = consenso_esito(&mut m, &tc, session, eph, NOW + 3).unwrap_err();
    let testo = err.to_string();
    assert!(
        testo.contains("TERS Industry")
            || testo.to_lowercase().contains("disco")
            || testo.contains("audit")
            || testo.contains("log"),
        "{testo}"
    );
    assert_eq!(
        m.broker.authorize_join(&session, 1, &tc, NOW + 4),
        Err(BrokerError::JoinDenied)
    );
}

#[test]
fn consenso_oltre_il_chiesto_si_rifiuta() {
    let mut m = mondo();
    let tc = login(&mut m.broker, &m.cliente, &m.cert_cliente, NOW);
    let tt = login(&mut m.broker, &m.tecnico, &m.cert_tecnico, NOW);
    registra(&mut m, &tc, NOW);
    lookup(&mut m, &tt, NOW + 1);
    let mut session_id = [0u8; 16];
    random_bytes(&mut session_id).unwrap();
    let mut ephemeral = [0u8; 32];
    random_bytes(&mut ephemeral).unwrap();
    let cert = m.cert_tecnico.to_bytes().unwrap();
    let nonce = m.broker.connect_challenge(&tt, NOW + 2).unwrap();
    let first = SecretCode(FIRST.into());
    let second = SecretCode(SECOND.into());
    let asked = Profile::VIEW_ONLY;
    let claim = ConnectClaim {
        message: "ConnectRequest".into(),
        version: 1,
        role: ConnectRole::Technician,
        key_serial: "SIM-T1".into(),
        install_id: "inst-t".into(),
        session: hex(&session_id),
        nonce,
        fields: connect_fields(&first, &second, &cert, &ephemeral, asked),
    };
    let (hw, inst) = firma(&m.tecnico, &m.inst_tecnico, &claim);
    m.broker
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
                requested: asked,
            },
            NOW + 2,
        )
        .unwrap();
    let pending = m.broker.pending_connect(&tc, NOW + 2).unwrap().unwrap();
    assert_eq!(pending.requested, asked);
    let cert_c = m.cert_cliente.to_bytes().unwrap();
    let mut customer_eph = [0u8; 32];
    random_bytes(&mut customer_eph).unwrap();
    let nonce = m.broker.connect_challenge(&tc, NOW + 3).unwrap();
    let grant = ConsentGrant::COMPLETE;
    let claim = ConnectClaim {
        message: "ConsentResponse".into(),
        version: 1,
        role: ConnectRole::Customer,
        key_serial: "SIM-1".into(),
        install_id: "inst-c".into(),
        session: hex(&session_id),
        nonce,
        fields: consent_fields(true, &ephemeral, &customer_eph, &cert_c, grant),
    };
    let (hw, inst) = firma(&m.cliente, &m.inst_cliente, &claim);
    let err = m
        .broker
        .consent_response(
            ConsentOffer {
                token: &tc,
                session_id,
                accept: true,
                grant,
                cert: &cert_c,
                ephemeral: customer_eph,
                install_id: "inst-c",
                nonce: &nonce,
                hw_sig: &hw,
                install_sig: &inst,
            },
            NOW + 3,
        )
        .unwrap_err();
    assert_eq!(err, BrokerError::DecisionMismatch);
}

#[test]
fn altro_tecnico_non_entra_nella_ripresa() {
    let mut m = mondo();
    let tc = login(&mut m.broker, &m.cliente, &m.cert_cliente, NOW);
    let tt = login(&mut m.broker, &m.tecnico, &m.cert_tecnico, NOW);
    registra(&mut m, &tc, NOW);
    lookup(&mut m, &tt, NOW + 1);
    let (session, eph, _) = collega(&mut m, &tt, NOW + 2);
    consenso_esito(&mut m, &tc, session, eph, NOW + 3).unwrap();
    assert_eq!(
        m.broker.authorize_join(&session, 2, &tc, NOW + 4),
        Err(BrokerError::WrongRole)
    );
    assert!(m.broker.authorize_join(&session, 2, &tt, NOW + 4).is_ok());
}

/// Il codice letto un secondo dopo `poi`: è l'invito di un collega?
fn e_un_invito(poi: u64) -> bool {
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
        true,
        ConsentGrant::VIEW_ONLY,
        NOW + 3,
    );

    let invite = "NPQR2345";
    let nonce = m.broker.connect_challenge(&tc, poi).unwrap();
    let claim = ConnectClaim {
        message: "RegisterCode".into(),
        version: 1,
        role: ConnectRole::Customer,
        key_serial: "SIM-1".into(),
        install_id: "inst-c".into(),
        session: String::new(),
        nonce,
        fields: vec![invite.into(), String::new()],
    };
    let (hw, inst) = firma(&m.cliente, &m.inst_cliente, &claim);
    m.broker
        .register_code(
            &tc,
            &SecretCode(invite.into()),
            "inst-c",
            &nonce,
            &hw,
            &inst,
            poi,
        )
        .unwrap();
    let nonce = m.broker.connect_challenge(&tt, poi + 1).unwrap();
    let claim = ConnectClaim {
        message: "LookupCode".into(),
        version: 1,
        role: ConnectRole::Technician,
        key_serial: "SIM-T1".into(),
        install_id: "inst-t".into(),
        session: String::new(),
        nonce,
        fields: vec![invite.into(), String::new()],
    };
    let (hw, inst) = firma(&m.tecnico, &m.inst_tecnico, &claim);
    let (_, _, expires, colleague) = m
        .broker
        .lookup_code(
            &tt,
            &SecretCode(invite.into()),
            "inst-t",
            &nonce,
            &hw,
            &inst,
            poi + 1,
        )
        .unwrap();
    assert!(expires > poi + 1);
    colleague
}

#[test]
fn codice_durante_la_sessione_e_invito_del_collega() {
    assert!(e_un_invito(NOW + 4));
    // Programma del cliente chiuso di colpo: il codice dopo è un'assistenza nuova.
    assert!(!e_un_invito(NOW + 40));
}

/// Assistenza accettata, senza PC ancora entrati.
fn accettata(m: &mut Mondo) -> (Id, Id, Id) {
    let tc = login(&mut m.broker, &m.cliente, &m.cert_cliente, NOW);
    let tt = login(&mut m.broker, &m.tecnico, &m.cert_tecnico, NOW);
    registra(m, &tc, NOW);
    lookup(m, &tt, NOW + 1);
    let (session, eph, _) = collega(m, &tt, NOW + 2);
    consenso(m, &tc, session, eph, true, ConsentGrant::COMPLETE, NOW + 3);
    (session, tc, tt)
}

fn voce(b: &Broker, nome: &str, now: u64) -> String {
    b.health_view(now)
        .into_iter()
        .find(|(k, _)| k == nome)
        .unwrap()
        .1
}

#[test]
fn accettata_non_vuol_dire_collegata_e_ogni_pc_conta_da_solo() {
    let mut m = mondo();
    let (id, tc, tt) = accettata(&mut m);
    let stato = |m: &Mondo, t: u64| m.broker.assistenze_aperte(t)[0].stato.clone();
    assert!(stato(&m, NOW + 3).contains("in attesa dei due PC"));
    m.broker.authorize_join(&id, 1, &tc, NOW + 4).unwrap();
    assert!(stato(&m, NOW + 4).contains("manca il tecnico"));
    m.broker.authorize_join(&id, 2, &tt, NOW + 5).unwrap();
    m.broker.session_pulse(&tc, &id, NOW + 6).unwrap();
    m.broker.session_pulse(&tt, &id, NOW + 6).unwrap();
    let s = stato(&m, NOW + 7);
    assert!(
        s.contains("macchina risponde") && s.contains("tecnico risponde"),
        "{s}"
    );
    // Batte solo il tecnico: la macchina risulta muta, l'altro no.
    m.broker.session_pulse(&tt, &id, NOW + 100).unwrap();
    let s = stato(&m, NOW + 101);
    assert!(s.contains("macchina senza segnali da 95 s"), "{s}");
    assert!(s.contains("tecnico risponde"), "{s}");
    assert_eq!(voce(&m.broker, "macchine in assistenza", NOW + 101), "1");
    assert!(voce(&m.broker, "posti occupati", NOW + 101).starts_with("1 su 100"));
    m.broker.close_session(&tt, &id, NOW + 102).unwrap();
    assert!(m.broker.assistenze_aperte(NOW + 102).is_empty());
}

#[test]
fn il_posto_si_libera_anche_se_nessuno_chiama() {
    let mut m = mondo();
    let (id, tc, tt) = accettata(&mut m);
    m.broker.authorize_join(&id, 1, &tc, NOW + 4).unwrap();
    m.broker.authorize_join(&id, 2, &tt, NOW + 4).unwrap();
    m.broker.giro(NOW + 4 + ABANDON_DEFAULT);
    assert_eq!(m.broker.assistenze_aperte(NOW).len(), 1);
    m.broker.giro(NOW + 5 + ABANDON_DEFAULT);
    assert!(m.broker.assistenze_aperte(NOW).is_empty());
}

#[test]
fn risposta_tardiva_non_cambia_l_esito() {
    let mut m = mondo();
    let tc = login(&mut m.broker, &m.cliente, &m.cert_cliente, NOW);
    let tt = login(&mut m.broker, &m.tecnico, &m.cert_tecnico, NOW);
    registra(&mut m, &tc, NOW);
    lookup(&mut m, &tt, NOW + 1);
    let (session, eph, _) = collega(&mut m, &tt, NOW + 2);
    let tardi = NOW + 2 + DECISION_TIMEOUT + 1;
    let esito = consenso_esito(&mut m, &tc, session, eph, tardi);
    assert!(esito.is_err());
    assert_eq!(
        m.broker.connect_state(&tt, &session, tardi).unwrap(),
        ConnectWait::TimedOut
    );
    assert!(m.broker.assistenze_aperte(tardi).is_empty());
}

#[test]
fn chiave_conosciuta_non_vuol_dire_collegata() {
    let mut m = mondo();
    let vista = |m: &Mondo, now| m.broker.chiavi_view(now)[0].contatto.clone();
    assert!(vista(&m, NOW).contains("nessun contatto"));
    login(&mut m.broker, &m.cliente, &m.cert_cliente, NOW + 5);
    assert!(vista(&m, NOW + 6).contains("ultimo contatto"));
}
