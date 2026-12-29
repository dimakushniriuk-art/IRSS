//! Guasto di disco: niente nuove assistenze, blocco ancora possibile.
#![allow(clippy::unwrap_used, clippy::panic, missing_docs)]

use ters_industry_core_crypto::{Domain, Signer, SoftKey};
use ters_industry_proto::*;
use ters_industry_server::*;

const NOW: u64 = 1_800_000_000;
const DAY: u64 = 86_400;

fn cert(ca: &SoftKey, kind: CertKind, key: &SoftKey, subject: &str, serial: u8) -> Certificate {
    Certificate::issue(
        CertBody {
            v: FORMAT_VERSION,
            env: Env::Dev,
            kind,
            serial: [serial; 16],
            subject: subject.into(),
            person_id: format!("prs-{subject}"),
            organization: "Cliente".into(),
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

#[test]
fn disco_guasto_rifiuta_login_e_lascia_bloccare() {
    let ca = SoftKey::generate().unwrap();
    let tech = SoftKey::generate().unwrap();
    let crl = RevocationList::issue(Env::Dev, vec![], NOW - 60, NOW + 7 * DAY, &ca).unwrap();
    let mut broker = Broker::new(TrustAnchor::new(Env::Dev, &ca.public_key()), crl);
    broker
        .load_signed_cert(cert(&ca, CertKind::Technician, &tech, "Mario", 2), NOW)
        .unwrap();
    broker.segna_disco_guasto();
    assert!(!broker.disco_ok());
    let challenge = match broker.handle_api(ApiRequest::Challenge, NOW) {
        ApiResponse::Challenge { challenge, .. } => challenge,
        other => panic!("sfida: {other:?}"),
    };
    let sig = tech.sign(Domain::TechLogin, &challenge).unwrap();
    let reply = broker.handle_api(
        ApiRequest::Login {
            cert: cert(&ca, CertKind::Technician, &tech, "Mario", 2)
                .to_bytes()
                .unwrap(),
            challenge,
            sig,
            machine: None,
        },
        NOW,
    );
    match reply {
        ApiResponse::Error(e) => assert!(e.contains("TERS Industry") && e.contains("disco"), "{e}"),
        other => panic!("atteso rifiuto, trovato {other:?}"),
    }
    broker.block("Mario", "IT", NOW + 1).unwrap();
    assert!(broker.blocks_view().iter().any(|(s, _)| s == "Mario"));
}
