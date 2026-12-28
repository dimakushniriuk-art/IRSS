//! Simulatore di carico in laboratorio: 100 sessioni sul centralino e 100
//! coppie aperte sul relay, senza clienti veri.
//!
//! `cargo run --release -p ters-industry-robustezza --example carico`
#![forbid(unsafe_code)]
#![allow(missing_docs, clippy::unwrap_used)]

use std::sync::Arc;

use ters_industry_core_crypto::{Domain, Signer, SoftKey};
use ters_industry_proto::*;
use ters_industry_server::*;
use ters_industry_transport::{OpenRelay, RelayClient, RelayLimits, RelayServer};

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
            organization: "Cliente Srl".into(),
            customers: if kind == CertKind::Technician {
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

fn login(b: &mut Broker, key: &SoftKey, cert: &Certificate) -> Id {
    let c = b.login_challenge(NOW).unwrap();
    let sig = key.sign(Domain::TechLogin, &c).unwrap();
    b.login(cert, c, &sig, NOW).unwrap()
}

fn main() {
    let start = std::time::Instant::now();
    let ca = SoftKey::generate().unwrap();
    let anchor = TrustAnchor::new(Env::Dev, &ca.public_key());
    let crl = RevocationList::issue(Env::Dev, vec![], NOW - 60, NOW + 7 * DAY, &ca).unwrap();
    let mut broker = Broker::new(anchor, crl);
    let tecnico = SoftKey::generate().unwrap();
    let cert_t = cert(&ca, CertKind::Technician, &tecnico, "Mario Rossi", 2);
    let t = login(&mut broker, &tecnico, &cert_t);
    for i in 0..100u8 {
        let machine_key = SoftKey::generate().unwrap();
        let name = format!("MAC-{i:04}");
        let cert_m = cert(&ca, CertKind::Machine, &machine_key, &name, 10 + i);
        broker.register_machine(cert_m.clone(), NOW).unwrap();
        let qr = SignedQr::create(&name, NOW, 600, &machine_key).unwrap();
        let id = broker
            .request_session(&t, &qr, Profile::VIEW_ONLY, NOW)
            .unwrap();
        let mt = login(&mut broker, &machine_key, &cert_m);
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
    }
    println!(
        "sessioni aperte: {} in {} ms",
        broker.sessions_view().len(),
        start.elapsed().as_millis()
    );
    assert_eq!(broker.sessions_view().len(), 100);

    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let relay = RelayServer::bind("127.0.0.1:0".parse().unwrap())
            .unwrap()
            .with_limits(RelayLimits {
                per_ip: 400,
                total: 400,
                new_per_ip_10s: 400,
                api_per_sec: 400,
                ..Default::default()
            });
        let addr = relay.local_addr().unwrap();
        let cert = relay.certificate_der();
        tokio::spawn(relay.serve(Arc::new(OpenRelay)));
        let mut aperte = Vec::new();
        for i in 0..100u8 {
            let mut sid = [0u8; 16];
            sid[0] = i;
            sid[1] = 3;
            let mc = RelayClient::new(addr, &cert).unwrap();
            let tc = RelayClient::new(addr, &cert).unwrap();
            let (m, t) = tokio::join!(mc.open(sid, 1, [0; 16]), tc.open(sid, 2, [0; 16]));
            aperte.push((m.unwrap(), t.unwrap()));
        }
        println!(
            "coppie sul relay: {} in {} ms",
            aperte.len(),
            start.elapsed().as_millis()
        );
        assert_eq!(aperte.len(), 100);
    });
}
