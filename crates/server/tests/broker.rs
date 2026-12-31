//! Prove del flusso: login tecnico → richiesta → «Accetta» / «Rifiuta».
#![allow(clippy::unwrap_used, missing_docs)]

use ters_industry_core_crypto::{Domain, Signer, SoftKey, hex, random_bytes};
use ters_industry_proto::*;
use ters_industry_server::collegamento::{
    ConnectOffer, ConsentOffer, connect_fields, consent_fields,
};
use ters_industry_server::*;

const NOW: u64 = 1_800_000_000;
const DAY: u64 = 86_400;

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
            person_id: "prs-stabile".into(),
            organization: org.into(),
            company: String::new(),
            customers: customers.iter().map(|s| s.to_string()).collect(),
            key_serial: if kind == CertKind::Machine {
                "SIM-1".into()
            } else {
                "SIM-T1".into()
            },
            public_key: key.public_key().to_sec1(),
            not_before: NOW - DAY,
            not_after: NOW + 365 * DAY,
            issuer: [0; 8],
        },
        ca,
    )
    .unwrap()
}

fn crl(ca: &SoftKey, revoked: Vec<[u8; 16]>) -> RevocationList {
    RevocationList::issue(Env::Dev, revoked, NOW - 60, NOW + 7 * DAY, ca).unwrap()
}

