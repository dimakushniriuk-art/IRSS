//! Copia verificata prima del ripristino; un blocco non torna indietro.
#![allow(clippy::unwrap_used, missing_docs)]

use ters_industry_core_crypto::{Signer, SoftKey};
use ters_industry_proto::*;
use ters_industry_server::*;

const NOW: u64 = 1_800_000_000;
const DAY: u64 = 86_400;

fn cert(ca: &SoftKey, key: &SoftKey, subject: &str) -> Certificate {
    Certificate::issue(
        CertBody {
            v: FORMAT_VERSION,
            env: Env::Dev,
            kind: CertKind::Technician,
            serial: [2; 16],
            subject: subject.into(),
            person_id: "prs-mario".into(),
            organization: "Tecnico".into(),
            company: String::new(),
            customers: vec!["Cliente".into()],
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

fn dir_prova() -> std::path::PathBuf {
    std::env::temp_dir().join(format!(
        "ters-industry-ripristino-{}",
        ters_industry_core_crypto::hex(&ters_industry_core_crypto::random_nonce().unwrap())
    ))
}

#[test]
fn copia_corrotta_non_si_ripristina() {
    let dir = dir_prova();
    std::fs::create_dir_all(dir.join("backup")).unwrap();
    let bad = dir.join("backup").join("centralino-1.sqlite");
    std::fs::write(&bad, b"non e sqlite").unwrap();
    let err = Broker::restore_storage(&dir, Some(&bad)).unwrap_err();
    assert!(err.contains("TERS Industry"), "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn dopo_ripristino_il_blocco_resta() {
    let ca = SoftKey::generate().unwrap();
    let tech = SoftKey::generate().unwrap();
    let lista = RevocationList::issue(Env::Dev, vec![], NOW - 60, NOW + 7 * DAY, &ca).unwrap();
    let anchor = TrustAnchor::new(Env::Dev, &ca.public_key());
    let dir = dir_prova();
    let copia;
    {
        let mut b = Broker::with_storage(anchor.clone(), lista.clone(), &dir, NOW).unwrap();
        b.load_signed_cert(cert(&ca, &tech, "Mario"), NOW).unwrap();
        copia = b.backup(NOW + 1).unwrap();
        b.block("Mario", "IT", NOW + 2).unwrap();
        assert!(b.is_blocked("Mario"));
    }
    Broker::restore_storage(&dir, Some(&copia)).unwrap();
    let b = Broker::with_storage(anchor, lista, &dir, NOW + 5).unwrap();
    assert!(b.is_blocked("Mario"), "il blocco è tornato indietro");
    let _ = std::fs::remove_dir_all(&dir);
}
