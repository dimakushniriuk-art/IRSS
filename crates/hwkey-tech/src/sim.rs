//! Simulazione della chiave del tecnico con la stessa chiavetta USB del cliente.

use crate::{TechKey, TechKeyError};
use std::path::Path;
use ters_industry_core_crypto::{CryptoError, PublicKey, Signer};
use ters_industry_hwkey_client::HwKey;
use ters_industry_hwkey_client::sim::SimUsbKey;

/// Chiave simulata del tecnico.
pub struct SimTechKey(SimUsbKey);

impl SimTechKey {
    /// Apre la chiavetta senza PIN. Solo sviluppo: la chiave resta un file copiabile.
    pub fn open_without_pin(usb: &Path) -> Result<Self, TechKeyError> {
        SimUsbKey::open_without_pin(usb)
            .map(SimTechKey)
            .map_err(map_sim_err)
    }

    /// Apre la chiavetta con il PIN. Resta per il flusso attuale, fino alla fase interfaccia.
    pub fn open(usb: &Path, pin: &str) -> Result<Self, TechKeyError> {
        SimUsbKey::open(usb, pin)
            .map(SimTechKey)
            .map_err(map_sim_err)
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

fn map_sim_err(e: ters_industry_hwkey_client::HwKeyError) -> TechKeyError {
    match e {
        ters_industry_hwkey_client::HwKeyError::NotPresent => TechKeyError::NotPresent,
        ters_industry_hwkey_client::HwKeyError::WrongPin => TechKeyError::WrongPin,
        other => TechKeyError::Unavailable(other.to_string()),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn apre_senza_pin() {
        let usb = std::env::temp_dir().join(format!(
            "ters-industry-tech-nopin-{}",
            ters_industry_core_crypto::hex(&ters_industry_core_crypto::random_nonce().unwrap())
        ));
        std::fs::create_dir_all(&usb).unwrap();
        let mut b = [0u8; 4];
        ters_industry_core_crypto::random_bytes(&mut b).unwrap();
        let pin = format!("{:06}", u32::from_le_bytes(b) % 1_000_000);
        SimUsbKey::provision(&usb, "SIM-T1", &pin).unwrap();
        let k = SimTechKey::open_without_pin(&usb).unwrap();
        assert_eq!(k.serial(), "SIM-T1");
        assert!(k.is_present());
    }
}
