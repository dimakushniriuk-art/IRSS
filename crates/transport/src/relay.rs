//! Relay QUIC: unisce due connessioni in uscita con lo stesso ID di sessione e
//! copia i byte nei due sensi. Non decifra nulla: dentro c'è TLS da capo a capo.
//! Se UDP non passa, lo stesso protocollo viaggia su TLS/TCP (stessa porta).

use crate::TransportError;
use crate::tcp::{self, accept_tls, connect_tls, tls_server_name};
use crate::tls::{RelayIdentity, ephemeral_cert, pinned_client_config, server_config};
use quinn::crypto::rustls::{QuicClientConfig, QuicServerConfig};
use quinn::{Connection, Endpoint, RecvStream, SendStream};
use rustls::pki_types::CertificateDer;
use std::collections::HashMap;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::task::{Context, Poll};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, Join, ReadBuf};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Mutex;

const ALPN: &[u8] = b"ters-industry-relay/2";
const MAGIC: &[u8; 4] = b"TERS";
/// Versione del saluto. La 1 (protocollo precedente) non si accetta.
const PROTO: u8 = 2;
const KIND_JOIN: u8 = b'J';
const KIND_API: u8 = b'A';
const JOIN_LEN: usize = 16 + 1 + 16;
const JOIN_OK: u8 = 0;
const JOIN_DENIED: u8 = 1;
const MAX_API_MSG: usize = 64 * 1024;
const PATH_AUTO: u8 = 0;
const PATH_QUIC: u8 = 1;
const PATH_TCP: u8 = 2;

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
        Err("phone unavailable".into())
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
pub const RELAY_NAME: &str = "ters-industry-relay";
/// Tempo massimo di attesa dell'altro capo.
pub const PAIR_TIMEOUT: Duration = Duration::from_secs(120);
/// Tempo per presentarsi dopo la connessione.
const HELLO_TIMEOUT: Duration = Duration::from_secs(10);
/// Un canale API senza richieste si chiude: chi sparisce non tiene il posto.
const API_IDLE: Duration = Duration::from_secs(600);
/// Risposta del centralino a una richiesta, oltre la quale si rinuncia.
const CALL_TIMEOUT: Duration = Duration::from_secs(15);
/// Dopo un ripiego su TCP si riprova QUIC: una rete caduta per due secondi non
/// deve lasciare il programma su TCP fino alla chiusura.
const QUIC_RETRY: Duration = Duration::from_secs(60);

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
    t.datagram_receive_buffer_size(Some(2 * 1024 * 1024));
    t.datagram_send_buffer_size(2 * 1024 * 1024);
    // Il protocollo usa un solo flusso. Con i valori predefiniti (100 + 100
    // flussi) chiunque farebbe tenere in memoria al relay 250 MB a connessione.
    t.max_concurrent_bidi_streams(1u32.into());
    t.max_concurrent_uni_streams(0u32.into());
    Ok(Arc::new(t))
}

enum Pipe {
    Quic {
        send: SendStream,
        recv: RecvStream,
        conn: Connection,
    },
    Tcp {
        stream: Box<tokio_rustls::server::TlsStream<TcpStream>>,
        /// Il posto resta occupato finché la connessione vive.
        slot: Slot,
    },
}

impl Pipe {
    fn close(self) {
        match self {
            Pipe::Quic { conn, send, recv } => {
                conn.close(3u32.into(), b"no other peer");
                drop((send, recv));
            }
            // Su TCP `close` deve chiudere davvero il socket: altrimenti
            // un'attesa sostituita o scaduta resta aperta e l'handshake
            // dell'altro capo non vede né dati né EOF.
            Pipe::Tcp { stream, slot } => {
                drop(stream);
                drop(slot);
            }
        }
    }
}

struct Waiting {
    role: u8,
    pipe: Pipe,
    /// Distingue due attese della stessa sessione: il timer della prima non
    /// deve chiudere la seconda.
    turn: u64,
}

fn next_turn() -> u64 {
    static TURN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    TURN.fetch_add(1, Ordering::Relaxed)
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
    /// Byte al secondo per senso su una sessione (0 = nessun limite).
    pub bytes_per_sec: u64,
}

impl Default for RelayLimits {
    fn default() -> Self {
        RelayLimits {
            // Più PC della stessa sede escono con un solo indirizzo pubblico:
            // ognuno usa fino a 4 connessioni, e a inizio turno partono insieme.
            per_ip: 256,
            total: 10_000,
            new_per_ip_10s: 256,
            api_per_sec: 20,
            bytes_per_sec: 50_000_000,
        }
    }
}

/// Byte inoltrati dall'avvio, in tutto. Solo quantità, mai contenuti.
static INOLTRATI: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

static BANDWIDTH: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(50_000_000);

