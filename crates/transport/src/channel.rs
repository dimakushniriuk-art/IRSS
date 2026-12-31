//! Canale cifrato da capo a capo, legato alle chiavi hardware.

use crate::TransportError;
use crate::tls::{ephemeral_cert, inner_client_config, server_config};
use crate::wire::{self, Wire};
use rustls::pki_types::ServerName;
use std::sync::Arc;
use std::time::Duration;
use ters_industry_core_crypto::{Domain, Signer};
use ters_industry_proto::{CertBody, CertKind, Certificate, RevocationList, TrustAnchor};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::mpsc;

const INNER_ALPN: &[u8] = b"ters-industry-e2e/2";
const EXPORTER_LABEL: &[u8] = b"EXPORTER-TERS-INDUSTRY-channel-binding";
const DATAGRAM_LABEL: &[u8] = crate::dgram::DATAGRAM_LABEL;
/// Battito inviato ogni secondo.
pub const HEARTBEAT: Duration = Duration::from_secs(1);
/// Senza notizie per 3 secondi la sessione si chiude.
pub const PEER_TIMEOUT: Duration = Duration::from_secs(3);
/// Controllo della chiave del cliente ogni 500 ms.
pub const PRESENCE_INTERVAL: Duration = Duration::from_millis(500);
/// Tra due richieste di fotogramma intero: una raffica di pezzi persi
/// non deve far ripartire il video a ogni datagramma.
const NEED_FULL_GAP: Duration = Duration::from_millis(250);

/// Immagini perse di fila, senza una completa in mezzo, prima di passare al
/// flusso: il tratto dal relay al tecnico può essere più stretto del nostro e il
/// relay non può spezzare un datagramma cifrato. Datagrammi sempre piccoli
/// costerebbero di più: con l'1% di perdite la risposta al mouse raddoppia.
const MAX_MISSES: u8 = 4;
/// Un messaggio di schermo che manca da tanto non è un riordino: è perso.
const SCREEN_GAP: Duration = Duration::from_millis(300);
/// Schermo fermo da tanto: chi invia annuncia l'ultimo messaggio.
const ANNOUNCE_IDLE: Duration = Duration::from_millis(200);
/// In movimento, l'annuncio parte comunque ogni secondo.
const ANNOUNCE_EVERY: Duration = Duration::from_secs(1);
/// Controllo interno: ultimo messaggio di schermo partito su datagrammi. Viaggia
/// sul flusso ordinato, quindi arriva anche se i datagrammi si perdono tutti.
const CTRL_LAST_SEQ: &[u8] = b"dgram-seq ";
/// Controllo interno: qui i datagrammi non arrivano, lo schermo va sul flusso.
const CTRL_USE_STREAM: &[u8] = b"screen-stream";
/// Controllo interno: byte di schermo arrivati su datagrammi, in decimale.
/// Senza questa conferma la banda del video resta a quella di partenza.
const CTRL_DGRAM_RX: &[u8] = b"dgram-rx ";
/// Controllo interno: pezzi di schermo persi, da rimandare.
const CTRL_REPEAT: &[u8] = b"dgram-ripeti ";
/// Senza pezzi nuovi da tanto, manca anche la coda dell'ultima immagine.
const DGRAM_IDLE: Duration = Duration::from_millis(80);
/// Oltre questo tempo una scrittura ferma vuol dire che l'altro capo non legge.
const WRITE_TIMEOUT: Duration = Duration::from_secs(5);
/// Handshake e prove di identità, dopo l'attesa dell'altro capo nel relay.
const ESTABLISH_TIMEOUT: Duration = Duration::from_secs(15);

/// Scrive senza poter bloccare la sessione per sempre: finché si scrive non si
/// guardano né la chiave né «Termina».
async fn put<W: AsyncWrite + Unpin>(w: &mut W, msg: &Wire) -> Result<(), TransportError> {
    wire::write_stalling(w, msg, WRITE_TIMEOUT).await
}

fn need_full_due(last: &mut Option<tokio::time::Instant>) -> bool {
    let now = tokio::time::Instant::now();
    if last.is_some_and(|t| now.duration_since(t) < NEED_FULL_GAP) {
        return false;
    }
    *last = Some(now);
    true
}

/// Ruolo di questo capo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// Macchina del cliente (lato server TLS).
    Machine,
    /// PC del tecnico (lato client TLS).
    Technician,
}

impl Role {
    /// Codice nel saluto al relay e nella firma di legame.
    pub fn code(self) -> u8 {
        match self {
            Role::Machine => 1,
            Role::Technician => 2,
        }
    }
    fn peer_kind(self) -> CertKind {
        match self {
            Role::Machine => CertKind::Technician,
            Role::Technician => CertKind::Machine,
        }
    }
}

