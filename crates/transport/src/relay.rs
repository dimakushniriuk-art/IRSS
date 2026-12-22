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
const KIND_JOIN: u8 = b'J';
const KIND_API: u8 = b'A';
const JOIN_LEN: usize = 16 + 1 + 16;
const JOIN_OK: u8 = 0;
const JOIN_DENIED: u8 = 1;
const MAX_API_MSG: usize = 64 * 1024;

/// Ciò che il server fa oltre a copiare byte: autorizzare l'ingresso nelle
/// sessioni e rispondere alle richieste API. Lo implementa il centralino.
pub trait ServerHandler: Send + Sync + 'static {
    /// Autorizza un capo a entrare nella sessione `session_id` con il ruolo
    /// indicato (1 macchina, 2 tecnico), presentando il token di login.
    fn authorize_join(&self, session_id: [u8; 16], role: u8, token: [u8; 16])
    -> Result<(), String>;
    /// Risponde a una richiesta API (CBOR in, CBOR out).
    fn api(&self, request: &[u8]) -> Vec<u8>;
    /// Autorizza il tecnico a collegare il cellulare del cliente nella
    /// sessione `session_id`. Senza implementazione: sempre rifiutato.
    fn authorize_phone(&self, _session_id: [u8; 16], _token: [u8; 16]) -> Result<(), String> {
        Err("cellulare non disponibile".into())
    }
}

/// Gestore che accetta qualunque sessione e non ha API: solo per prove.
pub struct OpenRelay;

impl ServerHandler for OpenRelay {
    fn authorize_join(&self, _: [u8; 16], _: u8, _: [u8; 16]) -> Result<(), String> {
        Ok(())
    }
    fn api(&self, _: &[u8]) -> Vec<u8> {
        Vec::new()
    }
    fn authorize_phone(&self, _: [u8; 16], _: [u8; 16]) -> Result<(), String> {
        Ok(())
    }
}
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
    // BBR invece di Cubic: Cubic legge ogni pacchetto perso come congestione e
    // su una rete con perdite casuali (4G, radio) crolla a una frazione della
    // banda; BBR misura banda e ritardo e resta veloce (misura in rete-scarsa).
    t.congestion_controller_factory(Arc::new(quinn::congestion::BbrConfig::default()));
    Ok(Arc::new(t))
}

struct Waiting {
    role: u8,
    send: SendStream,
    recv: RecvStream,
    conn: Connection,
}

type Pending = Arc<Mutex<HashMap<[u8; 16], Waiting>>>;

/// Limiti del relay contro le raffiche di connessioni (minaccia D3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RelayLimits {
    /// Connessioni aperte insieme dallo stesso indirizzo IP.
    pub per_ip: usize,
    /// Connessioni aperte in tutto.
    pub total: usize,
    /// Nuove connessioni dallo stesso IP in una finestra di 10 secondi.
    pub new_per_ip_10s: usize,
    /// Richieste API al secondo su una connessione.
    pub api_per_sec: u32,
}

impl Default for RelayLimits {
    fn default() -> Self {
        RelayLimits {
            per_ip: 32,
            total: 10_000,
            new_per_ip_10s: 60,
            api_per_sec: 20,
        }
    }
}

#[derive(Default)]
struct Counts {
    open: HashMap<std::net::IpAddr, usize>,
    recent: HashMap<std::net::IpAddr, std::collections::VecDeque<std::time::Instant>>,
    total: usize,
}

/// Libera il posto della connessione quando finisce.
struct Slot {
    counts: Arc<std::sync::Mutex<Counts>>,
    ip: std::net::IpAddr,
}

impl Drop for Slot {
    fn drop(&mut self) {
        let mut c = self.counts.lock().unwrap_or_else(|e| e.into_inner());
        c.total = c.total.saturating_sub(1);
        if let Some(n) = c.open.get_mut(&self.ip) {
            *n = n.saturating_sub(1);
            if *n == 0 {
                c.open.remove(&self.ip);
            }
        }
    }
}

fn admit(
    counts: &Arc<std::sync::Mutex<Counts>>,
    ip: std::net::IpAddr,
    limits: &RelayLimits,
) -> Option<Slot> {
    let now = std::time::Instant::now();
    let mut c = counts.lock().unwrap_or_else(|e| e.into_inner());
    if c.total >= limits.total || c.open.get(&ip).copied().unwrap_or(0) >= limits.per_ip {
        return None;
    }
    let recent = c.recent.entry(ip).or_default();
    while recent
        .front()
        .is_some_and(|t| now.duration_since(*t) > Duration::from_secs(10))
    {
        recent.pop_front();
    }
    if recent.len() >= limits.new_per_ip_10s {
        return None;
    }
    recent.push_back(now);
    // Pulizia: indirizzi senza connessioni recenti.
    if c.recent.len() > 4 * limits.total {
        c.recent.retain(|_, q| {
            q.back()
                .is_some_and(|t| now.duration_since(*t) <= Duration::from_secs(10))
        });
    }
    c.total += 1;
    *c.open.entry(ip).or_insert(0) += 1;
    Some(Slot {
        counts: counts.clone(),
        ip,
    })
}