async fn copy_limited<R, W>(reader: &mut R, writer: &mut W, bps: u64) -> std::io::Result<u64>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let mut buf = vec![0u8; 16 * 1024];
    let mut start = std::time::Instant::now();
    let mut sent = 0u64;
    loop {
        let n = reader.read(&mut buf).await?;
        if n == 0 {
            break;
        }
        writer.write_all(&buf[..n]).await?;
        sent += n as u64;
        INOLTRATI.fetch_add(n as u64, Ordering::Relaxed);
        if bps > 0 {
            let need = std::time::Duration::from_secs_f64(sent as f64 / bps as f64);
            let elapsed = start.elapsed();
            if need > elapsed {
                tokio::time::sleep(need - elapsed).await;
            } else if elapsed - need > Duration::from_secs(1) {
                // Il tempo passato in silenzio non diventa credito.
                start = std::time::Instant::now();
                sent = 0;
            }
        }
    }
    Ok(sent)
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
) -> Result<Slot, Rifiuto> {
    let now = std::time::Instant::now();
    let mut c = counts.lock().unwrap_or_else(|e| e.into_inner());
    if c.total >= limits.total {
        return Err(Rifiuto::Pieno);
    }
    if c.open.get(&ip).copied().unwrap_or(0) >= limits.per_ip {
        return Err(Rifiuto::Sede);
    }
    let recent = c.recent.entry(ip).or_default();
    while recent
        .front()
        .is_some_and(|t| now.duration_since(*t) > Duration::from_secs(10))
    {
        recent.pop_front();
    }
    if recent.len() >= limits.new_per_ip_10s {
        return Err(Rifiuto::Raffica);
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
    Ok(Slot {
        counts: counts.clone(),
        ip,
    })
}

/// Limite che ha rifiutato una connessione.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rifiuto {
    /// Troppe connessioni in tutto.
    Pieno,
    /// Troppe connessioni aperte dallo stesso indirizzo.
    Sede,
    /// Troppe connessioni nuove in 10 secondi dallo stesso indirizzo.
    Raffica,
}

/// Fotografia del relay.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RelayStato {
    /// Connessioni aperte.
    pub aperte: usize,
    /// Di queste, quante su TCP. Le altre sono QUIC.
    pub tcp: usize,
    /// Rifiuti dall'avvio: pieno, sede, raffica.
    pub rifiuti: [u64; 3],
    /// Rifiuti negli ultimi 10 minuti: pieno, sede, raffica.
    pub recenti: [u64; 3],
    /// Byte inoltrati dall'avvio.
    pub byte: u64,
}

/// Quanti minuti guarda il conto dei rifiuti recenti.
const MINUTI: u64 = 10;

/// Contatori del relay per la vista dell'IT.
#[derive(Debug, Clone, Default)]
pub struct RelayHealth {
    inner: Arc<std::sync::Mutex<HealthInner>>,
}

#[derive(Debug, Default)]
struct HealthInner {
    open: usize,
    tcp: usize,
    refused: [u64; 3],
    /// Rifiuti per minuto dall'avvio: minuto e conteggi.
    minuti: std::collections::VecDeque<(u64, [u64; 3])>,
    avvio: Option<std::time::Instant>,
}

impl HealthInner {
    fn minuto(&mut self) -> u64 {
        let inizio = *self.avvio.get_or_insert_with(std::time::Instant::now);
        let m = inizio.elapsed().as_secs() / 60;
        while self.minuti.front().is_some_and(|(q, _)| q + MINUTI <= m) {
            self.minuti.pop_front();
        }
        m
    }
}

impl RelayHealth {
    /// Connessioni aperte e rifiuti per limite.
    pub fn snapshot(&self) -> (usize, u64) {
        let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        (g.open, g.refused.iter().sum())
    }

    /// Fotografia completa: aperte, rifiuti per limite, byte inoltrati.
    pub fn stato(&self) -> RelayStato {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.minuto();
        let mut recenti = [0; 3];
        for (_, r) in &g.minuti {
            for (somma, n) in recenti.iter_mut().zip(r) {
                *somma += n;
            }
        }
        RelayStato {
            aperte: g.open,
            tcp: g.tcp,
            rifiuti: g.refused,
            recenti,
            byte: INOLTRATI.load(Ordering::Relaxed),
        }
    }

    fn tcp(&self, aperta: bool) {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.tcp = if aperta {
            g.tcp + 1
        } else {
            g.tcp.saturating_sub(1)
        };
    }

    fn set_open(&self, n: usize) {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).open = n;
    }

    fn refuse(&self, perche: Rifiuto) {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let i = perche as usize;
        g.refused[i] += 1;
        let m = g.minuto();
        match g.minuti.back_mut() {
            Some((q, r)) if *q == m => r[i] += 1,
            _ => {
                let mut r = [0; 3];
                r[i] = 1;
                g.minuti.push_back((m, r));
            }
        }
    }
}

const PORTA_MIN: u16 = 20_000;
const PORTA_SPAN: u16 = 40_000;
const DISTANZA_PORTE: u16 = 6_000;

fn porta_casuale() -> u16 {
    let mut b = [0u8; 2];
    if ters_industry_core_crypto::random_bytes(&mut b).is_err() {
        return PORTA_MIN;
    }
    PORTA_MIN + (u16::from_le_bytes(b) % PORTA_SPAN)
}

/// Porta casuale lontana dalla precedente, così un intervallo riservato non le prende tutte.
pub(crate) fn porta_lontana(precedente: Option<u16>) -> u16 {
    for _ in 0..32 {
        let p = porta_casuale();
        if precedente.is_none_or(|q| p.abs_diff(q) >= DISTANZA_PORTE) {
            return p;
        }
    }
    precedente
        .map(|q| {
            if q <= 65_535 - DISTANZA_PORTE {
                q + DISTANZA_PORTE
            } else {
                q.saturating_sub(DISTANZA_PORTE)
            }
        })
        .unwrap_or(PORTA_MIN)
}