/// Chi sono e chi mi aspetto dall'altra parte.
pub struct PeerIdentity<'a> {
    /// Radice di fiducia.
    pub anchor: &'a TrustAnchor,
    /// Radice successiva, durante il passaggio. `None` se non c'è.
    pub next_anchor: Option<&'a TrustAnchor>,
    /// Elenco di revoca in vigore.
    pub crl: &'a RevocationList,
    /// Il mio certificato.
    pub my_cert: &'a Certificate,
    /// La mia chiave hardware.
    pub signer: &'a (dyn Signer + Sync),
    /// Nome atteso dall'altra parte: ID macchina oppure nome del tecnico
    /// (lo stabilisce la richiesta accettata).
    pub expect_subject: &'a str,
    /// Cliente atteso se l'altra parte presenta la chiave master.
    pub expect_org: Option<&'a str>,
}

/// Canale stabilito e verificato.
pub struct SecureChannel<S> {
    stream: tokio_rustls::TlsStream<S>,
    /// Certificato verificato dell'altro capo.
    pub peer: CertBody,
    datagram_key: [u8; 32],
    datagrams: Option<quinn::Connection>,
    dgram_dir: u8,
}

impl SecureChannel<crate::RelayStream> {
    /// Collega i datagrammi QUIC del relay (dopo [`establish`]).
    pub fn attach_relay(&mut self, conn: quinn::Connection) {
        self.datagrams = Some(conn);
    }
}

/// Come [`establish`], poi abilita i datagrammi del relay.
pub async fn establish_on_relay(
    io: crate::RelayStream,
    role: Role,
    session_id: [u8; 16],
    me: &PeerIdentity<'_>,
    now: u64,
) -> Result<SecureChannel<crate::RelayStream>, TransportError> {
    let conn = io.connection();
    let mut ch = establish(io, role, session_id, me, now).await?;
    if let Some(conn) = conn {
        ch.attach_relay(conn);
    }
    Ok(ch)
}

fn binding_message(exporter: &[u8], session_id: &[u8; 16], role: u8) -> Vec<u8> {
    let mut m = Vec::with_capacity(exporter.len() + 17);
    m.extend_from_slice(exporter);
    m.extend_from_slice(session_id);
    m.push(role);
    m
}

/// Stabilisce TLS 1.3 sul flusso e scambia le prove di identità. Aspetta
/// l'altro capo quanto il relay, poi rinuncia.
pub async fn establish<S>(
    io: S,
    role: Role,
    session_id: [u8; 16],
    me: &PeerIdentity<'_>,
    now: u64,
) -> Result<SecureChannel<S>, TransportError>
where
    S: AsyncRead + AsyncWrite + Unpin + Send,
{
    let limit = crate::relay::PAIR_TIMEOUT + ESTABLISH_TIMEOUT;
    tokio::time::timeout(limit, handshake(io, role, session_id, me, now))
        .await
        .map_err(|_| TransportError::PeerRejected("no answer from the other side".into()))?
}