/// Relay in ascolto.
pub struct RelayServer {
    endpoint: Endpoint,
    cert: CertificateDer<'static>,
    limits: RelayLimits,
    phone: Option<Arc<crate::telefono::PhoneHub>>,
}

impl RelayServer {
    /// Avvia il relay con un certificato temporaneo.
    pub fn bind(addr: SocketAddr) -> Result<Self, TransportError> {
        Self::bind_with_identity(addr, None)
    }

    /// Avvia il relay. Con `saved` riusa certificato e chiave PKCS#8 già salvati;
    /// senza, ne crea di temporanei. Serve alle prove su due PC: il certificato
    /// fissato nei client resta lo stesso dopo un riavvio.
    pub fn bind_with_identity(
        addr: SocketAddr,
        saved: Option<(Vec<u8>, Vec<u8>)>,
    ) -> Result<Self, TransportError> {
        let (cert, key) = match saved {
            Some((cert, key)) => (
                CertificateDer::from(cert),
                rustls::pki_types::PrivateKeyDer::Pkcs8(
                    rustls::pki_types::PrivatePkcs8KeyDer::from(key),
                ),
            ),
            None => ephemeral_cert(RELAY_NAME)?,
        };
        let tls = server_config(cert.clone(), key, ALPN)?;
        let mut cfg = quinn::ServerConfig::with_crypto(Arc::new(
            QuicServerConfig::try_from(tls).map_err(quic_err)?,
        ));
        cfg.transport_config(transport_config()?);
        let endpoint = Endpoint::server(cfg, addr)?;
        Ok(RelayServer {
            endpoint,
            cert,
            limits: RelayLimits::default(),
            phone: None,
        })
    }

    /// Crea certificato e chiave del relay, da salvare e riusare.
    pub fn new_identity() -> Result<(Vec<u8>, Vec<u8>), TransportError> {
        let (cert, key) = ephemeral_cert(RELAY_NAME)?;
        Ok((cert.to_vec(), key.secret_der().to_vec()))
    }

    /// Abilita il collegamento del cellulare del cliente.
    pub fn with_phone(mut self, hub: Arc<crate::telefono::PhoneHub>) -> Self {
        self.phone = Some(hub);
        self
    }

