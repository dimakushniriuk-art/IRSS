//! Prove della schermata IT: aggiunta con chiave madre, blocco senza.
#![allow(clippy::unwrap_used, missing_docs)]

use ters_industry_core_crypto::{Signer, SoftKey};
use ters_industry_proto::*;
use ters_industry_server::*;

const NOW: u64 = 1_800_000_000;
const DAY: u64 = 86_400;

fn cert(
    ca: &SoftKey,
    kind: CertKind,
    key: &SoftKey,
    subject: &str,
    org: &str,
    serial: u8,
) -> Certificate {
    Certificate::issue(
        CertBody {
            v: FORMAT_VERSION,
            env: Env::Dev,
            kind,
            serial: [serial; 16],
            subject: subject.into(),
            person_id: format!("prs-{subject}"),
            organization: org.into(),
            company: String::new(),
            customers: vec![],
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

fn crl(ca: &SoftKey) -> RevocationList {
    RevocationList::issue(Env::Dev, vec![], NOW - 60, NOW + 7 * DAY, ca).unwrap()
}

#[test]
fn aggiunta_senza_madre_si_rifiuta() {
    let ca = SoftKey::generate().unwrap();
    let machine = SoftKey::generate().unwrap();
    let mut broker = Broker::new(TrustAnchor::new(Env::Dev, &ca.public_key()), crl(&ca));
    let dir = std::env::temp_dir().join(format!("ters-industry-it-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let err = it::aggiungi(
        &mut broker,
        cert(&ca, CertKind::Machine, &machine, "MAC-1", "Cliente", 1),
        &dir,
        NOW,
    )
    .unwrap_err();
    assert!(err.contains("TERS Industry"), "{err}");
    assert!(broker.machines_view().is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn aggiunta_con_madre_e_blocco_senza_madre() {
    let ca = SoftKey::generate().unwrap();
    let machine = SoftKey::generate().unwrap();
    let mut broker = Broker::new(TrustAnchor::new(Env::Dev, &ca.public_key()), crl(&ca));
    let dir = std::env::temp_dir().join(format!("ters-industry-it-ok-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    std::fs::write(dir.join("madre.key"), b"presente").unwrap();
    let id = it::aggiungi(
        &mut broker,
        cert(&ca, CertKind::Machine, &machine, "MAC-1", "Cliente", 1),
        &dir,
        NOW,
    )
    .unwrap();
    assert_eq!(id, "MAC-1");
    assert_eq!(it::cerca(&broker, "mac").len(), 1);
    it::blocca(&mut broker, "MAC-1", NOW + 1).unwrap();
    assert!(broker.machines_view()[0].2);
    broker.remove_key("MAC-1", NOW + 2).unwrap();
    assert!(broker.machines_view().is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}
