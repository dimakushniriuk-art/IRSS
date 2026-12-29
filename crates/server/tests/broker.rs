//! Prove del flusso: login tecnico → richiesta → «Accetta» / «Rifiuta».
#![allow(clippy::unwrap_used, missing_docs)]

use ters_industry_core_crypto::{Domain, Signer, SoftKey};
use ters_industry_proto::*;
use ters_industry_server::*;

const NOW: u64 = 1_800_000_000;
const DAY: u64 = 86_400;

struct Mondo {
    ca: SoftKey,
    broker: Broker,
    cliente: SoftKey,
    tecnico: SoftKey,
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
    let cert_tecnico = cert(
        &ca,
        CertKind::Technician,
        &tecnico,
        "Mario Rossi",
        "Tecnico TERS Industry",
        &["Cliente Srl"],
        2,
    );
    Mondo {
        ca,
        broker,
        cliente,
        tecnico,
        cert_tecnico,
    }
}

fn login(b: &mut Broker, key: &SoftKey, cert: &Certificate) -> Result<Id, BrokerError> {
    let c = b.login_challenge(NOW).unwrap();
    let sig = key.sign(Domain::TechLogin, &c).unwrap();
    b.login(cert, c, &sig, NOW)
}

fn qr(m: &Mondo) -> SignedQr {
    SignedQr::create("MAC-0001", NOW, 600, &m.cliente).unwrap()
}

fn risposta(id: Id, accept: bool, profile: Profile, key: &SoftKey) -> SignedDecision {
    SignedDecision::sign(
        &DecisionBody {
            v: FORMAT_VERSION,
            request_id: id,
            machine: "MAC-0001".into(),
            accept,
            profile,
            language: "de".into(),
            at: NOW + 10,
        },
        key,
    )
    .unwrap()
}

#[test]
fn flusso_completo_accettato_con_profilo_ridotto() {
    let mut m = mondo();
    let cert = m.cert_tecnico.clone();
    let t = login(&mut m.broker, &m.tecnico, &cert).unwrap();
    let id = m
        .broker
        .request_session(&t, &qr(&m), Profile::FULL, NOW + 5)
        .unwrap();
    let vista = m.broker.pending_for("MAC-0001", NOW + 6).unwrap();
    assert_eq!(vista.technician, "Mario Rossi");
    assert_eq!(vista.requested, Profile::FULL);
    assert_eq!(
        m.broker.request_state(&t, &id, NOW + 7).unwrap(),
        RequestState::Pending
    );
    let ridotto = Profile {
        view: true,
        control: true,
        files: false,
    };
    let d = risposta(id, true, ridotto, &m.cliente);
    let s = m.broker.decide(&d, NOW + 10).unwrap();
    assert_eq!(
        s,
        RequestState::Accepted {
            profile: ridotto,
            language: "de".into()
        }
    );
    assert_eq!(m.broker.request_state(&t, &id, NOW + 11).unwrap(), s);
    assert!(m.broker.pending_for("MAC-0001", NOW + 12).is_none());
}

#[test]
fn rifiuto() {
    let mut m = mondo();
    let cert = m.cert_tecnico.clone();
    let t = login(&mut m.broker, &m.tecnico, &cert).unwrap();
    let id = m
        .broker
        .request_session(&t, &qr(&m), Profile::FULL, NOW)
        .unwrap();
    let d = risposta(id, false, Profile::VIEW_ONLY, &m.cliente);
    assert_eq!(
        m.broker.decide(&d, NOW + 10).unwrap(),
        RequestState::Rejected
    );
}

#[test]
fn nessuna_risposta_entro_due_minuti() {
    let mut m = mondo();
    let cert = m.cert_tecnico.clone();
    let t = login(&mut m.broker, &m.tecnico, &cert).unwrap();
    let id = m
        .broker
        .request_session(&t, &qr(&m), Profile::FULL, NOW)
        .unwrap();
    assert!(m.broker.pending_for("MAC-0001", NOW + 121).is_none());
    assert_eq!(
        m.broker.request_state(&t, &id, NOW + 122).unwrap(),
        RequestState::TimedOut
    );
    let d = risposta(id, true, Profile::VIEW_ONLY, &m.cliente);
    assert_eq!(
        m.broker.decide(&d, NOW + 130),
        Err(BrokerError::UnknownRequest)
    );
}

#[test]
fn il_cliente_non_puo_concedere_piu_del_richiesto() {
    let mut m = mondo();
    let cert = m.cert_tecnico.clone();
    let t = login(&mut m.broker, &m.tecnico, &cert).unwrap();
    let id = m
        .broker
        .request_session(&t, &qr(&m), Profile::VIEW_ONLY, NOW)
        .unwrap();
    let d = risposta(id, true, Profile::FULL, &m.cliente);
    assert_eq!(
        m.broker.decide(&d, NOW + 10),
        Err(BrokerError::ProfileEscalation)
    );
}