/// Porta 0 al primo tentativo; poi porte casuali lontane. Una porta fissa resta quella.
pub(crate) fn indirizzo_tentativo(
    addr: SocketAddr,
    tentativo: u32,
    precedente: Option<u16>,
) -> SocketAddr {
    if addr.port() != 0 {
        return addr;
    }
    if tentativo == 0 {
        return addr;
    }
    SocketAddr::new(addr.ip(), porta_lontana(precedente))
}

/// Relay in ascolto (QUIC e TCP sulla stessa porta).
pub struct RelayServer {
    endpoint: Endpoint,
    tcp: std::net::TcpListener,
    tls: Arc<rustls::ServerConfig>,
    cert: CertificateDer<'static>,
    limits: RelayLimits,
    phone: Option<Arc<crate::telefono::PhoneHub>>,
    health: RelayHealth,
}

impl RelayServer {
    /// Avvia il relay con un certificato temporaneo.
    pub fn bind(addr: SocketAddr) -> Result<Self, TransportError> {
        let (cert, key) = ephemeral_cert(RELAY_NAME)?;
        Self::bind_with(addr, cert, key)
    }

    /// Avvia il relay con certificato e chiave già pronti (stabili tra i riavvii).
    pub fn bind_identity(addr: SocketAddr, id: &RelayIdentity) -> Result<Self, TransportError> {
        Self::bind_with(addr, id.cert(), id.key())
    }

    fn bind_with(
        addr: SocketAddr,
        cert: CertificateDer<'static>,
        key: rustls::pki_types::PrivateKeyDer<'static>,
    ) -> Result<Self, TransportError> {
        let tls = server_config(cert.clone(), key, ALPN)?;
        let tls_tcp = Arc::new(tls.clone());
        let mut cfg = quinn::ServerConfig::with_crypto(Arc::new(
            QuicServerConfig::try_from(tls).map_err(quic_err)?,
        ));
        cfg.transport_config(transport_config()?);
        // Su Windows la porta effimera può cadere in un intervallo riservato (errore 10013).
        // Se la porta richiesta è 0, ogni tentativo usa una porta esplicita lontana
        // dalle precedenti: restare sull'effimera ripete lo stesso intervallo.
        // Una porta fissa non si cambia: si riprova quella, senza saltare la prova.
        let mut last = None;
        let mut precedente = None;
        for tentativo in 0..8 {
            let prova = indirizzo_tentativo(addr, tentativo, precedente);
            if prova.port() != 0 {
                precedente = Some(prova.port());
            }
            match Endpoint::server(cfg.clone(), prova) {
                Ok(endpoint) => {
                    let local = endpoint.local_addr()?;
                    match std::net::TcpListener::bind(local) {
                        Ok(tcp) => {
                            tcp.set_nonblocking(true)?;
                            return Ok(RelayServer {
                                endpoint,
                                tcp,
                                tls: tls_tcp,
                                cert,
                                limits: RelayLimits::default(),
                                phone: None,
                                health: RelayHealth::default(),
                            });
                        }
                        Err(e)
                            if e.kind() == std::io::ErrorKind::PermissionDenied
                                || e.kind() == std::io::ErrorKind::AddrInUse =>
                        {
                            last = Some(e);
                        }
                        Err(e) => return Err(e.into()),
                    }
                }
                Err(e)
                    if e.kind() == std::io::ErrorKind::PermissionDenied
                        || e.kind() == std::io::ErrorKind::AddrInUse =>
                {
                    last = Some(e);
                }
                Err(e) => return Err(e.into()),
            }
        }
        Err(last
            .unwrap_or_else(|| std::io::Error::other("relay bind failed"))
            .into())
    }

    /// Contatori aggiornati mentre il relay serve.
    pub fn health(&self) -> RelayHealth {
        self.health.clone()
    }

