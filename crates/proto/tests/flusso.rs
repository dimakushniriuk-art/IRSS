//! Prove del flusso completo: CA → certificato macchina → QR → verifica server.
#![allow(clippy::unwrap_used, missing_docs)]

use irss_core_crypto::{Signer, SoftKey};
use irss_proto::*;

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
        organization: "Cliente Srl".into(),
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
    assert!(text.starts_with("IRSS1-"));
    assert!(text.len() < 260, "testo troppo lungo: {}", text.len());
    assert_eq!(SignedQr::parse(&text).unwrap(), qr);
    assert_eq!(
        SignedQr::parse(&text.to_lowercase().replace("irss1-", "IRSS1-")).unwrap(),
        qr
    );
    assert_eq!(SignedQr::parse(&qr.to_qr_string().unwrap()).unwrap(), qr);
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
