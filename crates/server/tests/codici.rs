//! Prove del nuovo codice sul centralino: RAM, associazioni, attacchi.
#![allow(clippy::unwrap_used, missing_docs)]

use ters_industry_core_crypto::{Domain, PublicKey, Signer, SoftKey};
use ters_industry_proto::*;
use ters_industry_server::*;

const NOW: u64 = 1_800_000_000;
const DAY: u64 = 86_400;
const FIRST: &str = "K7M4X9PR";
const SECOND: &str = "ABCDEFGH";

struct Mondo {
    ca: SoftKey,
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
        .load_associazioni(&assoc_text(
            &inst_cliente.public_key(),
            &inst_tecnico.public_key(),
            true,
        ))
        .unwrap();
    Mondo {
        ca,
        broker,
        cliente,
        tecnico,
        inst_cliente,
        inst_tecnico,
        cert_cliente,
        cert_tecnico,
    }
}

fn assoc_text(cli: &PublicKey, tech: &PublicKey, grant: bool) -> String {
    let mut t = format!(
        "macchina|MAC-0001|SIM-1|inst-c|{}|approvata\ntecnico|Mario Rossi|SIM-T1|inst-t|{}|approvata\n",
        ters_industry_core_crypto::hex(&cli.to_sec1()),
        ters_industry_core_crypto::hex(&tech.to_sec1())
    );
    if grant {
        t.push_str("autorizza|Mario Rossi|Cliente Srl\n");
    }
    t
}

fn login(b: &mut Broker, key: &SoftKey, cert: &Certificate, now: u64) -> Id {
    let c = b.login_challenge(now).unwrap();
    let sig = key.sign(Domain::TechLogin, &c).unwrap();
    b.login(cert, c, &sig, now).unwrap()
}

fn claim(
    message: &str,
    role: ConnectRole,
    key_serial: &str,
    install_id: &str,
    nonce: [u8; 32],
    first: &str,
    second: &str,
) -> ConnectClaim {
    ConnectClaim {
        message: message.into(),
        version: 1,
        role,
        key_serial: key_serial.into(),
        install_id: install_id.into(),
        session: String::new(),
        nonce,
        fields: vec![first.into(), second.into()],
    }
}

fn firma(hw: &SoftKey, inst: &SoftKey, claim: &ConnectClaim) -> (Vec<u8>, Vec<u8>) {
    (claim.sign(hw).unwrap(), claim.sign(inst).unwrap())
}