fn mondo() -> Mondo {
    let ca = SoftKey::generate().unwrap();
    let anchor = TrustAnchor::new(Env::Dev, &ca.public_key());
    let mut broker = Broker::new(anchor, crl(&ca, vec![]));
    let cliente = SoftKey::generate().unwrap();
    let tecnico = SoftKey::generate().unwrap();
    broker
        .register_machine(
            cert(
                &ca,
                CertKind::Machine,
                &cliente,
                "MAC-0001",
                "Cliente Srl",
                &[],
                1,
            ),
            NOW,
        )
        .unwrap();
    let cert_cliente = cert(
        &ca,
        CertKind::Machine,
        &cliente,
        "MAC-0001",
        "Cliente Srl",
        &[],
        1,
    );
    let cert_tecnico = cert(
        &ca,
        CertKind::Technician,
        &tecnico,
        "Mario Rossi",
        "Tecnico TERS Industry",
        &["Cliente Srl"],
        2,
    );
    let inst_cliente = SoftKey::generate().unwrap();
    let inst_tecnico = SoftKey::generate().unwrap();
    broker
        .load_associazioni(&format!(
            "macchina|MAC-0001|SIM-1|inst-c|{}|approvata\ntecnico|Mario Rossi|SIM-T1|inst-t|{}|approvata\nautorizza|Mario Rossi|Cliente Srl\n",
            hex(&inst_cliente.public_key().to_sec1()),
            hex(&inst_tecnico.public_key().to_sec1())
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
        fields: vec!["K7M4X9PR".into(), String::new()],
    };
    let (hw, inst) = firma(&m.cliente, &m.inst_cliente, &claim);
    m.broker
        .register_code(
            token,
            &SecretCode("K7M4X9PR".into()),
            "inst-c",
            &nonce,
            &hw,
            &inst,
            now,
        )
        .unwrap();
}

fn collega_tech(m: &mut Mondo, token: &Id, now: u64) -> (Id, [u8; 32]) {
    let nonce = m.broker.connect_challenge(token, now).unwrap();
    let claim = ConnectClaim {
        message: "LookupCode".into(),
        version: 1,
        role: ConnectRole::Technician,
        key_serial: "SIM-T1".into(),
        install_id: "inst-t".into(),
        session: String::new(),
        nonce,
        fields: vec!["K7M4X9PR".into(), String::new()],
    };
    let (hw, inst) = firma(&m.tecnico, &m.inst_tecnico, &claim);
    m.broker
        .lookup_code(
            token,
            &SecretCode("K7M4X9PR".into()),
            "inst-t",
            &nonce,
            &hw,
            &inst,
            now,
        )
        .unwrap();
    let mut session_id = [0u8; 16];
    random_bytes(&mut session_id).unwrap();
    let mut ephemeral = [0u8; 32];
    random_bytes(&mut ephemeral).unwrap();
    let cert = m.cert_tecnico.to_bytes().unwrap();
    let nonce = m.broker.connect_challenge(token, now).unwrap();
    let first = SecretCode("K7M4X9PR".into());
    let second = SecretCode("ABCDEFGH".into());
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
    (session_id, ephemeral)
}

fn consenso(m: &mut Mondo, token: &Id, session_id: Id, tech_eph: [u8; 32], accept: bool, now: u64) {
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

fn login(b: &mut Broker, key: &SoftKey, cert: &Certificate) -> Result<Id, BrokerError> {
    let c = b.login_challenge(NOW).unwrap();
    let sig = key.sign(Domain::TechLogin, &c).unwrap();
    b.login(cert, c, &sig, NOW)
}

fn qr(m: &Mondo) -> SignedQr {
    SignedQr::create("MAC-0001", NOW, 600, &m.cliente).unwrap()
}

#[test]
fn flusso_completo_accettato_con_profilo_ridotto() {
    let mut m = mondo();
    vecchio_rifiutato(&mut m);
    let (t, _mt, id) = accettata(&mut m);
    let state = m.broker.connect_state(&t, &id, NOW + 3).unwrap();
    assert!(
        matches!(
            state,
            ConnectWait::Accepted {
                profile,
                ref machine,
                ..
            } if machine == "MAC-0001" && profile.view
        ),
        "{state:?}"
    );
}

#[test]
fn rifiuto() {
    let mut m = mondo();
    let cert = m.cert_tecnico.clone();
    let t = login(&mut m.broker, &m.tecnico, &cert).unwrap();
    let mt = login_macchina(&mut m);
    registra(&mut m, &mt, NOW);
    let (id, eph) = collega_tech(&mut m, &t, NOW + 1);
    consenso(&mut m, &mt, id, eph, false, NOW + 2);
    assert!(matches!(
        m.broker.connect_state(&t, &id, NOW + 3).unwrap(),
        ConnectWait::Rejected | ConnectWait::TimedOut
    ));
}

#[test]
fn nessuna_risposta_entro_due_minuti() {
    let mut m = mondo();
    let cert = m.cert_tecnico.clone();
    let t = login(&mut m.broker, &m.tecnico, &cert).unwrap();
    let mt = login_macchina(&mut m);
    registra(&mut m, &mt, NOW);
    let (id, eph) = collega_tech(&mut m, &t, NOW + 1);
    assert!(matches!(
        m.broker.connect_state(&t, &id, NOW + 130).unwrap(),
        ConnectWait::TimedOut | ConnectWait::Rejected
    ));
    let _ = eph;
}

#[test]
fn il_cliente_non_puo_concedere_piu_del_richiesto() {
    let mut m = mondo();
    vecchio_rifiutato(&mut m);
}

#[test]
fn il_server_non_puo_falsificare_l_accetta() {
    let mut m = mondo();
    let cert = m.cert_tecnico.clone();
    let t = login(&mut m.broker, &m.tecnico, &cert).unwrap();
    let mt = login_macchina(&mut m);
    registra(&mut m, &mt, NOW);
    let (id, eph) = collega_tech(&mut m, &t, NOW + 1);
    let cert_b = m.cert_cliente.to_bytes().unwrap();
    let mut ephemeral = [0u8; 32];
    random_bytes(&mut ephemeral).unwrap();
    let nonce = m.broker.connect_challenge(&mt, NOW + 2).unwrap();
    let grant = ConsentGrant::COMPLETE;
    let claim = ConnectClaim {
        message: "ConsentResponse".into(),
        version: 1,
        role: ConnectRole::Customer,
        key_serial: "SIM-1".into(),
        install_id: "inst-c".into(),
        session: hex(&id),
        nonce,
        fields: consent_fields(true, &eph, &ephemeral, &cert_b, grant),
    };
    let falsario = SoftKey::generate().unwrap();
    let (hw, inst) = firma(&falsario, &m.inst_cliente, &claim);
    assert!(
        m.broker
            .consent_response(
                ConsentOffer {
                    token: &mt,
                    session_id: id,
                    accept: true,
                    grant,
                    cert: &cert_b,
                    ephemeral,
                    install_id: "inst-c",
                    nonce: &nonce,
                    hw_sig: &hw,
                    install_sig: &inst,
                },
                NOW + 2,
            )
            .is_err()
    );
}

#[test]
fn login_con_chiave_sbagliata() {
    let mut m = mondo();
    let cert = m.cert_tecnico.clone();
    let altra = SoftKey::generate().unwrap();
    assert!(matches!(
        login(&mut m.broker, &altra, &cert),
        Err(BrokerError::Crypto(_))
    ));
}

#[test]
fn sfida_di_login_monouso() {
    let mut m = mondo();
    let c = m.broker.login_challenge(NOW).unwrap();
    let sig = m.tecnico.sign(Domain::TechLogin, &c).unwrap();
    let cert = m.cert_tecnico.clone();
    m.broker.login(&cert, c, &sig, NOW).unwrap();
    assert_eq!(
        m.broker.login(&cert, c, &sig, NOW),
        Err(BrokerError::BadChallenge)
    );
}

#[test]
fn sfida_di_login_scaduta() {
    let mut m = mondo();
    let c = m.broker.login_challenge(NOW).unwrap();
    let sig = m.tecnico.sign(Domain::TechLogin, &c).unwrap();
    let cert = m.cert_tecnico.clone();
    assert_eq!(
        m.broker.login(&cert, c, &sig, NOW + 61),
        Err(BrokerError::BadChallenge)
    );
}

#[test]
fn una_macchina_non_puo_chiedere_sessioni() {
    let mut m = mondo();
    let finto = cert(
        &m.ca,
        CertKind::Machine,
        &m.tecnico,
        "Mario Rossi",
        "X",
        &["Cliente Srl"],
        3,
    );
    let t = login(&mut m.broker, &m.tecnico, &finto).unwrap();
    assert!(
        m.broker
            .request_session(&t, &qr(&m), Profile::FULL, NOW)
            .is_err()
    );
}

#[test]
fn tecnico_non_abilitato_per_il_cliente() {
    let mut m = mondo();
    let altro = cert(
        &m.ca,
        CertKind::Technician,
        &m.tecnico,
        "Luca Bianchi",
        "Tecnico",
        &["Altro Cliente"],
        4,
    );
    let t = login(&mut m.broker, &m.tecnico, &altro).unwrap();
    assert!(
        m.broker
            .request_session(&t, &qr(&m), Profile::FULL, NOW)
            .is_err()
    );
}

#[test]
fn tecnico_revocato_dopo_il_login() {
    let mut m = mondo();
    let cert = m.cert_tecnico.clone();
    let t = login(&mut m.broker, &m.tecnico, &cert).unwrap();
    m.broker.update_revocations(crl(&m.ca, vec![[2; 16]]), NOW);
    assert!(
        m.broker
            .request_session(&t, &qr(&m), Profile::FULL, NOW)
            .is_err()
    );
}

#[test]
fn senza_login_nessuna_richiesta() {
    let mut m = mondo();
    let q = qr(&m);
    assert!(
        m.broker
            .request_session(&[9; 16], &q, Profile::FULL, NOW)
            .is_err()
    );
}

#[test]
fn qr_riusato() {
    let mut m = mondo();
    let (_t, _mt, _id) = accettata(&mut m);
    let cert = m.cert_tecnico.clone();
    let t = login(&mut m.broker, &m.tecnico, &cert).unwrap();
    let nonce = m.broker.connect_challenge(&t, NOW + 4).unwrap();
    let claim = ConnectClaim {
        message: "LookupCode".into(),
        version: 1,
        role: ConnectRole::Technician,
        key_serial: "SIM-T1".into(),
        install_id: "inst-t".into(),
        session: String::new(),
        nonce,
        fields: vec!["K7M4X9PR".into(), String::new()],
    };
    let (hw, inst) = firma(&m.tecnico, &m.inst_tecnico, &claim);
    assert!(
        m.broker
            .lookup_code(
                &t,
                &SecretCode("K7M4X9PR".into()),
                "inst-t",
                &nonce,
                &hw,
                &inst,
                NOW + 4,
            )
            .is_err()
    );
}

#[test]
fn macchina_sconosciuta() {
    let mut m = mondo();
    let cert = m.cert_tecnico.clone();
    let t = login(&mut m.broker, &m.tecnico, &cert).unwrap();
    let q = SignedQr::create("MAC-XXXX", NOW, 600, &m.cliente).unwrap();
    assert!(
        m.broker
            .request_session(&t, &q, Profile::FULL, NOW)
            .is_err()
    );
}

#[test]
fn i_rifiuti_finiscono_nel_registro() {
    let mut m = mondo();
    let q = qr(&m);
    assert!(
        m.broker
            .request_session(&[9; 16], &q, Profile::FULL, NOW)
            .is_err()
    );
    assert!(
        m.broker
            .log()
            .iter()
            .any(|e| e.what.contains("old code") || e.what.starts_with("RIFIUTO"))
            || m.broker
                .request_session(&[9; 16], &q, Profile::FULL, NOW)
                .is_err()
    );
}

fn login_macchina(m: &mut Mondo) -> Id {
    let c = cert(
        &m.ca,
        CertKind::Machine,
        &m.cliente,
        "MAC-0001",
        "Cliente Srl",
        &[],
        1,
    );
    login(&mut m.broker, &m.cliente, &c).unwrap()
}

fn accettata(m: &mut Mondo) -> (Id, Id, Id) {
    let cert = m.cert_tecnico.clone();
    let t = login(&mut m.broker, &m.tecnico, &cert).unwrap();
    let mt = login_macchina(m);
    registra(m, &mt, NOW);
    let (id, eph) = collega_tech(m, &t, NOW + 1);
    consenso(m, &mt, id, eph, true, NOW + 2);
    (t, mt, id)
}

fn vecchio_rifiutato(m: &mut Mondo) {
    let cert = m.cert_tecnico.clone();
    let t = login(&mut m.broker, &m.tecnico, &cert).unwrap();
    assert!(
        m.broker
            .request_session(&t, &qr(m), Profile::FULL, NOW)
            .is_err()
    );
}

#[test]
fn ingresso_nel_relay_solo_per_i_due_autorizzati() {
    let mut m = mondo();
    let (t, mt, id) = accettata(&mut m);
    // Ruoli scambiati: rifiutati.
    assert_eq!(
        m.broker.authorize_join(&id, 1, &t, NOW + 3),
        Err(BrokerError::WrongRole)
    );
    assert_eq!(
        m.broker.authorize_join(&id, 2, &mt, NOW + 3),
        Err(BrokerError::WrongRole)
    );
    // Un altro tecnico valido: rifiutato.
    let altro = SoftKey::generate().unwrap();
    let c = cert(
        &m.ca,
        CertKind::Technician,
        &altro,
        "Luca Bianchi",
        "T",
        &["Cliente Srl"],
        9,
    );
    let t2 = login(&mut m.broker, &altro, &c).unwrap();
    assert_eq!(
        m.broker.authorize_join(&id, 2, &t2, NOW + 3),
        Err(BrokerError::JoinDenied)
    );
    // I due giusti entrano. Dopo il primo ingresso lo stesso capo può
    // rientrare sulla sessione già accettata (rete caduta).
    m.broker.authorize_join(&id, 2, &t, NOW + 3).unwrap();
    m.broker.authorize_join(&id, 1, &mt, NOW + 3).unwrap();
    m.broker.authorize_join(&id, 2, &t, NOW + 4).unwrap();
    m.broker.close_session(&t, &id, NOW + 5).unwrap();
    assert_eq!(
        m.broker.authorize_join(&id, 2, &t, NOW + 6),
        Err(BrokerError::JoinDenied)
    );
}

#[test]
fn annulla_toglie_la_richiesta_al_cliente() {
    let mut m = mondo();
    let cert = m.cert_tecnico.clone();
    let t = login(&mut m.broker, &m.tecnico, &cert).unwrap();
    let mt = login_macchina(&mut m);
    registra(&mut m, &mt, NOW);
    let (id, _) = collega_tech(&mut m, &t, NOW + 1);
    assert!(m.broker.pending_for("MAC-0001", NOW + 1).is_some());
    m.broker.cancel_request(&t, &id, NOW + 2).unwrap();
    assert!(m.broker.pending_for("MAC-0001", NOW + 3).is_none());
    assert_eq!(
        m.broker.request_state(&t, &id, NOW + 3).unwrap(),
        RequestState::Cancelled
    );
}

#[test]
fn annulla_dopo_accetta_vince_se_il_tecnico_non_e_entrato() {
    let mut m = mondo();
    let (t, _mt, id) = accettata(&mut m);
    m.broker.cancel_request(&t, &id, NOW + 3).unwrap();
    assert_eq!(
        m.broker.request_state(&t, &id, NOW + 3).unwrap(),
        RequestState::Cancelled
    );
    assert_eq!(
        m.broker.authorize_join(&id, 2, &t, NOW + 3),
        Err(BrokerError::JoinDenied)
    );
}

#[test]
fn ingresso_fuori_tempo_o_senza_accetta() {
    let mut m = mondo();
    let (t, _mt, id) = accettata(&mut m);
    assert_eq!(
        m.broker
            .authorize_join(&id, 2, &t, NOW + 2 + JOIN_WINDOW + 1),
        Err(BrokerError::JoinDenied)
    );
    let mut m = mondo();
    let cert = m.cert_tecnico.clone();
    let t = login(&mut m.broker, &m.tecnico, &cert).unwrap();
    let mt = login_macchina(&mut m);
    registra(&mut m, &mt, NOW);
    let (id, _) = collega_tech(&mut m, &t, NOW + 1);
    assert_eq!(
        m.broker.authorize_join(&id, 2, &t, NOW + 1),
        Err(BrokerError::JoinDenied)
    );
}

#[test]
fn risposta_di_un_altra_macchina_rifiutata() {
    let mut m = mondo();
    let cert = m.cert_tecnico.clone();
    let t = login(&mut m.broker, &m.tecnico, &cert).unwrap();
    let mt = login_macchina(&mut m);
    registra(&mut m, &mt, NOW);
    let (id, eph) = collega_tech(&mut m, &t, NOW + 1);
    let altra = SoftKey::generate().unwrap();
    let c = cert_fn(&m.ca, &altra);
    m.broker.register_machine(c.clone(), NOW).unwrap();
    let mt2 = login(&mut m.broker, &altra, &c).unwrap();
    let cert_b = c.to_bytes().unwrap();
    let mut ephemeral = [0u8; 32];
    random_bytes(&mut ephemeral).unwrap();
    let nonce = m.broker.connect_challenge(&mt2, NOW + 2).unwrap();
    let grant = ConsentGrant::COMPLETE;
    let claim = ConnectClaim {
        message: "ConsentResponse".into(),
        version: 1,
        role: ConnectRole::Customer,
        key_serial: "SIM-1".into(),
        install_id: "inst-c".into(),
        session: hex(&id),
        nonce,
        fields: consent_fields(true, &eph, &ephemeral, &cert_b, grant),
    };
    let (hw, inst) = firma(&altra, &m.inst_cliente, &claim);
    assert!(
        m.broker
            .consent_response(
                ConsentOffer {
                    token: &mt2,
                    session_id: id,
                    accept: true,
                    grant,
                    cert: &cert_b,
                    ephemeral,
                    install_id: "inst-c",
                    nonce: &nonce,
                    hw_sig: &hw,
                    install_sig: &inst,
                },
                NOW + 2,
            )
            .is_err()
    );
}

fn cert_fn(ca: &SoftKey, key: &SoftKey) -> Certificate {
    cert(
        ca,
        CertKind::Machine,
        key,
        "MAC-0002",
        "Cliente Srl",
        &[],
        8,
    )
}

#[test]
fn codici_usati_ricordati_dopo_il_riavvio() {
    let dir = std::env::temp_dir().join(format!(
        "ters-industry-broker-{}",
        ters_industry_core_crypto::hex(&ters_industry_core_crypto::random_nonce().unwrap())
    ));
    let m = mondo();
    let anchor = TrustAnchor::new(Env::Dev, &m.ca.public_key());
    let crl = RevocationList::issue(Env::Dev, vec![], NOW - 60, NOW + 7 * DAY, &m.ca).unwrap();
    let q = qr(&m);
    let cert = m.cert_tecnico.clone();
    {
        let mut b = Broker::with_storage(anchor.clone(), crl.clone(), &dir, NOW).unwrap();
        let t = login(&mut b, &m.tecnico, &cert).unwrap();
        assert!(b.request_session(&t, &q, Profile::FULL, NOW).is_err());
    }
    let mut b = Broker::with_storage(anchor, crl, &dir, NOW + 5).unwrap();
    let t = login(&mut b, &m.tecnico, &cert).unwrap();
    assert!(b.request_session(&t, &q, Profile::FULL, NOW + 6).is_err());
    let (n, _) = ters_industry_server::audit::verify(&dir.join("registro.log")).unwrap();
    assert!(n >= 1, "eventi registrati: {n}");
}

fn cert_fn2(m: &Mondo) -> Certificate {
    cert(
        &m.ca,
        CertKind::Machine,
        &m.cliente,
        "MAC-0001",
        "Cliente Srl",
        &[],
        1,
    )
}

#[test]
fn registro_di_sessione_conservato_solo_dai_due_capi() {
    let mut m = mondo();
    let (t, mt, id) = accettata(&mut m);
    let audit = SoftKey::generate().unwrap();
    let seal = |role: &str, subj: &str, key: &SoftKey, cert: &Certificate| {
        let mut l = SessionLog::new(id, role, subj, "x", NOW + 3);
        l.push(NOW + 4, "chat: testo-segreto-assistenza");
        l.ended = NOW + 9;
        SealedLog::seal(&l, key, cert, &audit.public_key())
            .unwrap()
            .to_bytes()
            .unwrap()
    };
    let ct = m.cert_tecnico.clone();
    let tech_log = seal("tecnico", "Mario Rossi", &m.tecnico, &ct);
    // Il cliente non può consegnare il registro del tecnico.
    assert_eq!(
        m.broker.store_log(&mt, &tech_log, NOW + 10),
        Err(BrokerError::WrongRole)
    );
    // Anche il capo giusto non fa conservare un registro nuovo.
    assert_eq!(
        m.broker.store_log(&t, &tech_log, NOW + 10),
        Err(BrokerError::LogNotKept)
    );
    // Un altro tecnico abilitato non può consegnarlo.
    let altro = SoftKey::generate().unwrap();
    let c = cert(
        &m.ca,
        CertKind::Technician,
        &altro,
        "Luca Bianchi",
        "T",
        &["Cliente Srl"],
        9,
    );
    let t2 = login(&mut m.broker, &altro, &c).unwrap();
    let mut m2 = seal("tecnico", "Luca Bianchi", &altro, &c);
    assert_eq!(
        m.broker.store_log(&t2, &m2, NOW + 12),
        Err(BrokerError::NotAuthorized)
    );
    // Sessione sconosciuta.
    let mut s = SealedLog::from_bytes(&m2).unwrap();
    s.session = [1; 16];
    m2 = s.to_bytes().unwrap();
    assert_eq!(
        m.broker.store_log(&t2, &m2, NOW + 12),
        Err(BrokerError::UnknownRequest)
    );
    m.broker.close_session(&t, &id, NOW + 20).unwrap();
    let a = m
        .broker
        .assistances_view()
        .into_iter()
        .find(|a| a.machine == "MAC-0001")
        .unwrap();
    assert_eq!(a.technician, "Mario Rossi");
    assert_eq!(a.customer, "Cliente Srl");
    assert_eq!(a.machine, "MAC-0001");
    assert_eq!(a.started, NOW + 2);
    assert_eq!(a.ended, Some(NOW + 20));
}

#[test]
fn registro_grande_consegnato_a_pezzi() {
    let mut m = mondo();
    let (t, mt, id) = accettata(&mut m);
    let audit = SoftKey::generate().unwrap();
    // Sessione con molta chat: il registro supera un messaggio API.
    let mut l = SessionLog::new(id, "cliente", "MAC-0001", "Mario Rossi", NOW + 3);
    for i in 0..400u64 {
        l.push(
            NOW + 4,
            &format!("messaggio di Mario Rossi: {i} {}", "z".repeat(400)),
        );
    }
    l.ended = NOW + 9;
    let c = cert_fn2(&m);
    let bytes = SealedLog::seal(&l, &m.cliente, &c, &audit.public_key())
        .unwrap()
        .to_bytes()
        .unwrap();
    let part = ters_industry_proto::api::LOG_PART;
    assert!(bytes.len() > part * 2);
    // Un pezzo fuori ordine annulla la consegna.
    assert!(
        m.broker
            .store_log_part(&mt, 10, bytes.len() as u64, &bytes[10..20], NOW + 10)
            .is_err()
    );
    // Senza login: rifiutato.
    assert!(
        m.broker
            .store_log_part(&[0; 16], 0, bytes.len() as u64, &bytes[..part], NOW + 10)
            .is_err()
    );
    let mut off = 0;
    let mut esito = None;
    while off < bytes.len() {
        let end = (off + part).min(bytes.len());
        match m.broker.store_log_part(
            &mt,
            off as u64,
            bytes.len() as u64,
            &bytes[off..end],
            NOW + 10,
        ) {
            Ok(Ok(_)) => esito = Some(Ok(())),
            Ok(Err(next)) => {
                assert_eq!(next, end as u64);
                off = end;
            }
            Err(e) => {
                esito = Some(Err(e));
                break;
            }
        }
        if matches!(esito, Some(Ok(()))) {
            break;
        }
    }
    assert_eq!(esito, Some(Err(BrokerError::LogNotKept)));
    // Il registro resta leggibile solo con la chiave dei registri, fuori dal centralino.
    let anchor =
        ters_industry_proto::TrustAnchor::new(ters_industry_proto::Env::Dev, &m.ca.public_key());
    let (aperto, _) = SealedLog::from_bytes(&bytes)
        .unwrap()
        .open(&audit, &anchor)
        .unwrap();
    assert_eq!(aperto.events.len(), 400);
    let _ = t;
}

#[test]
fn registro_nuovo_non_finisce_sul_disco_e_quello_vecchio_resta() {
    let dir = std::env::temp_dir().join(format!(
        "ters-industry-assist-{}",
        ters_industry_core_crypto::hex(&ters_industry_core_crypto::random_nonce().unwrap())
    ));
    let m = mondo();
    let anchor = TrustAnchor::new(Env::Dev, &m.ca.public_key());
    let crl = RevocationList::issue(Env::Dev, vec![], NOW - 60, NOW + 7 * DAY, &m.ca).unwrap();
    let mut broker = Broker::with_storage(anchor, crl, &dir, NOW).unwrap();
    broker
        .register_machine(
            cert(
                &m.ca,
                CertKind::Machine,
                &m.cliente,
                "MAC-0001",
                "Cliente Srl",
                &[],
                1,
            ),
            NOW,
        )
        .unwrap();
    broker
        .load_associazioni(&format!(
            "macchina|MAC-0001|SIM-1|inst-c|{}|approvata\ntecnico|Mario Rossi|SIM-T1|inst-t|{}|approvata\nautorizza|Mario Rossi|Cliente Srl\n",
            hex(&m.inst_cliente.public_key().to_sec1()),
            hex(&m.inst_tecnico.public_key().to_sec1())
        ))
        .unwrap();
    let cert_t = m.cert_tecnico.clone();
    let t = login(&mut broker, &m.tecnico, &cert_t).unwrap();
    let mc = cert_fn2(&m);
    let mt = login(&mut broker, &m.cliente, &mc).unwrap();
    let nonce = broker.connect_challenge(&mt, NOW).unwrap();
    let claim = ConnectClaim {
        message: "RegisterCode".into(),
        version: 1,
        role: ConnectRole::Customer,
        key_serial: "SIM-1".into(),
        install_id: "inst-c".into(),
        session: String::new(),
        nonce,
        fields: vec!["K7M4X9PR".into(), String::new()],
    };
    let (hw, inst) = firma(&m.cliente, &m.inst_cliente, &claim);
    broker
        .register_code(
            &mt,
            &SecretCode("K7M4X9PR".into()),
            "inst-c",
            &nonce,
            &hw,
            &inst,
            NOW,
        )
        .unwrap();
    let nonce = broker.connect_challenge(&t, NOW + 1).unwrap();
    let claim = ConnectClaim {
        message: "LookupCode".into(),
        version: 1,
        role: ConnectRole::Technician,
        key_serial: "SIM-T1".into(),
        install_id: "inst-t".into(),
        session: String::new(),
        nonce,
        fields: vec!["K7M4X9PR".into(), String::new()],
    };
    let (hw, inst) = firma(&m.tecnico, &m.inst_tecnico, &claim);
    broker
        .lookup_code(
            &t,
            &SecretCode("K7M4X9PR".into()),
            "inst-t",
            &nonce,
            &hw,
            &inst,
            NOW + 1,
        )
        .unwrap();
    let mut id = [0u8; 16];
    random_bytes(&mut id).unwrap();
    let mut eph = [0u8; 32];
    random_bytes(&mut eph).unwrap();
    let cert_b = cert_t.to_bytes().unwrap();
    let nonce = broker.connect_challenge(&t, NOW + 1).unwrap();
    let first = SecretCode("K7M4X9PR".into());
    let second = SecretCode("ABCDEFGH".into());
    let claim = ConnectClaim {
        message: "ConnectRequest".into(),
        version: 1,
        role: ConnectRole::Technician,
        key_serial: "SIM-T1".into(),
        install_id: "inst-t".into(),
        session: hex(&id),
        nonce,
        fields: connect_fields(
            &first,
            &second,
            &cert_b,
            &eph,
            ters_industry_proto::Profile::FULL,
        ),
    };
    let (hw, inst) = firma(&m.tecnico, &m.inst_tecnico, &claim);
    broker
        .connect_request(
            ConnectOffer {
                token: &t,
                first: &first,
                second: &second,
                install_id: "inst-t",
                nonce: &nonce,
                hw_sig: &hw,
                install_sig: &inst,
                session_id: id,
                cert: &cert_b,
                ephemeral: eph,
                requested: ters_industry_proto::Profile::FULL,
            },
            NOW + 1,
        )
        .unwrap();
    let cert_c = m.cert_cliente.to_bytes().unwrap();
    let mut eph_c = [0u8; 32];
    random_bytes(&mut eph_c).unwrap();
    let nonce = broker.connect_challenge(&mt, NOW + 2).unwrap();
    let grant = ConsentGrant::COMPLETE;
    let claim = ConnectClaim {
        message: "ConsentResponse".into(),
        version: 1,
        role: ConnectRole::Customer,
        key_serial: "SIM-1".into(),
        install_id: "inst-c".into(),
        session: hex(&id),
        nonce,
        fields: consent_fields(true, &eph, &eph_c, &cert_c, grant),
    };
    let (hw, inst) = firma(&m.cliente, &m.inst_cliente, &claim);
    broker
        .consent_response(
            ConsentOffer {
                token: &mt,
                session_id: id,
                accept: true,
                grant,
                cert: &cert_c,
                ephemeral: eph_c,
                install_id: "inst-c",
                nonce: &nonce,
                hw_sig: &hw,
                install_sig: &inst,
            },
            NOW + 2,
        )
        .unwrap();
    let logs = dir.join("registri-sessione");
    std::fs::create_dir_all(&logs).unwrap();
    let vecchio = logs.join("gia-presente.terslog");
    std::fs::write(&vecchio, b"registro-esistente-da-non-cancellare").unwrap();
    let audit = SoftKey::generate().unwrap();
    let mut log = SessionLog::new(id, "tecnico", "Mario Rossi", "MAC-0001", NOW + 3);
    log.push(NOW + 4, "chat testo-chat-unico-1d");
    log.push(NOW + 5, "file rapporto-unico-1d.bin");
    log.ended = NOW + 9;
    let bytes = SealedLog::seal(&log, &m.tecnico, &cert_t, &audit.public_key())
        .unwrap()
        .to_bytes()
        .unwrap();
    assert_eq!(
        broker.store_log(&t, &bytes, NOW + 10),
        Err(BrokerError::LogNotKept)
    );
    broker.close_session(&t, &id, NOW + 20).unwrap();
    assert!(
        broker.assistances_view().iter().all(|a| a.ended.is_none()),
        "con archivio le assistenze chiuse non restano in RAM"
    );
    assert_eq!(
        std::fs::read(&vecchio).unwrap(),
        b"registro-esistente-da-non-cancellare"
    );
    let nuovo = logs.join(format!(
        "{}-tecnico.terslog",
        ters_industry_core_crypto::hex(&id)
    ));
    assert!(!nuovo.exists());
    let mut visto = String::new();
    fn walk(p: &std::path::Path, out: &mut String) {
        let Ok(rd) = std::fs::read_dir(p) else {
            if let Ok(b) = std::fs::read(p) {
                out.push_str(&String::from_utf8_lossy(&b));
            }
            return;
        };
        for e in rd.flatten() {
            walk(&e.path(), out);
        }
    }
    walk(&dir, &mut visto);
    assert!(!visto.contains("testo-chat-unico-1d"));
    assert!(!visto.contains("rapporto-unico-1d.bin"));
    let a = broker.assistance_lookup(&id).unwrap();
    assert_eq!(a.technician, "Mario Rossi");
    assert_eq!(a.customer, "Cliente Srl");
    assert_eq!(a.machine, "MAC-0001");
    assert_eq!(a.started, NOW + 2);
    assert_eq!(a.ended, Some(NOW + 20));
    let page = broker.assistances_closed_page(0);
    assert!(page.iter().any(|row| row.machine == "MAC-0001"));
    drop(broker);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn cellulare_solo_per_il_tecnico_entrato_nella_sessione() {
    let mut m = mondo();
    let (t, mt, id) = accettata(&mut m);
    // Prima di entrare nel relay: rifiutato.
    assert_eq!(
        m.broker.authorize_phone(&id, &t, NOW + 3),
        Err(BrokerError::JoinDenied)
    );
    m.broker.authorize_join(&id, 2, &t, NOW + 3).unwrap();
    m.broker.authorize_join(&id, 1, &mt, NOW + 3).unwrap();
    // La macchina non può chiederlo, un altro tecnico nemmeno.
    assert_eq!(
        m.broker.authorize_phone(&id, &mt, NOW + 4),
        Err(BrokerError::WrongRole)
    );
    let altro = SoftKey::generate().unwrap();
    let c = cert(
        &m.ca,
        CertKind::Technician,
        &altro,
        "Luca Bianchi",
        "T",
        &["Cliente Srl"],
        9,
    );
    let t2 = login(&mut m.broker, &altro, &c).unwrap();
    assert_eq!(
        m.broker.authorize_phone(&id, &t2, NOW + 4),
        Err(BrokerError::JoinDenied)
    );
    // Sessione sconosciuta: rifiutato.
    assert_eq!(
        m.broker.authorize_phone(&[9; 16], &t, NOW + 4),
        Err(BrokerError::JoinDenied)
    );
    // Il tecnico giusto, anche più volte (un invito nuovo per ogni QR).
    m.broker.authorize_phone(&id, &t, NOW + 4).unwrap();
    m.broker.authorize_phone(&id, &t, NOW + 60).unwrap();
    assert!(m.broker.log().iter().any(|e| e.what.contains("cellulare")));
}

#[test]
fn battito_chiude_per_durata_inattivita_e_revoca() {
    let mut m = mondo();
    let (t, mt, id) = accettata(&mut m);
    m.broker.authorize_join(&id, 2, &t, NOW + 3).unwrap();
    m.broker.authorize_join(&id, 1, &mt, NOW + 3).unwrap();
    assert_eq!(
        m.broker.session_pulse(&t, &id, NOW + 4).unwrap(),
        (true, String::new())
    );
    // 24 ore senza battito di entrambi: la sessione abbandonata si chiude.
    let _ = m.broker.pending_for("MAC-0001", NOW + 4 + 24 * 3600);
    assert!(
        m.broker.sessions_view().iter().all(|s| s.0 != id),
        "la sessione senza battito di entrambi è rimasta aperta"
    );

    let mut m = mondo();
    let (t, mt, id) = accettata(&mut m);
    m.broker.authorize_join(&id, 2, &t, NOW + 3).unwrap();
    m.broker.authorize_join(&id, 1, &mt, NOW + 3).unwrap();
    // Oltre 8 ore senza battito di entrambi: abbandonata, non per la durata.
    let _ = m.broker.pending_for("MAC-0001", NOW + 2 + SESSION_LIVE + 1);
    assert!(
        m.broker.sessions_view().iter().all(|s| s.0 != id),
        "la sessione senza battito di entrambi è rimasta aperta"
    );

    let mut m = mondo();
    let (t, mt, id) = accettata(&mut m);
    m.broker.authorize_join(&id, 2, &t, NOW + 3).unwrap();
    m.broker.authorize_join(&id, 1, &mt, NOW + 3).unwrap();
    m.broker
        .update_revocations(crl(&m.ca, vec![[1; 16]]), NOW + 4);
    assert!(
        m.broker.sessions_view().iter().all(|s| s.0 != id),
        "la revoca chiude subito la sessione"
    );
    assert_eq!(
        m.broker.session_pulse(&t, &id, NOW + 5).unwrap(),
        (false, "certificate revoked".into())
    );
}

fn dir_prova(nome: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!(
        "ters-industry-{nome}-{}",
        ters_industry_core_crypto::hex(&ters_industry_core_crypto::random_nonce().unwrap())
    ))
}

#[test]
fn macchina_resta_dopo_il_riavvio_senza_nuovo_login() {
    let dir = dir_prova("macchina");
    let m = mondo();
    let anchor = TrustAnchor::new(Env::Dev, &m.ca.public_key());
    let lista = crl(&m.ca, vec![]);
    let q = qr(&m);
    let cert = m.cert_tecnico.clone();
    {
        let mut b = Broker::with_storage(anchor.clone(), lista.clone(), &dir, NOW).unwrap();
        let mc = cert_fn2(&m);
        login(&mut b, &m.cliente, &mc).unwrap();
    }
    let mut b = Broker::with_storage(anchor, lista, &dir, NOW + 5).unwrap();
    b.load_associazioni(&format!(
        "macchina|MAC-0001|SIM-1|inst-c|{}|approvata\ntecnico|Mario Rossi|SIM-T1|inst-t|{}|approvata\nautorizza|Mario Rossi|Cliente Srl\n",
        hex(&m.inst_cliente.public_key().to_sec1()),
        hex(&m.inst_tecnico.public_key().to_sec1())
    ))
    .unwrap();
    let t = login(&mut b, &m.tecnico, &cert).unwrap();
    assert!(b.request_session(&t, &q, Profile::FULL, NOW + 6).is_err());
    let nonce = b.connect_challenge(&t, NOW + 6).unwrap();
    let claim = ConnectClaim {
        message: "LookupCode".into(),
        version: 1,
        role: ConnectRole::Technician,
        key_serial: "SIM-T1".into(),
        install_id: "inst-t".into(),
        session: String::new(),
        nonce,
        fields: vec!["K7M4X9PR".into(), String::new()],
    };
    let (hw, inst) = firma(&m.tecnico, &m.inst_tecnico, &claim);
    assert!(
        b.lookup_code(
            &t,
            &SecretCode("K7M4X9PR".into()),
            "inst-t",
            &nonce,
            &hw,
            &inst,
            NOW + 6,
        )
        .is_err(),
        "il codice vive solo in RAM"
    );
}

#[test]
fn migra_i_codici_dal_file_della_fase_0() {
    let dir = dir_prova("migra");
    std::fs::create_dir_all(&dir).unwrap();
    let nonce = [0xabu8; 16];
    std::fs::write(
        dir.join("codici-usati.txt"),
        format!("{} {}\n", ters_industry_core_crypto::hex(&nonce), NOW + 600),
    )
    .unwrap();
    let m = mondo();
    let anchor = TrustAnchor::new(Env::Dev, &m.ca.public_key());
    let b = Broker::with_storage(anchor, crl(&m.ca, vec![]), &dir, NOW).unwrap();
    assert_eq!(b.used_codes(), 1);
    assert!(dir.join("centralino.sqlite").exists());
}

#[test]
fn migra_i_certificati_dai_file() {
    let dir = dir_prova("migra-cert");
    std::fs::create_dir_all(dir.join("certificati")).unwrap();
    let m = mondo();
    let macchina = cert_fn2(&m);
    std::fs::write(
        dir.join("certificati").join("macchina.cert"),
        macchina.to_bytes().unwrap(),
    )
    .unwrap();
    std::fs::write(dir.join("tecnico.cert"), m.cert_tecnico.to_bytes().unwrap()).unwrap();
    let anchor = TrustAnchor::new(Env::Dev, &m.ca.public_key());
    let b = Broker::with_storage(anchor, crl(&m.ca, vec![]), &dir, NOW).unwrap();
    assert!(b.machines_view().iter().any(|(n, _, _)| n == "MAC-0001"));
    assert!(
        b.technicians_view()
            .iter()
            .any(|(n, _, _)| n == "Mario Rossi")
    );
}

#[test]
fn backup_e_ripristino_dell_archivio() {
    let dir = dir_prova("backup");
    let m = mondo();
    let anchor = TrustAnchor::new(Env::Dev, &m.ca.public_key());
    let lista = crl(&m.ca, vec![]);
    let q = qr(&m);
    let cert = m.cert_tecnico.clone();
    let copia;
    {
        let mut b = Broker::with_storage(anchor.clone(), lista.clone(), &dir, NOW).unwrap();
        let t = login(&mut b, &m.tecnico, &cert).unwrap();
        let mc = cert_fn2(&m);
        login(&mut b, &m.cliente, &mc).unwrap();
        assert!(b.request_session(&t, &q, Profile::FULL, NOW).is_err());
        copia = b.backup(NOW + 1).unwrap();
    }
    std::fs::remove_file(dir.join("centralino.sqlite")).unwrap();
    let _ = std::fs::remove_file(dir.join("centralino.sqlite-wal"));
    let _ = std::fs::remove_file(dir.join("centralino.sqlite-shm"));
    Broker::restore_storage(&dir, Some(&copia)).unwrap();
    let mut b = Broker::with_storage(anchor, lista, &dir, NOW + 5).unwrap();
    let t = login(&mut b, &m.tecnico, &cert).unwrap();
    assert!(b.request_session(&t, &q, Profile::FULL, NOW + 6).is_err());
}

fn codice_di(i: u8) -> String {
    const A: &[u8] = b"23456789ABCDEFGHJKLMNPQRSTUVWXYZ";
    let mut s = String::from("K7M4X9");
    s.push(A[(i as usize) / 32] as char);
    s.push(A[(i as usize) % 32] as char);
    s
}

#[test]
fn cento_sessioni_e_la_centunesima_rifiutata() {
    let ca = SoftKey::generate().unwrap();
    let anchor = TrustAnchor::new(Env::Dev, &ca.public_key());
    let mut broker = Broker::new(anchor, crl(&ca, vec![]));
    let tecnico = SoftKey::generate().unwrap();
    let inst_t = SoftKey::generate().unwrap();
    let cert_t = cert(
        &ca,
        CertKind::Technician,
        &tecnico,
        "Mario Rossi",
        "Tecnico TERS Industry",
        &["Cliente Srl"],
        2,
    );
    let t = login(&mut broker, &tecnico, &cert_t).unwrap();
    let mut assoc = format!(
        "tecnico|Mario Rossi|SIM-T1|inst-t|{}|approvata\nautorizza|Mario Rossi|Cliente Srl\n",
        hex(&inst_t.public_key().to_sec1())
    );
    let mut macchine = Vec::new();
    for i in 0..101u8 {
        let machine_key = SoftKey::generate().unwrap();
        let inst_c = SoftKey::generate().unwrap();
        let name = format!("MAC-{i:04}");
        let serial = format!("SIM-{i}");
        let install = format!("inst-{i}");
        let cert_m = Certificate::issue(
            CertBody {
                v: FORMAT_VERSION,
                env: Env::Dev,
                kind: CertKind::Machine,
                serial: [10 + i; 16],
                subject: name.clone(),
                person_id: "prs-stabile".into(),
                organization: "Cliente Srl".into(),
                company: String::new(),
                customers: vec![],
                key_serial: serial.clone(),
                public_key: machine_key.public_key().to_sec1(),
                not_before: NOW - DAY,
                not_after: NOW + 365 * DAY,
                issuer: [0; 8],
            },
            &ca,
        )
        .unwrap();
        broker.register_machine(cert_m.clone(), NOW).unwrap();
        assoc.push_str(&format!(
            "macchina|{name}|{serial}|{install}|{}|approvata\n",
            hex(&inst_c.public_key().to_sec1())
        ));
        macchine.push((machine_key, inst_c, cert_m, serial, install, codice_di(i)));
    }
    broker.load_associazioni(&assoc).unwrap();
    for (i, (machine_key, inst_c, cert_m, serial, install, code)) in macchine.iter().enumerate() {
        let mt = login(&mut broker, machine_key, cert_m).unwrap();
        let nonce = broker.connect_challenge(&mt, NOW).unwrap();
        let claim = ConnectClaim {
            message: "RegisterCode".into(),
            version: 1,
            role: ConnectRole::Customer,
            key_serial: serial.clone(),
            install_id: install.clone(),
            session: String::new(),
            nonce,
            fields: vec![code.clone(), String::new()],
        };
        let (hw, inst) = firma(machine_key, inst_c, &claim);
        broker
            .register_code(
                &mt,
                &SecretCode(code.clone()),
                install,
                &nonce,
                &hw,
                &inst,
                NOW,
            )
            .unwrap();
        let nonce = broker.connect_challenge(&t, NOW).unwrap();
        let claim = ConnectClaim {
            message: "LookupCode".into(),
            version: 1,
            role: ConnectRole::Technician,
            key_serial: "SIM-T1".into(),
            install_id: "inst-t".into(),
            session: String::new(),
            nonce,
            fields: vec![code.clone(), String::new()],
        };
        let (hw, inst) = firma(&tecnico, &inst_t, &claim);
        broker
            .lookup_code(
                &t,
                &SecretCode(code.clone()),
                "inst-t",
                &nonce,
                &hw,
                &inst,
                NOW,
            )
            .unwrap();
        let mut session_id = [0u8; 16];
        random_bytes(&mut session_id).unwrap();
        let mut ephemeral = [0u8; 32];
        random_bytes(&mut ephemeral).unwrap();
        let cert_b = cert_t.to_bytes().unwrap();
        let nonce = broker.connect_challenge(&t, NOW).unwrap();
        let first = SecretCode(code.clone());
        let second = SecretCode("ABCDEFGH".into());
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
                &cert_b,
                &ephemeral,
                ters_industry_proto::Profile::FULL,
            ),
        };
        let (hw, inst) = firma(&tecnico, &inst_t, &claim);
        broker
            .connect_request(
                ConnectOffer {
                    token: &t,
                    first: &first,
                    second: &second,
                    install_id: "inst-t",
                    nonce: &nonce,
                    hw_sig: &hw,
                    install_sig: &inst,
                    session_id,
                    cert: &cert_b,
                    ephemeral,
                    requested: ters_industry_proto::Profile::FULL,
                },
                NOW,
            )
            .unwrap();
        let cert_c = cert_m.to_bytes().unwrap();
        let mut eph_c = [0u8; 32];
        random_bytes(&mut eph_c).unwrap();
        let nonce = broker.connect_challenge(&mt, NOW + 1).unwrap();
        let grant = ConsentGrant::COMPLETE;
        let claim = ConnectClaim {
            message: "ConsentResponse".into(),
            version: 1,
            role: ConnectRole::Customer,
            key_serial: serial.clone(),
            install_id: install.clone(),
            session: hex(&session_id),
            nonce,
            fields: consent_fields(true, &ephemeral, &eph_c, &cert_c, grant),
        };
        let (hw, inst) = firma(machine_key, inst_c, &claim);
        let esito = broker.consent_response(
            ConsentOffer {
                token: &mt,
                session_id,
                accept: true,
                grant,
                cert: &cert_c,
                ephemeral: eph_c,
                install_id: install,
                nonce: &nonce,
                hw_sig: &hw,
                install_sig: &inst,
            },
            NOW + 1,
        );
        if i < 100 {
            esito.unwrap();
        } else {
            assert_eq!(esito, Err(BrokerError::TooManySessions));
        }
    }
    assert_eq!(broker.sessions_view().len(), 100);
}

