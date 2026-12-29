//! Centralino e cellulare: invito monouso, autorizzazione, inoltro dei
//! pacchetti solo verso gli indirizzi ammessi, pagina con CSP.
#![allow(clippy::unwrap_used, clippy::panic, missing_docs)]

use std::sync::Arc;
use std::time::Duration;

use ters_industry_transport::telefono::{ErroreTelefono, Tunnel};
use ters_industry_transport::{OpenRelay, PhoneHub, RelayClient, RelayServer, ServerHandler};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::UdpSocket;

const ATTESA: Duration = Duration::from_secs(5);

async fn centralino(
    h: Arc<dyn ServerHandler>,
) -> (Arc<PhoneHub>, RelayClient, std::net::SocketAddr) {
    let hub = PhoneHub::bind("127.0.0.1:0".parse().unwrap(), None)
        .await
        .unwrap();
    let relay = RelayServer::bind("127.0.0.1:0".parse().unwrap())
        .unwrap()
        .with_phone(hub.clone());
    let client = RelayClient::new(relay.local_addr().unwrap(), &relay.certificate_der()).unwrap();
    tokio::spawn(relay.serve(h));
    let web = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let web_addr = web.local_addr().unwrap();
    tokio::spawn(ters_industry_server::web::serve(web, None, hub.clone()));
    (hub, client, web_addr)
}

fn stun(username: &str) -> Vec<u8> {
    let u = username.as_bytes();
    let pad = u.len().div_ceil(4) * 4;
    let mut p = vec![0x00, 0x01];
    p.extend_from_slice(&((4 + pad) as u16).to_be_bytes());
    p.extend_from_slice(&[0x21, 0x12, 0xA4, 0x42]);
    p.extend_from_slice(&[7; 12]);
    p.extend_from_slice(&[0x00, 0x06]);
    p.extend_from_slice(&(u.len() as u16).to_be_bytes());
    p.extend_from_slice(u);
    p.resize(p.len() + pad - u.len(), 0);
    p
}

async fn http(addr: std::net::SocketAddr, richiesta: String) -> String {
    let mut s = tokio::net::TcpStream::connect(addr).await.unwrap();
    s.write_all(richiesta.as_bytes()).await.unwrap();
    let mut out = String::new();
    tokio::time::timeout(ATTESA, s.read_to_string(&mut out))
        .await
        .unwrap()
        .unwrap();
    out
}

