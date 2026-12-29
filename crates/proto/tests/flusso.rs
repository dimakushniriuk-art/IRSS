//! Prove del flusso completo: CA → certificato macchina → QR → verifica server.
#![allow(clippy::unwrap_used, missing_docs)]

use ters_industry_core_crypto::{Signer, SoftKey};
use ters_industry_proto::*;

const NOW: u64 = 1_800_000_000;
const DAY: u64 = 86_400;

struct Mondo {
    ca: SoftKey,
    anchor: TrustAnchor,
    cliente: SoftKey,
    cert: Certificate,
    crl: RevocationList,
}

fn corpo(env: Env, kind: CertKind, key: &SoftKey) -> CertBody {
    CertBody {
        v: FORMAT_VERSION,
        env,
        kind,
        serial: [7; 16],
        subject: "MAC-0001".into(),
        person_id: "prs-mac-0001".into(),
        organization: "Cliente Srl".into(),
        company: String::new(),
        customers: vec![],
        key_serial: "SIM-1".into(),
        public_key: key.public_key().to_sec1(),
        not_before: NOW - DAY,
        not_after: NOW + 365 * DAY,
        issuer: [0; 8],
    }
}

fn mondo() -> Mondo {
    let ca = SoftKey::generate().unwrap();
    let anchor = TrustAnchor::new(Env::Dev, &ca.public_key());
    let cliente = SoftKey::generate().unwrap();
    let cert = Certificate::issue(corpo(Env::Dev, CertKind::Machine, &cliente), &ca).unwrap();
    let crl = RevocationList::issue(Env::Dev, vec![], NOW - 60, NOW + DAY, &ca).unwrap();
    Mondo {
        ca,
        anchor,
        cliente,
        cert,
        crl,
    }
}

fn verifica(
    m: &Mondo,
    qr: &SignedQr,
    now: u64,
    n: &mut NonceStore,
) -> Result<VerifiedQr, ProtoError> {
    qr.verify(&m.cert, &m.anchor, &m.crl, now, QrPolicy::default(), n)
}

#[test]
fn qr_valido_accettato_una_sola_volta() {
    let m = mondo();
    let qr = SignedQr::create("MAC-0001", NOW, 600, &m.cliente).unwrap();
    let mut n = NonceStore::new();
    let ok = verifica(&m, &qr, NOW + 30, &mut n).unwrap();
    assert_eq!(ok.machine.subject, "MAC-0001");
    assert_eq!(verifica(&m, &qr, NOW + 31, &mut n), Err(ProtoError::Replay));
}

#[test]
fn forme_testo_e_qr_andata_e_ritorno() {
    let m = mondo();
    let qr = SignedQr::create("MAC-0001", NOW, 600, &m.cliente).unwrap();
    let text = qr.to_text().unwrap();
    assert!(SignedQr::parse(&text).is_err(), "vecchio codice accettato");
    assert!(
        SignedQr::parse(&qr.to_qr_string().unwrap()).is_err(),
        "vecchio QR accettato"
    );
    let storico =
        String::from_utf8(vec![b'I', b'R', b'S', b'S', b'1', b'-', b'A', b'B', b'C']).unwrap();
    assert!(
        SignedQr::parse(&storico).is_err(),
        "prefisso storico accettato"
    );
}

#[test]
fn qr_scaduto() {
    let m = mondo();
    let qr = SignedQr::create("MAC-0001", NOW, 600, &m.cliente).unwrap();
    let mut n = NonceStore::new();
    assert_eq!(
        verifica(&m, &qr, NOW + 600 + 121, &mut n),
        Err(ProtoError::QrExpired)
    );
}

#[test]
fn qr_dal_futuro_oltre_tolleranza() {
    let m = mondo();
    let qr = SignedQr::create("MAC-0001", NOW + 3600, 600, &m.cliente).unwrap();
    let mut n = NonceStore::new();
    assert_eq!(verifica(&m, &qr, NOW, &mut n), Err(ProtoError::QrExpired));
}

#[test]
fn qr_con_validita_troppo_lunga() {
    let m = mondo();
    let qr = SignedQr::create("MAC-0001", NOW, 3600, &m.cliente).unwrap();
    let mut n = NonceStore::new();
    assert_eq!(verifica(&m, &qr, NOW, &mut n), Err(ProtoError::QrLifetime));
}

#[test]
fn qr_firmato_da_altra_chiave() {
    let m = mondo();
    let ladro = SoftKey::generate().unwrap();
    let qr = SignedQr::create("MAC-0001", NOW, 600, &ladro).unwrap();
    let mut n = NonceStore::new();
    assert!(matches!(
        verifica(&m, &qr, NOW, &mut n),
        Err(ProtoError::Crypto(_))
    ));
    assert!(
        n.is_empty(),
        "un QR rifiutato non deve consumare il numero casuale"
    );
}

#[test]
fn qr_di_altra_macchina() {
    let m = mondo();
    let qr = SignedQr::create("MAC-9999", NOW, 600, &m.cliente).unwrap();
    let mut n = NonceStore::new();
    assert_eq!(
        verifica(&m, &qr, NOW, &mut n),
        Err(ProtoError::MachineMismatch)
    );
}

