//! Messaggi dentro il canale cifrato: length (u32) + CBOR.

use crate::TransportError;
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// Dimensione massima di un messaggio.
pub const MAX_FRAME: usize = 1 << 20;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Wire {
    /// Prova di identità legata al canale.
    Bind {
        role: u8,
        #[serde(with = "serde_bytes")]
        cert: Vec<u8>,
        #[serde(with = "serde_bytes")]
        sig: Vec<u8>,
    },
    Heartbeat,
    /// Messaggio di chat (formato del modulo `chat`), in entrambe le direzioni.
    Chat(#[serde(with = "serde_bytes")] Vec<u8>),
    /// Pezzo di un messaggio grande: `kind` 1 = schermo (solo macchina →
    /// tecnico), 2 = file (entrambe le direzioni); `last` chiude il messaggio.
    Bulk {
        kind: u8,
        last: bool,
        #[serde(with = "serde_bytes")]
        data: Vec<u8>,
    },
    /// Conferma: numero totale di pezzi ricevuti finora.
    Ack(u64),
    /// Evento di mouse o tastiera (solo tecnico → macchina).
    Input(#[serde(with = "serde_bytes")] Vec<u8>),
    /// Controllo dello schermo: elenco monitor, scelta, richiesta di immagine intera.
    Ctrl(#[serde(with = "serde_bytes")] Vec<u8>),
    Close(String),
}

fn encode(msg: &Wire) -> Result<Vec<u8>, TransportError> {
    let mut body = Vec::new();
    ciborium::into_writer(msg, &mut body).map_err(|e| TransportError::Protocol(e.to_string()))?;
    if body.len() > MAX_FRAME {
        return Err(TransportError::Protocol("message too large".into()));
    }
    let len = u32::try_from(body.len()).map_err(|_| TransportError::Protocol("length".into()))?;
    let mut out = Vec::with_capacity(4 + body.len());
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(&body);
    Ok(out)
}

pub(crate) async fn write<W: AsyncWrite + Unpin>(
    w: &mut W,
    msg: &Wire,
) -> Result<(), TransportError> {
    w.write_all(&encode(msg)?).await?;
    w.flush().await?;
    Ok(())
}

/// Come [`write`], ma rinuncia se per `stall` non passa più nulla. Il limite
/// vale per ogni pezzo: su una linea lenta un messaggio grande può metterci
/// tanto e va bene lo stesso.
pub(crate) async fn write_stalling<W: AsyncWrite + Unpin>(
    w: &mut W,
    msg: &Wire,
    stall: std::time::Duration,
) -> Result<(), TransportError> {
    let gone = |_| TransportError::Protocol("the other side is not reading".into());
    for part in encode(msg)?.chunks(4096) {
        tokio::time::timeout(stall, w.write_all(part))
            .await
            .map_err(gone)??;
    }
    tokio::time::timeout(stall, w.flush())
        .await
        .map_err(gone)??;
    Ok(())
}

pub(crate) async fn read<R: AsyncRead + Unpin>(r: &mut R) -> Result<Wire, TransportError> {
    let mut len = [0u8; 4];
    r.read_exact(&mut len).await?;
    let len = u32::from_be_bytes(len) as usize;
    if len > MAX_FRAME {
        return Err(TransportError::Protocol("message too large".into()));
    }
    let mut body = vec![0u8; len];
    r.read_exact(&mut body).await?;
    ciborium::from_reader(&body[..]).map_err(|e| TransportError::Protocol(e.to_string()))
}
