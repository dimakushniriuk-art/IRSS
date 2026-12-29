//! TERS Industry - chiave del tecnico.
//!
//! Tutto il codice passa dall'interfaccia [`TechKey`]. Implementazioni:
//! - `sim` (feature `sim-usb`): chiavetta USB normale, solo sviluppo.
//! - `fido2` (da fare): chiave PIV o FIDO2, senza marca.
#![forbid(unsafe_code)]

#[cfg(all(feature = "sim-usb", not(debug_assertions)))]
compile_error!(
    "La feature `sim-usb` è vietata nei rilasci: le chiavi simulate non danno nessuna protezione."
);

use ters_industry_core_crypto::{CryptoError, PublicKey, Signer};

pub mod fido2;

#[cfg(feature = "sim-usb")]
pub mod sim;

/// Errori della chiave del tecnico.
#[derive(Debug, thiserror::Error)]
pub enum TechKeyError {
    /// Nessuna chiave inserita.
    #[error("insert the technician key")]
    NotPresent,
    /// PIN errato.
    #[error("wrong PIN")]
    WrongPin,
    /// Hardware non disponibile.
    #[error("{0}")]
    Unavailable(String),
    /// Errore crittografico.
    #[error(transparent)]
    Crypto(#[from] CryptoError),
}

/// Chiave del tecnico: firma dentro il dispositivo.
pub trait TechKey: Signer {
    /// Numero di serie del dispositivo.
    fn serial(&self) -> &str;
    /// Vero se il dispositivo è ancora collegato.
    fn is_present(&self) -> bool;
    /// Vero se è una simulazione (mai accettata in produzione).
    fn is_simulated(&self) -> bool;
}

/// Chiave FIDO2 non ancora collegata all'hardware.
#[allow(dead_code)]
pub struct Fido2Key {
    serial: String,
    public: PublicKey,
}

impl Fido2Key {
    /// Apre la chiave hardware del tecnico. Oggi rifiuta senza hardware.
    pub fn open() -> Result<Self, TechKeyError> {
        Err(TechKeyError::Unavailable(
            "TERS Industry: serve la chiave hardware del tecnico. Senza chiave vera il programma non parte. / TERS Industry: the technician hardware key is required. Without a real key the program does not start.".into(),
        ))
    }
}

impl Signer for Fido2Key {
    fn public_key(&self) -> PublicKey {
        self.public.clone()
    }

    fn sign_prehash(&self, _digest: &[u8; 32]) -> Result<Vec<u8>, CryptoError> {
        Err(CryptoError::Signing("FIDO2 unavailable".into()))
    }
}

impl TechKey for Fido2Key {
    fn serial(&self) -> &str {
        &self.serial
    }

    fn is_present(&self) -> bool {
        false
    }

    fn is_simulated(&self) -> bool {
        false
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn fido2_senza_hardware_rifiuta() {
        let e = Fido2Key::open().err().unwrap().to_string();
        assert!(e.contains("TERS Industry"), "{e}");
        assert!(!e.to_lowercase().contains("yubikey"), "{e}");
    }
}