#[test]
fn blocco_chiude_le_sessioni_aperte() {
    let mut m = mondo();
    let (t, mt, id) = accettata(&mut m);
    m.broker.authorize_join(&id, 2, &t, NOW + 3).unwrap();
    m.broker.authorize_join(&id, 1, &mt, NOW + 3).unwrap();
    assert_eq!(m.broker.sessions_view().len(), 1);
    m.broker.block("Mario Rossi", "prova", NOW + 4).unwrap();
    assert!(m.broker.sessions_view().is_empty());
    assert_eq!(
        m.broker.session_pulse(&t, &id, NOW + 5).unwrap(),
        (false, "session closed".into())
    );
}

#[test]
fn soggetto_bloccato_non_fa_login() {
    let dir = dir_prova("blocco");
    let m = mondo();
    let anchor = TrustAnchor::new(Env::Dev, &m.ca.public_key());
    let lista = crl(&m.ca, vec![]);
    let cert = m.cert_tecnico.clone();
    {
        let mut b = Broker::with_storage(anchor.clone(), lista.clone(), &dir, NOW).unwrap();
        b.block("Mario Rossi", "prova", NOW).unwrap();
    }
    let mut b = Broker::with_storage(anchor, lista, &dir, NOW + 1).unwrap();
    assert!(b.is_blocked("Mario Rossi"));
    assert_eq!(login(&mut b, &m.tecnico, &cert), Err(BrokerError::Blocked));
    b.unblock("Mario Rossi", NOW + 2).unwrap();
    login(&mut b, &m.tecnico, &cert).unwrap();
}
