//! TERS Industry - trasporto: relay QUIC «cieco» e canale cifrato da capo a capo.
//!
//! Strati, dall'esterno verso l'interno:
//! 1. **QUIC verso il relay** (solo connessioni in uscita). Il relay unisce i
//!    due capi con lo stesso ID di sessione e copia i byte senza capirli.
//! 2. **TLS 1.3 da capo a capo** dentro il flusso del relay, con chiavi
//!    temporanee: il relay vede solo dati cifrati.
//! 3. **Legame alle chiavi hardware**: ciascun capo firma l'exporter TLS con la
//!    propria chiave e l'altro la verifica con il certificato della CA. Un relay
//!    che si mettesse in mezzo avrebbe due sessioni TLS diverse, quindi due
//!    exporter diversi, e le firme non tornerebbero.
#![forbid(unsafe_code)]

pub mod channel;
pub mod client_api;
pub mod console;
mod dgram;
pub mod flow;
pub mod relay;
mod tcp;
pub mod telefono;
mod tls;
pub mod tubo;
mod wire;

pub use channel::{
    CloseReason, Event, Outgoing, PeerIdentity, Role, SecureChannel, establish, establish_on_relay,
    run_session, while_disconnected,
};
pub use flow::{Flow, FlowStats};
pub use relay::{
    ApiClient, OpenRelay, RelayClient, RelayHealth, RelayLimits, RelayServer, RelayStato,
    RelayStream, ServerHandler,
};
pub use telefono::{PhoneHub, Tunnel, TunnelTecnico};
pub use tls::RelayIdentity;

/// Errori del trasporto.
#[derive(Debug, thiserror::Error)]
pub enum TransportError {
    /// Errore di rete o di I/O.
    #[error("network: {0}")]
    Io(#[from] std::io::Error),
    /// Errore TLS.
    #[error("TLS: {0}")]
    Tls(String),
    /// Errore QUIC.
    #[error("QUIC: {0}")]
    Quic(String),
    /// Messaggio non valido.
    #[error("invalid message: {0}")]
    Protocol(String),
    /// Verifica dell'altro capo fallita: la sessione non parte.
    #[error("peer identity not valid: {0}")]
    PeerRejected(String),
    /// Errore crittografico.
    #[error(transparent)]
    Crypto(#[from] ters_industry_core_crypto::CryptoError),
}

#[cfg(test)]
mod tests;