#[tokio::test(flavor = "multi_thread")]
async fn invito_monouso_e_pacchetti_solo_verso_il_telefono() {
    let (hub, client, _) = centralino(Arc::new(OpenRelay)).await;
    let invito = [5u8; 16];
    hub.imposta_pagina("https://ters-industry.example/");
    let tunnel = client.phone([1; 16], [2; 16], invito).await.unwrap();
    assert_eq!(tunnel.media, hub.indirizzo_media());
    assert_eq!(tunnel.pagina, "https://ters-industry.example");
    let mut uscita = tunnel.uscita;
    let mut entrata = tunnel.entrata;

    // Un secondo tunnel con lo stesso invito non è ammesso.
    let doppio = client.phone([1; 16], [2; 16], invito).await;
    if let Ok(mut d) = doppio {
        assert!(
            tokio::time::timeout(ATTESA, d.entrata.ricevi())
                .await
                .unwrap()
                .is_err()
        );
    }

    // Invito sconosciuto.
    assert_eq!(
        hub.offerta([6; 16], "v=0".into(), vec![0; 32]).await,
        Err(ErroreTelefono::Invito)
    );
    // Il telefono offre; il tecnico risponde con il suo nome ICE.
    let h2 = hub.clone();
    let offerta =
        tokio::spawn(async move { h2.offerta(invito, "v=0\r\n".into(), vec![1; 32]).await });
    match tokio::time::timeout(ATTESA, entrata.ricevi())
        .await
        .unwrap()
        .unwrap()
    {
        Tunnel::Offerta { sdp, mac } => {
            assert_eq!(sdp, "v=0\r\n");
            assert_eq!(mac, vec![1; 32]);
        }
        m => panic!("{m:?}"),
    }
    uscita
        .invia(&Tunnel::Risposta {
            sdp: "v=0\r\na=ice-ufrag:tecnico1\r\n".into(),
        })
        .await
        .unwrap();
    assert_eq!(
        offerta.await.unwrap().unwrap(),
        "v=0\r\na=ice-ufrag:tecnico1\r\n"
    );
    // Una seconda offerta per lo stesso invito: rifiutata.
    assert_eq!(
        hub.offerta(invito, "v=0".into(), vec![1; 32]).await,
        Err(ErroreTelefono::Invito)
    );

    // Pacchetto da un estraneo (non STUN, o STUN con un altro nome): scartato.
    let estraneo = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    estraneo
        .send_to(b"\x80ciao", hub.indirizzo_media())
        .await
        .unwrap();
    estraneo
        .send_to(&stun("altro:x"), hub.indirizzo_media())
        .await
        .unwrap();
    // Il telefono si presenta con la richiesta STUN giusta.
    let tel = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let richiesta = stun("tecnico1:tel");
    tel.send_to(&richiesta, hub.indirizzo_media())
        .await
        .unwrap();
    match tokio::time::timeout(ATTESA, entrata.ricevi())
        .await
        .unwrap()
        .unwrap()
    {
        Tunnel::Pacchetto { indirizzo, dati } => {
            assert_eq!(indirizzo, tel.local_addr().unwrap());
            assert_eq!(dati, richiesta);
        }
        m => panic!("{m:?}"),
    }
    // Ora anche gli altri pacchetti dello stesso indirizzo passano.
    tel.send_to(b"\x80media", hub.indirizzo_media())
        .await
        .unwrap();
    match tokio::time::timeout(ATTESA, entrata.ricevi())
        .await
        .unwrap()
        .unwrap()
    {
        Tunnel::Pacchetto { dati, .. } => assert_eq!(dati, b"\x80media"),
        m => panic!("{m:?}"),
    }
    // Il tecnico non può usare il centralino per spedire altrove.
    uscita
        .invia(&Tunnel::Pacchetto {
            indirizzo: estraneo.local_addr().unwrap(),
            dati: b"no".to_vec(),
        })
        .await
        .unwrap();
    uscita
        .invia(&Tunnel::Pacchetto {
            indirizzo: tel.local_addr().unwrap(),
            dati: b"si".to_vec(),
        })
        .await
        .unwrap();
    let mut buf = [0u8; 64];
    let (n, da) = tokio::time::timeout(ATTESA, tel.recv_from(&mut buf))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(&buf[..n], b"si");
    assert_eq!(da, hub.indirizzo_media());
    assert!(
        tokio::time::timeout(Duration::from_millis(300), estraneo.recv_from(&mut buf))
            .await
            .is_err()
    );

    // Il tecnico chiude: il centralino dimentica l'invito e gli indirizzi.
    uscita.chiudi();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(hub.inviti(), 0);
}

