#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::tls::{ephemeral_cert, inner_client_config, server_config};
use crate::*;
use irss_core_crypto::{Signer, SoftKey};
use irss_proto::{
    CertBody, CertKind, Certificate, Env, FORMAT_VERSION, RevocationList, TrustAnchor,
};
use rustls::pki_types::ServerName;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::mpsc;

const DAY: u64 = 86_400;

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

struct Pki {
    ca: SoftKey,
    anchor: TrustAnchor,
    crl: RevocationList,
    machine_key: SoftKey,
    machine_cert: Certificate,
    tech_key: SoftKey,
    tech_cert: Certificate,
}

fn cert(ca: &SoftKey, kind: CertKind, key: &SoftKey, subject: &str, serial: u8) -> Certificate {
    Certificate::issue(
        CertBody {
            v: FORMAT_VERSION,
            env: Env::Dev,
            kind,
            serial: [serial; 16],
            subject: subject.into(),
            organization: "Cliente Srl".into(),
            customers: vec!["Cliente Srl".into()],
            key_serial: "SIM".into(),
            public_key: key.public_key().to_sec1(),
            not_before: now() - DAY,
            not_after: now() + DAY,
            issuer: [0; 8],
        },
        ca,
    )
    .unwrap()
}

fn pki() -> Pki {
    let ca = SoftKey::generate().unwrap();
    let anchor = TrustAnchor::new(Env::Dev, &ca.public_key());
    let crl = RevocationList::issue(Env::Dev, vec![], now() - 60, now() + DAY, &ca).unwrap();
    let machine_key = SoftKey::generate().unwrap();
    let tech_key = SoftKey::generate().unwrap();
    let machine_cert = cert(&ca, CertKind::Machine, &machine_key, "MAC-0001", 1);
    let tech_cert = cert(&ca, CertKind::Technician, &tech_key, "Mario Rossi", 2);
    Pki {
        ca,
        anchor,
        crl,
        machine_key,
        machine_cert,
        tech_key,
        tech_cert,
    }
}

const SID: [u8; 16] = [42; 16];

async fn both<A, B>(
    p: &Pki,
    m_io: A,
    t_io: B,
) -> (
    Result<SecureChannel<A>, TransportError>,
    Result<SecureChannel<B>, TransportError>,
)
where
    A: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send,
    B: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send,
{
    let m = PeerIdentity {
        anchor: &p.anchor,
        crl: &p.crl,
        my_cert: &p.machine_cert,
        signer: &p.machine_key,
        expect_subject: "Mario Rossi",
    };
    let t = PeerIdentity {
        anchor: &p.anchor,
        crl: &p.crl,
        my_cert: &p.tech_cert,
        signer: &p.tech_key,
        expect_subject: "MAC-0001",
    };
    tokio::join!(
        establish(m_io, Role::Machine, SID, &m, now()),
        establish(t_io, Role::Technician, SID, &t, now())
    )
}

async fn relay() -> (std::net::SocketAddr, Vec<u8>) {
    let r = RelayServer::bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let addr = r.local_addr().unwrap();
    let cert = r.certificate_der();
    tokio::spawn(r.serve(Arc::new(OpenRelay)));
    (addr, cert)
}

#[tokio::test]
async fn sessione_completa_attraverso_il_relay() {
    let p = pki();
    let (addr, cert) = relay().await;
    let mc = RelayClient::new(addr, &cert).unwrap();
    let tc = RelayClient::new(addr, &cert).unwrap();
    let (m_io, t_io) = tokio::join!(mc.open(SID, 1, [0; 16]), tc.open(SID, 2, [0; 16]));
    let (m, t) = both(&p, m_io.unwrap(), t_io.unwrap()).await;
    let (m, t) = (m.unwrap(), t.unwrap());
    assert_eq!(m.peer.subject, "Mario Rossi");
    assert_eq!(t.peer.subject, "MAC-0001");

    let (m_out, m_out_rx) = mpsc::channel(8);
    let (m_ev_tx, mut m_ev) = mpsc::channel(8);
    let (t_out, t_out_rx) = mpsc::channel(8);
    let (t_ev_tx, mut t_ev) = mpsc::channel(8);
    let mh = tokio::spawn(run_session(m, None, m_out_rx, m_ev_tx, Flow::new()));
    let th = tokio::spawn(run_session(t, None, t_out_rx, t_ev_tx, Flow::new()));
    t_out
        .send(Outgoing::Chat(b"Guten Tag".to_vec()))
        .await
        .unwrap();
    assert_eq!(
        m_ev.recv().await.unwrap(),
        Event::Chat(b"Guten Tag".to_vec())
    );
    m_out.send(Outgoing::File(b"ciao".to_vec())).await.unwrap();
    assert_eq!(t_ev.recv().await.unwrap(), Event::File(b"ciao".to_vec()));
    t_out.send(Outgoing::End).await.unwrap();
    assert_eq!(th.await.unwrap(), CloseReason::LocalEnd);
    assert!(matches!(mh.await.unwrap(), CloseReason::PeerClosed(_)));
}

