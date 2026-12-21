//! Canale cifrato da capo a capo, legato alle chiavi hardware.

use crate::TransportError;
use crate::tls::{ephemeral_cert, inner_client_config, server_config};
use crate::wire::{self, Wire};
use irss_core_crypto::{Domain, Signer};
use irss_proto::{CertBody, CertKind, Certificate, RevocationList, TrustAnchor};
use rustls::pki_types::ServerName;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::mpsc;

const INNER_ALPN: &[u8] = b"irss-e2e/1";
const EXPORTER_LABEL: &[u8] = b"EXPORTER-IRSS-channel-binding";
/// Battito inviato ogni secondo.
pub const HEARTBEAT: Duration = Duration::from_secs(1);
/// Senza notizie per 3 secondi la sessione si chiude.
pub const PEER_TIMEOUT: Duration = Duration::from_secs(3);
/// Controllo della chiave del cliente ogni 500 ms.
pub const PRESENCE_INTERVAL: Duration = Duration::from_millis(500);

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
    /// Elenco di revoca in vigore.
    pub crl: &'a RevocationList,
    /// Il mio certificato.
    pub my_cert: &'a Certificate,
    /// La mia chiave hardware.
    pub signer: &'a (dyn Signer + Sync),
    /// Nome atteso dall'altra parte: ID macchina oppure nome del tecnico
    /// (lo stabilisce la richiesta accettata).
    pub expect_subject: &'a str,
}

/// Canale stabilito e verificato.
pub struct SecureChannel<S> {
    stream: tokio_rustls::TlsStream<S>,
    /// Certificato verificato dell'altro capo.
    pub peer: CertBody,
}

fn binding_message(exporter: &[u8], session_id: &[u8; 16], role: u8) -> Vec<u8> {
    let mut m = Vec::with_capacity(exporter.len() + 17);
    m.extend_from_slice(exporter);
    m.extend_from_slice(session_id);
    m.push(role);
    m
}

/// Stabilisce TLS 1.3 sul flusso e scambia le prove di identità.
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
    let tls_err = |e: std::io::Error| TransportError::Tls(e.to_string());
    let (mut stream, exporter): (tokio_rustls::TlsStream<S>, [u8; 32]) = match role {
        Role::Machine => {
            let (cert, key) = ephemeral_cert("irss-machine")?;
            let acceptor =
                tokio_rustls::TlsAcceptor::from(Arc::new(server_config(cert, key, INNER_ALPN)?));
            let s = acceptor.accept(io).await.map_err(tls_err)?;
            let exp = s
                .get_ref()
                .1
                .export_keying_material([0u8; 32], EXPORTER_LABEL, Some(&session_id))
                .map_err(|e| TransportError::Tls(e.to_string()))?;
            (s.into(), exp)
        }
        Role::Technician => {
            let connector =
                tokio_rustls::TlsConnector::from(Arc::new(inner_client_config(INNER_ALPN)?));
            let name = ServerName::try_from("irss-machine")
                .map_err(|e| TransportError::Tls(e.to_string()))?;
            let s = connector.connect(name, io).await.map_err(tls_err)?;
            let exp = s
                .get_ref()
                .1
                .export_keying_material([0u8; 32], EXPORTER_LABEL, Some(&session_id))
                .map_err(|e| TransportError::Tls(e.to_string()))?;
            (s.into(), exp)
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
        .map_err(|_| TransportError::PeerRejected("nessuna prova di identità".into()))??;
    let Wire::Bind {
        role: peer_role,
        cert,
        sig,
    } = reply
    else {
        return Err(TransportError::PeerRejected(
            "prova di identità mancante".into(),
        ));
    };
    let reject = |m: String| TransportError::PeerRejected(m);
    if peer_role == role.code() {
        return Err(reject("ruolo dell'altro capo non valido".into()));
    }
    let cert = Certificate::from_bytes(&cert).map_err(|e| reject(e.to_string()))?;
    let peer = cert
        .verify(me.anchor, role.peer_kind(), me.crl, now)
        .map_err(|e| reject(e.to_string()))?;
    if peer.subject != me.expect_subject {
        return Err(reject(format!(
            "atteso «{}», trovato «{}»",
            me.expect_subject, peer.subject
        )));
    }
    let key = Certificate::subject_key(&peer).map_err(|e| reject(e.to_string()))?;
    key.verify(
        Domain::ChannelBinding,
        &binding_message(&exporter, &session_id, peer_role),
        &sig,
    )
    .map_err(|_| {
        reject("la firma non corrisponde a questo canale (possibile intermediario)".into())
    })?;
    Ok(SecureChannel { stream, peer })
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
    /// «Termina».
    End,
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
}

impl std::fmt::Display for CloseReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CloseReason::LocalEnd => write!(f, "sessione terminata da questo lato"),
            CloseReason::PeerClosed(r) => write!(f, "chiusa dall'altro lato: {r}"),
            CloseReason::KeyRemoved => write!(f, "chiave del cliente rimossa"),
            CloseReason::Timeout => write!(f, "nessuna risposta dall'altro lato"),
            CloseReason::Error(e) => write!(f, "errore: {e}"),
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
}