    /// Limiti attuali contro le raffiche.
    pub fn limits(&self) -> RelayLimits {
        self.limits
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
    /// Sulla stessa porta ascolta anche TLS/TCP, per le reti senza UDP.
    pub async fn serve(self, handler: Arc<dyn ServerHandler>) {
        let pending: Pending = Arc::new(Mutex::new(HashMap::new()));
        let counts: Arc<std::sync::Mutex<Counts>> = Arc::default();
        let limits = self.limits;
        BANDWIDTH.store(limits.bytes_per_sec, Ordering::Relaxed);
        let phone = self.phone.clone();
        let health = self.health.clone();
        if let Ok(tcp) = TcpListener::from_std(self.tcp) {
            let pending_t = pending.clone();
            let counts_t = counts.clone();
            let handler_t = handler.clone();
            let tls = self.tls.clone();
            let health_t = health.clone();
            tokio::spawn(serve_tcp(
                tcp, tls, pending_t, counts_t, handler_t, limits, health_t,
            ));
        }
        while let Some(incoming) = self.endpoint.accept().await {
            if !incoming.remote_address_validated() {
                let _ = incoming.retry();
                continue;
            }
            let slot = match admit(&counts, incoming.remote_address().ip(), &limits) {
                Ok(s) => s,
                Err(perche) => {
                    health.refuse(perche);
                    incoming.refuse();
                    continue;
                }
            };
            health.set_open(counts.lock().unwrap_or_else(|e| e.into_inner()).total);
            let pending = pending.clone();
            let handler = handler.clone();
            let phone = phone.clone();
            let health_end = health.clone();
            let counts_end = counts.clone();
            tokio::spawn(async move {
                let _slot = slot;
                if let Ok(conn) = incoming.await {
                    // Il posto resta occupato finché la connessione è aperta,
                    // anche mentre aspetta l'altro capo.
                    let watch = conn.clone();
                    if handle(conn, pending, handler, phone, limits.api_per_sec)
                        .await
                        .is_err()
                    {
                        watch.close(1u32.into(), b"protocollo");
                    }
                    watch.closed().await;
                }
                health_end.set_open(counts_end.lock().unwrap_or_else(|e| e.into_inner()).total);
            });
        }
    }
}

async fn serve_tcp(
    listener: TcpListener,
    tls: Arc<rustls::ServerConfig>,
    pending: Pending,
    counts: Arc<std::sync::Mutex<Counts>>,
    handler: Arc<dyn ServerHandler>,
    limits: RelayLimits,
    health: RelayHealth,
) {
    loop {
        let Ok((tcp, peer)) = listener.accept().await else {
            // Descrittori finiti: senza pausa il ciclo occuperebbe un core.
            tokio::time::sleep(Duration::from_millis(50)).await;
            continue;
        };
        let slot = match admit(&counts, peer.ip(), &limits) {
            Ok(s) => s,
            Err(perche) => {
                health.refuse(perche);
                drop(tcp);
                continue;
            }
        };
        health.tcp(true);
        health.set_open(counts.lock().unwrap_or_else(|e| e.into_inner()).total);
        let tls = tls.clone();
        let pending = pending.clone();
        let handler = handler.clone();
        let health_end = health.clone();
        let counts_end = counts.clone();
        tokio::spawn(async move {
            if let Ok(stream) = accept_tls(tcp, tls).await {
                let _ = handle_tcp(stream, slot, pending, handler, limits.api_per_sec).await;
            }
            health_end.tcp(false);
            health_end.set_open(counts_end.lock().unwrap_or_else(|e| e.into_inner()).total);
        });
    }
}

async fn serve_api_io<R, W>(
    mut send: W,
    mut recv: R,
    handler: Arc<dyn ServerHandler>,
    per_sec: u32,
) -> Result<(), TransportError>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let mut window = std::time::Instant::now();
    let mut in_window = 0u32;
    loop {
        if window.elapsed() >= Duration::from_secs(1) {
            window = std::time::Instant::now();
            in_window = 0;
        }
        in_window += 1;
        if in_window > per_sec {
            break;
        }
        let mut len = [0u8; 4];
        if !matches!(
            tokio::time::timeout(API_IDLE, recv.read_exact(&mut len)).await,
            Ok(Ok(_))
        ) {
            break;
        }
        let len = u32::from_be_bytes(len) as usize;
        if len > MAX_API_MSG {
            break;
        }
        let mut req = vec![0u8; len];
        tokio::time::timeout(HELLO_TIMEOUT, recv.read_exact(&mut req))
            .await
            .map_err(|_| TransportError::Protocol("incomplete request".into()))??;
        let h = handler.clone();
        let resp = tokio::task::spawn_blocking(move || h.api(&req))
            .await
            .map_err(quic_err)?;
        let rlen = u32::try_from(resp.len()).map_err(quic_err)?;
        send.write_all(&rlen.to_be_bytes()).await?;
        send.write_all(&resp).await?;
        // TLS su TCP può tenere la coda della risposta nel suo buffer.
        send.flush().await?;
    }
    Ok(())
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
        if !matches!(
            tokio::time::timeout(API_IDLE, recv.read_exact(&mut len)).await,
            Ok(Ok(_))
        ) {
            break;
        }
        let len = u32::from_be_bytes(len) as usize;
        if len > MAX_API_MSG {
            conn.close(5u32.into(), b"message too large");
            break;
        }
        let mut req = vec![0u8; len];
        tokio::time::timeout(HELLO_TIMEOUT, recv.read_exact(&mut req))
            .await
            .map_err(|_| TransportError::Protocol("incomplete request".into()))?
            .map_err(quic_err)?;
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
    let (mut send, mut recv) = tokio::time::timeout(HELLO_TIMEOUT, conn.accept_bi())
        .await
        .map_err(|_| TransportError::Protocol("hello missing".into()))?
        .map_err(quic_err)?;
    let mut head = [0u8; 6];
    tokio::time::timeout(HELLO_TIMEOUT, recv.read_exact(&mut head))
        .await
        .map_err(|_| TransportError::Protocol("hello missing".into()))?
        .map_err(quic_err)?;
    if &head[..4] != MAGIC || head[4] != PROTO {
        conn.close(1u32.into(), b"protocollo");
        return Err(TransportError::Protocol("invalid hello".into()));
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
    tokio::time::timeout(HELLO_TIMEOUT, recv.read_exact(&mut join))
        .await
        .map_err(|_| TransportError::Protocol("hello missing".into()))?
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
        conn.close(4u32.into(), b"not authorized");
        return Err(TransportError::PeerRejected(reason));
    }
    send.write_all(&[JOIN_OK]).await.map_err(quic_err)?;
    pair(
        pending,
        id,
        Waiting {
            role,
            pipe: Pipe::Quic { send, recv, conn },
            turn: next_turn(),
        },
    )
    .await;
    Ok(())
}