async fn handshake<S>(
    io: S,
    role: Role,
    session_id: [u8; 16],
    me: &PeerIdentity<'_>,
    now: u64,
) -> Result<SecureChannel<S>, TransportError>
where
    S: AsyncRead + AsyncWrite + Unpin + Send,
{
    let tls_err = |e: std::io::Error| TransportError::Tls(e.to_string());
    let (mut stream, exporter, datagram_key): (tokio_rustls::TlsStream<S>, [u8; 32], [u8; 32]) =
        match role {
            Role::Machine => {
                let (cert, key) = ephemeral_cert("ters-industry-machine")?;
                let acceptor = tokio_rustls::TlsAcceptor::from(Arc::new(server_config(
                    cert, key, INNER_ALPN,
                )?));
                let s = acceptor.accept(io).await.map_err(tls_err)?;
                let exp = s
                    .get_ref()
                    .1
                    .export_keying_material([0u8; 32], EXPORTER_LABEL, Some(&session_id))
                    .map_err(|e| TransportError::Tls(e.to_string()))?;
                let dgram = s
                    .get_ref()
                    .1
                    .export_keying_material([0u8; 32], DATAGRAM_LABEL, Some(&session_id))
                    .map_err(|e| TransportError::Tls(e.to_string()))?;
                (s.into(), exp, dgram)
            }
            Role::Technician => {
                let connector =
                    tokio_rustls::TlsConnector::from(Arc::new(inner_client_config(INNER_ALPN)?));
                let name = ServerName::try_from("ters-industry-machine")
                    .map_err(|e| TransportError::Tls(e.to_string()))?;
                let s = connector.connect(name, io).await.map_err(tls_err)?;
                let exp = s
                    .get_ref()
                    .1
                    .export_keying_material([0u8; 32], EXPORTER_LABEL, Some(&session_id))
                    .map_err(|e| TransportError::Tls(e.to_string()))?;
                let dgram = s
                    .get_ref()
                    .1
                    .export_keying_material([0u8; 32], DATAGRAM_LABEL, Some(&session_id))
                    .map_err(|e| TransportError::Tls(e.to_string()))?;
                (s.into(), exp, dgram)
            }
        };

    let my_sig = me.signer.sign(
        Domain::ChannelBinding,
        &binding_message(&exporter, &session_id, role.code()),
    )?;
    let my_cert = me
        .my_cert
        .to_bytes()
        .map_err(|e| TransportError::Protocol(e.to_string()))?;
    wire::write(
        &mut stream,
        &Wire::Bind {
            role: role.code(),
            cert: my_cert,
            sig: my_sig,
        },
    )
    .await?;

    let reply = tokio::time::timeout(Duration::from_secs(10), wire::read(&mut stream))
        .await
        .map_err(|_| TransportError::PeerRejected("no identity proof".into()))??;
    let Wire::Bind {
        role: peer_role,
        cert,
        sig,
    } = reply
    else {
        return Err(TransportError::PeerRejected(
            "identity proof missing".into(),
        ));
    };
    let reject = |m: String| TransportError::PeerRejected(m);
    if peer_role == role.code() {
        return Err(reject("peer role not valid".into()));
    }
    let cert = Certificate::from_bytes(&cert).map_err(|e| reject(e.to_string()))?;
    let peeked = cert.peek().map_err(|e| reject(e.to_string()))?;
    let want = if role == Role::Technician && peeked.kind == CertKind::Master {
        CertKind::Master
    } else {
        role.peer_kind()
    };
    let peer = cert
        .verify_con_prossima(me.anchor, me.next_anchor, want, me.crl, now)
        .map_err(|e| reject(e.to_string()))?;
    if peer.kind == CertKind::Master {
        let Some(org) = me.expect_org else {
            return Err(reject(
                "master key needs the customer of this machine".into(),
            ));
        };
        if peer.organization != org {
            return Err(reject("master key of another customer".into()));
        }
    } else if peer.subject != me.expect_subject {
        return Err(reject(format!(
            "expected «{}», found «{}»",
            me.expect_subject, peer.subject
        )));
    }
    let key = Certificate::subject_key(&peer).map_err(|e| reject(e.to_string()))?;
    key.verify(
        Domain::ChannelBinding,
        &binding_message(&exporter, &session_id, peer_role),
        &sig,
    )
    .map_err(|_| reject("signature does not match this channel (possible intermediary)".into()))?;
    Ok(SecureChannel {
        stream,
        peer,
        datagram_key,
        datagrams: None,
        dgram_dir: role.code(),
    })
}

/// Comandi verso la sessione.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outgoing {
    /// Messaggio di chat.
    Chat(Vec<u8>),
    /// Messaggio di trasferimento file.
    File(Vec<u8>),
    /// Aggiornamento dello schermo (consentito solo alla macchina).
    Screen(Vec<u8>),
    /// Evento di mouse o tastiera (consentito solo al tecnico).
    Input(Vec<u8>),
    /// Controllo dello schermo (monitor, scelta, immagine intera).
    Ctrl(Vec<u8>),
    /// «Termina».
    End,
    /// Il centralino ha chiuso la sessione (revoca, durata, inattività).
    BrokerClosed(String),
}

/// Motivo di chiusura.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CloseReason {
    /// Questo capo ha premuto «Termina».
    LocalEnd,
    /// L'altro capo ha chiuso (motivo indicato da lui).
    PeerClosed(String),
    /// La chiave del cliente è stata tolta.
    KeyRemoved,
    /// Nessuna notizia dall'altro capo entro il limite.
    Timeout,
    /// Errore di rete o di protocollo.
    Error(String),
    /// Il centralino ha chiuso la sessione.
    BrokerClosed(String),
}

impl std::fmt::Display for CloseReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CloseReason::LocalEnd => write!(f, "session ended on this side"),
            CloseReason::PeerClosed(r) => write!(f, "closed by the other side: {r}"),
            CloseReason::KeyRemoved => write!(f, "customer key removed"),
            CloseReason::Timeout => write!(f, "no answer from the other side"),
            CloseReason::Error(e) => write!(f, "error: {e}"),
            CloseReason::BrokerClosed(r) => write!(f, "closed by the broker: {r}"),
        }
    }
}

