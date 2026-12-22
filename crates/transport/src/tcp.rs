//! Ripiego TLS su TCP: stesso protocollo del relay QUIC, un flusso per connessione.
//! Usato se UDP è bloccato o se c'è un proxy HTTP CONNECT in uscita.

use crate::TransportError;
use rustls::pki_types::ServerName;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpStream, lookup_host};
use tokio_rustls::{TlsAcceptor, TlsConnector};

/// Attesa massima per aprire QUIC prima di passare a TCP.
pub(crate) const QUIC_WAIT: Duration = Duration::from_secs(2);
/// Attesa massima per TCP, proxy e handshake.
pub(crate) const TCP_WAIT: Duration = Duration::from_secs(8);

fn tls_err(e: impl std::fmt::Display) -> TransportError {
    TransportError::Tls(e.to_string())
}

/// `true` se conviene aprire il socket QUIC in IPv4.
pub(crate) fn resolve_sync_family(server: &str) -> Result<bool, TransportError> {
    let host = host_of(server)?;
    if let Ok(ip) = host.parse::<std::net::IpAddr>() {
        return Ok(ip.is_ipv4());
    }
    Ok(true)
}

/// Parte host di `host:porta` (anche IPv6 tra parentesi).
pub fn host_of(server: &str) -> Result<&str, TransportError> {
    if let Some(rest) = server.strip_prefix('[') {
        let end = rest
            .find(']')
            .ok_or_else(|| TransportError::Protocol("indirizzo IPv6 non valido".into()))?;
        return Ok(&rest[..end]);
    }
    server
        .rsplit_once(':')
        .map(|(h, _)| h)
        .ok_or_else(|| TransportError::Protocol("serve host:porta".into()))
}

/// Nome TLS: IP → nome fisso del relay; altrimenti il nome host (dominio).
pub fn tls_server_name(server: &str, relay_name: &str) -> Result<String, TransportError> {
    let host = host_of(server)?;
    if host.parse::<std::net::IpAddr>().is_ok() {
        Ok(relay_name.to_owned())
    } else {
        Ok(host.to_owned())
    }
}

/// Risolve `host:porta` nel primo indirizzo.
pub(crate) async fn resolve(server: &str) -> Result<SocketAddr, TransportError> {
    let mut addrs = lookup_host(server).await?;
    addrs
        .next()
        .ok_or_else(|| TransportError::Protocol(format!("nessun indirizzo per {server}")))
}

async fn tcp_to(server: &str, proxy: Option<&str>) -> Result<TcpStream, TransportError> {
    let stream = if let Some(proxy) = proxy {
        let mut s = tokio::time::timeout(TCP_WAIT, TcpStream::connect(resolve(proxy).await?))
            .await
            .map_err(|_| TransportError::Protocol("proxy non raggiungibile".into()))??;
        http_connect(&mut s, server).await?;
        s
    } else {
        tokio::time::timeout(TCP_WAIT, TcpStream::connect(resolve(server).await?))
            .await
            .map_err(|_| TransportError::Protocol("centralino TCP non raggiungibile".into()))??
    };
    stream.set_nodelay(true)?;
    Ok(stream)
}

/// Tunnel HTTP CONNECT verso `host:porta`.
async fn http_connect(stream: &mut TcpStream, target: &str) -> Result<(), TransportError> {
    let req = format!("CONNECT {target} HTTP/1.1\r\nHost: {target}\r\n\r\n");
    stream.write_all(req.as_bytes()).await?;
    let mut buf = Vec::with_capacity(256);
    let mut b = [0u8; 1];
    loop {
        let n = tokio::time::timeout(TCP_WAIT, stream.read(&mut b))
            .await
            .map_err(|_| TransportError::Protocol("proxy: risposta assente".into()))??;
        if n == 0 {
            return Err(TransportError::Protocol("proxy: connessione chiusa".into()));
        }
        buf.push(b[0]);
        if buf.len() > 8192 {
            return Err(TransportError::Protocol(
                "proxy: risposta troppo lunga".into(),
            ));
        }
        if buf.windows(4).any(|w| w == b"\r\n\r\n") {
            break;
        }
    }
    let text = String::from_utf8_lossy(&buf);
    let status = text.lines().next().unwrap_or("");
    if !(status.contains(" 200 ") || status.ends_with(" 200")) {
        return Err(TransportError::Protocol(format!(
            "proxy: CONNECT rifiutato ({status})"
        )));
    }
    Ok(())
}

/// Client TLS su TCP verso il relay (certificato fissato).
pub(crate) async fn connect_tls(
    server: &str,
    proxy: Option<&str>,
    tls_name: &str,
    cfg: Arc<rustls::ClientConfig>,
) -> Result<tokio_rustls::client::TlsStream<TcpStream>, TransportError> {
    let tcp = tcp_to(server, proxy).await?;
    let name = ServerName::try_from(tls_name.to_owned()).map_err(tls_err)?;
    let connector = TlsConnector::from(cfg);
    tokio::time::timeout(TCP_WAIT, connector.connect(name, tcp))
        .await
        .map_err(|_| TransportError::Tls("handshake TCP scaduto".into()))?
        .map_err(tls_err)
}

/// Accetta TLS sul socket TCP già connesso.
pub(crate) async fn accept_tls(
    tcp: TcpStream,
    cfg: Arc<rustls::ServerConfig>,
) -> Result<tokio_rustls::server::TlsStream<TcpStream>, TransportError> {
    tcp.set_nodelay(true)?;
    let acceptor = TlsAcceptor::from(cfg);
    tokio::time::timeout(TCP_WAIT, acceptor.accept(tcp))
        .await
        .map_err(|_| TransportError::Tls("handshake TCP scaduto".into()))?
        .map_err(tls_err)
}