#[tokio::test]
async fn schermo_e_input_solo_nella_direzione_giusta() {
    let p = pki();
    let (addr, cert) = relay().await;
    let mc = RelayClient::new(addr, &cert).unwrap();
    let tc = RelayClient::new(addr, &cert).unwrap();
    let (m_io, t_io) = tokio::join!(mc.open(SID, 1, [0; 16]), tc.open(SID, 2, [0; 16]));
    let (m, t) = both(&p, m_io.unwrap(), t_io.unwrap()).await;
    let (m_out, m_out_rx) = mpsc::channel(8);
    let (m_ev_tx, mut m_ev) = mpsc::channel(8);
    let (t_out, t_out_rx) = mpsc::channel(8);
    let (t_ev_tx, mut t_ev) = mpsc::channel(8);
    let mh = tokio::spawn(run_session(
        m.unwrap(),
        None,
        m_out_rx,
        m_ev_tx,
        Flow::new(),
    ));
    let th = tokio::spawn(run_session(
        t.unwrap(),
        None,
        t_out_rx,
        t_ev_tx,
        Flow::new(),
    ));
    // Direzione sbagliata: scartata dal mittente stesso, non arriva nulla.
    m_out.send(Outgoing::Input(vec![9])).await.unwrap();
    t_out.send(Outgoing::Screen(vec![9])).await.unwrap();
    // Direzione giusta.
    m_out.send(Outgoing::Screen(vec![1, 2, 3])).await.unwrap();
    t_out.send(Outgoing::Input(vec![4])).await.unwrap();
    assert_eq!(t_ev.recv().await.unwrap(), Event::Screen(vec![1, 2, 3]));
    assert_eq!(m_ev.recv().await.unwrap(), Event::Input(vec![4]));
    t_out.send(Outgoing::End).await.unwrap();
    assert_eq!(th.await.unwrap(), CloseReason::LocalEnd);
    assert!(matches!(mh.await.unwrap(), CloseReason::PeerClosed(_)));
}

#[tokio::test]
async fn chiave_tolta_chiude_entro_un_secondo() {
    let p = pki();
    let (addr, cert) = relay().await;
    let mc = RelayClient::new(addr, &cert).unwrap();
    let tc = RelayClient::new(addr, &cert).unwrap();
    let (m_io, t_io) = tokio::join!(mc.open(SID, 1, [0; 16]), tc.open(SID, 2, [0; 16]));
    let (m, t) = both(&p, m_io.unwrap(), t_io.unwrap()).await;
    let present = Arc::new(AtomicBool::new(true));
    let flag = present.clone();
    let (_m_out, m_out_rx) = mpsc::channel(8);
    let (m_ev_tx, _m_ev) = mpsc::channel(8);
    let (_t_out, t_out_rx) = mpsc::channel(8);
    let (t_ev_tx, _t_ev) = mpsc::channel(8);
    let mh = tokio::spawn(run_session(
        m.unwrap(),
        Some(Box::new(move || flag.load(Ordering::SeqCst))),
        m_out_rx,
        m_ev_tx,
        Flow::new(),
    ));
    let th = tokio::spawn(run_session(
        t.unwrap(),
        None,
        t_out_rx,
        t_ev_tx,
        Flow::new(),
    ));
    // A metà tra due controlli: il caso medio, non quello fortunato.
    tokio::time::sleep(Duration::from_millis(1750)).await;
    let start = Instant::now();
    present.store(false, Ordering::SeqCst);
    let t_reason = th.await.unwrap();
    let elapsed = start.elapsed();
    assert_eq!(mh.await.unwrap(), CloseReason::KeyRemoved);
    assert!(
        matches!(t_reason, CloseReason::PeerClosed(ref r) if r.contains("chiave")),
        "{t_reason:?}"
    );
    eprintln!("chiusura dopo la rimozione della chiave: {elapsed:?}");
    assert!(elapsed < Duration::from_secs(1), "chiusura in {elapsed:?}");
}

