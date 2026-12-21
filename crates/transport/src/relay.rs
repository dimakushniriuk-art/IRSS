//! Relay QUIC: unisce due connessioni in uscita con lo stesso ID di sessione e
//! copia i byte nei due sensi. Non decifra nulla: dentro c'è TLS da capo a capo.

use crate::TransportError;
use crate::tls::{ephemeral_cert, pinned_client_config, server_config};
use quinn::crypto::rustls::{QuicClientConfig, QuicServerConfig};
use quinn::{Connection, Endpoint, RecvStream, SendStream};
use rustls::pki_types::CertificateDer;
use std::collections::HashMap;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt, Join, ReadBuf};
use tokio::sync::Mutex;

const ALPN: &[u8] = b"irss-relay/1";
const MAGIC: &[u8; 4] = b"IRSS";
const HELLO_LEN: usize = 4 + 1 + 16 + 1;
/// Nome nel certificato del relay.
pub const RELAY_NAME: &str = "irss-relay";
/// Tempo massimo di attesa dell'altro capo.
pub const PAIR_TIMEOUT: Duration = Duration::from_secs(120);

fn quic_err(e: impl std::fmt::Display) -> TransportError {
    TransportError::Quic(e.to_string())
}

fn transport_config() -> Result<Arc<quinn::TransportConfig>, TransportError> {
    let mut t = quinn::TransportConfig::default();
    t.keep_alive_interval(Some(Duration::from_secs(1)));
    t.max_idle_timeout(Some(Duration::from_secs(5).try_into().map_err(quic_err)?));
    Ok(Arc::new(t))
}

struct Waiting {
    role: u8,
    send: SendStream,
    recv: RecvStream,
    conn: Connection,
}

type Pending = Arc<Mutex<HashMap<[u8; 16], Waiting>>>;

/// Relay in ascolto.
pub struct RelayServer {
    endpoint: Endpoint,
    cert: CertificateDer<'static>,
}

impl RelayServer {
    /// Avvia il relay con un certificato temporaneo.
    pub fn bind(addr: SocketAddr) -> Result<Self, TransportError> {
        let (cert, key) = ephemeral_cert(RELAY_NAME)?;
        let tls = server_config(cert.clone(), key, ALPN)?;
        let mut cfg = quinn::ServerConfig::with_crypto(Arc::new(
            QuicServerConfig::try_from(tls).map_err(quic_err)?,
        ));
        cfg.transport_config(transport_config()?);
        let endpoint = Endpoint::server(cfg, addr)?;
        Ok(RelayServer { endpoint, cert })
    }

    /// Indirizzo effettivo.
    pub fn local_addr(&self) -> Result<SocketAddr, TransportError> {
        Ok(self.endpoint.local_addr()?)
    }

    /// Certificato da fissare nei client (DER).
    pub fn certificate_der(&self) -> Vec<u8> {
        self.cert.to_vec()
    }

    /// Serve le connessioni finché il relay è attivo.
    pub async fn serve(self) {
        let pending: Pending = Arc::new(Mutex::new(HashMap::new()));
        while let Some(incoming) = self.endpoint.accept().await {
            let pending = pending.clone();
            tokio::spawn(async move {
                if let Ok(conn) = incoming.await {
                    let _ = handle(conn, pending).await;
                }
            });
        }
    }
}

async fn handle(conn: Connection, pending: Pending) -> Result<(), TransportError> {
    let (send, mut recv) = conn.accept_bi().await.map_err(quic_err)?;
    let mut hello = [0u8; HELLO_LEN];
    tokio::time::timeout(Duration::from_secs(10), recv.read_exact(&mut hello))
        .await
        .map_err(|_| TransportError::Protocol("saluto mancante".into()))?
        .map_err(quic_err)?;
    if &hello[..4] != MAGIC || hello[4] != 1 {
        conn.close(1u32.into(), b"protocollo");
        return Err(TransportError::Protocol("saluto non valido".into()));
    }
    let mut id = [0u8; 16];
    id.copy_from_slice(&hello[5..21]);
    let role = hello[21];

    let mut map = pending.lock().await;
    match map.remove(&id) {
        Some(other) if other.role != role => {
            drop(map);
            bridge(
                Waiting {
                    role,
                    send,
                    recv,
                    conn,
                },
                other,
            )
            .await;
        }
        Some(other) => {
            // Stesso ruolo due volte: si chiudono entrambi.
            other.conn.close(2u32.into(), b"ruolo duplicato");
            conn.close(2u32.into(), b"ruolo duplicato");
        }
        None => {
            map.insert(
                id,
                Waiting {
                    role,
                    send,
                    recv,
                    conn,
                },
            );
            drop(map);
            tokio::spawn(async move {
                tokio::time::sleep(PAIR_TIMEOUT).await;
                if let Some(w) = pending.lock().await.remove(&id) {
                    w.conn.close(3u32.into(), b"nessun altro capo");
                }
            });
        }
    }
    Ok(())
}