/// Eventi verso l'interfaccia.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// Messaggio di chat ricevuto.
    Chat(Vec<u8>),
    /// Messaggio di trasferimento file ricevuto.
    File(Vec<u8>),
    /// Aggiornamento dello schermo ricevuto (solo sul lato tecnico).
    Screen(Vec<u8>),
    /// Evento di mouse o tastiera ricevuto (solo sul lato macchina).
    Input(Vec<u8>),
    /// Controllo dello schermo ricevuto.
    Ctrl(Vec<u8>),
}

/// Messaggio di schermo massimo ricomposto (byte).
const MAX_SCREEN_MESSAGE: usize = 4 << 20;
/// Messaggio di file massimo ricomposto (byte).
const MAX_FILE_MESSAGE: usize = 2 << 20;
const KIND_SCREEN: u8 = 1;
const KIND_FILE: u8 = 2;

/// Pezzi in attesa di partire, per tipo.
#[derive(Default)]
struct BulkQueue {
    q: std::collections::VecDeque<(bool, Vec<u8>)>,
    bytes: usize,
    /// Il primo messaggio in coda è già partito in parte.
    started: bool,
}

/// Schermo in coda al massimo (byte): oltre, chi riceve è troppo lento e le
/// immagini vecchie non servono più.
const MAX_SCREEN_QUEUE: usize = 8 << 20;

/// Un compito che finisce con la sessione, anche se questa viene interrotta.
struct AbortOnDrop(tokio::task::JoinHandle<()>);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

impl BulkQueue {
    fn push(&mut self, msg: Vec<u8>) {
        let n = msg.len().div_ceil(crate::flow::FRAGMENT).max(1);
        for (i, part) in msg.chunks(crate::flow::FRAGMENT).enumerate() {
            self.bytes += part.len();
            self.q.push_back((i + 1 == n, part.to_vec()));
        }
        if msg.is_empty() {
            self.q.push_back((true, Vec::new()));
        }
    }
    fn pop(&mut self) -> Option<(bool, Vec<u8>)> {
        let p = self.q.pop_front()?;
        self.bytes -= p.1.len();
        self.started = !p.0;
        Some(p)
    }

    /// Butta i messaggi non ancora iniziati; quello a metà si finisce.
    fn drop_waiting(&mut self) {
        let keep = if self.started {
            self.q.iter().position(|p| p.0).map_or(0, |i| i + 1)
        } else {
            0
        };
        for (_, part) in self.q.drain(keep..) {
            self.bytes -= part.len();
        }
    }
}

/// Ricompone i pezzi in arrivo.
struct Reassembly {
    buf: Vec<u8>,
    max: usize,
}

impl Reassembly {
    fn new(max: usize) -> Self {
        Reassembly {
            buf: Vec::new(),
            max,
        }
    }
    fn add(&mut self, data: &[u8], last: bool) -> Result<Option<Vec<u8>>, String> {
        if self.buf.len() + data.len() > self.max {
            return Err("reassembled message too large".into());
        }
        self.buf.extend_from_slice(data);
        Ok(last.then(|| std::mem::take(&mut self.buf)))
    }
}

/// Aspetta `again` (la riconnessione) svuotando intanto la coda in uscita.
///
/// Mouse, tastiera, schermo e file si buttano: un clic dato a rete caduta
/// arriverebbe secondi dopo, su una macchina che nel frattempo è cambiata.
/// Chat e controllo si restituiscono, da rimandare. «Termina» e la chiusura del
/// centralino valgono subito.
pub async fn while_disconnected<T>(
    outgoing: &mut mpsc::Receiver<Outgoing>,
    flow: &crate::Flow,
    again: impl Future<Output = T>,
) -> Result<(T, Vec<Outgoing>), CloseReason> {
    fn sort(m: Outgoing, held: &mut Vec<Outgoing>) -> Option<CloseReason> {
        match m {
            Outgoing::Input(_) | Outgoing::Screen(_) | Outgoing::File(_) => None,
            Outgoing::End => Some(CloseReason::LocalEnd),
            Outgoing::BrokerClosed(r) => Some(CloseReason::BrokerClosed(r)),
            m => {
                held.push(m);
                None
            }
        }
    }
    let mut held = Vec::new();
    let mut open = true;
    flow.resume();
    tokio::pin!(again);
    let done = loop {
        tokio::select! {
            r = &mut again => break r,
            m = outgoing.recv(), if open => match m {
                Some(m) => {
                    // Libera chi cattura lo schermo per gli altri tecnici.
                    if matches!(m, Outgoing::Screen(_)) {
                        flow.resume();
                    }
                    if let Some(why) = sort(m, &mut held) {
                        return Err(why);
                    }
                }
                None => open = false,
            },
        }
    };
    while let Ok(m) = outgoing.try_recv() {
        if let Some(why) = sort(m, &mut held) {
            return Err(why);
        }
    }
    Ok((done, held))
}

