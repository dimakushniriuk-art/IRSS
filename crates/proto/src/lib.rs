//! IRSS - formati del protocollo: certificati, elenco di revoca, token del QR.
//!
//! Tutti i formati sono CBOR. Ogni oggetto firmato è `[corpo, firma]`, dove
//! `corpo` sono i byte CBOR esatti che sono stati firmati: la verifica non
//! dipende mai da una nuova serializzazione.
#![forbid(unsafe_code)]

pub mod api;
pub mod base45;
pub mod cert;
pub mod nonce;
pub mod qr;
pub mod session;
pub mod session_log;

mod signed;

pub use api::{ApiRequest, ApiResponse, ApiState, PendingView};
pub use cert::{CertBody, CertKind, Certificate, Env, RevocationList, TrustAnchor};
pub use nonce::NonceStore;
pub use qr::{QrPayload, QrPolicy, SignedQr, VerifiedQr};
pub use session::{DecisionBody, Profile, SignedDecision};
pub use session_log::{LogEvent, SealedLog, SessionLog};

/// Versione dei formati.
pub const FORMAT_VERSION: u8 = 1;

/// Errori di formato e di verifica.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ProtoError {
    /// Dati CBOR non leggibili.
    #[error("dati non validi: {0}")]
    Decode(String),
    /// Errore di serializzazione.
    #[error("serializzazione non riuscita: {0}")]
    Encode(String),
    /// Versione del formato non supportata.
    #[error("versione {0} non supportata")]
    Version(u8),
    /// Errore crittografico.
    #[error(transparent)]
    Crypto(#[from] irss_core_crypto::CryptoError),
    /// Certificato emesso da un'altra CA.
    #[error("certificato non emesso da questa CA")]
    WrongIssuer,
    /// Ambiente (sviluppo/produzione) diverso da quello atteso.
    #[error("ambiente sbagliato: certificato di {found:?}, atteso {expected:?}")]
    WrongEnv {
        /// Ambiente del certificato.
        found: cert::Env,
        /// Ambiente della CA di fiducia.
        expected: cert::Env,
    },
    /// Tipo di certificato non adatto all'uso.
    #[error("tipo di certificato sbagliato")]
    WrongKind,
    /// Certificato non ancora valido o scaduto.
    #[error("certificato fuori dal periodo di validità")]
    CertExpired,
    /// Certificato revocato.
    #[error("certificato revocato")]
    Revoked,
    /// Elenco di revoca troppo vecchio.
    #[error("elenco di revoca scaduto: serve un elenco aggiornato")]
    StaleRevocationList,
    /// Il QR appartiene a un'altra macchina.
    #[error("il QR non corrisponde alla macchina del certificato")]
    MachineMismatch,
    /// QR scaduto o con orari impossibili.
    #[error("QR scaduto o non ancora valido")]
    QrExpired,
    /// QR con validità più lunga del consentito.
    #[error("validità del QR troppo lunga")]
    QrLifetime,
    /// QR già usato.
    #[error("QR già usato")]
    Replay,
    /// Impossibile salvare il registro: per sicurezza si rifiuta.
    #[error("registro non scrivibile: {0}")]
    Storage(String),
}