/// Fa girare la sessione finché uno dei due capi chiude.
///
/// `presence` (solo lato macchina) viene chiamato ogni 500 ms: se risponde
/// `false` la sessione si chiude subito e l'altro capo viene avvisato.
pub async fn run_session<S>(
    channel: SecureChannel<S>,
    mut presence: Option<Box<dyn FnMut() -> bool + Send>>,
    mut outgoing: mpsc::Receiver<Outgoing>,
    events: mpsc::Sender<Event>,
) -> CloseReason
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    // Direzioni consentite: lo schermo va solo dalla macchina al tecnico,
    // mouse e tastiera solo dal tecnico alla macchina.
    let i_am_machine = channel.peer.kind == CertKind::Technician;
    let (mut rd, mut wr) = tokio::io::split(channel.stream);
    let (in_tx, mut in_rx) = mpsc::channel::<Result<Wire, String>>(64);
    let reader = tokio::spawn(async move {
        loop {
            let r = wire::read(&mut rd).await.map_err(|e| e.to_string());
            let stop = r.is_err();
            if in_tx.send(r).await.is_err() || stop {
                break;
            }
        }
    });
    let mut heartbeat = tokio::time::interval(HEARTBEAT);
    let mut check = tokio::time::interval(PRESENCE_INTERVAL);
    let mut last_rx = tokio::time::Instant::now();

    let reason = loop {
        tokio::select! {
            msg = in_rx.recv() => match msg {
                Some(Ok(Wire::Heartbeat)) => last_rx = tokio::time::Instant::now(),
                Some(Ok(Wire::Chat(b))) => {
                    last_rx = tokio::time::Instant::now();
                    let _ = events.send(Event::Chat(b)).await;
                }
                Some(Ok(Wire::File(b))) => {
                    last_rx = tokio::time::Instant::now();
                    let _ = events.send(Event::File(b)).await;
                }
                Some(Ok(Wire::Screen(b))) if !i_am_machine => {
                    last_rx = tokio::time::Instant::now();
                    let _ = events.send(Event::Screen(b)).await;
                }
                Some(Ok(Wire::Input(b))) if i_am_machine => {
                    last_rx = tokio::time::Instant::now();
                    let _ = events.send(Event::Input(b)).await;
                }
                Some(Ok(Wire::Screen(_) | Wire::Input(_))) => {
                    let _ = wire::write(&mut wr, &Wire::Close("messaggio non consentito".into())).await;
                    break CloseReason::Error("messaggio non consentito dall'altro capo".into());
                }
                Some(Ok(Wire::Close(r))) => break CloseReason::PeerClosed(r),
                Some(Ok(Wire::Bind { .. })) => break CloseReason::Error("messaggio inatteso".into()),
                Some(Err(e)) => break CloseReason::Error(e),
                None => break CloseReason::Error("canale chiuso".into()),
            },
            cmd = outgoing.recv() => match cmd {
                Some(Outgoing::Chat(b)) => {
                    if let Err(e) = wire::write(&mut wr, &Wire::Chat(b)).await {
                        break CloseReason::Error(e.to_string());
                    }
                }
                Some(Outgoing::File(b)) => {
                    if let Err(e) = wire::write(&mut wr, &Wire::File(b)).await {
                        break CloseReason::Error(e.to_string());
                    }
                }
                Some(Outgoing::Screen(b)) if i_am_machine => {
                    if let Err(e) = wire::write(&mut wr, &Wire::Screen(b)).await {
                        break CloseReason::Error(e.to_string());
                    }
                }
                Some(Outgoing::Input(b)) if !i_am_machine => {
                    if let Err(e) = wire::write(&mut wr, &Wire::Input(b)).await {
                        break CloseReason::Error(e.to_string());
                    }
                }
                Some(Outgoing::Screen(_) | Outgoing::Input(_)) => {}
                Some(Outgoing::End) | None => {
                    let _ = wire::write(&mut wr, &Wire::Close("terminata dall'utente".into())).await;
                    break CloseReason::LocalEnd;
                }
            },
            _ = heartbeat.tick() => {
                if last_rx.elapsed() > PEER_TIMEOUT {
                    break CloseReason::Timeout;
                }
                if let Err(e) = wire::write(&mut wr, &Wire::Heartbeat).await {
                    break CloseReason::Error(e.to_string());
                }
            },
            _ = check.tick(), if presence.is_some() => {
                if let Some(p) = presence.as_mut()
                    && !p()
                {
                    let _ = wire::write(&mut wr, &Wire::Close("chiave del cliente rimossa".into())).await;
                    break CloseReason::KeyRemoved;
                }
            },
        }
    };
    use tokio::io::AsyncWriteExt;
    let _ = wr.shutdown().await;
    reader.abort();
    reason
}
