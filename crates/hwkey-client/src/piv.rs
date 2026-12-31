//! Chiave PIV P-256 della macchina.
//!
//! Nessuna marca: qualunque chiave PIV con ECDSA P-256. Niente PIN.
//! Presenza: firma senza tocco. Approvazione: firma con tocco.
//! Il dialogo con la chiave vera arriva dopo. Fino ad allora [`PivKey::open`] rifiuta.

use crate::{HwKey, HwKeyError};
use ters_industry_core_crypto::{CryptoError, PublicKey, Signer};

/// Messaggio se manca la chiave vera. Vale in italiano e in inglese.
pub const SENZA_CHIAVE: &str = "TERS Industry: serve la chiave hardware PIV P-256. Senza chiave vera il programma non parte. / TERS Industry: the PIV P-256 hardware key is required. Without a real key the program does not start.";

/// Algoritmo richiesto.
pub const ALGORITMO: &str = "ECDSA P-256";

/// Chiave PIV. Oggi non si può aprire: manca l'hardware.
#[allow(dead_code)]
pub struct PivKey {
    serial: String,
    public: PublicKey,
}

impl PivKey {
    /// Apre la chiave PIV. Oggi restituisce sempre il rifiuto senza hardware.
    pub fn open() -> Result<Self, HwKeyError> {
        Err(HwKeyError::Corrupt(SENZA_CHIAVE.into()))
    }

    /// Vero: la presenza non chiede PIN né tocco.
    pub fn presenza_senza_tocco() -> bool {
        true
    }

    /// Vero: l'approvazione chiede il tocco.
    pub fn approvazione_con_tocco() -> bool {
        true
    }
}

impl Signer for PivKey {
    fn public_key(&self) -> PublicKey {
        self.public.clone()
    }

    fn sign_prehash(&self, _digest: &[u8; 32]) -> Result<Vec<u8>, CryptoError> {
        Err(CryptoError::Signing(SENZA_CHIAVE.into()))
    }
}

impl crate::HardwareKey for PivKey {
    fn certificate(&self) -> Result<ters_industry_proto::Certificate, HwKeyError> {
        Err(HwKeyError::Corrupt(SENZA_CHIAVE.into()))
    }

    fn sign_presence(&self, _message: &[u8]) -> Result<Vec<u8>, HwKeyError> {
        Err(HwKeyError::Corrupt(SENZA_CHIAVE.into()))
    }

    fn sign_approval(&self, _message: &[u8]) -> Result<Vec<u8>, HwKeyError> {
        Err(HwKeyError::Corrupt(SENZA_CHIAVE.into()))
    }
}

impl HwKey for PivKey {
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
    use crate::HardwareKey;

    #[test]
    fn piv_senza_hardware_rifiuta() {
        let e = PivKey::open().err().unwrap().to_string();
        assert!(e.contains("TERS Industry"), "{e}");
        assert!(e.contains("P-256"), "{e}");
        assert!(!e.to_lowercase().contains("yubikey"), "{e}");
        assert!(PivKey::presenza_senza_tocco());
        assert!(PivKey::approvazione_con_tocco());
        assert_eq!(ALGORITMO, "ECDSA P-256");
    }

    #[test]
    fn piv_presenza_e_approvazione_rifiutano_senza_chiave() {
        let key = PivKey {
            serial: "x".into(),
            public: ters_industry_core_crypto::SoftKey::generate()
                .unwrap()
                .public_key(),
        };
        assert!(key.sign_presence(b"p").is_err());
        assert!(key.sign_approval(b"a").is_err());
    }
}