async fn bridge(a: Waiting, b: Waiting) {
    let Waiting {
        send: mut a_send,
        recv: mut a_recv,
        conn: a_conn,
        ..
    } = a;
    let Waiting {
        send: mut b_send,
        recv: mut b_recv,
        conn: b_conn,
        ..
    } = b;
    // Ogni senso, finito il flusso, chiude in modo ordinato il lato opposto così
    // gli ultimi messaggi (per esempio «chiave rimossa») arrivano sempre.
    let ab = async {
        let _ = tokio::io::copy(&mut a_recv, &mut b_send).await;
        let _ = b_send.shutdown().await;
    };
    let ba = async {
        let _ = tokio::io::copy(&mut b_recv, &mut a_send).await;
        let _ = a_send.shutdown().await;
    };
    tokio::select! {
        _ = async { tokio::join!(ab, ba) } => {}
        _ = a_conn.closed() => {}
        _ = b_conn.closed() => {}
    }
    // Breve attesa perché i dati già inviati vengano confermati, poi chiusura.
    tokio::time::sleep(Duration::from_millis(200)).await;
    a_conn.close(0u32.into(), b"fine");
    b_conn.close(0u32.into(), b"fine");
}

/// Client del relay (cliente o tecnico).
pub struct RelayClient {
    endpoint: Endpoint,
    relay: SocketAddr,
}

impl RelayClient {
    /// Prepara il client fissando il certificato del relay.
    pub fn new(relay: SocketAddr, relay_cert_der: &[u8]) -> Result<Self, TransportError> {
        let tls = pinned_client_config(CertificateDer::from(relay_cert_der.to_vec()), ALPN)?;
        let mut cfg =
            quinn::ClientConfig::new(Arc::new(QuicClientConfig::try_from(tls).map_err(quic_err)?));
        cfg.transport_config(transport_config()?);
        let bind: SocketAddr = if relay.is_ipv4() {
            SocketAddr::from(([0, 0, 0, 0], 0))
        } else {
            SocketAddr::from(([0u16; 8], 0))
        };
        let mut endpoint = Endpoint::client(bind)?;
        endpoint.set_default_client_config(cfg);
        Ok(RelayClient { endpoint, relay })
    }

    /// Apre il flusso verso il relay per una sessione. `role`: 1 macchina, 2 tecnico.
    pub async fn open(
        &self,
        session_id: [u8; 16],
        role: u8,
    ) -> Result<RelayStream, TransportError> {
        let conn = self
            .endpoint
            .connect(self.relay, RELAY_NAME)
            .map_err(quic_err)?
            .await
            .map_err(quic_err)?;
        let (mut send, recv) = conn.open_bi().await.map_err(quic_err)?;
        let mut hello = Vec::with_capacity(HELLO_LEN);
        hello.extend_from_slice(MAGIC);
        hello.push(1);
        hello.extend_from_slice(&session_id);
        hello.push(role);
        send.write_all(&hello).await.map_err(quic_err)?;
        Ok(RelayStream {
            io: tokio::io::join(recv, send),
            _conn: conn,
            _endpoint: self.endpoint.clone(),
        })
    }
}

/// Flusso bidirezionale attraverso il relay.
pub struct RelayStream {
    io: Join<RecvStream, SendStream>,
    _conn: Connection,
    _endpoint: Endpoint,
}

impl Drop for RelayStream {
    fn drop(&mut self) {
        // Chiudere subito la connessione QUIC farebbe perdere gli ultimi dati non
        // ancora confermati (per esempio il messaggio di chiusura). Si tiene viva
        // la connessione finché il relay la chiude, al massimo 2 secondi.
        if let Ok(rt) = tokio::runtime::Handle::try_current() {
            let conn = self._conn.clone();
            let endpoint = self._endpoint.clone();
            rt.spawn(async move {
                let _ = tokio::time::timeout(Duration::from_secs(2), conn.closed()).await;
                conn.close(0u32.into(), b"fine");
                drop(endpoint);
            });
        }
    }
}

impl AsyncRead for RelayStream {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.get_mut().io).poll_read(cx, buf)
    }
}

impl AsyncWrite for RelayStream {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        Pin::new(&mut self.get_mut().io).poll_write(cx, buf)
    }
    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.get_mut().io).poll_flush(cx)
    }
    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.get_mut().io).poll_shutdown(cx)
    }
}