async fn handle_tcp(
    mut stream: tokio_rustls::server::TlsStream<TcpStream>,
    slot: Slot,
    pending: Pending,
    handler: Arc<dyn ServerHandler>,
    api_per_sec: u32,
) -> Result<(), TransportError> {
    let mut head = [0u8; 6];
    tokio::time::timeout(HELLO_TIMEOUT, stream.read_exact(&mut head))
        .await
        .map_err(|_| TransportError::Protocol("hello missing".into()))??;
    if &head[..4] != MAGIC || head[4] != PROTO {
        return Err(TransportError::Protocol("invalid hello".into()));
    }
    if head[5] == KIND_API {
        let (recv, send) = tokio::io::split(stream);
        let _slot = slot;
        return serve_api_io(send, recv, handler, api_per_sec).await;
    }
    if head[5] == crate::telefono::KIND_PHONE {
        let reason = "phone: UDP required";
        let _ = stream.write_all(&[JOIN_DENIED]).await;
        let _ = stream.write_all(reason.as_bytes()).await;
        return Err(TransportError::PeerRejected(reason.into()));
    }
    if head[5] != KIND_JOIN {
        return Err(TransportError::Protocol(
            "tipo di flusso sconosciuto".into(),
        ));
    }
    let mut join = [0u8; JOIN_LEN];
    tokio::time::timeout(HELLO_TIMEOUT, stream.read_exact(&mut join))
        .await
        .map_err(|_| TransportError::Protocol("hello missing".into()))??;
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
        let _ = stream.write_all(&[JOIN_DENIED]).await;
        let _ = stream.write_all(reason.as_bytes()).await;
        let _ = stream.shutdown().await;
        return Err(TransportError::PeerRejected(reason));
    }
    stream.write_all(&[JOIN_OK]).await?;
    stream.flush().await?;
    pair(
        pending,
        id,
        Waiting {
            role,
            pipe: Pipe::Tcp {
                stream: Box::new(stream),
                slot,
            },
            turn: next_turn(),
        },
    )
    .await;
    Ok(())
}

async fn pair(pending: Pending, id: [u8; 16], me: Waiting) {
    let mut map = pending.lock().await;
    match map.remove(&id) {
        Some(other) if other.role != me.role => {
            drop(map);
            bridge(me, other).await;
        }
        old => {
            // Lo stesso capo che rientra dopo una caduta: la connessione di
            // prima è morta, vale la nuova.
            if let Some(old) = old {
                old.pipe.close();
            }
            let turn = me.turn;
            map.insert(id, me);
            drop(map);
            tokio::spawn(async move {
                tokio::time::sleep(PAIR_TIMEOUT).await;
                let mut map = pending.lock().await;
                if map.get(&id).is_some_and(|w| w.turn == turn)
                    && let Some(w) = map.remove(&id)
                {
                    w.pipe.close();
                }
            });
        }
    }
}

async fn serve_phone(
    conn: Connection,
    mut send: SendStream,
    mut recv: RecvStream,
    handler: Arc<dyn ServerHandler>,
    phone: Option<Arc<crate::telefono::PhoneHub>>,
) -> Result<(), TransportError> {
    let mut head = [0u8; crate::telefono::PHONE_LEN];
    tokio::time::timeout(HELLO_TIMEOUT, recv.read_exact(&mut head))
        .await
        .map_err(|_| TransportError::Protocol("hello missing".into()))?
        .map_err(quic_err)?;
    let mut session = [0u8; 16];
    let mut token = [0u8; 16];
    let mut invite = [0u8; 16];
    session.copy_from_slice(&head[..16]);
    token.copy_from_slice(&head[16..32]);
    invite.copy_from_slice(&head[32..48]);
    let auth = match &phone {
        None => Err("phone not enabled on this broker".to_string()),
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
        conn.close(4u32.into(), b"not authorized");
        return Err(TransportError::PeerRejected(reason));
    };
    send.write_all(&[JOIN_OK]).await.map_err(quic_err)?;
    hub.servi(invite, conn, send, recv).await
}

async fn bridge(a: Waiting, b: Waiting) {
    match (a.pipe, b.pipe) {
        (
            Pipe::Quic {
                send: a_send,
                recv: a_recv,
                conn: a_conn,
            },
            Pipe::Quic {
                send: b_send,
                recv: b_recv,
                conn: b_conn,
            },
        ) => bridge_quic(a_send, a_recv, a_conn, b_send, b_recv, b_conn).await,
        (pa, pb) => bridge_mixed(pa, pb).await,
    }
}