/// Fa girare la sessione finché uno dei due capi chiude.
///
/// `presence` (solo lato macchina) viene chiamato ogni 500 ms: se risponde
/// `false` la sessione si chiude subito e l'altro capo viene avvisato.
///
/// Mouse, tastiera, chat e battito partono subito. Schermo e file viaggiano a
/// pezzi da 16 KiB confermati dall'altro capo, solo quando la rete ha spazio
/// (vedi [`crate::flow`]): così non si accumula ritardo e i comandi del tecnico
/// non restano dietro a un'immagine o a un file.
pub async fn run_session<S>(
    channel: SecureChannel<S>,
    mut presence: Option<Box<dyn FnMut() -> bool + Send>>,
    outgoing: &mut mpsc::Receiver<Outgoing>,
    events: mpsc::Sender<Event>,
    flow: crate::Flow,
) -> CloseReason
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    // Direzioni consentite: lo schermo va solo dalla macchina al tecnico,
    // mouse e tastiera solo dal tecnico alla macchina.
    let i_am_machine = channel.peer.kind == CertKind::Technician;
    let dgram_key = channel.datagram_key;
    let dgram_dir = channel.dgram_dir;
    let peer_dir = if dgram_dir == 1 { 2 } else { 1 };
    let datagrams = channel.datagrams.clone();
    let mut use_dgram = datagrams
        .as_ref()
        .and_then(|c| c.max_datagram_size())
        .is_some();
    flow.start_channel(use_dgram);
    // Chi invia: ultimo messaggio partito e ultimo annunciato.
    let mut sent_at = tokio::time::Instant::now();
    let mut announced_at = tokio::time::Instant::now();
    let mut announced_seq = 0u32;
    // Chi riceve: ultimo messaggio annunciato e da quando manca qualcosa.
    let mut peer_seq: Option<u32> = None;
    let mut gap: Option<tokio::time::Instant> = None;
    let mut any_datagram = false;
    let mut misses = 0u8;
    let mut dgram_seq = 0u32;
    let mut dgram_ctr = 0u64;
    let mut assemble = crate::dgram::ScreenAssemble::default();
    let mut storia = crate::dgram::Storia::default();
    let mut last_dgram = tokio::time::Instant::now();
    let mut last_need_full: Option<tokio::time::Instant> = None;
    let (mut rd, mut wr) = tokio::io::split(channel.stream);
    let (in_tx, mut in_rx) = mpsc::channel::<Result<Wire, String>>(64);
    let reader = AbortOnDrop(tokio::spawn(async move {
        loop {
            let r = wire::read(&mut rd).await.map_err(|e| e.to_string());
            let stop = r.is_err();
            if in_tx.send(r).await.is_err() || stop {
                break;
            }
        }
    }));
    let mut heartbeat = tokio::time::interval(HEARTBEAT);
    let mut check = tokio::time::interval(PRESENCE_INTERVAL);
    // Dopo una conferma si riprova a inviare; il timer copre i casi limite.
    let mut pump_tick = tokio::time::interval(Duration::from_millis(20));
    let mut last_rx = tokio::time::Instant::now();
    let mut screen_q = BulkQueue::default();
    let mut file_q = BulkQueue::default();
    let mut screen_in = Reassembly::new(MAX_SCREEN_MESSAGE);
    let mut file_in = Reassembly::new(MAX_FILE_MESSAGE);
    let mut received: u64 = 0;
    let mut outgoing_open = true;

    let reason = loop {
        tokio::select! {
            msg = in_rx.recv() => {
                last_rx = tokio::time::Instant::now();
                match msg {
                    Some(Ok(Wire::Heartbeat)) => {}
                    Some(Ok(Wire::Ack(n))) => flow.on_ack(n),
                    Some(Ok(Wire::Chat(b))) => {
                        let _ = events.send(Event::Chat(b)).await;
                    }
                    Some(Ok(Wire::Bulk { kind, last, data })) => {
                        let (re, screen) = match kind {
                            KIND_SCREEN if !i_am_machine => (&mut screen_in, true),
                            KIND_FILE => (&mut file_in, false),
                            _ => {
                                let _ = put(&mut wr, &Wire::Close("message not allowed".into())).await;
                                break CloseReason::Error("message not allowed from the other side".into());
                            }
                        };
                        let done = match re.add(&data, last) {
                            Ok(d) => d,
                            Err(e) => {
                                let _ = put(&mut wr, &Wire::Close(e.clone())).await;
                                break CloseReason::Error(e);
                            }
                        };
                        received += 1;
                        if let Err(e) = put(&mut wr, &Wire::Ack(received)).await {
                            break CloseReason::Error(e.to_string());
                        }
                        if let Some(m) = done {
                            if screen {
                                if events.try_send(Event::Screen(m)).is_err()
                                    && need_full_due(&mut last_need_full)
                                {
                                    let need = b"need-full".to_vec();
                                    let _ = events.try_send(Event::Ctrl(need.clone()));
                                    if put(&mut wr, &Wire::Ctrl(need)).await.is_err() {
                                        break CloseReason::Error("channel closed".into());
                                    }
                                }
                            } else {
                                let _ = events.send(Event::File(m)).await;
                            }
                        }
                    }
                    Some(Ok(Wire::Input(b))) if i_am_machine => {
                        let _ = events.send(Event::Input(b)).await;
                    }
                    Some(Ok(Wire::Input(_))) => {
                        let _ = put(&mut wr, &Wire::Close("message not allowed".into())).await;
                        break CloseReason::Error("message not allowed from the other side".into());
                    }
                    Some(Ok(Wire::Ctrl(b))) if b.starts_with(CTRL_LAST_SEQ) => {
                        if !i_am_machine {
                            peer_seq = b[CTRL_LAST_SEQ.len()..]
                                .try_into()
                                .ok()
                                .map(u32::from_be_bytes);
                        }
                    }
                    Some(Ok(Wire::Ctrl(b))) if b.starts_with(CTRL_REPEAT) => {
                        if i_am_machine
                            && use_dgram
                            && let Some(conn) = datagrams.as_ref()
                            && let Some(r) = crate::dgram::leggi_richieste(&b[CTRL_REPEAT.len()..])
                        {
                            for p in storia.rimanda(&r) {
                                let _ = conn.send_datagram(p.into());
                            }
                        }
                    }
                    Some(Ok(Wire::Ctrl(b))) if b == CTRL_USE_STREAM => {
                        if i_am_machine && use_dgram {
                            use_dgram = false;
                            flow.set_unpaced_screen(false);
                            let _ = events.send(Event::Ctrl(b"need-full".to_vec())).await;
                        }
                    }
                    Some(Ok(Wire::Ctrl(b))) if b.starts_with(CTRL_DGRAM_RX) => {
                        if i_am_machine
                            && let Ok(n) = std::str::from_utf8(&b[CTRL_DGRAM_RX.len()..])
                                .unwrap_or("")
                                .parse::<usize>()
                        {
                            flow.on_datagram_rx(n);
                        }
                    }
                    Some(Ok(Wire::Ctrl(b))) => {
                        let _ = events.send(Event::Ctrl(b)).await;
                    }
                    Some(Ok(Wire::Close(r))) => break CloseReason::PeerClosed(r),
                    Some(Ok(Wire::Bind { .. })) => break CloseReason::Error("unexpected message".into()),
                    Some(Err(e)) => break CloseReason::Error(e),
                    None => break CloseReason::Error("channel closed".into()),
                }
            },
            cmd = outgoing.recv(), if outgoing_open => match cmd {
                Some(Outgoing::Chat(b)) => {
                    if let Err(e) = put(&mut wr, &Wire::Chat(b)).await {
                        break CloseReason::Error(e.to_string());
                    }
                }
                Some(Outgoing::File(b)) => file_q.push(b),
                Some(Outgoing::Screen(b)) if i_am_machine => {
                    let room = datagrams
                        .as_ref()
                        .filter(|_| use_dgram)
                        .and_then(|c| Some((c, c.max_datagram_size()?)));
                    if let Some((conn, max)) = room {
                        let seq = dgram_seq.wrapping_add(1);
                        let sealed = crate::dgram::seal_screen(
                            &dgram_key,
                            dgram_dir,
                            &mut dgram_ctr,
                            seq,
                            &b,
                            max,
                        );
                        let sent = sealed.is_ok_and(|parts| {
                            let ok = parts
                                .iter()
                                .all(|p| conn.send_datagram(p.clone().into()).is_ok());
                            storia.ricorda(seq, parts);
                            ok
                        });
                        if sent {
                            dgram_seq = seq;
                            sent_at = tokio::time::Instant::now();
                            flow.on_datagram_sent(b.len());
                        } else {
                            // Da qui in poi tutto sul flusso: mischiare le due
                            // strade farebbe arrivare i ritagli fuori ordine.
                            use_dgram = false;
                            flow.set_unpaced_screen(false);
                            let _ = events.send(Event::Ctrl(b"need-full".to_vec())).await;
                        }
                    } else if screen_q.bytes > MAX_SCREEN_QUEUE {
                        screen_q.drop_waiting();
                        let _ = events.send(Event::Ctrl(b"need-full".to_vec())).await;
                    } else {
                        screen_q.push(b);
                    }
                }
                Some(Outgoing::Input(b)) if !i_am_machine => {
                    if let Err(e) = put(&mut wr, &Wire::Input(b)).await {
                        break CloseReason::Error(e.to_string());
                    }
                }
                Some(Outgoing::Ctrl(b)) => {
                    if let Err(e) = put(&mut wr, &Wire::Ctrl(b)).await {
                        break CloseReason::Error(e.to_string());
                    }
                }
                Some(Outgoing::Screen(_) | Outgoing::Input(_)) => {}
                Some(Outgoing::End) => {
                    let _ = put(&mut wr, &Wire::Close("terminata dall'utente".into())).await;
                    break CloseReason::LocalEnd;
                }
                Some(Outgoing::BrokerClosed(reason)) => {
                    let _ = put(&mut wr, &Wire::Close(reason.clone())).await;
                    break CloseReason::BrokerClosed(reason);
                }
                None => {
                    // Chi invia ha finito: si chiude dopo aver svuotato le code.
                    outgoing_open = false;
                    if screen_q.q.is_empty() && file_q.q.is_empty() {
                        let _ = put(&mut wr, &Wire::Close("terminata dall'utente".into())).await;
                        break CloseReason::LocalEnd;
                    }
                }
            },
            _ = pump_tick.tick() => {
                let now = tokio::time::Instant::now();
                if use_dgram
                    && dgram_seq != announced_seq
                    && (now.duration_since(sent_at) >= ANNOUNCE_IDLE
                        || now.duration_since(announced_at) >= ANNOUNCE_EVERY)
                {
                    let mut m = CTRL_LAST_SEQ.to_vec();
                    m.extend_from_slice(&dgram_seq.to_be_bytes());
                    announced_seq = dgram_seq;
                    announced_at = now;
                    if let Err(e) = put(&mut wr, &Wire::Ctrl(m)).await {
                        break CloseReason::Error(e.to_string());
                    }
                }
                if !i_am_machine && any_datagram {
                    let fermo = now.duration_since(last_dgram) >= DGRAM_IDLE;
                    let r = assemble.da_ripetere(peer_seq, fermo, now);
                    if !r.is_empty() {
                        let mut m = CTRL_REPEAT.to_vec();
                        m.extend(crate::dgram::scrivi_richieste(&r));
                        if let Err(e) = put(&mut wr, &Wire::Ctrl(m)).await {
                            break CloseReason::Error(e.to_string());
                        }
                    }
                }
                // Un messaggio perso prima che lo schermo si fermi non ha un
                // seguito che lo riveli: senza questo controllo il tecnico
                // resterebbe a guardare uno stato vecchio della macchina.
                if assemble.behind(peer_seq) {
                    // Finché arrivano pezzi l'immagine è in viaggio, anche se
                    // su una linea lenta ci mette secondi.
                    let quiet = now.duration_since(*gap.get_or_insert(now));
                    let perso = assemble.perso(now) || (!any_datagram && quiet >= SCREEN_GAP);
                    if perso && need_full_due(&mut last_need_full) {
                        assemble.give_up(peer_seq);
                        gap = None;
                        misses = misses.saturating_add(1);
                        // Se non è mai arrivato nulla il percorso non porta
                        // datagrammi (l'altro capo è su QUIC, questo su TCP).
                        let limit = match (any_datagram, datagrams.is_some()) {
                            (true, _) => MAX_MISSES,
                            (false, true) => 2,
                            (false, false) => 1,
                        };
                        let ask = if misses < limit {
                            let _ = events.try_send(Event::Ctrl(b"need-full".to_vec()));
                            b"need-full".to_vec()
                        } else {
                            CTRL_USE_STREAM.to_vec()
                        };
                        if let Err(e) = put(&mut wr, &Wire::Ctrl(ask)).await {
                            break CloseReason::Error(e.to_string());
                        }
                    }
                } else {
                    gap = None;
                }
                if !outgoing_open && screen_q.q.is_empty() && file_q.q.is_empty() {
                    let _ = put(&mut wr, &Wire::Close("terminata dall'utente".into())).await;
                    break CloseReason::LocalEnd;
                }
            },
            _ = heartbeat.tick() => {
                // Dopo una scrittura lenta i suoi segni di vita sono in coda.
                if last_rx.elapsed() > PEER_TIMEOUT && in_rx.is_empty() {
                    break CloseReason::Timeout;
                }
                if let Err(e) = put(&mut wr, &Wire::Heartbeat).await {
                    break CloseReason::Error(e.to_string());
                }
            },
            _ = check.tick(), if presence.is_some() => {
                if let Some(p) = presence.as_mut()
                    && !p()
                {
                    let _ = put(&mut wr, &Wire::Close("customer key removed".into())).await;
                    break CloseReason::KeyRemoved;
                }
            },
            d = async {
                match &datagrams {
                    Some(c) => c.read_datagram().await.map_err(|e| e.to_string()),
                    None => std::future::pending().await,
                }
            }, if datagrams.is_some() && !i_am_machine => {
                match d {
                    Ok(raw) => {
                        if let Some((seq, frag, nfrag, part)) =
                            crate::dgram::open_datagram(&dgram_key, peer_dir, &raw)
                        {
                            // Solo un datagramma autentico vale come notizia
                            // dell'altro capo: il relay ne può inventare.
                            last_rx = tokio::time::Instant::now();
                            any_datagram = true;
                            last_dgram = last_rx;
                            gap = None;
                            match assemble.push(seq, frag, nfrag, part) {
                                Ok(msgs) => {
                                    if !msgs.is_empty() {
                                        misses = 0;
                                    }
                                    let mut closed = None;
                                    let mut rx_bytes = 0usize;
                                    for m in msgs {
                                        rx_bytes = rx_bytes.saturating_add(m.len());
                                        // Lo schermo non deve bloccare la sessione:
                                        // se la finestra è indietro, si chiede un
                                        // fotogramma intero invece di saltare un delta.
                                        if events.try_send(Event::Screen(m)).is_err()
                                            && need_full_due(&mut last_need_full)
                                        {
                                            let need = b"need-full".to_vec();
                                            let _ = events.try_send(Event::Ctrl(need.clone()));
                                            if put(&mut wr, &Wire::Ctrl(need)).await.is_err()
                                            {
                                                closed = Some(CloseReason::Error(
                                                    "channel closed".into(),
                                                ));
                                                break;
                                            }
                                        }
                                    }
                                    if let Some(reason) = closed {
                                        break reason;
                                    }
                                    if rx_bytes > 0 {
                                        let mut ack = CTRL_DGRAM_RX.to_vec();
                                        ack.extend_from_slice(rx_bytes.to_string().as_bytes());
                                        if let Err(e) = put(&mut wr, &Wire::Ctrl(ack)).await {
                                            break CloseReason::Error(e.to_string());
                                        }
                                    }
                                }
                                Err(()) => {
                                    if need_full_due(&mut last_need_full) {
                                        misses = misses.saturating_add(1);
                                        let need = b"need-full".to_vec();
                                        let _ = events.send(Event::Ctrl(need.clone())).await;
                                        let ask = if misses < MAX_MISSES {
                                            need
                                        } else {
                                            CTRL_USE_STREAM.to_vec()
                                        };
                                        let _ = put(&mut wr, &Wire::Ctrl(ask)).await;
                                    }
                                }
                            }
                        }
                    }
                    Err(e) => break CloseReason::Error(e),
                }
            },
        }
        // Invio dei pezzi finché la rete ha spazio: prima lo schermo, poi i file.
        let mut failed = None;
        while flow.can_send() {
            let (kind, part) = if let Some(p) = screen_q.pop() {
                (KIND_SCREEN, p)
            } else if let Some(p) = file_q.pop() {
                (KIND_FILE, p)
            } else {
                break;
            };
            let n = part.1.len() + 16;
            let msg = Wire::Bulk {
                kind,
                last: part.0,
                data: part.1,
            };
            if let Err(e) = put(&mut wr, &msg).await {
                failed = Some(e.to_string());
                break;
            }
            flow.on_send(n);
        }
        flow.set_queued(screen_q.bytes, file_q.bytes);
        if let Some(e) = failed {
            break CloseReason::Error(e);
        }
    };
    use tokio::io::AsyncWriteExt;
    let _ = tokio::time::timeout(HEARTBEAT, wr.shutdown()).await;
    drop(reader);
    reason
}
