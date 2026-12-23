//! Prove nate dall'esame del codice del 23 dicembre 2026: ognuna riproduce un
//! difetto trovato nel centralino.
#![allow(clippy::unwrap_used, missing_docs)]

use irss_core_crypto::{Domain, Signer, SoftKey};
use irss_proto::*;
use irss_server::*;

const NOW: u64 = 1_800_000_000;
const DAY: u64 = 86_400;

struct Mondo {
    ca: SoftKey,
    anchor: TrustAnchor,
    broker: Broker,
    cliente: SoftKey,
    cert_m: Certificate,
}

fn cert(ca: &SoftKey, kind: CertKind, key: &SoftKey, subject: &str, serial: u8) -> Certificate {
    let tecnico = kind == CertKind::Technician;
    Certificate::issue(
        CertBody {
            v: FORMAT_VERSION,
            env: Env::Dev,
            kind,
            serial: [serial; 16],
            subject: subject.into(),
            organization: if tecnico { "Tecnico" } else { "Cliente Srl" }.into(),
            customers: if tecnico {
                vec!["Cliente Srl".into()]
            } else {
                vec![]
            },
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

fn crl(ca: &SoftKey, revoked: Vec<[u8; 16]>, issued: u64) -> RevocationList {
    RevocationList::issue(Env::Dev, revoked, issued, NOW + 7 * DAY, ca).unwrap()
}

fn mondo() -> Mondo {
    let ca = SoftKey::generate().unwrap();
    let anchor = TrustAnchor::new(Env::Dev, &ca.public_key());
    let mut broker = Broker::new(anchor.clone(), crl(&ca, vec![], NOW - 60));
    let cliente = SoftKey::generate().unwrap();
    let cert_m = cert(&ca, CertKind::Machine, &cliente, "MAC-0001", 1);
    broker.register_machine(cert_m.clone(), NOW).unwrap();
    Mondo {
        ca,
        anchor,
        broker,
        cliente,
        cert_m,
    }
}

fn login(b: &mut Broker, key: &SoftKey, cert: &Certificate) -> Id {
    let c = b.login_challenge(NOW).unwrap();
    let sig = key.sign(Domain::TechLogin, &c).unwrap();
    b.login(cert, c, &sig, NOW).unwrap()
}

fn tecnico(m: &mut Mondo, nome: &str, serial: u8) -> Id {
    let k = SoftKey::generate().unwrap();
    let c = cert(&m.ca, CertKind::Technician, &k, nome, serial);
    login(&mut m.broker, &k, &c)
}

fn accetta(m: &mut Mondo, id: Id, profile: Profile, at: u64) {
    let d = SignedDecision::sign(
        &DecisionBody {
            v: FORMAT_VERSION,
            request_id: id,
            machine: "MAC-0001".into(),
            accept: true,
            profile,
            language: "en".into(),
            at,
        },
        &m.cliente,
    )
    .unwrap();
    m.broker.decide(&d, at).unwrap();
}

/// Sessione aperta del primo tecnico: (token tecnico, token macchina, sessione).
fn aperta(m: &mut Mondo) -> (Id, Id, Id) {
    let t = tecnico(m, "Mario Rossi", 2);
    let mt = login(&mut m.broker, &m.cliente, &m.cert_m);
    let qr = SignedQr::create("MAC-0001", NOW, 600, &m.cliente).unwrap();
    let id = m
        .broker
        .request_session(&t, &qr, Profile::FULL, NOW)
        .unwrap();
    accetta(m, id, Profile::FULL, NOW + 1);
    m.broker.authorize_join(&id, 2, &t, NOW + 2).unwrap();
    m.broker.authorize_join(&id, 1, &mt, NOW + 2).unwrap();
    (t, mt, id)
}

fn ospite(m: &mut Mondo, host: &Id, stanza: &Id, nome: &str, serial: u8) -> (Id, Id) {
    let tc = tecnico(m, nome, serial);
    let (inv, _) = m.broker.create_invite(host, stanza, NOW + 3).unwrap();
    let id = m.broker.join_invite(&tc, &inv, NOW + 3).unwrap();
    accetta(m, id, Profile::VIEW_ONLY, NOW + 4);
    (tc, id)
}

fn dir_prova(nome: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!(
        "irss-{nome}-{}",
        irss_core_crypto::hex(&irss_core_crypto::random_nonce().unwrap())
    ))
}

#[test]
fn sessione_abbandonata_libera_il_posto() {
    let mut m = mondo();
    let (_, mt, _) = aperta(&mut m);
    // I due PC si spengono: nessun battito e nessuna chiusura dichiarata.
    let dopo = NOW + 2 + SESSION_IDLE + 1;
    let _ = m.broker.pending_for_login(&mt, dopo);
    assert!(
        m.broker.sessions_view().is_empty(),
        "la sessione senza battito occupa ancora uno dei {MAX_SESSIONS} posti"
    );
}

#[test]
fn dieci_tecnici_anche_con_inviti_accettati_insieme() {
    let mut m = mondo();
    let (t, mt, id) = aperta(&mut m);
    let mut attese = Vec::new();
    for i in 0..12u8 {
        let tc = tecnico(&mut m, &format!("Tecnico {i}"), 10 + i);
        let (inv, _) = m.broker.create_invite(&t, &id, NOW + 3).unwrap();
        attese.push(m.broker.join_invite(&tc, &inv, NOW + 3).unwrap());
    }
    for r in attese {
        let d = SignedDecision::sign(
            &DecisionBody {
                v: FORMAT_VERSION,
                request_id: r,
                machine: "MAC-0001".into(),
                accept: true,
                profile: Profile::VIEW_ONLY,
                language: "en".into(),
                at: NOW + 4,
            },
            &m.cliente,
        )
        .unwrap();
        let _ = m.broker.decide(&d, NOW + 4);
    }
    let n = m
        .broker
        .list_party(&mt, &id, NOW + 5)
        .unwrap()
        .participants
        .len();
    assert!(n <= MAX_TECHS, "{n} tecnici nella stanza");
}

#[test]
fn passaggio_non_chiude_la_sessione_di_un_altro() {
    let mut m = mondo();
    let (t, _, id) = aperta(&mut m);
    let (tc, figlio) = ospite(&mut m, &t, &id, "Luca Bianchi", 3);
    // Il primo tecnico indica la sessione dell'ospite al posto della propria.
    let _ = m.broker.party_action(
        &t,
        &figlio,
        PartyOp::Handover {
            to: "Luca Bianchi".into(),
        },
        NOW + 5,
    );
    assert!(
        m.broker.authorize_join(&figlio, 2, &tc, NOW + 6).is_ok(),
        "la sessione di Luca è stata chiusa da Mario"
    );
}

#[test]
fn tecnico_bloccato_esce_dalla_stanza() {
    let mut m = mondo();
    let (t, mt, id) = aperta(&mut m);
    let (tc, _) = ospite(&mut m, &t, &id, "Luca Bianchi", 3);
    m.broker
        .party_action(
            &t,
            &id,
            PartyOp::PassCommand {
                to: "Luca Bianchi".into(),
            },
            NOW + 5,
        )
        .unwrap();
    m.broker.block("Luca Bianchi", "prova", NOW + 6).unwrap();
    let p = m.broker.list_party(&mt, &id, NOW + 7).unwrap();
    assert_ne!(
        p.commander.as_deref(),
        Some("Luca Bianchi"),
        "il tecnico bloccato ha ancora il comando"
    );
    assert!(m.broker.create_invite(&tc, &id, NOW + 8).is_err());
}

#[test]
fn chiusura_dalla_console_chiude_anche_gli_ospiti() {
    let mut m = mondo();
    let (t, _, id) = aperta(&mut m);
    ospite(&mut m, &t, &id, "Luca Bianchi", 3);
    m.broker.admin_close_session(&id, NOW + 5).unwrap();
    assert!(m.broker.sessions_view().is_empty());
}

#[test]
fn niente_cellulare_a_sessione_chiusa() {
    let mut m = mondo();
    let (t, _, id) = aperta(&mut m);
    m.broker.close_session(&t, &id, NOW + 5).unwrap();
    assert_eq!(
        m.broker.authorize_phone(&id, &t, NOW + 6),
        Err(BrokerError::JoinDenied)
    );
}

#[test]
fn una_revoca_non_torna_indietro() {
    let mut m = mondo();
    m.broker
        .load_signed_crl(crl(&m.ca, vec![[2; 16]], NOW - 10), NOW)
        .unwrap();
    // Il file sul disco è rimasto quello vecchio e viene riletto.
    m.broker
        .update_revocations(crl(&m.ca, vec![], NOW - 60), NOW + 1);
    assert_eq!(m.broker.revocations_view(NOW + 1).unwrap(), vec![[2; 16]]);
}

#[test]
fn una_revoca_sopravvive_al_riavvio() {
    let dir = dir_prova("crl");
    let m = mondo();
    let vecchio = crl(&m.ca, vec![], NOW - 60);
    {
        let mut b = Broker::with_storage(m.anchor.clone(), vecchio.clone(), &dir, NOW).unwrap();
        b.load_signed_crl(crl(&m.ca, vec![[2; 16]], NOW - 10), NOW)
            .unwrap();
    }
    let b = Broker::with_storage(m.anchor.clone(), vecchio, &dir, NOW + 5).unwrap();
    assert_eq!(b.revocations_view(NOW + 5).unwrap(), vec![[2; 16]]);
}

#[test]
fn due_centralini_sulla_stessa_cartella_non_rompono_il_registro() {
    let dir = dir_prova("doppio");
    let m = mondo();
    let lista = crl(&m.ca, vec![], NOW - 60);
    let mut primo = Broker::with_storage(m.anchor.clone(), lista.clone(), &dir, NOW).unwrap();
    // `irss-server blocca` mentre il centralino è acceso.
    if let Ok(mut secondo) = Broker::with_storage(m.anchor.clone(), lista.clone(), &dir, NOW + 1) {
        secondo.block("Mario Rossi", "prova", NOW + 1).unwrap();
    }
    primo.register_machine(m.cert_m.clone(), NOW + 2).unwrap();
    drop(primo);
    irss_server::audit::verify(&dir.join("registro.log")).unwrap();
    Broker::with_storage(m.anchor.clone(), lista, &dir, NOW + 3).unwrap();
}

#[test]
fn riga_troncata_da_mancanza_di_corrente_non_impedisce_l_avvio() {
    let dir = dir_prova("troncata");
    let m = mondo();
    let lista = crl(&m.ca, vec![], NOW - 60);
    drop(Broker::with_storage(m.anchor.clone(), lista.clone(), &dir, NOW).unwrap());
    use std::io::Write;
    std::fs::OpenOptions::new()
        .append(true)
        .open(dir.join("registro.log"))
        .unwrap()
        .write_all(b"1800000001\tmacchina regis")
        .unwrap();
    Broker::with_storage(m.anchor.clone(), lista, &dir, NOW + 5).unwrap();
    irss_server::audit::verify(&dir.join("registro.log")).unwrap();
}

#[test]
fn raffica_di_sfide_non_chiude_fuori_i_tecnici() {
    let mut m = mondo();
    for _ in 0..MAX_OPEN_CHALLENGES + 5 {
        let _ = m.broker.login_challenge(NOW);
    }
    tecnico(&mut m, "Mario Rossi", 2);
}