#[test]
fn il_server_non_puo_falsificare_l_accetta() {
    let mut m = mondo();
    let cert = m.cert_tecnico.clone();
    let t = login(&mut m.broker, &m.tecnico, &cert).unwrap();
    let id = m
        .broker
        .request_session(&t, &qr(&m), Profile::FULL, NOW)
        .unwrap();
    let falsario = SoftKey::generate().unwrap();
    let d = risposta(id, true, Profile::FULL, &falsario);
    assert!(matches!(
        m.broker.decide(&d, NOW + 10),
        Err(BrokerError::Proto(ProtoError::Crypto(_)))
    ));
    assert!(m.broker.pending_for("MAC-0001", NOW + 11).is_some());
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
    let q = qr(&m);
    assert_eq!(
        m.broker.request_session(&t, &q, Profile::FULL, NOW),
        Err(BrokerError::WrongRole)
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
    assert_eq!(
        m.broker.request_session(&t, &qr(&m), Profile::FULL, NOW),
        Err(BrokerError::NotAuthorized)
    );
}

#[test]
fn tecnico_revocato_dopo_il_login() {
    let mut m = mondo();
    let cert = m.cert_tecnico.clone();
    let t = login(&mut m.broker, &m.tecnico, &cert).unwrap();
    m.broker.update_revocations(crl(&m.ca, vec![[2; 16]]), NOW);
    assert_eq!(
        m.broker.request_session(&t, &qr(&m), Profile::FULL, NOW),
        Err(BrokerError::Proto(ProtoError::Revoked))
    );
}

#[test]
fn senza_login_nessuna_richiesta() {
    let mut m = mondo();
    let q = qr(&m);
    assert_eq!(
        m.broker.request_session(&[9; 16], &q, Profile::FULL, NOW),
        Err(BrokerError::NotLoggedIn)
    );
}

#[test]
fn qr_riusato() {
    let mut m = mondo();
    let cert = m.cert_tecnico.clone();
    let t = login(&mut m.broker, &m.tecnico, &cert).unwrap();
    let q = qr(&m);
    m.broker
        .request_session(&t, &q, Profile::FULL, NOW)
        .unwrap();
    assert_eq!(
        m.broker.request_session(&t, &q, Profile::FULL, NOW + 1),
        Err(BrokerError::Proto(ProtoError::Replay))
    );
}

#[test]
fn macchina_sconosciuta() {
    let mut m = mondo();
    let cert = m.cert_tecnico.clone();
    let t = login(&mut m.broker, &m.tecnico, &cert).unwrap();
    let q = SignedQr::create("MAC-XXXX", NOW, 600, &m.cliente).unwrap();
    assert_eq!(
        m.broker.request_session(&t, &q, Profile::FULL, NOW),
        Err(BrokerError::UnknownMachine)
    );
}

#[test]
fn i_rifiuti_finiscono_nel_registro() {
    let mut m = mondo();
    let q = qr(&m);
    let _ = m.broker.request_session(&[9; 16], &q, Profile::FULL, NOW);
    assert!(m.broker.log().iter().any(|e| e.what.starts_with("RIFIUTO")));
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
    let id = m
        .broker
        .request_session(&t, &qr(m), Profile::FULL, NOW)
        .unwrap();
    let v = m.broker.pending_for_login(&mt, NOW + 1).unwrap().unwrap();
    assert_eq!(v.id, id);
    let d = risposta(id, true, Profile::VIEW_ONLY, &m.cliente);
    m.broker.decide_with_login(&mt, &d, NOW + 2).unwrap();
    (t, mt, id)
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
    let id = m
        .broker
        .request_session(&t, &qr(&m), Profile::FULL, NOW)
        .unwrap();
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
    let id = m
        .broker
        .request_session(&t, &qr(&m), Profile::FULL, NOW)
        .unwrap();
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
    let id = m
        .broker
        .request_session(&t, &qr(&m), Profile::FULL, NOW)
        .unwrap();
    let altra = SoftKey::generate().unwrap();
    let c = cert_fn(&m.ca, &altra);
    let mt2 = login(&mut m.broker, &altra, &c).unwrap();
    let d = risposta(id, true, Profile::VIEW_ONLY, &m.cliente);
    assert_eq!(
        m.broker.decide_with_login(&mt2, &d, NOW + 1),
        Err(BrokerError::DecisionMismatch)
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
        let mc = cert_fn2(&m);
        login(&mut b, &m.cliente, &mc).unwrap();
        b.request_session(&t, &q, Profile::FULL, NOW).unwrap();
    }
    let mut b = Broker::with_storage(anchor, crl, &dir, NOW + 5).unwrap();
    assert_eq!(b.used_codes(), 1);
    let t = login(&mut b, &m.tecnico, &cert).unwrap();
    let mc = cert_fn2(&m);
    login(&mut b, &m.cliente, &mc).unwrap();
    assert_eq!(
        b.request_session(&t, &q, Profile::FULL, NOW + 6),
        Err(BrokerError::Proto(ProtoError::Replay))
    );
    let (n, _) = ters_industry_server::audit::verify(&dir.join("registro.log")).unwrap();
    assert!(n >= 6, "eventi registrati: {n}");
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
    assert!(a.customer.is_empty());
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
    let cert_t = m.cert_tecnico.clone();
    let t = login(&mut broker, &m.tecnico, &cert_t).unwrap();
    let mc = cert_fn2(&m);
    let mt = login(&mut broker, &m.cliente, &mc).unwrap();
    let q = qr(&m);
    let id = broker.request_session(&t, &q, Profile::FULL, NOW).unwrap();
    let d = risposta(id, true, Profile::FULL, &m.cliente);
    broker.decide_with_login(&mt, &d, NOW + 2).unwrap();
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
    assert!(a.customer.is_empty());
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
    let t = login(&mut b, &m.tecnico, &cert).unwrap();
    b.request_session(&t, &q, Profile::FULL, NOW + 6).unwrap();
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
        b.request_session(&t, &q, Profile::FULL, NOW).unwrap();
        copia = b.backup(NOW + 1).unwrap();
    }
    std::fs::remove_file(dir.join("centralino.sqlite")).unwrap();
    let _ = std::fs::remove_file(dir.join("centralino.sqlite-wal"));
    let _ = std::fs::remove_file(dir.join("centralino.sqlite-shm"));
    Broker::restore_storage(&dir, Some(&copia)).unwrap();
    let mut b = Broker::with_storage(anchor, lista, &dir, NOW + 5).unwrap();
    assert_eq!(b.used_codes(), 1);
    let t = login(&mut b, &m.tecnico, &cert).unwrap();
    assert_eq!(
        b.request_session(&t, &q, Profile::FULL, NOW + 6),
        Err(BrokerError::Proto(ProtoError::Replay))
    );
}

