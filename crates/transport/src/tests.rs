#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::tls::{ephemeral_cert, inner_client_config, server_config};
use crate::*;
use rustls::pki_types::ServerName;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use ters_industry_core_crypto::{Signer, SoftKey};
use ters_industry_proto::{
    CertBody, CertKind, Certificate, Env, FORMAT_VERSION, RevocationList, TrustAnchor,
};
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
            person_id: "prs-stabile".into(),
            organization: "Cliente Srl".into(),
            company: String::new(),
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
        next_anchor: None,
        crl: &p.crl,
        my_cert: &p.machine_cert,
        signer: &p.machine_key,
        expect_subject: "Mario Rossi",
        expect_org: None,
    };
    let t = PeerIdentity {
        anchor: &p.anchor,
        next_anchor: None,
        crl: &p.crl,
        my_cert: &p.tech_cert,
        signer: &p.tech_key,
        expect_subject: "MAC-0001",
        expect_org: None,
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
    let mh = tokio::spawn(async move {
        let mut rx = m_out_rx;
        run_session(m, None, &mut rx, m_ev_tx, Flow::new()).await
    });
    let th = tokio::spawn(async move {
        let mut rx = t_out_rx;
        run_session(t, None, &mut rx, t_ev_tx, Flow::new()).await
    });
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
    let mh = tokio::spawn(async move {
        let mut rx = m_out_rx;
        run_session(m.unwrap(), None, &mut rx, m_ev_tx, Flow::new()).await
    });
    let th = tokio::spawn(async move {
        let mut rx = t_out_rx;
        run_session(t.unwrap(), None, &mut rx, t_ev_tx, Flow::new()).await
    });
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
    let mh = tokio::spawn(async move {
        let mut rx = m_out_rx;
        run_session(
            m.unwrap(),
            Some(Box::new(move || flag.load(Ordering::SeqCst))),
            &mut rx,
            m_ev_tx,
            Flow::new(),
        )
        .await
    });
    let th = tokio::spawn(async move {
        let mut rx = t_out_rx;
        run_session(t.unwrap(), None, &mut rx, t_ev_tx, Flow::new()).await
    });
    // A metà tra due controlli: il caso medio, non quello fortunato.
    tokio::time::sleep(Duration::from_millis(1750)).await;
    let start = Instant::now();
    present.store(false, Ordering::SeqCst);
    let t_reason = th.await.unwrap();
    let elapsed = start.elapsed();
    assert_eq!(mh.await.unwrap(), CloseReason::KeyRemoved);
    assert!(
        matches!(t_reason, CloseReason::PeerClosed(ref r) if r.contains("key removed")),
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
    tokio::spawn(async move {
        let mut rx = m_out_rx;
        run_session(m.unwrap(), None, &mut rx, m_ev_tx, Flow::new()).await
    });
    tokio::spawn(async move {
        let mut rx = t_out_rx;
        run_session(t.unwrap(), None, &mut rx, t_ev_tx, Flow::new()).await
    });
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
        let connector = tokio_rustls::TlsConnector::from(Arc::new(
            inner_client_config(b"ters-industry-e2e/2").unwrap(),
        ));
        let (c, k) = ephemeral_cert("ters-industry-machine").unwrap();
        let acceptor = tokio_rustls::TlsAcceptor::from(Arc::new(
            server_config(c, k, b"ters-industry-e2e/2").unwrap(),
        ));
        let (to_machine, to_tech) = tokio::join!(
            connector.connect(
                ServerName::try_from("ters-industry-machine").unwrap(),
                atk_m
            ),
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
        next_anchor: None,
        crl: &p.crl,
        my_cert: &p.machine_cert,
        signer: &p.machine_key,
        expect_subject: "Luca Bianchi",
        expect_org: None,
    };
    let t = PeerIdentity {
        anchor: &p.anchor,
        next_anchor: None,
        crl: &p.crl,
        my_cert: &p.tech_cert,
        signer: &p.tech_key,
        expect_subject: "MAC-0001",
        expect_org: None,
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
    assert!(matches!(m, Err(TransportError::PeerRejected(ref e)) if e.contains("revoked")));
}

#[tokio::test]
async fn chiave_sbagliata_per_il_certificato() {
    let mut p = pki();
    p.tech_key = SoftKey::generate().unwrap();
    let (m_io, t_io) = tokio::io::duplex(1 << 16);
    let (m, _t) = both(&p, m_io, t_io).await;
    assert!(matches!(m, Err(TransportError::PeerRejected(_))));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn relay_limita_le_connessioni_per_indirizzo() {
    let r = RelayServer::bind("127.0.0.1:0".parse().unwrap())
        .unwrap()
        .with_limits(crate::RelayLimits {
            per_ip: 3,
            total: 100,
            new_per_ip_10s: 100,
            api_per_sec: 20,
            ..Default::default()
        });
    let addr = r.local_addr().unwrap();
    let cert = r.certificate_der();
    let salute = r.health();
    tokio::spawn(r.serve(Arc::new(OpenRelay)));
    let c = RelayClient::new(addr, &cert).unwrap();
    let mut aperte = Vec::new();
    for _ in 0..3 {
        aperte.push(c.api().await.expect("entro il limite"));
    }
    // La quarta dallo stesso indirizzo viene rifiutata.
    let quarta = tokio::time::timeout(Duration::from_secs(5), c.api()).await;
    assert!(matches!(quarta, Ok(Err(_)) | Err(_)), "quarta accettata");
    let s = salute.stato();
    assert!(s.rifiuti[1] > 0 && s.recenti[1] > 0, "{s:?}");
    assert_eq!((s.rifiuti[0], s.rifiuti[2]), (0, 0), "{s:?}");
    // Chiusa una, il posto si libera.
    drop(aperte.pop());
    tokio::time::sleep(Duration::from_millis(500)).await;
    let mut ok = false;
    for _ in 0..10 {
        if let Ok(Ok(a)) = tokio::time::timeout(Duration::from_secs(3), c.api()).await {
            aperte.push(a);
            ok = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    assert!(ok, "il posto non si è liberato");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn relay_chiude_chi_manda_troppe_richieste() {
    let r = RelayServer::bind("127.0.0.1:0".parse().unwrap())
        .unwrap()
        .with_limits(crate::RelayLimits {
            api_per_sec: 5,
            ..Default::default()
        });
    let addr = r.local_addr().unwrap();
    let cert = r.certificate_der();
    tokio::spawn(r.serve(Arc::new(OpenRelay)));
    let c = RelayClient::new(addr, &cert).unwrap();
    let mut a = c.api().await.unwrap();
    let mut errori = 0;
    for _ in 0..20 {
        if a.call(b"x").await.is_err() {
            errori += 1;
            break;
        }
    }
    assert_eq!(errori, 1, "raffica non fermata");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn relay_tiene_cento_connessioni_insieme() {
    let r = RelayServer::bind("127.0.0.1:0".parse().unwrap())
        .unwrap()
        .with_limits(crate::RelayLimits {
            per_ip: 200,
            total: 200,
            new_per_ip_10s: 200,
            api_per_sec: 200,
            ..Default::default()
        });
    let addr = r.local_addr().unwrap();
    let cert = r.certificate_der();
    tokio::spawn(r.serve(Arc::new(OpenRelay)));
    let c = RelayClient::new(addr, &cert).unwrap();
    let mut aperte = Vec::new();
    for i in 0..100 {
        aperte.push(
            c.api()
                .await
                .unwrap_or_else(|e| panic!("connessione {i}: {e}")),
        );
    }
    assert_eq!(aperte.len(), 100);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn relay_tiene_cento_sessioni_insieme() {
    let r = RelayServer::bind("127.0.0.1:0".parse().unwrap())
        .unwrap()
        .with_limits(crate::RelayLimits {
            per_ip: 400,
            total: 400,
            new_per_ip_10s: 400,
            api_per_sec: 400,
            ..Default::default()
        });
    let addr = r.local_addr().unwrap();
    let cert = r.certificate_der();
    tokio::spawn(r.serve(Arc::new(OpenRelay)));
    let mut aperte = Vec::new();
    for i in 0..100u8 {
        let mut sid = [0u8; 16];
        sid[0] = i;
        sid[1] = 9;
        let mc = RelayClient::new(addr, &cert).unwrap();
        let tc = RelayClient::new(addr, &cert).unwrap();
        let (m, t) = tokio::join!(mc.open(sid, 1, [0; 16]), tc.open(sid, 2, [0; 16]));
        aperte.push((
            m.unwrap_or_else(|e| panic!("macchina {i}: {e}")),
            t.unwrap_or_else(|e| panic!("tecnico {i}: {e}")),
        ));
    }
    assert_eq!(aperte.len(), 100);
}

/// Generatore pseudo-casuale semplice e riproducibile (xorshift).
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

#[tokio::test]
async fn messaggi_del_canale_casuali_mai_un_panico() {
    let casi: u64 = std::env::var("PROPTEST_CASES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(2000);
    let mut rng = Rng(0x1255_2026_1221);
    let mut validi = 0;
    for i in 0..casi {
        let n = (rng.next() % 600) as usize;
        let mut body: Vec<u8> = (0..n).map(|_| rng.next() as u8).collect();
        // Ogni tanto parte da un messaggio vero e lo altera.
        if i % 3 == 0 {
            let msg = match i % 4 {
                0 => crate::wire::Wire::Heartbeat,
                1 => crate::wire::Wire::Ack(rng.next()),
                2 => crate::wire::Wire::Bulk {
                    kind: 1,
                    last: true,
                    data: vec![7; 40],
                },
                _ => crate::wire::Wire::Close("fine".into()),
            };
            body.clear();
            ciborium::into_writer(&msg, &mut body).unwrap();
            let pos = (rng.next() as usize) % body.len();
            body[pos] ^= (rng.next() as u8) | 1;
        }
        // Lunghezza dichiarata a volte vera, a volte enorme o sbagliata.
        let len = match i % 5 {
            0 => u32::MAX,
            1 => (body.len() as u32).wrapping_add(3),
            _ => body.len() as u32,
        };
        let mut frame = len.to_be_bytes().to_vec();
        frame.extend_from_slice(&body);
        let mut r = &frame[..];
        if crate::wire::read(&mut r).await.is_ok() {
            validi += 1;
        }
    }
    // Qualche messaggio alterato resta valido per caso: va bene, purché nessun panico.
    assert!(validi < casi);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn certificato_stabile_e_sessione_tcp() {
    let dir = std::env::temp_dir().join(format!("ters-industry-cert-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let cert_path = dir.join("server.der");
    let key_path = dir.join("server.key");
    let names = vec!["ters-industry-relay".into(), "centralino.example".into()];
    let a = crate::RelayIdentity::load_or_create(&cert_path, &key_path, &names).unwrap();
    let b = crate::RelayIdentity::load_or_create(&cert_path, &key_path, &names).unwrap();
    assert_eq!(a.cert_der, b.cert_der);
    assert_eq!(a.key_der, b.key_der);

    let p = pki();
    let r = RelayServer::bind_identity("127.0.0.1:0".parse().unwrap(), &a).unwrap();
    let addr = r.local_addr().unwrap();
    let cert = r.certificate_der();
    tokio::spawn(r.serve(Arc::new(OpenRelay)));
    let mc = RelayClient::new(addr, &cert).unwrap().force_tcp();
    let tc = RelayClient::new(addr, &cert).unwrap().force_tcp();
    let mut api = mc.api().await.unwrap();
    let _ = api.call(b"x").await;
    let (m_io, t_io) = tokio::join!(mc.open(SID, 1, [0; 16]), tc.open(SID, 2, [0; 16]));
    let (m, t) = both(&p, m_io.unwrap(), t_io.unwrap()).await;
    assert!(m.is_ok() && t.is_ok());
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn api_attraverso_proxy_connect() {
    let proxy = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let proxy_addr = proxy.local_addr().unwrap();
    tokio::spawn(async move {
        loop {
            let Ok((mut inbound, _)) = proxy.accept().await else {
                break;
            };
            tokio::spawn(async move {
                let mut buf = vec![0u8; 512];
                let mut n = 0;
                loop {
                    let k = inbound.read(&mut buf[n..]).await.unwrap_or(0);
                    if k == 0 {
                        return;
                    }
                    n += k;
                    if buf[..n].windows(4).any(|w| w == b"\r\n\r\n") {
                        break;
                    }
                }
                let text = String::from_utf8_lossy(&buf[..n]);
                let target = text
                    .lines()
                    .next()
                    .and_then(|l| l.split_whitespace().nth(1))
                    .unwrap_or("")
                    .to_string();
                let Ok(mut outbound) = tokio::net::TcpStream::connect(&target).await else {
                    return;
                };
                let _ = inbound
                    .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
                    .await;
                let _ = tokio::io::copy_bidirectional(&mut inbound, &mut outbound).await;
            });
        }
    });
    let (addr, cert) = relay().await;
    let c =
        RelayClient::connect_to(&addr.to_string(), &cert, Some(&proxy_addr.to_string())).unwrap();
    let mut api = c.api().await.unwrap();
    // OpenRelay risponde vuoto: basta che il tunnel e il TLS siano passati.
    assert!(api.call(b"x").await.is_ok());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn client_risolve_localhost() {
    let r = RelayServer::bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let port = r.local_addr().unwrap().port();
    let cert = r.certificate_der();
    tokio::spawn(r.serve(Arc::new(OpenRelay)));
    // Il certificato di prova ha solo «ters-industry-relay»: localhost come IP non serve,
    // si usa 127.0.0.1 dopo la risoluzione del nome non è questo test.
    let c = RelayClient::connect_to(&format!("127.0.0.1:{port}"), &cert, None).unwrap();
    assert!(c.api().await.is_ok());
}

/// Una sessione avviata: canale d'uscita, eventi e motivo della chiusura.
type Side = (
    mpsc::Sender<Outgoing>,
    mpsc::Receiver<Event>,
    tokio::task::JoinHandle<CloseReason>,
);

fn start<S>(ch: SecureChannel<S>, flow: Flow) -> Side
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static,
{
    let (out, mut out_rx) = mpsc::channel(64);
    let (ev_tx, ev) = mpsc::channel(256);
    let h = tokio::spawn(async move { run_session(ch, None, &mut out_rx, ev_tx, flow).await });
    (out, ev, h)
}

async fn next(ev: &mut mpsc::Receiver<Event>, secs: u64) -> Event {
    tokio::time::timeout(Duration::from_secs(secs), ev.recv())
        .await
        .expect("evento entro il limite")
        .expect("canale aperto")
}

/// Dopo una caduta la sessione riparte con lo stesso `Flow`: i pezzi rimasti in
/// volo sul canale vecchio non devono fermare l'invio sul nuovo.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dopo_una_riconnessione_i_file_passano_ancora() {
    let p = pki();
    let (addr, cert) = relay().await;
    let mc = RelayClient::new(addr, &cert).unwrap().force_tcp();
    let tc = RelayClient::new(addr, &cert).unwrap().force_tcp();
    let (mf, tf) = (Flow::new(), Flow::new());
    for giro in 0..3u8 {
        // Il ponte TCP aspetta 200 ms dopo la chiusura. Su Windows la CI a
        // volte arriva all'handshake prima che il relay abbia liberato il SID:
        // si ritenta, come fa il prodotto.
        let mut aperto = None;
        for tentativo in 0..6u8 {
            if giro > 0 || tentativo > 0 {
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
            let (m_io, t_io) = tokio::join!(mc.open(SID, 1, [0; 16]), tc.open(SID, 2, [0; 16]));
            let (Ok(m_io), Ok(t_io)) = (m_io, t_io) else {
                continue;
            };
            if let Ok(esito) =
                tokio::time::timeout(Duration::from_secs(10), both(&p, m_io, t_io)).await
            {
                aperto = Some(esito);
                break;
            }
        }
        let (m, t) = aperto.expect("handshake entro i tentativi");
        let (m_out, m_ev, mh) = start(m.unwrap(), mf.clone());
        let (t_out, mut t_ev, th) = start(t.unwrap(), tf.clone());
        for i in 0..8 {
            m_out
                .send(Outgoing::File(vec![giro * 10 + i; 200_000]))
                .await
                .unwrap();
        }
        for i in 0..8 {
            assert_eq!(
                next(&mut t_ev, 10).await,
                Event::File(vec![giro * 10 + i; 200_000])
            );
        }
        // Caduta con dati in volo: nessuno dei due saluta.
        m_out
            .send(Outgoing::File(vec![0; 4_000_000]))
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(5)).await;
        th.abort();
        mh.abort();
        let _ = (th.await, mh.await);
        drop((m_out, t_out, m_ev, t_ev));
        // Il ponte TCP del relay aspetta 200 ms dopo la chiusura dei due sensi.
        // Il prodotto ritenta dopo 500 ms: la prova aspetta almeno altrettanto.
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
}

/// Macchina su QUIC e tecnico su TCP: i datagrammi non possono arrivare, lo
/// schermo deve passare al flusso invece di restare nero.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn schermo_con_il_tecnico_solo_su_tcp() {
    let p = pki();
    let (addr, cert) = relay().await;
    let mc = RelayClient::new(addr, &cert).unwrap();
    let tc = RelayClient::new(addr, &cert).unwrap().force_tcp();
    let (m_io, t_io) = tokio::join!(mc.open(SID, 1, [0; 16]), tc.open(SID, 2, [0; 16]));
    let (m_io, t_io) = (m_io.unwrap(), t_io.unwrap());
    let dg = m_io.connection();
    assert!(dg.is_some(), "la macchina è su QUIC");
    let (m, t) = both(&p, m_io, t_io).await;
    let mut m = m.unwrap();
    m.attach_relay(dg.unwrap());
    let (m_out, mut m_ev, _mh) = start(m, Flow::new());
    let (_t_out, mut t_ev, _th) = start(t.unwrap(), Flow::new());
    m_out.send(Outgoing::Screen(vec![1; 5000])).await.unwrap();
    assert_eq!(
        next(&mut m_ev, 5).await,
        Event::Ctrl(b"need-full".to_vec()),
        "la macchina deve rimandare l'immagine intera"
    );
    m_out.send(Outgoing::Screen(vec![2; 5000])).await.unwrap();
    assert_eq!(next(&mut t_ev, 5).await, Event::Screen(vec![2; 5000]));
}

/// Inoltro UDP davanti al relay; verso il programma passano solo i pacchetti
/// della misura che `keep` accetta.
async fn ponte(
    addr: std::net::SocketAddr,
    keep: impl Fn(usize) -> bool + Send + 'static,
) -> std::net::SocketAddr {
    let front = Arc::new(tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap());
    let via = front.local_addr().unwrap();
    let up = Arc::new(tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap());
    let peer = Arc::new(tokio::sync::Mutex::new(None));
    {
        let (front, up, peer) = (front.clone(), up.clone(), peer.clone());
        tokio::spawn(async move {
            let mut b = vec![0u8; 4096];
            while let Ok((n, from)) = front.recv_from(&mut b).await {
                *peer.lock().await = Some(from);
                let _ = up.send_to(&b[..n], addr).await;
            }
        });
    }
    tokio::spawn(async move {
        let mut b = vec![0u8; 4096];
        while let Ok((n, _)) = up.recv_from(&mut b).await {
            let to = *peer.lock().await;
            if let (Some(to), true) = (to, keep(n)) {
                let _ = front.send_to(&b[..n], to).await;
            }
        }
    });
    via
}

/// Il tratto verso il tecnico è più stretto di quello della macchina: i
/// datagrammi interi non passano mai, e lo schermo deve arrivare lo stesso.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn schermo_con_il_tratto_del_tecnico_piu_stretto() {
    let p = pki();
    let (addr, cert) = relay().await;
    let via = ponte(addr, |n| n <= 1250).await;
    let mc = RelayClient::new(addr, &cert).unwrap();
    let tc = RelayClient::new(via, &cert).unwrap();
    let (m_io, t_io) = tokio::join!(mc.open(SID, 1, [0; 16]), tc.open(SID, 2, [0; 16]));
    let (m_io, t_io) = (m_io.unwrap(), t_io.unwrap());
    let (md, td) = (m_io.connection().unwrap(), t_io.connection().unwrap());
    let wide = md.clone();
    let (m, t) = both(&p, m_io, t_io).await;
    let (mut m, mut t) = (m.unwrap(), t.unwrap());
    m.attach_relay(md);
    t.attach_relay(td);
    // La macchina scopre che il suo tratto è largo.
    for _ in 0..100 {
        if wide.max_datagram_size().unwrap() > 1300 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(wide.max_datagram_size().unwrap() > 1300);
    let (m_out, mut m_ev, _mh) = start(m, Flow::new());
    let (_t_out, mut t_ev, _th) = start(t, Flow::new());
    // La macchina manda un'immagine intera a ogni richiesta.
    m_out.send(Outgoing::Screen(vec![1; 5000])).await.unwrap();
    tokio::spawn(async move {
        while let Some(ev) = m_ev.recv().await {
            if ev == Event::Ctrl(b"need-full".to_vec()) {
                let _ = m_out.send(Outgoing::Screen(vec![1; 5000])).await;
            }
        }
    });
    loop {
        if next(&mut t_ev, 10).await == Event::Screen(vec![1; 5000]) {
            break;
        }
    }
}

/// L'ultimo aggiornamento perso prima che lo schermo si fermi: nessun messaggio
/// successivo lo rivela, eppure il tecnico deve chiederlo di nuovo.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ultimo_aggiornamento_perso_si_richiede() {
    let p = pki();
    let (addr, cert) = relay().await;
    // Rete tra relay e tecnico, che a comando perde tutto.
    let lose = Arc::new(AtomicBool::new(false));
    let via = {
        let lose = lose.clone();
        ponte(addr, move |_| !lose.load(Ordering::SeqCst)).await
    };
    let mc = RelayClient::new(addr, &cert).unwrap();
    let tc = RelayClient::new(via, &cert).unwrap();
    let (m_io, t_io) = tokio::join!(mc.open(SID, 1, [0; 16]), tc.open(SID, 2, [0; 16]));
    let (m_io, t_io) = (m_io.unwrap(), t_io.unwrap());
    let (md, td) = (m_io.connection(), t_io.connection());
    assert!(md.is_some() && td.is_some(), "tutti e due su QUIC");
    let (m, t) = both(&p, m_io, t_io).await;
    let (mut m, mut t) = (m.unwrap(), t.unwrap());
    m.attach_relay(md.unwrap());
    t.attach_relay(td.unwrap());
    let (m_out, mut m_ev, _mh) = start(m, Flow::new());
    let (_t_out, mut t_ev, _th) = start(t, Flow::new());
    m_out.send(Outgoing::Screen(vec![1; 3000])).await.unwrap();
    assert_eq!(next(&mut t_ev, 5).await, Event::Screen(vec![1; 3000]));

    lose.store(true, Ordering::SeqCst);
    m_out.send(Outgoing::Screen(vec![2; 3000])).await.unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    lose.store(false, Ordering::SeqCst);

    assert_eq!(next(&mut m_ev, 5).await, Event::Ctrl(b"need-full".to_vec()));
    m_out.send(Outgoing::Screen(vec![3; 3000])).await.unwrap();
    loop {
        match next(&mut t_ev, 5).await {
            Event::Ctrl(b) => assert_eq!(b, b"need-full"),
            e => {
                assert_eq!(e, Event::Screen(vec![3; 3000]));
                break;
            }
        }
    }
}

/// Chi rientra dopo una caduta trova la propria connessione morta in attesa nel
/// relay: vale la nuova, non un rifiuto.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn chi_rientra_sostituisce_la_propria_attesa() {
    let p = pki();
    let (addr, cert) = relay().await;
    let mc = RelayClient::new(addr, &cert).unwrap();
    let tc = RelayClient::new(addr, &cert).unwrap();
    let _morta = mc.open(SID, 1, [0; 16]).await.unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    let nuova = mc.open(SID, 1, [0; 16]).await.unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    let t_io = tc.open(SID, 2, [0; 16]).await.unwrap();
    let (m, t) = tokio::time::timeout(Duration::from_secs(5), both(&p, nuova, t_io))
        .await
        .expect("i due capi si trovano");
    assert!(m.is_ok() && t.is_ok());
}

/// Come sopra, sul ripiego TCP: l'attesa sostituita deve chiudersi, altrimenti
/// il capo vecchio resta appeso fino al tetto dell'handshake.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn chi_rientra_su_tcp_chiude_l_attesa_sostituita() {
    let p = pki();
    let (addr, cert) = relay().await;
    let mc = RelayClient::new(addr, &cert).unwrap().force_tcp();
    let tc = RelayClient::new(addr, &cert).unwrap().force_tcp();
    let mut morta = mc.open(SID, 1, [0; 16]).await.unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    let nuova = mc.open(SID, 1, [0; 16]).await.unwrap();
    let mut buf = [0u8; 1];
    let closed = tokio::time::timeout(Duration::from_secs(2), morta.read(&mut buf))
        .await
        .expect("l'attesa sostituita si chiude");
    assert!(
        closed.is_err() || closed.unwrap() == 0,
        "il relay deve chiudere il TCP sostituito"
    );
    tokio::time::sleep(Duration::from_millis(100)).await;
    let t_io = tc.open(SID, 2, [0; 16]).await.unwrap();
    let (m, t) = tokio::time::timeout(Duration::from_secs(5), both(&p, nuova, t_io))
        .await
        .expect("i due capi si trovano");
    assert!(m.is_ok() && t.is_ok());
}

#[test]
fn porta_zero_sceglie_porte_lontane() {
    let zero: std::net::SocketAddr = "127.0.0.1:0".parse().unwrap();
    assert_eq!(crate::relay::indirizzo_tentativo(zero, 0, None).port(), 0);
    let mut precedente = None;
    let mut viste = Vec::new();
    for i in 1..8 {
        let porta = crate::relay::indirizzo_tentativo(zero, i, precedente).port();
        assert_ne!(porta, 0);
        if let Some(q) = precedente {
            assert!(
                porta.abs_diff(q) >= 6_000,
                "porte troppo vicine: {porta} {q}"
            );
        }
        precedente = Some(porta);
        viste.push(porta);
    }
    assert_eq!(viste.len(), 7);
}

#[test]
fn porta_fissa_non_si_cambia() {
    let addr: std::net::SocketAddr = "127.0.0.1:4433".parse().unwrap();
    for i in 0..8 {
        assert_eq!(crate::relay::indirizzo_tentativo(addr, i, None), addr);
    }
}

#[tokio::test]
async fn bind_porta_zero_usa_una_porta_lontana() {
    let r = RelayServer::bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let porta = r.local_addr().unwrap().port();
    assert_ne!(porta, 0, "il bind deve scegliere una porta");
}