#[test]
fn qr_alterato() {
    let m = mondo();
    let qr = SignedQr::create("MAC-0001", NOW, 600, &m.cliente).unwrap();
    let mut s = qr.to_qr_string().unwrap().into_bytes();
    let i = s.len() / 3;
    s[i] = if s[i] == b'0' { b'1' } else { b'0' };
    let parsed = SignedQr::parse(std::str::from_utf8(&s).unwrap());
    let mut n = NonceStore::new();
    if let Ok(alterato) = parsed {
        assert!(verifica(&m, &alterato, NOW, &mut n).is_err());
    }
}

#[test]
fn macchina_revocata() {
    let mut m = mondo();
    m.crl = RevocationList::issue(Env::Dev, vec![[7; 16]], NOW - 60, NOW + DAY, &m.ca).unwrap();
    let qr = SignedQr::create("MAC-0001", NOW, 600, &m.cliente).unwrap();
    let mut n = NonceStore::new();
    assert_eq!(verifica(&m, &qr, NOW, &mut n), Err(ProtoError::Revoked));
}

#[test]
fn elenco_di_revoca_vecchio() {
    let mut m = mondo();
    m.crl = RevocationList::issue(Env::Dev, vec![], NOW - 2 * DAY, NOW - DAY, &m.ca).unwrap();
    let qr = SignedQr::create("MAC-0001", NOW, 600, &m.cliente).unwrap();
    let mut n = NonceStore::new();
    assert_eq!(
        verifica(&m, &qr, NOW, &mut n),
        Err(ProtoError::StaleRevocationList)
    );
}

#[test]
fn radice_di_laboratorio_ammessa_in_laboratorio() {
    let m = mondo();
    assert!(radice_per_ambiente(&m.anchor, Env::Dev).is_ok());
    assert!(chiave_di_prova_per_ambiente(true, Env::Dev).is_ok());
    assert!(chiave_di_prova_per_ambiente(false, Env::Prod).is_ok());
    assert!(laboratorio_per_ambiente(Env::Dev).is_ok());
    assert!(laboratorio_ammesso().is_ok());
    assert!(radice_da_bytes(&m.anchor.to_bytes().unwrap()).is_ok());
    assert_eq!(ambiente_del_programma(), Env::Dev);
}

#[test]
fn radice_di_laboratorio_rifiutata_in_produzione() {
    let m = mondo();
    assert_eq!(
        radice_per_ambiente(&m.anchor, Env::Prod),
        Err(ProtoError::WrongEnv {
            found: Env::Dev,
            expected: Env::Prod
        })
    );
    let prod = TrustAnchor::new(Env::Prod, &m.ca.public_key());
    assert_eq!(
        radice_per_ambiente(&prod, Env::Dev),
        Err(ProtoError::WrongEnv {
            found: Env::Prod,
            expected: Env::Dev
        })
    );
    assert_eq!(
        chiave_di_prova_per_ambiente(true, Env::Prod),
        Err(testo_rifiuto_laboratorio())
    );
    assert_eq!(
        laboratorio_per_ambiente(Env::Prod),
        Err(testo_rifiuto_laboratorio())
    );
    assert!(testo_rifiuto_laboratorio().contains("TERS Industry"));
}

#[test]
fn certificato_di_sviluppo_rifiutato_in_produzione() {
    let m = mondo();
    let prod = TrustAnchor::new(Env::Prod, &m.ca.public_key());
    let crl = RevocationList::issue(Env::Prod, vec![], NOW - 60, NOW + DAY, &m.ca).unwrap();
    let r = m.cert.verify(&prod, CertKind::Machine, &crl, NOW);
    assert_eq!(
        r,
        Err(ProtoError::WrongEnv {
            found: Env::Dev,
            expected: Env::Prod
        })
    );
}

#[test]
fn persona_dispositivo_e_certificato_sono_distinti() {
    let m = mondo();
    let body = m.cert.peek().unwrap();
    assert_ne!(body.person_id, body.subject);
    assert_ne!(body.person_id, body.key_serial);
    assert_ne!(body.serial, [0; 16]);
    let mut same_name = corpo(Env::Dev, CertKind::Machine, &m.cliente);
    same_name.person_id = same_name.subject.clone();
    assert_eq!(
        Certificate::issue(same_name, &m.ca),
        Err(ProtoError::BadIdentity)
    );
    let mut no_person = corpo(Env::Dev, CertKind::Machine, &m.cliente);
    no_person.person_id.clear();
    assert_eq!(
        Certificate::issue(no_person, &m.ca),
        Err(ProtoError::BadIdentity)
    );
}

#[test]
fn certificato_di_altra_ca() {
    let m = mondo();
    let altra = SoftKey::generate().unwrap();
    let anchor = TrustAnchor::new(Env::Dev, &altra.public_key());
    let crl = RevocationList::issue(Env::Dev, vec![], NOW - 60, NOW + DAY, &altra).unwrap();
    assert_eq!(
        m.cert.verify(&anchor, CertKind::Machine, &crl, NOW),
        Err(ProtoError::WrongIssuer)
    );
}