    /// Cambia i limiti contro le raffiche di connessioni.
    pub fn with_limits(mut self, limits: RelayLimits) -> Self {
        self.limits = limits;
        self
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
    ///
    /// Prima di tutto l'indirizzo viene verificato (QUIC «retry»: un indirizzo
    /// falsificato non riceve risposta), poi si applicano i [`RelayLimits`].
    pub async fn serve(self, handler: Arc<dyn ServerHandler>) {
        let pending: Pending = Arc::new(Mutex::new(HashMap::new()));
        let counts: Arc<std::sync::Mutex<Counts>> = Arc::default();
        let limits = self.limits;
        let phone = self.phone.clone();
        while let Some(incoming) = self.endpoint.accept().await {
            if !incoming.remote_address_validated() {
                let _ = incoming.retry();
                continue;
            }
            let Some(slot) = admit(&counts, incoming.remote_address().ip(), &limits) else {
                incoming.refuse();
                continue;
            };
            let pending = pending.clone();
            let handler = handler.clone();
            let phone = phone.clone();
            tokio::spawn(async move {
                let _slot = slot;
                if let Ok(conn) = incoming.await {
                    // Il posto resta occupato finché la connessione è aperta,
                    // anche mentre aspetta l'altro capo.
                    let watch = conn.clone();
                    let _ = handle(conn, pending, handler, phone, limits.api_per_sec).await;
                    watch.closed().await;
                }
            });
        }
    }
}

async fn serve_api(
    conn: Connection,
    mut send: SendStream,
    mut recv: RecvStream,
    handler: Arc<dyn ServerHandler>,
    per_sec: u32,
) -> Result<(), TransportError> {
    let mut window = std::time::Instant::now();
    let mut in_window = 0u32;
    loop {
        if window.elapsed() >= Duration::from_secs(1) {
            window = std::time::Instant::now();
            in_window = 0;
        }
        in_window += 1;
        if in_window > per_sec {
            conn.close(6u32.into(), b"troppe richieste");
            break;
        }
        let mut len = [0u8; 4];
        if recv.read_exact(&mut len).await.is_err() {
            break;
        }
        let len = u32::from_be_bytes(len) as usize;
        if len > MAX_API_MSG {
            conn.close(5u32.into(), b"messaggio troppo grande");
            break;
        }
        let mut req = vec![0u8; len];
        recv.read_exact(&mut req).await.map_err(quic_err)?;
        let h = handler.clone();
        let resp = tokio::task::spawn_blocking(move || h.api(&req))
            .await
            .map_err(quic_err)?;
        let rlen = u32::try_from(resp.len()).map_err(quic_err)?;
        send.write_all(&rlen.to_be_bytes())
            .await
            .map_err(quic_err)?;
        send.write_all(&resp).await.map_err(quic_err)?;
    }
    Ok(())
}

async fn handle(
    conn: Connection,
    pending: Pending,
    handler: Arc<dyn ServerHandler>,
    phone: Option<Arc<crate::telefono::PhoneHub>>,
    api_per_sec: u32,
) -> Result<(), TransportError> {
    let (mut send, mut recv) = conn.accept_bi().await.map_err(quic_err)?;
    let mut head = [0u8; 6];
    tokio::time::timeout(Duration::from_secs(10), recv.read_exact(&mut head))
        .await
        .map_err(|_| TransportError::Protocol("saluto mancante".into()))?
        .map_err(quic_err)?;
    if &head[..4] != MAGIC || head[4] != 1 {
        conn.close(1u32.into(), b"protocollo");
        return Err(TransportError::Protocol("saluto non valido".into()));
    }
    if head[5] == KIND_API {
        return serve_api(conn, send, recv, handler, api_per_sec).await;
    }
    if head[5] == crate::telefono::KIND_PHONE {
        return serve_phone(conn, send, recv, handler, phone).await;
    }
    if head[5] != KIND_JOIN {
        conn.close(1u32.into(), b"protocollo");
        return Err(TransportError::Protocol(
            "tipo di flusso sconosciuto".into(),
        ));
    }
    let mut join = [0u8; JOIN_LEN];
    tokio::time::timeout(Duration::from_secs(10), recv.read_exact(&mut join))
        .await
        .map_err(|_| TransportError::Protocol("saluto mancante".into()))?
        .map_err(quic_err)?;
    let mut id = [0u8; 16];
    id.copy_from_slice(&join[..16]);
    let role = join[16];
    let mut token = [0u8; 16];
    token.copy_from_slice(&join[17..33]);
    let h = handler.clone();
    let auth = tokio::task::spawn_blocking(move || h.authorize_join(id, role, token))
        .await
        .map_err(quic_err)?;
    if let Err(reason) = auth {
        let _ = send.write_all(&[JOIN_DENIED]).await;
        let _ = send.write_all(reason.as_bytes()).await;
        let _ = send.shutdown().await;
        tokio::time::sleep(Duration::from_millis(200)).await;
        conn.close(4u32.into(), b"non autorizzato");
        return Err(TransportError::PeerRejected(reason));
    }
    send.write_all(&[JOIN_OK]).await.map_err(quic_err)?;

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

async fn serve_phone(
    conn: Connection,
    mut send: SendStream,
    mut recv: RecvStream,
    handler: Arc<dyn ServerHandler>,
    phone: Option<Arc<crate::telefono::PhoneHub>>,
) -> Result<(), TransportError> {
    let mut head = [0u8; crate::telefono::PHONE_LEN];
    tokio::time::timeout(Duration::from_secs(10), recv.read_exact(&mut head))
        .await
        .map_err(|_| TransportError::Protocol("saluto mancante".into()))?
        .map_err(quic_err)?;
    let mut session = [0u8; 16];
    let mut token = [0u8; 16];
    let mut invite = [0u8; 16];
    session.copy_from_slice(&head[..16]);
    token.copy_from_slice(&head[16..32]);
    invite.copy_from_slice(&head[32..48]);
    let auth = match &phone {
        None => Err("cellulare non attivo su questo centralino".to_string()),
        Some(_) => {
            let h = handler.clone();
            tokio::task::spawn_blocking(move || h.authorize_phone(session, token))
                .await
                .map_err(quic_err)?
        }
    };
    let (Ok(()), Some(hub)) = (&auth, phone) else {
        let reason = auth.err().unwrap_or_default();
        let _ = send.write_all(&[JOIN_DENIED]).await;
        let _ = send.write_all(reason.as_bytes()).await;
        let _ = send.shutdown().await;
        tokio::time::sleep(Duration::from_millis(200)).await;
        conn.close(4u32.into(), b"non autorizzato");
        return Err(TransportError::PeerRejected(reason));
    };
    send.write_all(&[JOIN_OK]).await.map_err(quic_err)?;
    hub.servi(invite, conn, send, recv).await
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

    async fn connect(
        &self,
        kind: u8,
    ) -> Result<(Connection, SendStream, RecvStream), TransportError> {
        let conn = self
            .endpoint
            .connect(self.relay, RELAY_NAME)
            .map_err(quic_err)?
            .await
            .map_err(quic_err)?;
        let (mut send, recv) = conn.open_bi().await.map_err(quic_err)?;
        let mut head = Vec::with_capacity(6);
        head.extend_from_slice(MAGIC);
        head.push(1);
        head.push(kind);
        send.write_all(&head).await.map_err(quic_err)?;
        Ok((conn, send, recv))
    }

    /// Entra nella sessione autorizzata. `role`: 1 macchina, 2 tecnico.
    pub async fn open(
        &self,
        session_id: [u8; 16],
        role: u8,
        token: [u8; 16],
    ) -> Result<RelayStream, TransportError> {
        let (conn, mut send, mut recv) = self.connect(KIND_JOIN).await?;
        let mut join = Vec::with_capacity(JOIN_LEN);
        join.extend_from_slice(&session_id);
        join.push(role);
        join.extend_from_slice(&token);
        send.write_all(&join).await.map_err(quic_err)?;
        let mut status = [0u8; 1];
        recv.read_exact(&mut status).await.map_err(quic_err)?;
        if status[0] != JOIN_OK {
            let reason = recv.read_to_end(1024).await.unwrap_or_default();
            return Err(TransportError::PeerRejected(format!(
                "il centralino non autorizza l'ingresso: {}",
                String::from_utf8_lossy(&reason)
            )));
        }
        Ok(RelayStream {
            io: tokio::io::join(recv, send),
            _conn: conn,
            _endpoint: self.endpoint.clone(),
        })
    }

    /// Apre il tunnel per il cellulare del cliente nella sessione
    /// `session_id` (solo tecnico), per l'invito `invite_id`.
    pub async fn phone(
        &self,
        session_id: [u8; 16],
        token: [u8; 16],
        invite_id: [u8; 16],
    ) -> Result<crate::telefono::TunnelTecnico, TransportError> {
        let (conn, send, recv) = self.connect(crate::telefono::KIND_PHONE).await?;
        let mut saluto = [0u8; crate::telefono::PHONE_LEN];
        saluto[..16].copy_from_slice(&session_id);
        saluto[16..32].copy_from_slice(&token);
        saluto[32..].copy_from_slice(&invite_id);
        crate::telefono::apri(conn, send, recv, self.endpoint.clone(), saluto).await
    }

    /// Apre un canale per le richieste al centralino.
    pub async fn api(&self) -> Result<ApiClient, TransportError> {
        let (conn, send, recv) = self.connect(KIND_API).await?;
        Ok(ApiClient {
            send,
            recv,
            _conn: conn,
        })
    }

    /// Attende che le connessioni si chiudano in modo ordinato (massimo 2 s).
    pub async fn shutdown(&self) {
        let _ = tokio::time::timeout(Duration::from_secs(2), self.endpoint.wait_idle()).await;
    }
}

/// Canale per le richieste al centralino.
pub struct ApiClient {
    send: SendStream,
    recv: RecvStream,
    _conn: Connection,
}

impl ApiClient {
    /// Invia una richiesta (CBOR) e attende la risposta.
    pub async fn call(&mut self, request: &[u8]) -> Result<Vec<u8>, TransportError> {
        let len = u32::try_from(request.len()).map_err(quic_err)?;
        self.send
            .write_all(&len.to_be_bytes())
            .await
            .map_err(quic_err)?;
        self.send.write_all(request).await.map_err(quic_err)?;
        let mut rlen = [0u8; 4];
        self.recv.read_exact(&mut rlen).await.map_err(quic_err)?;
        let rlen = u32::from_be_bytes(rlen) as usize;
        if rlen > MAX_API_MSG {
            return Err(TransportError::Protocol("risposta troppo grande".into()));
        }
        let mut resp = vec![0u8; rlen];
        self.recv.read_exact(&mut resp).await.map_err(quic_err)?;
        Ok(resp)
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