async fn bridge_quic(
    mut a_send: SendStream,
    mut a_recv: RecvStream,
    a_conn: Connection,
    mut b_send: SendStream,
    mut b_recv: RecvStream,
    b_conn: Connection,
) {
    // Ogni senso, finito il flusso, chiude in modo ordinato il lato opposto così
    // gli ultimi messaggi (per esempio «chiave rimossa») arrivano sempre.
    let ab = async {
        let _ = copy_limited(&mut a_recv, &mut b_send, BANDWIDTH.load(Ordering::Relaxed)).await;
        let _ = b_send.shutdown().await;
    };
    let ba = async {
        let _ = copy_limited(&mut b_recv, &mut a_send, BANDWIDTH.load(Ordering::Relaxed)).await;
        let _ = a_send.shutdown().await;
    };
    let a_d = a_conn.clone();
    let b_d = b_conn.clone();
    let a_d2 = a_conn.clone();
    let b_d2 = b_conn.clone();
    let ad = async move {
        while let Ok(d) = a_d.read_datagram().await {
            let _ = b_d.send_datagram(d);
        }
    };
    let bd = async move {
        while let Ok(d) = b_d2.read_datagram().await {
            let _ = a_d2.send_datagram(d);
        }
    };
    let a_closed = a_conn.clone();
    let b_closed = b_conn.clone();
    tokio::select! {
        _ = async { tokio::join!(ab, ba) } => {}
        _ = ad => {}
        _ = bd => {}
        _ = a_closed.closed() => {}
        _ = b_closed.closed() => {}
    }
    // Breve attesa perché i dati già inviati vengano confermati, poi chiusura.
    tokio::time::sleep(Duration::from_millis(200)).await;
    a_conn.close(0u32.into(), b"fine");
    b_conn.close(0u32.into(), b"fine");
}

type HalfRead = Pin<Box<dyn AsyncRead + Send>>;
type HalfWrite = Pin<Box<dyn AsyncWrite + Send>>;

fn split_pipe(pipe: Pipe) -> (HalfRead, HalfWrite, Option<Connection>, Option<Slot>) {
    match pipe {
        Pipe::Quic { send, recv, conn } => (Box::pin(recv), Box::pin(send), Some(conn), None),
        Pipe::Tcp { stream, slot } => {
            let (r, w) = tokio::io::split(*stream);
            (Box::pin(r), Box::pin(w), None, Some(slot))
        }
    }
}

async fn bridge_mixed(a: Pipe, b: Pipe) {
    let (mut a_recv, mut a_send, a_conn, _a_slot) = split_pipe(a);
    let (mut b_recv, mut b_send, b_conn, _b_slot) = split_pipe(b);
    let ab = async {
        let _ = copy_limited(&mut a_recv, &mut b_send, BANDWIDTH.load(Ordering::Relaxed)).await;
        let _ = b_send.shutdown().await;
    };
    let ba = async {
        let _ = copy_limited(&mut b_recv, &mut a_send, BANDWIDTH.load(Ordering::Relaxed)).await;
        let _ = a_send.shutdown().await;
    };
    tokio::join!(ab, ba);
    tokio::time::sleep(Duration::from_millis(200)).await;
    if let Some(c) = a_conn {
        c.close(0u32.into(), b"fine");
    }
    if let Some(c) = b_conn {
        c.close(0u32.into(), b"fine");
    }
}

/// Client del relay (cliente o tecnico).
#[derive(Clone)]
pub struct RelayClient {
    endpoint: Endpoint,
    server: String,
    tls_name: String,
    cert: Vec<u8>,
    proxy: Option<String>,
    path: Arc<AtomicU8>,
    /// Quando QUIC non ha risposto l'ultima volta.
    quic_failed: Arc<std::sync::Mutex<Option<std::time::Instant>>>,
    tcp_only: bool,
}

impl RelayClient {
    /// Prepara il client fissando il certificato del relay.
    pub fn new(relay: SocketAddr, relay_cert_der: &[u8]) -> Result<Self, TransportError> {
        Self::connect_to(&relay.to_string(), relay_cert_der, None)
    }

    /// Come [`Self::new`], con nome host (o IP) e proxy HTTP CONNECT facoltativo.
    pub fn connect_to(
        server: &str,
        relay_cert_der: &[u8],
        proxy: Option<&str>,
    ) -> Result<Self, TransportError> {
        let tls = pinned_client_config(CertificateDer::from(relay_cert_der.to_vec()), ALPN)?;
        let mut cfg =
            quinn::ClientConfig::new(Arc::new(QuicClientConfig::try_from(tls).map_err(quic_err)?));
        cfg.transport_config(transport_config()?);
        let bind = match tcp::resolve_sync_family(server) {
            Ok(true) => SocketAddr::from(([0, 0, 0, 0], 0)),
            _ => SocketAddr::from(([0u16; 8], 0)),
        };
        let mut endpoint = Endpoint::client(bind)?;
        endpoint.set_default_client_config(cfg);
        let tls_name = tls_server_name(server, RELAY_NAME)?;
        Ok(RelayClient {
            endpoint,
            server: server.to_owned(),
            tls_name,
            cert: relay_cert_der.to_vec(),
            proxy: proxy.map(str::to_owned),
            path: Arc::new(AtomicU8::new(if proxy.is_some() {
                PATH_TCP
            } else {
                PATH_AUTO
            })),
            quic_failed: Arc::default(),
            tcp_only: proxy.is_some(),
        })
    }

    /// Forza il ripiego TCP (prove: UDP considerato bloccato).
    pub fn force_tcp(mut self) -> Self {
        self.tcp_only = true;
        self.path.store(PATH_TCP, Ordering::Relaxed);
        self
    }

