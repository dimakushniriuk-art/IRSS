//! Schede rimaste del blocco 5: omonimi, uscita di un ospite, disco.
#![allow(clippy::unwrap_used, missing_docs)]

use ters_industry_core_crypto::{Signer, SoftKey};
use ters_industry_proto::*;
use ters_industry_server::*;

const NOW: u64 = 1_800_000_000;
const DAY: u64 = 86_400;

fn cert(ca: &SoftKey, key: &SoftKey, subject: &str, person: &str, serial: u8) -> Certificate {
    Certificate::issue(
        CertBody {
            v: FORMAT_VERSION,
            env: Env::Dev,
            kind: CertKind::Technician,
            serial: [serial; 16],
            subject: subject.into(),
            person_id: person.into(),
            organization: "Tecnico".into(),
            company: String::new(),
            customers: vec!["Cliente".into()],
            key_serial: format!("SIM{serial}"),
            public_key: key.public_key().to_sec1(),
            not_before: NOW - DAY,
            not_after: NOW + 365 * DAY,
            issuer: [0; 8],
        },
        ca,
    )
    .unwrap()
}

#[test]
fn blocco_per_nome_rifiuta_gli_omonimi() {
    let ca = SoftKey::generate().unwrap();
    let a = SoftKey::generate().unwrap();
    let b = SoftKey::generate().unwrap();
    let crl = RevocationList::issue(Env::Dev, vec![], NOW - 60, NOW + 7 * DAY, &ca).unwrap();
    let mut broker = Broker::new(TrustAnchor::new(Env::Dev, &ca.public_key()), crl);
    broker
        .load_signed_cert(cert(&ca, &a, "Mario", "prs-mario-1", 2), NOW)
        .unwrap();
    broker
        .load_signed_cert(cert(&ca, &b, "Mario", "prs-mario-2", 3), NOW)
        .unwrap();
    let err = broker.block("Mario", "IT", NOW + 1).unwrap_err();
    assert!(err.contains("TERS Industry"), "{err}");
    broker.block("prs-mario-1", "IT", NOW + 2).unwrap();
    assert!(broker.is_blocked("prs-mario-1"));
    assert!(!broker.is_blocked("prs-mario-2"));
}

#[test]
fn disco_guasto_non_carica_una_chiave() {
    let ca = SoftKey::generate().unwrap();
    let a = SoftKey::generate().unwrap();
    let crl = RevocationList::issue(Env::Dev, vec![], NOW - 60, NOW + 7 * DAY, &ca).unwrap();
    let mut broker = Broker::new(TrustAnchor::new(Env::Dev, &ca.public_key()), crl);
    broker.segna_disco_guasto();
    assert!(
        broker
            .load_signed_cert(cert(&ca, &a, "Mario", "prs-mario-1", 2), NOW)
            .is_err()
    );
}