struct Chiuso;
impl ServerHandler for Chiuso {
    fn authorize_join(&self, _: [u8; 16], _: u8, _: [u8; 16]) -> Result<(), String> {
        Err("no".into())
    }
    fn api(&self, _: &[u8]) -> Vec<u8> {
        Vec::new()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn tunnel_rifiutato_senza_autorizzazione_e_pagina_con_csp() {
    let (hub, client, web) = centralino(Arc::new(Chiuso)).await;
    assert!(client.phone([1; 16], [2; 16], [3; 16]).await.is_err());
    assert_eq!(hub.inviti(), 0);

    let r = http(
        web,
        "GET /t HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n".into(),
    )
    .await;
    assert!(r.starts_with("HTTP/1.1 200"));
    assert!(r.contains("content-security-policy: default-src 'none'; script-src 'sha256-"));
    assert!(r.contains("cache-control: no-store"));
    assert!(r.contains("<title>TERS Industry</title>"));

    let corpo = r#"{"id":"BQUFBQUFBQUFBQUFBQUFBQ","sdp":"v=0","mac":"AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA"}"#;
    let r = http(
        web,
        format!(
            "POST /api/telefono/offerta HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{corpo}",
            corpo.len()
        ),
    )
    .await;
    assert!(r.starts_with("HTTP/1.1 404"), "{r}");

    let r = http(
        web,
        "GET /../etc/passwd HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n".into(),
    )
    .await;
    assert!(r.starts_with("HTTP/1.1 404") || r.starts_with("HTTP/1.1 400"));

    // Corpo troppo grande.
    let r = http(
        web,
        format!(
            "POST /api/telefono/offerta HTTP/1.1\r\nHost: x\r\nContent-Length: 200000\r\nConnection: close\r\n\r\n{}",
            "a".repeat(200_000)
        ),
    )
    .await;
    assert!(r.starts_with("HTTP/1.1 413"), "{}", &r[..40.min(r.len())]);
}

/// Traffico fitto nei due sensi insieme: il tunnel non deve perdere
/// l'allineamento dei messaggi (lettura e scrittura contemporanee).
#[tokio::test(flavor = "multi_thread")]
async fn traffico_nei_due_sensi_insieme() {
    let (hub, client, _) = centralino(Arc::new(OpenRelay)).await;
    let invito = [9u8; 16];
    let tunnel = client.phone([1; 16], [2; 16], invito).await.unwrap();
    let mut uscita = tunnel.uscita;
    let mut entrata = tunnel.entrata;
    let h2 = hub.clone();
    let offerta = tokio::spawn(async move { h2.offerta(invito, "v=0".into(), vec![1; 32]).await });
    assert!(matches!(
        tokio::time::timeout(ATTESA, entrata.ricevi())
            .await
            .unwrap()
            .unwrap(),
        Tunnel::Offerta { .. }
    ));
    uscita
        .invia(&Tunnel::Risposta {
            sdp: "a=ice-ufrag:tec\r\n".into(),
        })
        .await
        .unwrap();
    offerta.await.unwrap().unwrap();
    let tel = Arc::new(UdpSocket::bind("127.0.0.1:0").await.unwrap());
    tel.send_to(&stun("tec:tel"), hub.indirizzo_media())
        .await
        .unwrap();
    assert!(matches!(
        tokio::time::timeout(ATTESA, entrata.ricevi())
            .await
            .unwrap()
            .unwrap(),
        Tunnel::Pacchetto { .. }
    ));
    let tel_addr = tel.local_addr().unwrap();
    const N: usize = 3000;
    // Telefono → centralino → tecnico.
    let t2 = tel.clone();
    let media = hub.indirizzo_media();
    let invio_tel = tokio::spawn(async move {
        for i in 0..N {
            let mut p = vec![0x80u8; 1200];
            p[1..9].copy_from_slice(&(i as u64).to_le_bytes());
            t2.send_to(&p, media).await.unwrap();
            if i % 50 == 0 {
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
        }
    });
    // Tecnico → centralino → telefono, nello stesso momento.
    let invio_tec = tokio::spawn(async move {
        for _ in 0..N {
            uscita
                .invia(&Tunnel::Pacchetto {
                    indirizzo: tel_addr,
                    dati: vec![0x90; 1200],
                })
                .await
                .unwrap();
        }
        uscita
    });
    let t3 = tel.clone();
    let ricevuti_tel = tokio::spawn(async move {
        let mut n = 0usize;
        let mut buf = [0u8; 1500];
        while let Ok(Ok(_)) =
            tokio::time::timeout(Duration::from_millis(800), t3.recv_from(&mut buf)).await
        {
            n += 1;
        }
        n
    });
    let mut al_tecnico = 0usize;
    while let Ok(m) = tokio::time::timeout(Duration::from_millis(800), entrata.ricevi()).await {
        match m.unwrap() {
            Tunnel::Pacchetto { dati, .. } => {
                assert_eq!(dati.len(), 1200);
                al_tecnico += 1;
            }
            m => panic!("{m:?}"),
        }
    }
    invio_tel.await.unwrap();
    let mut uscita = invio_tec.await.unwrap();
    let al_telefono = ricevuti_tel.await.unwrap();
    assert!(al_tecnico > N / 2, "al tecnico: {al_tecnico}");
    assert!(al_telefono > N / 2, "al telefono: {al_telefono}");
    // Il tunnel è ancora vivo.
    uscita
        .invia(&Tunnel::Pacchetto {
            indirizzo: tel_addr,
            dati: b"ancora".to_vec(),
        })
        .await
        .unwrap();
    let mut buf = [0u8; 64];
    let (n, _) = tokio::time::timeout(ATTESA, tel.recv_from(&mut buf))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(&buf[..n], b"ancora");
}

#[tokio::test(flavor = "multi_thread")]
async fn invito_scaduto_usato_o_revocato_si_rifiuta() {
    let (hub, client, _) = centralino(Arc::new(OpenRelay)).await;
    hub.imposta_pagina("https://ters-industry.example/");
    assert_eq!(
        ters_industry_transport::telefono::DURATA_INVITO,
        Duration::from_secs(120)
    );

    let scaduto = [8u8; 16];
    let _t2 = client.phone([1; 16], [3; 16], scaduto).await.unwrap();
    hub.scadi_invito_per_prova(scaduto);
    assert_eq!(
        hub.offerta(scaduto, "v=0".into(), vec![1; 32]).await,
        Err(ErroreTelefono::Invito)
    );

    let revocato = [9u8; 16];
    let t3 = client.phone([1; 16], [4; 16], revocato).await.unwrap();
    t3.uscita.chiudi();
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(
        hub.offerta(revocato, "v=0".into(), vec![1; 32]).await,
        Err(ErroreTelefono::Invito)
    );
}
