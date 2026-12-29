//! Prove della sessione condivisa: due tecnici insieme, caccia, tetto di 3.
#![allow(clippy::unwrap_used, missing_docs)]

use ters_industry_core_crypto::{Domain, Signer, SoftKey, hex, random_bytes};
use ters_industry_proto::*;
use ters_industry_server::collegamento::{
    ConnectOffer, ConsentOffer, connect_fields, consent_fields,
};
use ters_industry_server::*;

const NOW: u64 = 1_800_000_000;
const DAY: u64 = 86_400;
const FIRST: &str = "K7M4X9PR";
const SECOND: &str = "ABCDEFGH";

struct CertSpec<'a> {
    kind: CertKind,
    key: &'a SoftKey,
    subject: &'a str,
    org: &'a str,
    customers: &'a [&'a str],
    serial: u8,
    key_serial: &'a str,
}

fn cert(ca: &SoftKey, spec: CertSpec<'_>) -> Certificate {
    Certificate::issue(
        CertBody {
            v: FORMAT_VERSION,
            env: Env::Dev,
            kind: spec.kind,
            serial: [spec.serial; 16],
            subject: spec.subject.into(),
            person_id: "prs-stabile".into(),
            organization: spec.org.into(),
            company: String::new(),
            customers: spec.customers.iter().map(|s| s.to_string()).collect(),
            key_serial: spec.key_serial.into(),
            public_key: spec.key.public_key().to_sec1(),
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

struct Mondo {
    ca: SoftKey,
    broker: Broker,
    cliente: SoftKey,
    tecnico: SoftKey,
    collega: SoftKey,
    inst_cliente: SoftKey,
    inst_tecnico: SoftKey,
    inst_collega: SoftKey,
    cert_m: Certificate,
    cert_t: Certificate,
    cert_c: Certificate,
    assoc: String,
}

fn mondo() -> Mondo {
    let ca = SoftKey::generate().unwrap();
    let anchor = TrustAnchor::new(Env::Dev, &ca.public_key());
    let crl = RevocationList::issue(Env::Dev, vec![], NOW - 60, NOW + 7 * DAY, &ca).unwrap();
    let mut broker = Broker::new(anchor, crl);
    let cliente = SoftKey::generate().unwrap();
    let tecnico = SoftKey::generate().unwrap();
    let collega = SoftKey::generate().unwrap();
    let inst_cliente = SoftKey::generate().unwrap();
    let inst_tecnico = SoftKey::generate().unwrap();
    let inst_collega = SoftKey::generate().unwrap();
    let cert_m = cert(
        &ca,
        CertSpec {
            kind: CertKind::Machine,
            key: &cliente,
            subject: "MAC-0001",
            org: "Cliente Srl",
            customers: &[],
            serial: 1,
            key_serial: "SIM-1",
        },
    );
    broker.register_machine(cert_m.clone(), NOW).unwrap();
    let cert_t = cert(
        &ca,
        CertSpec {
            kind: CertKind::Technician,
            key: &tecnico,
            subject: "Mario Rossi",
            org: "Tecnico TERS Industry",
            customers: &["Cliente Srl"],
            serial: 2,
            key_serial: "SIM-T1",
        },
    );
    let cert_c = cert(
        &ca,
        CertSpec {
            kind: CertKind::Technician,
            key: &collega,
            subject: "Luca Bianchi",
            org: "Tecnico TERS Industry",
            customers: &["Cliente Srl"],
            serial: 3,
            key_serial: "SIM-T2",
        },
    );
    let assoc = format!(
        "macchina|MAC-0001|SIM-1|inst-c|{}|approvata\ntecnico|Mario Rossi|SIM-T1|inst-t|{}|approvata\ntecnico|Luca Bianchi|SIM-T2|inst-t2|{}|approvata\nautorizza|Mario Rossi|Cliente Srl\nautorizza|Luca Bianchi|Cliente Srl\n",
        hex(&inst_cliente.public_key().to_sec1()),
        hex(&inst_tecnico.public_key().to_sec1()),
        hex(&inst_collega.public_key().to_sec1())
    );
    broker.load_associazioni(&assoc).unwrap();
    Mondo {
        ca,
        broker,
        cliente,
        tecnico,
        collega,
        inst_cliente,
        inst_tecnico,
        inst_collega,
        cert_m,
        cert_t,
        cert_c,
        assoc,
    }
}

fn firma(hw: &SoftKey, inst: &SoftKey, claim: &ConnectClaim) -> (Vec<u8>, Vec<u8>) {
    (claim.sign(hw).unwrap(), claim.sign(inst).unwrap())
}

fn registra(m: &mut Mondo, token: &Id, code: &str, now: u64) {
    let nonce = m.broker.connect_challenge(token, now).unwrap();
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
    let (hw, inst) = firma(&m.cliente, &m.inst_cliente, &claim);
    m.broker
        .register_code(
            token,
            &SecretCode(code.into()),
            "inst-c",
            &nonce,
            &hw,
            &inst,
            now,
        )
        .unwrap();
}

fn entra(m: &mut Mondo, token: &Id, who: &str, first: &str, now: u64) -> (Id, [u8; 32]) {
    let (serial, install) = if who == "tecnico" {
        ("SIM-T1", "inst-t")
    } else {
        ("SIM-T2", "inst-t2")
    };
    let nonce = m.broker.connect_challenge(token, now).unwrap();
    let claim = ConnectClaim {
        message: "LookupCode".into(),
        version: 1,
        role: ConnectRole::Technician,
        key_serial: serial.into(),
        install_id: install.into(),
        session: String::new(),
        nonce,
        fields: vec![first.into(), String::new()],
    };
    let (hw, inst_sig) = if who == "tecnico" {
        firma(&m.tecnico, &m.inst_tecnico, &claim)
    } else {
        firma(&m.collega, &m.inst_collega, &claim)
    };
    m.broker
        .lookup_code(
            token,
            &SecretCode(first.into()),
            install,
            &nonce,
            &hw,
            &inst_sig,
            now,
        )
        .unwrap();
    let mut session_id = [0u8; 16];
    random_bytes(&mut session_id).unwrap();
    let mut ephemeral = [0u8; 32];
    random_bytes(&mut ephemeral).unwrap();
    let cert_b = if who == "tecnico" {
        m.cert_t.to_bytes().unwrap()
    } else {
        m.cert_c.to_bytes().unwrap()
    };
    let nonce = m.broker.connect_challenge(token, now).unwrap();
    let first_c = SecretCode(first.into());
    let second_c = SecretCode(SECOND.into());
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
    let (hw, inst_sig) = if who == "tecnico" {
        firma(&m.tecnico, &m.inst_tecnico, &claim)
    } else {
        firma(&m.collega, &m.inst_collega, &claim)
    };
    m.broker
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
}

fn consenso(m: &mut Mondo, token: &Id, session_id: Id, tech_eph: [u8; 32], now: u64) {
    let cert = m.cert_m.to_bytes().unwrap();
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
    m.broker
        .consent_response(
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
        )
        .unwrap();
}

fn sessione_aperta(m: &mut Mondo) -> (Id, Id, Id) {
    let t = login(&mut m.broker, &m.tecnico, &m.cert_t);
    let mt = login(&mut m.broker, &m.cliente, &m.cert_m);
    registra(m, &mt, FIRST, NOW);
    let (id, eph) = entra(m, &t, "tecnico", FIRST, NOW + 1);
    consenso(m, &mt, id, eph, NOW + 2);
    (t, mt, id)
}

fn invita_collega(m: &mut Mondo, mt: &Id, now: u64) -> (Id, Id) {
    let tc = login(&mut m.broker, &m.collega, &m.cert_c);
    registra(m, mt, "MNPQRSTU", now);
    let (child, eph) = entra(m, &tc, "collega", "MNPQRSTU", now + 1);
    consenso(m, mt, child, eph, now + 2);
    (tc, child)
}

#[test]
fn due_tecnici_insieme_e_caccia() {
    let mut m = mondo();
    let (t, mt, id) = sessione_aperta(&mut m);
    assert!(m.broker.create_invite(&t, &id, NOW + 2).is_err());
    assert!(
        m.broker
            .join_invite(
                &t,
                &format!("{}ABC", ters_industry_proto::INVITE_PREFIX),
                NOW + 2
            )
            .is_err()
    );
    let (tc, child) = invita_collega(&mut m, &mt, NOW + 3);
    let party = m.broker.list_party(&mt, &id, NOW + 6).unwrap();
    assert_eq!(party.participants.len(), 2);
    assert_eq!(
        party.responsible,
        Some(id),
        "il primo tecnico è responsabile"
    );
    // Un tecnico non toglie un collega.
    assert!(
        m.broker
            .party_action(&tc, &id, PartyOp::Kick { session: id }, NOW + 7)
            .is_err()
    );
    m.broker
        .party_action(&mt, &id, PartyOp::Kick { session: child }, NOW + 12)
        .unwrap();
    let party = m.broker.list_party(&mt, &id, NOW + 13).unwrap();
    assert_eq!(party.participants.len(), 1);
    assert_eq!(
        m.broker.authorize_join(&child, 2, &tc, NOW + 14),
        Err(BrokerError::JoinDenied)
    );
    let again = m
        .broker
        .party_action(&mt, &id, PartyOp::Kick { session: child }, NOW + 15)
        .unwrap();
    assert_eq!(again.participants.len(), 1);
}

#[test]
fn passa_solo_il_responsabile_e_nessuno_esce() {
    let mut m = mondo();
    let (t, mt, id) = sessione_aperta(&mut m);
    let (tc, child) = invita_collega(&mut m, &mt, NOW + 3);
    let passa = |m: &mut Mondo, chi: &Id, to: Id, now: u64| {
        m.broker
            .party_action(chi, &id, PartyOp::Handover { to }, now)
    };
    // Il collega non se la prende, il cliente non la assegna, un estraneo non la riceve.
    assert!(passa(&mut m, &tc, child, NOW + 6).is_err());
    assert!(passa(&mut m, &mt, child, NOW + 6).is_err());
    assert!(passa(&mut m, &t, [9; 16], NOW + 6).is_err());
    assert!(passa(&mut m, &t, id, NOW + 6).is_err(), "a sé stesso no");
    let v = passa(&mut m, &t, child, NOW + 7).unwrap();
    assert_eq!(v.responsible, Some(child));
    assert_eq!(v.participants.len(), 2, "nessuno esce");
    assert!(m.broker.authorize_join(&id, 2, &t, NOW + 8).is_ok());
    assert!(m.broker.authorize_join(&child, 2, &tc, NOW + 8).is_ok());
    // Chi l'ha ceduta non la passa più.
    assert!(passa(&mut m, &t, child, NOW + 9).is_err());
    assert!(m.broker.log().iter().any(|e| {
        e.what
            .contains("Mario Rossi passa la responsabilità a Luca Bianchi")
    }));
}

#[test]
fn se_il_responsabile_esce_resta_un_responsabile() {
    let mut m = mondo();
    let (t, mt, id) = sessione_aperta(&mut m);
    let (_tc, child) = invita_collega(&mut m, &mt, NOW + 3);
    m.broker
        .party_action(&t, &id, PartyOp::Handover { to: child }, NOW + 6)
        .unwrap();
    // Il cliente toglie il collega diventato responsabile.
    let v = m
        .broker
        .party_action(&mt, &id, PartyOp::Kick { session: child }, NOW + 7)
        .unwrap();
    assert_eq!(v.responsible, Some(id));
    assert_eq!(v.participants.len(), 1);
}

struct Altro<'a> {
    mt: &'a Id,
    nome: &'a str,
    serial_n: u8,
    key_serial: &'a str,
    install: &'a str,
    code: &'a str,
    now: u64,
}

fn entra_altro(m: &mut Mondo, altro: Altro<'_>) -> Result<Id, BrokerError> {
    let Altro {
        mt,
        nome,
        serial_n,
        key_serial,
        install,
        code,
        now,
    } = altro;
    let key = SoftKey::generate().unwrap();
    let inst = SoftKey::generate().unwrap();
    let c = cert(
        &m.ca,
        CertSpec {
            kind: CertKind::Technician,
            key: &key,
            subject: nome,
            org: "Tecnico TERS Industry",
            customers: &["Cliente Srl"],
            serial: serial_n,
            key_serial,
        },
    );
    m.assoc.push_str(&format!(
        "tecnico|{nome}|{key_serial}|{install}|{}|approvata\nautorizza|{nome}|Cliente Srl\n",
        hex(&inst.public_key().to_sec1())
    ));
    m.broker.load_associazioni(&m.assoc).unwrap();
    let tok = login(&mut m.broker, &key, &c);
    registra(m, mt, code, now);
    let nonce = m.broker.connect_challenge(&tok, now + 1).unwrap();
    let claim = ConnectClaim {
        message: "LookupCode".into(),
        version: 1,
        role: ConnectRole::Technician,
        key_serial: key_serial.into(),
        install_id: install.into(),
        session: String::new(),
        nonce,
        fields: vec![code.into(), String::new()],
    };
    let (hw, inst_sig) = firma(&key, &inst, &claim);
    m.broker.lookup_code(
        &tok,
        &SecretCode(code.into()),
        install,
        &nonce,
        &hw,
        &inst_sig,
        now + 1,
    )?;
    let mut session_id = [0u8; 16];
    random_bytes(&mut session_id).unwrap();
    let mut ephemeral = [0u8; 32];
    random_bytes(&mut ephemeral).unwrap();
    let cert_b = c.to_bytes().unwrap();
    let nonce = m.broker.connect_challenge(&tok, now + 1).unwrap();
    let first_c = SecretCode(code.into());
    let second_c = SecretCode(SECOND.into());
    let claim = ConnectClaim {
        message: "ConnectRequest".into(),
        version: 1,
        role: ConnectRole::Technician,
        key_serial: key_serial.into(),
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
    let (hw, inst_sig) = firma(&key, &inst, &claim);
    m.broker.connect_request(
        ConnectOffer {
            token: &tok,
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
        now + 1,
    )?;
    consenso(m, mt, session_id, ephemeral, now + 2);
    Ok(session_id)
}

#[test]
fn quarto_tecnico_rifiutato() {
    let mut m = mondo();
    let (_t, mt, id) = sessione_aperta(&mut m);
    invita_collega(&mut m, &mt, NOW + 3);
    entra_altro(
        &mut m,
        Altro {
            mt: &mt,
            nome: "Terzo Tecnico",
            serial_n: 4,
            key_serial: "SIM-T3",
            install: "inst-t3",
            code: "QRSTUVWX",
            now: NOW + 6,
        },
    )
    .unwrap();
    let party = m.broker.list_party(&mt, &id, NOW + 9).unwrap();
    assert_eq!(party.participants.len(), 3);
    assert!(
        entra_altro(
            &mut m,
            Altro {
                mt: &mt,
                nome: "Quarto Tecnico",
                serial_n: 5,
                key_serial: "SIM-T4",
                install: "inst-t4",
                code: "YZ234567",
                now: NOW + 10,
            },
        )
        .is_err()
    );
    let party = m.broker.list_party(&mt, &id, NOW + 13).unwrap();
    assert_eq!(party.participants.len(), 3);
}

#[test]
fn codice_invito_andata_e_ritorno() {
    let id = [7u8; 16];
    let text = invite_to_text(&id);
    assert_eq!(invite_from_text(&text), None);
    assert_eq!(
        invite_from_text(&format!("{}ABC", ters_industry_proto::TEXT_PREFIX)),
        None
    );
    assert_eq!(
        invite_from_text(&format!("{}ABC", ters_industry_proto::INVITE_PREFIX)),
        None
    );
}
