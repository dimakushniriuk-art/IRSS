//! Simulatore di carico in laboratorio: 100 sessioni sul centralino
//! con archivio su disco, tempi di accessi e battiti anche durante le copie, e 100
//! coppie aperte sul relay, senza clienti veri.
//!
//! `cargo run --release -p ters-industry-robustezza --example carico`
#![forbid(unsafe_code)]
#![allow(missing_docs, clippy::unwrap_used)]

use std::sync::Arc;

use ters_industry_core_crypto::{Domain, Signer, SoftKey, hex, random_bytes};
use ters_industry_proto::*;
use ters_industry_server::collegamento::{
    ConnectOffer, ConsentOffer, connect_fields, consent_fields,
};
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
            person_id: format!("prs-{subject}"),
            organization: "Cliente Srl".into(),
            company: String::new(),
            customers: if kind == CertKind::Technician {
                vec!["Cliente Srl".into()]
            } else {
                vec![]
            },
            key_serial: if kind == CertKind::Technician {
                "SIM-T1".into()
            } else {
                format!("SIM-{serial}")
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

fn login(b: &mut Broker, key: &SoftKey, cert: &Certificate) -> Id {
    let c = b.login_challenge(NOW).unwrap();
    let sig = key.sign(Domain::TechLogin, &c).unwrap();
    b.login(cert, c, &sig, NOW).unwrap()
}

/// Millisecondi al 50, 95 e 99 per cento.
fn tempi(nome: &str, mut v: Vec<f64>) {
    v.sort_by(f64::total_cmp);
    let q = |p: usize| v[(v.len() * p / 100).min(v.len() - 1)];
    println!(
        "  {nome}: p50 {:.2} ms, p95 {:.2} ms, p99 {:.2} ms",
        q(50),
        q(95),
        q(99)
    );
}

fn cronometra(n: usize, mut f: impl FnMut(usize)) -> Vec<f64> {
    (0..n)
        .map(|i| {
            let t = std::time::Instant::now();
            f(i);
            t.elapsed().as_secs_f64() * 1000.0
        })
        .collect()
}

/// Accessi e battiti con `n` sessioni aperte e archivio su disco vero.
fn misura(
    b: &mut Broker,
    tecnico: &SoftKey,
    cert_t: &Certificate,
    capi: &[(Id, Id)],
    quando: &str,
) {
    println!("{} sessioni aperte, {quando}", capi.len());
    let sfida = cronometra(100, |_| {
        login(b, tecnico, cert_t);
    });
    tempi("accesso di un tecnico", sfida);
    let battiti = cronometra(200, |i| {
        let (t, s) = capi[i % capi.len()];
        // Ogni giro cade in un minuto nuovo: ogni battito si salva.
        b.session_pulse(&t, &s, NOW + 60 * (2 + (i / capi.len()) as u64))
            .unwrap();
    });
    tempi("battito salvato", battiti);
}

fn main() {
    let start = std::time::Instant::now();
    let ca = SoftKey::generate().unwrap();
    let anchor = TrustAnchor::new(Env::Dev, &ca.public_key());
    let crl = RevocationList::issue(Env::Dev, vec![], NOW - 60, NOW + 7 * DAY, &ca).unwrap();
    let dir = std::env::temp_dir().join(format!("ters-industry-carico-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut broker = Broker::with_storage(anchor, crl, &dir, NOW).unwrap();
    let mut capi = Vec::new();
    let tecnico = SoftKey::generate().unwrap();
    let inst_t = SoftKey::generate().unwrap();
    let cert_t = cert(&ca, CertKind::Technician, &tecnico, "Mario Rossi", 2);
    let t = login(&mut broker, &tecnico, &cert_t);
    let mut assoc = format!(
        "tecnico|Mario Rossi|SIM-T1|inst-t|{}|approvata\nautorizza|Mario Rossi|Cliente Srl\n",
        hex(&inst_t.public_key().to_sec1())
    );
    const A: &[u8] = b"23456789ABCDEFGHJKLMNPQRSTUVWXYZ";
    for i in 0..100u8 {
        let machine_key = SoftKey::generate().unwrap();
        let inst_c = SoftKey::generate().unwrap();
        let name = format!("MAC-{i:04}");
        let serial_n = 10 + i;
        let cert_m = cert(&ca, CertKind::Machine, &machine_key, &name, serial_n);
        broker.register_machine(cert_m.clone(), NOW).unwrap();
        let key_serial = format!("SIM-{serial_n}");
        let install = format!("inst-{i}");
        assoc.push_str(&format!(
            "macchina|{name}|{key_serial}|{install}|{}|approvata\n",
            hex(&inst_c.public_key().to_sec1())
        ));
        broker.load_associazioni(&assoc).unwrap();
        let mt = login(&mut broker, &machine_key, &cert_m);
        let mut code = String::from("K7M4X9");
        code.push(A[(i as usize) / 32] as char);
        code.push(A[(i as usize) % 32] as char);
        let nonce = broker.connect_challenge(&mt, NOW).unwrap();
        let claim = ConnectClaim {
            message: "RegisterCode".into(),
            version: 1,
            role: ConnectRole::Customer,
            key_serial: key_serial.clone(),
            install_id: install.clone(),
            session: String::new(),
            nonce,
            fields: vec![code.clone(), String::new()],
        };
        broker
            .register_code(
                &mt,
                &SecretCode(code.clone()),
                &install,
                &nonce,
                &claim.sign(&machine_key).unwrap(),
                &claim.sign(&inst_c).unwrap(),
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
        broker
            .lookup_code(
                &t,
                &SecretCode(code.clone()),
                "inst-t",
                &nonce,
                &claim.sign(&tecnico).unwrap(),
                &claim.sign(&inst_t).unwrap(),
                NOW,
            )
            .unwrap();
        let mut session_id = [0u8; 16];
        random_bytes(&mut session_id).unwrap();
        let mut ephemeral = [0u8; 32];
        random_bytes(&mut ephemeral).unwrap();
        let cert_b = cert_t.to_bytes().unwrap();
        let nonce = broker.connect_challenge(&t, NOW).unwrap();
        let first = SecretCode(code);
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
        broker
            .connect_request(
                ConnectOffer {
                    token: &t,
                    first: &first,
                    second: &second,
                    install_id: "inst-t",
                    nonce: &nonce,
                    hw_sig: &claim.sign(&tecnico).unwrap(),
                    install_sig: &claim.sign(&inst_t).unwrap(),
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
            key_serial,
            install_id: install.clone(),
            session: hex(&session_id),
            nonce,
            fields: consent_fields(true, &ephemeral, &eph_c, &cert_c, grant),
        };
        broker
            .consent_response(
                ConsentOffer {
                    token: &mt,
                    session_id,
                    accept: true,
                    grant,
                    cert: &cert_c,
                    ephemeral: eph_c,
                    install_id: &install,
                    nonce: &nonce,
                    hw_sig: &claim.sign(&machine_key).unwrap(),
                    install_sig: &claim.sign(&inst_c).unwrap(),
                },
                NOW + 1,
            )
            .unwrap();
        capi.push((mt, session_id));
        if [1, 10, 50, 100].contains(&capi.len()) {
            misura(&mut broker, &tecnico, &cert_t, &capi, "server tranquillo");
        }
    }
    let fine = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (d, f) = (dir.clone(), fine.clone());
    let copie = std::thread::spawn(move || {
        let mut n = 0u64;
        while !f.load(std::sync::atomic::Ordering::Relaxed) {
            n += 1;
            store::copia(&d, NOW + n).unwrap();
        }
        n
    });
    misura(
        &mut broker,
        &tecnico,
        &cert_t,
        &capi,
        "copie di sicurezza di continuo",
    );
    fine.store(true, std::sync::atomic::Ordering::Relaxed);
    println!("  copie fatte intanto: {}", copie.join().unwrap());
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
    let _ = std::fs::remove_dir_all(&dir);
}
