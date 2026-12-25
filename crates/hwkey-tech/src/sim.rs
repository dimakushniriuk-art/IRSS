//! Simulazione della chiave del tecnico con la stessa chiavetta USB del cliente.

use crate::{TechKey, TechKeyError};
use std::path::Path;
use ters_core_crypto::{CryptoError, PublicKey, Signer};
use ters_hwkey_client::HwKey;
use ters_hwkey_client::sim::SimUsbKey;

/// Chiave simulata del tecnico.
pub struct SimTechKey(SimUsbKey);

impl SimTechKey {
    /// Apre la chiavetta con il PIN.
    pub fn open(usb: &Path, pin: &str) -> Result<Self, TechKeyError> {
        SimUsbKey::open(usb, pin)
            .map(SimTechKey)
            .map_err(|e| match e {
                ters_hwkey_client::HwKeyError::NotPresent => TechKeyError::NotPresent,
                ters_hwkey_client::HwKeyError::WrongPin => TechKeyError::WrongPin,
                other => TechKeyError::Unavailable(other.to_string()),
            })
    }

    /// Percorso del certificato tecnico.
    pub fn cert_path(&self) -> std::path::PathBuf {
        self.0.tech_cert_path()
    }
}

impl Signer for SimTechKey {
    fn public_key(&self) -> PublicKey {
        self.0.public_key()
    }

    fn sign_prehash(&self, digest: &[u8; 32]) -> Result<Vec<u8>, CryptoError> {
        self.0.sign_prehash(digest)
    }
}

impl TechKey for SimTechKey {
    fn serial(&self) -> &str {
        self.0.serial()
    }

    fn is_present(&self) -> bool {
        self.0.is_present()
    }

    fn is_simulated(&self) -> bool {
        true
    }
}
