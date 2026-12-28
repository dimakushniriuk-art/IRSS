//! Chiave PIV della macchina (YubiKey).
//!
//! L'interfaccia è pronta: il dialogo PC/SC con la YubiKey vera arriva dopo,
//! quando ci sarà l'hardware. Fino ad allora [`PivKey::open`] rifiuta.

use crate::{HwKey, HwKeyError};
use ters_industry_core_crypto::{CryptoError, PublicKey, Signer};

/// Chiave PIV. Oggi non si può aprire: manca l'hardware.
#[allow(dead_code)]
pub struct PivKey {
    serial: String,
    public: PublicKey,
}

impl PivKey {
    /// Apre la YubiKey PIV. Oggi restituisce sempre «hardware non disponibile».
    pub fn open() -> Result<Self, HwKeyError> {
        Err(HwKeyError::Corrupt(
            "PIV: the real YubiKey is required; PC/SC comes later".into(),
        ))
    }
}

impl Signer for PivKey {
    fn public_key(&self) -> PublicKey {
        self.public.clone()
    }

    fn sign_prehash(&self, _digest: &[u8; 32]) -> Result<Vec<u8>, CryptoError> {
        Err(CryptoError::Signing("PIV not available".into()))
    }
}

impl crate::HardwareKey for PivKey {
    fn certificate(&self) -> Result<ters_industry_proto::Certificate, HwKeyError> {
        Err(HwKeyError::Corrupt(
            "PIV: the real YubiKey is required; PC/SC comes later".into(),
        ))
    }

    fn sign_presence(&self, _message: &[u8]) -> Result<Vec<u8>, HwKeyError> {
        Err(HwKeyError::Corrupt(
            "PIV: the real YubiKey is required; PC/SC comes later".into(),
        ))
    }

    fn sign_approval(&self, _message: &[u8]) -> Result<Vec<u8>, HwKeyError> {
        Err(HwKeyError::Corrupt(
            "PIV: the real YubiKey is required; PC/SC comes later".into(),
        ))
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

    #[test]
    fn piv_senza_hardware_rifiuta() {
        assert!(PivKey::open().is_err());
    }
}
