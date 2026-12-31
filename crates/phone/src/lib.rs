//! TERS Industry - modulo `phone`: video e audio dal cellulare del cliente.
//!
//! Il cliente scansiona un QR (mostrato dal programma del PC della macchina)
//! e apre una pagina web: il telefono invia la fotocamera e l'audio al
//! tecnico, il tecnico risponde a voce. Niente app da installare.
//!
//! - [`invito`]: contenuto del QR e verifica reciproca telefono/tecnico.
//! - [`collegamento`]: WebRTC lato tecnico con `str0m` (senza rete propria).
//! - [`cripto`]: DTLS e SRTP in Rust puro.
//! - [`g711`]: audio G.711 µ-law (ripiego).
//! - [`opus`]: audio Opus a 48 kHz.
//! - [`tecnico`]: lato tecnico in rete (tunnel verso il centralino).
//! - [`PAGINA`]: la pagina web del telefono.
#![forbid(unsafe_code)]

pub mod collegamento;
pub mod cripto;
pub mod g711;
pub mod invito;
pub mod opus;
pub mod tecnico;

pub use collegamento::{Collegamento, Evento};
pub use cripto::Certificato;
pub use invito::Invito;

/// Pagina web per il telefono (HTML con JavaScript incluso, nessuna risorsa esterna).
pub const PAGINA: &str = include_str!("../web/telefono.html");

#[cfg(test)]
mod pagina_tests {
    #[test]
    fn codice_vecchio_e_spiegato() {
        assert!(super::PAGINA.contains("e_codice"));
        assert!(super::PAGINA.contains("r.status === 404"));
        assert!(super::PAGINA.contains("usato, è scaduto o è stato revocato"));
    }
}

/// Errori del modulo.
#[derive(Debug, thiserror::Error)]
pub enum PhoneError {
    /// Errore di crittografia.
    #[error("cryptography: {0}")]
    Crypto(&'static str),
    /// Invito non valido.
    #[error("invalid invite: {0}")]
    Invito(&'static str),
    /// SDP non valido.
    #[error("invalid SDP: {0}")]
    Sdp(&'static str),
    /// Richiesta rifiutata.
    #[error("rejected: {0}")]
    Rifiutato(&'static str),
}