#[test]
fn cento_sessioni_e_la_centunesima_rifiutata() {
    let ca = SoftKey::generate().unwrap();
    let anchor = TrustAnchor::new(Env::Dev, &ca.public_key());
    let mut broker = Broker::new(anchor, crl(&ca, vec![]));
    let tecnico = SoftKey::generate().unwrap();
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
    let mut last = None;
    for i in 0..100u8 {
        let machine_key = SoftKey::generate().unwrap();
        let name = format!("MAC-{i:04}");
        broker
            .register_machine(
                cert(
                    &ca,
                    CertKind::Machine,
                    &machine_key,
                    &name,
                    "Cliente Srl",
                    &[],
                    10 + i,
                ),
                NOW,
            )
            .unwrap();
        let qr = SignedQr::create(&name, NOW, 600, &machine_key).unwrap();
        let id = broker
            .request_session(&t, &qr, Profile::VIEW_ONLY, NOW)
            .unwrap();
        let mt = login(
            &mut broker,
            &machine_key,
            &cert(
                &ca,
                CertKind::Machine,
                &machine_key,
                &name,
                "Cliente Srl",
                &[],
                10 + i,
            ),
        )
        .unwrap();
        let decision = SignedDecision::sign(
            &DecisionBody {
                v: FORMAT_VERSION,
                request_id: id,
                machine: name,
                accept: true,
                profile: Profile::VIEW_ONLY,
                language: "en".into(),
                at: NOW + 1,
            },
            &machine_key,
        )
        .unwrap();
        broker.decide_with_login(&mt, &decision, NOW + 1).unwrap();
        last = Some((machine_key, i));
    }
    assert_eq!(broker.sessions_view().len(), 100);
    let extra_key = SoftKey::generate().unwrap();
    broker
        .register_machine(
            cert(
                &ca,
                CertKind::Machine,
                &extra_key,
                "MAC-EXTRA",
                "Cliente Srl",
                &[],
                200,
            ),
            NOW,
        )
        .unwrap();
    let qr = SignedQr::create("MAC-EXTRA", NOW, 600, &extra_key).unwrap();
    assert_eq!(
        broker.request_session(&t, &qr, Profile::VIEW_ONLY, NOW),
        Err(BrokerError::TooManySessions)
    );
    let _ = last;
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