    async fn quic_connect(
        &self,
        kind: u8,
    ) -> Result<(Connection, SendStream, RecvStream), TransportError> {
        let addr = tcp::resolve(&self.server).await?;
        let conn = self
            .endpoint
            .connect(addr, &self.tls_name)
            .map_err(quic_err)?
            .await
            .map_err(quic_err)?;
        let (mut send, recv) = conn.open_bi().await.map_err(quic_err)?;
        let mut head = Vec::with_capacity(6);
        head.extend_from_slice(MAGIC);
        head.push(PROTO);
        head.push(kind);
        send.write_all(&head).await.map_err(quic_err)?;
        Ok((conn, send, recv))
    }

    async fn tcp_connect(
        &self,
        kind: u8,
    ) -> Result<tokio_rustls::client::TlsStream<TcpStream>, TransportError> {
        let tls = pinned_client_config(CertificateDer::from(self.cert.clone()), ALPN)?;
        let mut stream = connect_tls(
            &self.server,
            self.proxy.as_deref(),
            &self.tls_name,
            Arc::new(tls),
        )
        .await?;
        let mut head = Vec::with_capacity(6);
        head.extend_from_slice(MAGIC);
        head.push(PROTO);
        head.push(kind);
        stream.write_all(&head).await?;
        Ok(stream)
    }

    async fn prefer_tcp(&self) -> bool {
        let recent = self
            .quic_failed
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_some_and(|t| t.elapsed() < QUIC_RETRY);
        self.tcp_only || (self.path.load(Ordering::Relaxed) == PATH_TCP && recent)
    }

    fn quic_down(&self) {
        *self.quic_failed.lock().unwrap_or_else(|e| e.into_inner()) =
            Some(std::time::Instant::now());
        self.path.store(PATH_TCP, Ordering::Relaxed);
    }