fn registra(m: &mut Mondo, token: &Id, now: u64) {
    let nonce = m.broker.connect_challenge(token, now).unwrap();
    let c = claim(
        "RegisterCode",
        ConnectRole::Customer,
        "SIM-1",
        "inst-c",
        nonce,
        FIRST,
        "",
    );
    let (hw, inst) = firma(&m.cliente, &m.inst_cliente, &c);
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

#[test]
fn registra_prenota_consuma() {
    let mut m = mondo();
    let tc = login(&mut m.broker, &m.cliente, &m.cert_cliente, NOW);
    let tt = login(&mut m.broker, &m.tecnico, &m.cert_tecnico, NOW);
    registra(&mut m, &tc, NOW);
    assert_eq!(m.broker.live_codes(), 1);

    let nonce = m.broker.connect_challenge(&tt, NOW + 1).unwrap();
    let c = claim(
        "LookupCode",
        ConnectRole::Technician,
        "SIM-T1",
        "inst-t",
        nonce,
        FIRST,
        "",
    );
    let (hw, inst) = firma(&m.tecnico, &m.inst_tecnico, &c);
    let (customer, machine, expires, colleague) = m
        .broker
        .lookup_code(
            &tt,
            &SecretCode(FIRST.into()),
            "inst-t",
            &nonce,
            &hw,
            &inst,
            NOW + 1,
        )
        .unwrap();
    assert_eq!(customer, "Cliente Srl");
    assert_eq!(machine, "MAC-0001");
    assert!(expires > NOW + 1);
    assert!(!colleague);

    let nonce = m.broker.connect_challenge(&tt, NOW + 2).unwrap();
    let c = claim(
        "ConnectRequest",
        ConnectRole::Technician,
        "SIM-T1",
        "inst-t",
        nonce,
        FIRST,
        SECOND,
    );
    let (hw, inst) = firma(&m.tecnico, &m.inst_tecnico, &c);
    m.broker
        .connect_code(
            &tt,
            &SecretCode(FIRST.into()),
            &SecretCode(SECOND.into()),
            "inst-t",
            &nonce,
            &hw,
            &inst,
            NOW + 2,
        )
        .unwrap();

    let nonce = m.broker.connect_challenge(&tc, NOW + 3).unwrap();
    let c = claim(
        "ConsumeCode",
        ConnectRole::Customer,
        "SIM-1",
        "inst-c",
        nonce,
        FIRST,
        SECOND,
    );
    let (hw, inst) = firma(&m.cliente, &m.inst_cliente, &c);
    m.broker
        .consume_code(
            &tc,
            &SecretCode(FIRST.into()),
            &SecretCode(SECOND.into()),
            "Mario Rossi",
            "inst-c",
            &nonce,
            &hw,
            &inst,
            NOW + 3,
        )
        .unwrap();
    assert_eq!(m.broker.live_codes(), 0);

    let nonce = m.broker.connect_challenge(&tc, NOW + 4).unwrap();
    let c = claim(
        "ConsumeCode",
        ConnectRole::Customer,
        "SIM-1",
        "inst-c",
        nonce,
        FIRST,
        SECOND,
    );
    let (hw, inst) = firma(&m.cliente, &m.inst_cliente, &c);
    assert!(
        m.broker
            .consume_code(
                &tc,
                &SecretCode(FIRST.into()),
                &SecretCode(SECOND.into()),
                "Mario Rossi",
                "inst-c",
                &nonce,
                &hw,
                &inst,
                NOW + 4,
            )
            .is_err()
    );
}

#[test]
fn secondo_tecnico_non_prende_lo_stesso_codice() {
    let mut m = mondo();
    let tc = login(&mut m.broker, &m.cliente, &m.cert_cliente, NOW);
    let tt = login(&mut m.broker, &m.tecnico, &m.cert_tecnico, NOW);
    registra(&mut m, &tc, NOW);
    let nonce = m.broker.connect_challenge(&tt, NOW + 1).unwrap();
    let c = claim(
        "LookupCode",
        ConnectRole::Technician,
        "SIM-T1",
        "inst-t",
        nonce,
        FIRST,
        "",
    );
    let (hw, inst) = firma(&m.tecnico, &m.inst_tecnico, &c);
    m.broker
        .lookup_code(
            &tt,
            &SecretCode(FIRST.into()),
            "inst-t",
            &nonce,
            &hw,
            &inst,
            NOW + 1,
        )
        .unwrap();
    let nonce = m.broker.connect_challenge(&tt, NOW + 2).unwrap();
    let c = claim(
        "LookupCode",
        ConnectRole::Technician,
        "SIM-T1",
        "inst-t",
        nonce,
        FIRST,
        "",
    );
    let (hw, inst) = firma(&m.tecnico, &m.inst_tecnico, &c);
    let err = m
        .broker
        .lookup_code(
            &tt,
            &SecretCode(FIRST.into()),
            "inst-t",
            &nonce,
            &hw,
            &inst,
            NOW + 2,
        )
        .unwrap_err();
    assert_eq!(err, BrokerError::InvalidCode);
}

#[test]
fn tecnico_non_autorizzato_e_messaggio_unico() {
    let mut m = mondo();
    m.broker
        .load_associazioni(&assoc_text(
            &m.inst_cliente.public_key(),
            &m.inst_tecnico.public_key(),
            false,
        ))
        .unwrap();
    let tc = login(&mut m.broker, &m.cliente, &m.cert_cliente, NOW);
    let tt = login(&mut m.broker, &m.tecnico, &m.cert_tecnico, NOW);
    registra(&mut m, &tc, NOW);
    let nonce = m.broker.connect_challenge(&tt, NOW + 1).unwrap();
    let c = claim(
        "LookupCode",
        ConnectRole::Technician,
        "SIM-T1",
        "inst-t",
        nonce,
        FIRST,
        "",
    );
    let (hw, inst) = firma(&m.tecnico, &m.inst_tecnico, &c);
    let err = m.broker.handle_api(
        ApiRequest::LookupCode {
            token: tt,
            code: SecretCode(FIRST.into()),
            install_id: "inst-t".into(),
            nonce,
            hw_sig: hw,
            install_sig: inst,
        },
        NOW + 1,
    );
    assert_eq!(err, ApiResponse::Error("invalid code".into()));
}

#[test]
fn cinque_errori_bloccano() {
    let mut m = mondo();
    let tt = login(&mut m.broker, &m.tecnico, &m.cert_tecnico, NOW);
    for i in 0..5 {
        let nonce = m.broker.connect_challenge(&tt, NOW + i).unwrap();
        let c = claim(
            "LookupCode",
            ConnectRole::Technician,
            "SIM-T1",
            "inst-t",
            nonce,
            "ZZZZZZZZ",
            "",
        );
        let (hw, inst) = firma(&m.tecnico, &m.inst_tecnico, &c);
        let err = m
            .broker
            .lookup_code(
                &tt,
                &SecretCode("ZZZZZZZZ".into()),
                "inst-t",
                &nonce,
                &hw,
                &inst,
                NOW + i,
            )
            .unwrap_err();
        assert_eq!(err, BrokerError::InvalidCode);
    }
    let nonce = m.broker.connect_challenge(&tt, NOW + 6).unwrap();
    let c = claim(
        "LookupCode",
        ConnectRole::Technician,
        "SIM-T1",
        "inst-t",
        nonce,
        FIRST,
        "",
    );
    let (hw, inst) = firma(&m.tecnico, &m.inst_tecnico, &c);
    let err = m
        .broker
        .lookup_code(
            &tt,
            &SecretCode(FIRST.into()),
            "inst-t",
            &nonce,
            &hw,
            &inst,
            NOW + 6,
        )
        .unwrap_err();
    assert_eq!(err, BrokerError::TooManyAttempts);
}

#[test]
fn registro_senza_codice_e_riavvio_svuota() {
    let mut m = mondo();
    let tc = login(&mut m.broker, &m.cliente, &m.cert_cliente, NOW);
    registra(&mut m, &tc, NOW);
    let log: String = m
        .broker
        .log()
        .iter()
        .map(|e| e.what.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(!log.contains(FIRST));
    assert!(!log.contains("K7M4"));
    let ca_anchor = TrustAnchor::new(Env::Dev, &SoftKey::generate().unwrap().public_key());
    let crl = RevocationList::issue(
        Env::Dev,
        vec![],
        NOW - 60,
        NOW + DAY,
        &SoftKey::generate().unwrap(),
    )
    .unwrap();
    let fresh = Broker::new(ca_anchor, crl);
    assert_eq!(fresh.live_codes(), 0);
}

#[test]
fn firma_con_campo_cambiato_rifiuta() {
    let mut m = mondo();
    let tc = login(&mut m.broker, &m.cliente, &m.cert_cliente, NOW);
    let nonce = m.broker.connect_challenge(&tc, NOW).unwrap();
    let c = claim(
        "RegisterCode",
        ConnectRole::Customer,
        "SIM-1",
        "inst-c",
        nonce,
        FIRST,
        "",
    );
    let (hw, inst) = firma(&m.cliente, &m.inst_cliente, &c);
    assert!(
        m.broker
            .register_code(
                &tc,
                &SecretCode("ABCDEFGH".into()),
                "inst-c",
                &nonce,
                &hw,
                &inst,
                NOW,
            )
            .is_err()
    );
}

#[test]
fn debug_api_non_stampa_il_codice() {
    let req = ApiRequest::LookupCode {
        token: [1; 16],
        code: SecretCode(FIRST.into()),
        install_id: "inst-t".into(),
        nonce: [2; 32],
        hw_sig: vec![3],
        install_sig: vec![4],
    };
    let d = format!("{req:?}");
    assert!(!d.contains(FIRST));
}

fn lookup(
    m: &mut Mondo,
    token: &Id,
    code: &str,
    install_id: &str,
    now: u64,
) -> Result<(String, String, u64, bool), BrokerError> {
    let nonce = m.broker.connect_challenge(token, now).unwrap();
    let c = claim(
        "LookupCode",
        ConnectRole::Technician,
        "SIM-T1",
        install_id,
        nonce,
        code,
        "",
    );
    let (hw, inst) = firma(&m.tecnico, &m.inst_tecnico, &c);
    m.broker.lookup_code(
        token,
        &SecretCode(code.into()),
        install_id,
        &nonce,
        &hw,
        &inst,
        now,
    )
}

#[test]
fn codice_scaduto_revocato_o_gia_usato_e_non_valido() {
    let mut m = mondo();
    let tc = login(&mut m.broker, &m.cliente, &m.cert_cliente, NOW);
    let tt = login(&mut m.broker, &m.tecnico, &m.cert_tecnico, NOW);
    registra(&mut m, &tc, NOW);
    assert_eq!(
        lookup(&mut m, &tt, FIRST, "inst-t", NOW + 3_600).unwrap_err(),
        BrokerError::InvalidCode
    );

    registra(&mut m, &tc, NOW + 3_601);
    let nonce = m.broker.connect_challenge(&tc, NOW + 3_602).unwrap();
    let c = claim(
        "RevokeCode",
        ConnectRole::Customer,
        "SIM-1",
        "inst-c",
        nonce,
        FIRST,
        "",
    );
    let (hw, inst) = firma(&m.cliente, &m.inst_cliente, &c);
    m.broker
        .revoke_code(
            &tc,
            &SecretCode(FIRST.into()),
            "inst-c",
            &nonce,
            &hw,
            &inst,
            NOW + 3_602,
        )
        .unwrap();
    assert_eq!(
        lookup(&mut m, &tt, FIRST, "inst-t", NOW + 3_603).unwrap_err(),
        BrokerError::InvalidCode
    );
}

#[test]
fn pc_non_associato_e_tecnico_bloccato_non_passano() {
    let mut m = mondo();
    let tc = login(&mut m.broker, &m.cliente, &m.cert_cliente, NOW);
    let tt = login(&mut m.broker, &m.tecnico, &m.cert_tecnico, NOW);
    registra(&mut m, &tc, NOW);
    assert_eq!(
        lookup(&mut m, &tt, FIRST, "altro-pc", NOW + 1).unwrap_err(),
        BrokerError::InvalidCode
    );

    m.broker.block("Mario Rossi", "prova", NOW + 2).unwrap();
    let nonce = m.broker.connect_challenge(&tt, NOW + 2).unwrap();
    let c = claim(
        "LookupCode",
        ConnectRole::Technician,
        "SIM-T1",
        "inst-t",
        nonce,
        FIRST,
        "",
    );
    let (hw, inst) = firma(&m.tecnico, &m.inst_tecnico, &c);
    let err = m.broker.handle_api(
        ApiRequest::LookupCode {
            token: tt,
            code: SecretCode(FIRST.into()),
            install_id: "inst-t".into(),
            nonce,
            hw_sig: hw,
            install_sig: inst,
        },
        NOW + 2,
    );
    assert_eq!(err, ApiResponse::Error("invalid code".into()));
}

#[test]
fn registrazione_ripetuta_e_nonce_riusato_rifiutati() {
    let mut m = mondo();
    let tc = login(&mut m.broker, &m.cliente, &m.cert_cliente, NOW);
    registra(&mut m, &tc, NOW);

    let nonce = m.broker.connect_challenge(&tc, NOW + 1).unwrap();
    let c = claim(
        "RegisterCode",
        ConnectRole::Customer,
        "SIM-1",
        "inst-c",
        nonce,
        FIRST,
        "",
    );
    let (hw, inst) = firma(&m.cliente, &m.inst_cliente, &c);
    assert_eq!(
        m.broker
            .register_code(
                &tc,
                &SecretCode(FIRST.into()),
                "inst-c",
                &nonce,
                &hw,
                &inst,
                NOW + 1,
            )
            .unwrap_err(),
        BrokerError::CodeDuplicate
    );
    assert!(
        m.broker
            .register_code(
                &tc,
                &SecretCode(FIRST.into()),
                "inst-c",
                &nonce,
                &hw,
                &inst,
                NOW + 1,
            )
            .is_err()
    );
}

#[test]
fn due_tecnici_stesso_codice_ne_passa_uno() {
    let mut m = mondo();
    let altro = SoftKey::generate().unwrap();
    let inst_altro = SoftKey::generate().unwrap();
    let cert_altro = cert(
        &m.ca,
        CertKind::Technician,
        &altro,
        "Luca Bianchi",
        "Tecnico TERS Industry",
        3,
        "SIM-T2",
    );
    let mut text = assoc_text(
        &m.inst_cliente.public_key(),
        &m.inst_tecnico.public_key(),
        true,
    );
    text.push_str(&format!(
        "tecnico|Luca Bianchi|SIM-T2|inst-t2|{}|approvata\nautorizza|Luca Bianchi|Cliente Srl\n",
        ters_industry_core_crypto::hex(&inst_altro.public_key().to_sec1())
    ));
    m.broker.load_associazioni(&text).unwrap();

    let tc = login(&mut m.broker, &m.cliente, &m.cert_cliente, NOW);
    let tt = login(&mut m.broker, &m.tecnico, &m.cert_tecnico, NOW);
    let t2 = login(&mut m.broker, &altro, &cert_altro, NOW);
    registra(&mut m, &tc, NOW);
    lookup(&mut m, &tt, FIRST, "inst-t", NOW + 1).unwrap();

    let nonce = m.broker.connect_challenge(&t2, NOW + 2).unwrap();
    let c = claim(
        "LookupCode",
        ConnectRole::Technician,
        "SIM-T2",
        "inst-t2",
        nonce,
        FIRST,
        "",
    );
    let (hw, inst) = firma(&altro, &inst_altro, &c);
    let err = m
        .broker
        .lookup_code(
            &t2,
            &SecretCode(FIRST.into()),
            "inst-t2",
            &nonce,
            &hw,
            &inst,
            NOW + 2,
        )
        .unwrap_err();
    assert_eq!(err, BrokerError::InvalidCode);
}

#[test]
fn disco_e_riavvio_senza_il_codice() {
    let ca = SoftKey::generate().unwrap();
    let anchor = TrustAnchor::new(Env::Dev, &ca.public_key());
    let crl = RevocationList::issue(Env::Dev, vec![], NOW - 60, NOW + 7 * DAY, &ca).unwrap();
    let cliente = SoftKey::generate().unwrap();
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
    let dir = std::env::temp_dir().join(format!(
        "ters-industry-codici-{}-{}",
        std::process::id(),
        NOW
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("associazioni.txt"),
        assoc_text(&inst_cliente.public_key(), &inst_tecnico.public_key(), true),
    )
    .unwrap();
    {
        let mut broker = Broker::with_storage(anchor.clone(), crl.clone(), &dir, NOW).unwrap();
        broker.register_machine(cert_cliente.clone(), NOW).unwrap();
        let tc = login(&mut broker, &cliente, &cert_cliente, NOW);
        let nonce = broker.connect_challenge(&tc, NOW).unwrap();
        let c = claim(
            "RegisterCode",
            ConnectRole::Customer,
            "SIM-1",
            "inst-c",
            nonce,
            FIRST,
            "",
        );
        let (hw, inst) = firma(&cliente, &inst_cliente, &c);
        broker
            .register_code(
                &tc,
                &SecretCode(FIRST.into()),
                "inst-c",
                &nonce,
                &hw,
                &inst,
                NOW,
            )
            .unwrap();
        assert_eq!(broker.live_codes(), 1);
        // Su Windows il lucchetto e SQLite restano aperti: si leggono i file
        // accessibili ora, e tutto il resto dopo lo spegnimento.
        cerca_codice(&dir, true);
    }
    cerca_codice(&dir, false);
    {
        let broker = Broker::with_storage(anchor, crl, &dir, NOW + 1).unwrap();
        assert_eq!(broker.live_codes(), 0);
    }
    cerca_codice(&dir, false);
    let _ = std::fs::remove_dir_all(&dir);
}

fn cerca_codice(dir: &std::path::Path, salta_bloccati: bool) {
    fn walk(path: &std::path::Path, salta_bloccati: bool) {
        if path.is_dir() {
            for e in std::fs::read_dir(path).unwrap() {
                walk(&e.unwrap().path(), salta_bloccati);
            }
            return;
        }
        let bytes = if salta_bloccati {
            match std::fs::read(path) {
                Ok(b) => b,
                Err(_) => return,
            }
        } else {
            std::fs::read(path).unwrap()
        };
        let text = String::from_utf8_lossy(&bytes);
        assert!(
            !text.contains(FIRST) && !bytes.windows(FIRST.len()).any(|w| w == FIRST.as_bytes()),
            "codice trovato in {}",
            path.display()
        );
    }
    walk(dir, salta_bloccati);
}

#[test]
fn seconda_parte_sbagliata_e_altra_installazione_non_collegano() {
    let mut m = mondo();
    let tc = login(&mut m.broker, &m.cliente, &m.cert_cliente, NOW);
    let tt = login(&mut m.broker, &m.tecnico, &m.cert_tecnico, NOW);
    registra(&mut m, &tc, NOW);
    lookup(&mut m, &tt, FIRST, "inst-t", NOW + 1).unwrap();

    let nonce = m.broker.connect_challenge(&tt, NOW + 2).unwrap();
    let other = claim(
        "ConnectRequest",
        ConnectRole::Technician,
        "SIM-T1",
        "inst-t",
        nonce,
        FIRST,
        SECOND,
    );
    let (hw, _) = firma(&m.tecnico, &m.inst_tecnico, &other);
    let inst = other.sign(&m.inst_cliente).unwrap();
    assert_eq!(
        m.broker
            .connect_code(
                &tt,
                &SecretCode(FIRST.into()),
                &SecretCode(SECOND.into()),
                "inst-t",
                &nonce,
                &hw,
                &inst,
                NOW + 2,
            )
            .unwrap_err(),
        BrokerError::InvalidCode
    );

    let nonce = m.broker.connect_challenge(&tt, NOW + 3).unwrap();
    let ok = claim(
        "ConnectRequest",
        ConnectRole::Technician,
        "SIM-T1",
        "inst-t",
        nonce,
        FIRST,
        SECOND,
    );
    let (hw, inst) = firma(&m.tecnico, &m.inst_tecnico, &ok);
    m.broker
        .connect_code(
            &tt,
            &SecretCode(FIRST.into()),
            &SecretCode(SECOND.into()),
            "inst-t",
            &nonce,
            &hw,
            &inst,
            NOW + 3,
        )
        .unwrap();

    let nonce = m.broker.connect_challenge(&tc, NOW + 4).unwrap();
    let bad = claim(
        "ConsumeCode",
        ConnectRole::Customer,
        "SIM-1",
        "inst-c",
        nonce,
        FIRST,
        "ZZZZZZZZ",
    );
    let (hw, inst) = firma(&m.cliente, &m.inst_cliente, &bad);
    assert!(
        m.broker
            .consume_code(
                &tc,
                &SecretCode(FIRST.into()),
                &SecretCode("ZZZZZZZZ".into()),
                "Mario Rossi",
                "inst-c",
                &nonce,
                &hw,
                &inst,
                NOW + 4,
            )
            .is_err()
    );
}

#[test]
fn master_dello_stesso_cliente_entra_e_l_altra_no() {
    let mut m = mondo();
    let master = SoftKey::generate().unwrap();
    let cert_master = cert(
        &m.ca,
        CertKind::Master,
        &master,
        "Responsabile",
        "Cliente Srl",
        9,
        "SIM-M1",
    );
    let altra = SoftKey::generate().unwrap();
    let cert_altra = cert(
        &m.ca,
        CertKind::Master,
        &altra,
        "Altro",
        "Altro Cliente",
        8,
        "SIM-M2",
    );
    let c = m.broker.login_challenge(NOW).unwrap();
    let sig = master.sign(Domain::TechLogin, &c).unwrap();
    assert!(
        m.broker
            .login_for(&cert_master, c, &sig, Some("MAC-0001"), NOW)
            .is_ok()
    );
    assert!(
        m.broker.log().iter().any(|e| e.what.contains("USO MASTER")),
        "uso master non evidenziato"
    );
    let c = m.broker.login_challenge(NOW + 1).unwrap();
    let sig = altra.sign(Domain::TechLogin, &c).unwrap();
    assert!(
        m.broker
            .login_for(&cert_altra, c, &sig, Some("MAC-0001"), NOW + 1)
            .is_err()
    );
    let c = m.broker.login_challenge(NOW + 2).unwrap();
    let sig = master.sign(Domain::TechLogin, &c).unwrap();
    assert!(
        m.broker
            .login_for(&cert_master, c, &sig, None, NOW + 2)
            .is_err()
    );

    let inst_m = SoftKey::generate().unwrap();
    let mut assoc = assoc_text(
        &m.inst_cliente.public_key(),
        &m.inst_tecnico.public_key(),
        true,
    );
    assoc.push_str(&format!(
        "master|Cliente Srl|SIM-M1|inst-m|{}|approvata\n",
        ters_industry_core_crypto::hex(&inst_m.public_key().to_sec1())
    ));
    m.broker.load_associazioni(&assoc).unwrap();
    let c = m.broker.login_challenge(NOW + 3).unwrap();
    let sig = master.sign(Domain::TechLogin, &c).unwrap();
    let token = m
        .broker
        .login_for(&cert_master, c, &sig, Some("MAC-0001"), NOW + 3)
        .unwrap();
    let nonce = m.broker.connect_challenge(&token, NOW + 3).unwrap();
    let claim = claim(
        "RegisterCode",
        ConnectRole::Customer,
        "SIM-M1",
        "inst-m",
        nonce,
        FIRST,
        "",
    );
    let (hw, inst) = firma(&master, &inst_m, &claim);
    m.broker
        .register_code(
            &token,
            &SecretCode(FIRST.into()),
            "inst-m",
            &nonce,
            &hw,
            &inst,
            NOW + 3,
        )
        .unwrap();
    assert_eq!(m.broker.live_codes(), 1);
}
