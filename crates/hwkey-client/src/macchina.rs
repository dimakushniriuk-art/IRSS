//! Unico punto di apertura della chiave macchina.
//!
//! In sviluppo apre la simulazione. In rilascio apre la PIV: senza chiave vera rifiuta.

use crate::HwKeyError;
use std::path::{Path, PathBuf};
use ters_industry_core_crypto::{PublicKey, Signer, SoftKey};

/// Chiave macchina aperta da servizio, rete e biglietto.
pub struct ChiaveMacchina {
    #[cfg(feature = "sim-usb")]
    inner: crate::sim::SimUsbKey,
}

impl ChiaveMacchina {
    /// Apre la chiave macchina. Senza `sim-usb` passa solo da [`crate::piv::PivKey::open`].
    pub fn apri(usb: Option<&Path>) -> Result<Self, HwKeyError> {
        #[cfg(feature = "sim-usb")]
        {
            let usb = usb.ok_or(HwKeyError::NotPresent)?;
            let inner = crate::sim::SimUsbKey::open_without_pin(usb)?;
            Ok(Self { inner })
        }
        #[cfg(not(feature = "sim-usb"))]
        {
            let _ = usb;
            let _ = crate::piv::PivKey::open()?;
            Err(HwKeyError::Corrupt(crate::piv::SENZA_CHIAVE.into()))
        }
    }

    /// Copia software, solo simulazione. Serve a cifrare il biglietto.
    pub fn chiave_software(&self) -> Result<SoftKey, HwKeyError> {
        #[cfg(feature = "sim-usb")]
        {
            self.inner.chiave_software()
        }
        #[cfg(not(feature = "sim-usb"))]
        {
            Err(HwKeyError::Corrupt(crate::piv::SENZA_CHIAVE.into()))
        }
    }

    /// Certificato macchina sulla chiavetta. In rilascio non c'è ancora il dialogo PIV.
    pub fn cert_path(&self) -> PathBuf {
        #[cfg(feature = "sim-usb")]
        {
            self.inner.cert_path()
        }
        #[cfg(not(feature = "sim-usb"))]
        {
            PathBuf::new()
        }
    }

    /// Certificato master sulla chiavetta.
    pub fn master_cert_path(&self) -> PathBuf {
        #[cfg(feature = "sim-usb")]
        {
            self.inner.master_cert_path()
        }
        #[cfg(not(feature = "sim-usb"))]
        {
            PathBuf::new()
        }
    }
}

impl Signer for ChiaveMacchina {
    fn public_key(&self) -> PublicKey {
        #[cfg(feature = "sim-usb")]
        {
            self.inner.public_key()
        }
        #[cfg(not(feature = "sim-usb"))]
        {
            unreachable!("senza chiave vera la macchina non si apre")
        }
    }

    fn sign_prehash(
        &self,
        digest: &[u8; 32],
    ) -> Result<Vec<u8>, ters_industry_core_crypto::CryptoError> {
        #[cfg(feature = "sim-usb")]
        {
            self.inner.sign_prehash(digest)
        }
        #[cfg(not(feature = "sim-usb"))]
        {
            let _ = digest;
            Err(ters_industry_core_crypto::CryptoError::Signing(
                crate::piv::SENZA_CHIAVE.into(),
            ))
        }
    }
}

impl crate::HardwareKey for ChiaveMacchina {
    fn certificate(&self) -> Result<ters_industry_proto::Certificate, HwKeyError> {
        #[cfg(feature = "sim-usb")]
        {
            crate::HardwareKey::certificate(&self.inner)
        }
        #[cfg(not(feature = "sim-usb"))]
        {
            Err(HwKeyError::Corrupt(crate::piv::SENZA_CHIAVE.into()))
        }
    }

    fn sign_presence(&self, message: &[u8]) -> Result<Vec<u8>, HwKeyError> {
        #[cfg(feature = "sim-usb")]
        {
            crate::HardwareKey::sign_presence(&self.inner, message)
        }
        #[cfg(not(feature = "sim-usb"))]
        {
            let _ = message;
            Err(HwKeyError::Corrupt(crate::piv::SENZA_CHIAVE.into()))
        }
    }

    fn sign_approval(&self, message: &[u8]) -> Result<Vec<u8>, HwKeyError> {
        #[cfg(feature = "sim-usb")]
        {
            crate::HardwareKey::sign_approval(&self.inner, message)
        }
        #[cfg(not(feature = "sim-usb"))]
        {
            let _ = message;
            Err(HwKeyError::Corrupt(crate::piv::SENZA_CHIAVE.into()))
        }
    }
}

impl crate::HwKey for ChiaveMacchina {
    fn serial(&self) -> &str {
        #[cfg(feature = "sim-usb")]
        {
            self.inner.serial()
        }
        #[cfg(not(feature = "sim-usb"))]
        {
            ""
        }
    }

    fn is_present(&self) -> bool {
        #[cfg(feature = "sim-usb")]
        {
            self.inner.is_present()
        }
        #[cfg(not(feature = "sim-usb"))]
        {
            false
        }
    }

    fn is_simulated(&self) -> bool {
        #[cfg(feature = "sim-usb")]
        {
            self.inner.is_simulated()
        }
        #[cfg(not(feature = "sim-usb"))]
        {
            false
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn senza_chiave_la_macchina_non_si_apre() {
        let err = ChiaveMacchina::apri(None).err().unwrap().to_string();
        assert!(!err.is_empty());
    }
}