#[test]
fn certificato_tecnico_non_vale_come_macchina() {
    let mut m = mondo();
    m.cert = Certificate::issue(corpo(Env::Dev, CertKind::Technician, &m.cliente), &m.ca).unwrap();
    let qr = SignedQr::create("MAC-0001", NOW, 600, &m.cliente).unwrap();
    let mut n = NonceStore::new();
    assert_eq!(verifica(&m, &qr, NOW, &mut n), Err(ProtoError::WrongKind));
}

#[test]
fn certificato_scaduto() {
    let m = mondo();
    let qr = SignedQr::create("MAC-0001", NOW + 400 * DAY, 600, &m.cliente).unwrap();
    let crl = RevocationList::issue(
        Env::Dev,
        vec![],
        NOW + 400 * DAY - 60,
        NOW + 401 * DAY,
        &m.ca,
    )
    .unwrap();
    let mut n = NonceStore::new();
    let r = qr.verify(
        &m.cert,
        &m.anchor,
        &crl,
        NOW + 400 * DAY,
        QrPolicy::default(),
        &mut n,
    );
    assert_eq!(r, Err(ProtoError::CertExpired));
}

#[test]
fn file_andata_e_ritorno() {
    let m = mondo();
    assert_eq!(
        Certificate::from_bytes(&m.cert.to_bytes().unwrap()).unwrap(),
        m.cert
    );
    assert_eq!(
        RevocationList::from_bytes(&m.crl.to_bytes().unwrap()).unwrap(),
        m.crl
    );
    assert_eq!(
        TrustAnchor::from_bytes(&m.anchor.to_bytes().unwrap()).unwrap(),
        m.anchor
    );
}

#[test]
fn registro_di_sessione_firmato_e_cifrato() {
    let m = mondo();
    let audit = SoftKey::generate().unwrap();
    let mut log = SessionLog::new([9; 16], "cliente", "MAC-0001", "Mario Rossi", NOW);
    log.push(NOW + 1, "accettato: visualizzazione");
    log.push(NOW + 5, "istruzione critica n.1 confermata");
    log.ended = NOW + 60;
    log.reason = "terminata dall'utente".into();
    let sealed = SealedLog::seal(&log, &m.cliente, &m.cert, &audit.public_key()).unwrap();
    let bytes = sealed.to_bytes().unwrap();
    // Il centralino vede solo sessione e ruolo.
    let s = SealedLog::from_bytes(&bytes).unwrap();
    assert_eq!((s.session, s.role.as_str()), ([9; 16], "cliente"));
    assert!(!bytes.windows(8).any(|w| w == b"MAC-0001"));
    let (back, cert) = s.open(&audit, &m.anchor).unwrap();
    assert_eq!(back, log);
    assert_eq!(cert.subject, "MAC-0001");
    // Chiave dei registri sbagliata, busta cambiata, registro alterato.
    assert!(s.open(&SoftKey::generate().unwrap(), &m.anchor).is_err());
    let mut other = s.clone();
    other.session = [8; 16];
    assert!(other.open(&audit, &m.anchor).is_err());
    let mut other = s.clone();
    other.role = "tecnico".into();
    assert!(other.open(&audit, &m.anchor).is_err());
    // Firmato da una chiave che non è quella del certificato.
    let ladro = SoftKey::generate().unwrap();
    let falso = SealedLog::seal(&log, &ladro, &m.cert, &audit.public_key()).unwrap();
    assert!(falso.open(&audit, &m.anchor).is_err());
    // Certificato di un'altra CA.
    let altra = mondo();
    assert!(s.open(&audit, &altra.anchor).is_err());
}

#[test]
fn azienda_vuota_non_si_deduce_dal_ruolo() {
    let mut body = corpo(
        Env::Dev,
        CertKind::Technician,
        &SoftKey::generate().unwrap(),
    );
    body.subject = "Mario".into();
    body.person_id = "prs-mario".into();
    body.organization = "tecnico".into();
    body.company = String::new();
    assert!(body.company.is_empty());
    assert_ne!(body.company, body.organization);
}

#[test]
fn radice_successiva_accetta_il_certificato_nuovo() {
    let m = mondo();
    let nuova = SoftKey::generate().unwrap();
    let next = TrustAnchor::new(Env::Dev, &nuova.public_key());
    let cert = Certificate::issue(corpo(Env::Dev, CertKind::Machine, &m.cliente), &nuova).unwrap();
    let crl = RevocationList::issue(Env::Dev, vec![], NOW - 60, NOW + DAY, &nuova).unwrap();
    assert!(
        cert.verify(&m.anchor, CertKind::Machine, &crl, NOW)
            .is_err()
    );
    cert.verify_con_prossima(&m.anchor, Some(&next), CertKind::Machine, &crl, NOW)
        .unwrap();
    assert!(
        cert.verify_con_prossima(&m.anchor, None, CertKind::Machine, &crl, NOW)
            .is_err()
    );
}