    /// Entra nella sessione autorizzata. `role`: 1 macchina, 2 tecnico.
    pub async fn open(
        &self,
        session_id: [u8; 16],
        role: u8,
        token: [u8; 16],
    ) -> Result<RelayStream, TransportError> {
        let mut join = Vec::with_capacity(JOIN_LEN);
        join.extend_from_slice(&session_id);
        join.push(role);
        join.extend_from_slice(&token);
        if !self.prefer_tcp().await {
            match tokio::time::timeout(tcp::QUIC_WAIT, self.quic_connect(KIND_JOIN)).await {
                Ok(Ok((conn, mut send, mut recv))) => {
                    send.write_all(&join).await.map_err(quic_err)?;
                    let mut status = [0u8; 1];
                    tokio::time::timeout(CALL_TIMEOUT, recv.read_exact(&mut status))
                        .await
                        .map_err(|_| quic_err("no answer from the broker"))?
                        .map_err(quic_err)?;
                    if status[0] != JOIN_OK {
                        let reason = recv.read_to_end(1024).await.unwrap_or_default();
                        return Err(TransportError::PeerRejected(format!(
                            "the broker does not authorize join: {}",
                            String::from_utf8_lossy(&reason)
                        )));
                    }
                    self.path.store(PATH_QUIC, Ordering::Relaxed);
                    return Ok(RelayStream {
                        io: StreamIo::Quic(tokio::io::join(recv, send)),
                        hold: Hold::Quic {
                            conn,
                            endpoint: self.endpoint.clone(),
                        },
                    });
                }
                _ => self.quic_down(),
            }
        }
        let mut stream = self.tcp_connect(KIND_JOIN).await?;
        stream.write_all(&join).await?;
        stream.flush().await?;
        let mut status = [0u8; 1];
        tokio::time::timeout(CALL_TIMEOUT, stream.read_exact(&mut status))
            .await
            .map_err(|_| quic_err("no answer from the broker"))??;
        if status[0] != JOIN_OK {
            let mut reason = Vec::new();
            let _ = stream.read_to_end(&mut reason).await;
            return Err(TransportError::PeerRejected(format!(
                "the broker does not authorize join: {}",
                String::from_utf8_lossy(&reason)
            )));
        }
        self.path.store(PATH_TCP, Ordering::Relaxed);
        Ok(RelayStream {
            io: StreamIo::Tcp(Box::new(stream)),
            hold: Hold::Tcp,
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
        let (conn, send, recv) = self.quic_connect(crate::telefono::KIND_PHONE).await?;
        let mut saluto = [0u8; crate::telefono::PHONE_LEN];
        saluto[..16].copy_from_slice(&session_id);
        saluto[16..32].copy_from_slice(&token);
        saluto[32..].copy_from_slice(&invite_id);
        crate::telefono::apri(conn, send, recv, self.endpoint.clone(), saluto).await
    }

    /// Apre un canale per le richieste al centralino.
    pub async fn api(&self) -> Result<ApiClient, TransportError> {
        if !self.prefer_tcp().await {
            match tokio::time::timeout(tcp::QUIC_WAIT, self.quic_connect(KIND_API)).await {
                Ok(Ok((conn, send, recv))) => {
                    self.path.store(PATH_QUIC, Ordering::Relaxed);
                    return Ok(ApiClient {
                        io: ApiIo::Quic {
                            send,
                            recv,
                            _conn: conn,
                        },
                        broken: false,
                    });
                }
                _ => self.quic_down(),
            }
        }
        let stream = self.tcp_connect(KIND_API).await?;
        self.path.store(PATH_TCP, Ordering::Relaxed);
        Ok(ApiClient {
            io: ApiIo::Tcp(Box::new(stream)),
            broken: false,
        })
    }

    /// Attende che le connessioni si chiudano in modo ordinato (massimo 2 s).
    pub async fn shutdown(&self) {
        let _ = tokio::time::timeout(Duration::from_secs(2), self.endpoint.wait_idle()).await;
    }
}

enum ApiIo {
    Quic {
        send: SendStream,
        recv: RecvStream,
        _conn: Connection,
    },
    Tcp(Box<tokio_rustls::client::TlsStream<TcpStream>>),
}

/// Canale per le richieste al centralino.
pub struct ApiClient {
    io: ApiIo,
    /// Una richiesta interrotta lascia il flusso a metà: non si riusa.
    broken: bool,
}

impl ApiClient {
    /// Invia una richiesta (CBOR) e attende la risposta, al massimo 15 secondi.
    pub async fn call(&mut self, request: &[u8]) -> Result<Vec<u8>, TransportError> {
        if self.broken {
            return Err(TransportError::Protocol("broker channel closed".into()));
        }
        self.broken = true;
        let r = tokio::time::timeout(CALL_TIMEOUT, self.exchange(request))
            .await
            .map_err(|_| TransportError::Protocol("no answer from the broker".into()))?;
        self.broken = r.is_err();
        r
    }

    async fn exchange(&mut self, request: &[u8]) -> Result<Vec<u8>, TransportError> {
        let len = u32::try_from(request.len()).map_err(quic_err)?;
        match &mut self.io {
            ApiIo::Quic { send, recv, .. } => {
                send.write_all(&len.to_be_bytes()).await.map_err(quic_err)?;
                send.write_all(request).await.map_err(quic_err)?;
                let mut rlen = [0u8; 4];
                recv.read_exact(&mut rlen).await.map_err(quic_err)?;
                let rlen = u32::from_be_bytes(rlen) as usize;
                if rlen > MAX_API_MSG {
                    return Err(TransportError::Protocol("response too large".into()));
                }
                let mut resp = vec![0u8; rlen];
                recv.read_exact(&mut resp).await.map_err(quic_err)?;
                Ok(resp)
            }
            ApiIo::Tcp(stream) => {
                stream.write_all(&len.to_be_bytes()).await?;
                stream.write_all(request).await?;
                stream.flush().await?;
                let mut rlen = [0u8; 4];
                stream.read_exact(&mut rlen).await?;
                let rlen = u32::from_be_bytes(rlen) as usize;
                if rlen > MAX_API_MSG {
                    return Err(TransportError::Protocol("response too large".into()));
                }
                let mut resp = vec![0u8; rlen];
                stream.read_exact(&mut resp).await?;
                Ok(resp)
            }
        }
    }
}

enum StreamIo {
    Quic(Join<RecvStream, SendStream>),
    Tcp(Box<tokio_rustls::client::TlsStream<TcpStream>>),
}

enum Hold {
    Quic {
        conn: Connection,
        endpoint: Endpoint,
    },
    Tcp,
}

/// Flusso bidirezionale attraverso il relay.
pub struct RelayStream {
    io: StreamIo,
    hold: Hold,
}

impl RelayStream {
    /// Connessione QUIC verso il relay (datagrammi dello schermo).
    /// Assente sul ripiego TCP: lo schermo passa sul flusso ordinato.
    pub fn connection(&self) -> Option<Connection> {
        match &self.hold {
            Hold::Quic { conn, .. } => Some(conn.clone()),
            Hold::Tcp => None,
        }
    }
}

impl Drop for RelayStream {
    fn drop(&mut self) {
        // Chiudere subito la connessione QUIC farebbe perdere gli ultimi dati non
        // ancora confermati (per esempio il messaggio di chiusura). Si tiene viva
        // la connessione finché il relay la chiude, al massimo 2 secondi.
        if let Hold::Quic { conn, endpoint } = &self.hold
            && let Ok(rt) = tokio::runtime::Handle::try_current()
        {
            let conn = conn.clone();
            let endpoint = endpoint.clone();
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
        match &mut self.get_mut().io {
            StreamIo::Quic(io) => Pin::new(io).poll_read(cx, buf),
            StreamIo::Tcp(io) => Pin::new(io).poll_read(cx, buf),
        }
    }
}

impl AsyncWrite for RelayStream {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        match &mut self.get_mut().io {
            StreamIo::Quic(io) => Pin::new(io).poll_write(cx, buf),
            StreamIo::Tcp(io) => Pin::new(io).poll_write(cx, buf),
        }
    }
    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        match &mut self.get_mut().io {
            StreamIo::Quic(io) => Pin::new(io).poll_flush(cx),
            StreamIo::Tcp(io) => Pin::new(io).poll_flush(cx),
        }
    }
    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        match &mut self.get_mut().io {
            StreamIo::Quic(io) => Pin::new(io).poll_shutdown(cx),
            StreamIo::Tcp(io) => Pin::new(io).poll_shutdown(cx),
        }
    }
}