async fn pump(
    mut r: tokio::io::ReadHalf<tokio::io::DuplexStream>,
    mut w: tokio::io::WriteHalf<tokio::io::DuplexStream>,
    log: Arc<tokio::sync::Mutex<Vec<u8>>>,
) {
    let mut buf = [0u8; 4096];
    loop {
        let n = match r.read(&mut buf).await {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        log.lock().await.extend_from_slice(&buf[..n]);
        if w.write_all(&buf[..n]).await.is_err() {
            break;
        }
    }
}

#[tokio::test]
async fn il_relay_vede_solo_dati_cifrati() {
    let p = pki();
    let (m_io, relay_m) = tokio::io::duplex(1 << 16);
    let (t_io, relay_t) = tokio::io::duplex(1 << 16);
    let seen = Arc::new(tokio::sync::Mutex::new(Vec::<u8>::new()));
    let (mr, mw) = tokio::io::split(relay_m);
    let (tr, tw) = tokio::io::split(relay_t);
    tokio::spawn(pump(mr, tw, seen.clone()));
    tokio::spawn(pump(tr, mw, seen.clone()));
    let (m, t) = both(&p, m_io, t_io).await;
    let (_m_out, m_out_rx) = mpsc::channel(8);
    let (m_ev_tx, mut m_ev) = mpsc::channel(8);
    let (t_out, t_out_rx) = mpsc::channel(8);
    let (t_ev_tx, _t_ev) = mpsc::channel(8);
    tokio::spawn(run_session(
        m.unwrap(),
        None,
        m_out_rx,
        m_ev_tx,
        Flow::new(),
    ));
    tokio::spawn(run_session(
        t.unwrap(),
        None,
        t_out_rx,
        t_ev_tx,
        Flow::new(),
    ));
    t_out
        .send(Outgoing::Chat(b"PAROLA-SEGRETA-123".to_vec()))
        .await
        .unwrap();
    assert_eq!(
        m_ev.recv().await.unwrap(),
        Event::Chat(b"PAROLA-SEGRETA-123".to_vec())
    );
    let seen = seen.lock().await;
    assert!(seen.len() > 100);
    let needle = b"PAROLA-SEGRETA";
    assert!(
        !seen.windows(needle.len()).any(|w| w == needle),
        "il relay ha visto il testo in chiaro"
    );
    let name = b"Mario Rossi";
    assert!(
        !seen.windows(name.len()).any(|w| w == name),
        "il relay ha visto i certificati in chiaro"
    );
}

#[tokio::test]
async fn relay_intermediario_scoperto() {
    let p = pki();
    let (m_io, atk_m) = tokio::io::duplex(1 << 16);
    let (t_io, atk_t) = tokio::io::duplex(1 << 16);
    // L'attaccante fa TLS con entrambi e inoltra il contenuto in chiaro.
    let attacker = tokio::spawn(async move {
        let connector =
            tokio_rustls::TlsConnector::from(Arc::new(inner_client_config(b"irss-e2e/1").unwrap()));
        let (c, k) = ephemeral_cert("irss-machine").unwrap();
        let acceptor =
            tokio_rustls::TlsAcceptor::from(Arc::new(server_config(c, k, b"irss-e2e/1").unwrap()));
        let (to_machine, to_tech) = tokio::join!(
            connector.connect(ServerName::try_from("irss-machine").unwrap(), atk_m),
            acceptor.accept(atk_t)
        );
        let (mut a, mut b) = (to_machine.unwrap(), to_tech.unwrap());
        let _ = tokio::io::copy_bidirectional(&mut a, &mut b).await;
    });
    let (m, t) = both(&p, m_io, t_io).await;
    assert!(
        matches!(m, Err(TransportError::PeerRejected(_))),
        "la macchina doveva rifiutare"
    );
    assert!(
        matches!(t, Err(TransportError::PeerRejected(_))),
        "il tecnico doveva rifiutare"
    );
    attacker.abort();
}

#[tokio::test]
async fn tecnico_diverso_da_quello_accettato() {
    let p = pki();
    let (m_io, t_io) = tokio::io::duplex(1 << 16);
    let m = PeerIdentity {
        anchor: &p.anchor,
        crl: &p.crl,
        my_cert: &p.machine_cert,
        signer: &p.machine_key,
        expect_subject: "Luca Bianchi",
    };
    let t = PeerIdentity {
        anchor: &p.anchor,
        crl: &p.crl,
        my_cert: &p.tech_cert,
        signer: &p.tech_key,
        expect_subject: "MAC-0001",
    };
    let (mr, _tr) = tokio::join!(
        establish(m_io, Role::Machine, SID, &m, now()),
        establish(t_io, Role::Technician, SID, &t, now())
    );
    assert!(matches!(mr, Err(TransportError::PeerRejected(ref e)) if e.contains("Luca Bianchi")));
}

#[tokio::test]
async fn tecnico_revocato() {
    let mut p = pki();
    p.crl = RevocationList::issue(Env::Dev, vec![[2; 16]], now() - 60, now() + DAY, &p.ca).unwrap();
    let (m_io, t_io) = tokio::io::duplex(1 << 16);
    let (m, _t) = both(&p, m_io, t_io).await;
    assert!(matches!(m, Err(TransportError::PeerRejected(ref e)) if e.contains("revocato")));
}

#[tokio::test]
async fn chiave_sbagliata_per_il_certificato() {
    let mut p = pki();
    p.tech_key = SoftKey::generate().unwrap();
    let (m_io, t_io) = tokio::io::duplex(1 << 16);
    let (m, _t) = both(&p, m_io, t_io).await;
    assert!(matches!(m, Err(TransportError::PeerRejected(_))));
}
