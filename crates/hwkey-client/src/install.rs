//! Identità dell'installazione: seconda firma, distinta dalla chiave hardware.
//!
//! In sviluppo sta in un file accanto alla chiave simulata. Il TPM vero arriva dopo.

use crate::HwKeyError;
use std::path::{Path, PathBuf};
use ters_industry_core_crypto::{PublicKey, Signer, SoftKey};
use zeroize::Zeroizing;

const ID_FILE: &str = "install.id";
const KEY_FILE: &str = "install.key";

/// Chiave e identificativo dell'installazione.
pub struct InstallIdentity {
    /// Identificativo stabile di questo PC.
    pub id: String,
    key: SoftKey,
}

impl InstallIdentity {
    /// Legge l'identità dalla cartella, o la crea se manca.
    pub fn load_or_create(dir: &Path) -> Result<Self, HwKeyError> {
        std::fs::create_dir_all(dir)?;
        let id_path = dir.join(ID_FILE);
        let key_path = dir.join(KEY_FILE);
        if id_path.is_file() && key_path.is_file() {
            ters_industry_core_crypto::restrict_secret_file(&key_path)?;
            let id = std::fs::read_to_string(&id_path)?.trim().to_string();
            if id.is_empty() {
                return Err(HwKeyError::Corrupt(
                    "installazione senza identificativo".into(),
                ));
            }
            let secret = Zeroizing::new(std::fs::read(&key_path)?);
            let key = SoftKey::from_secret(&secret)?;
            return Ok(Self { id, key });
        }
        let key = SoftKey::generate()?;
        let mut raw = [0u8; 16];
        ters_industry_core_crypto::random_bytes(&mut raw).map_err(HwKeyError::Crypto)?;
        let id = format!("inst-{}", ters_industry_core_crypto::hex(&raw));
        std::fs::write(&id_path, format!("{id}\n"))?;
        ters_industry_core_crypto::write_secret_file(&key_path, &key.secret())?;
        Ok(Self { id, key })
    }

    /// Percorso della cartella usata dalla simulazione.
    pub fn sim_dir(usb_root: &Path) -> PathBuf {
        usb_root.join(crate::sim_dir_name())
    }
}

impl Signer for InstallIdentity {
    fn public_key(&self) -> PublicKey {
        self.key.public_key()
    }

    fn sign_prehash(
        &self,
        digest: &[u8; 32],
    ) -> Result<Vec<u8>, ters_industry_core_crypto::CryptoError> {
        self.key.sign_prehash(digest)
    }
}
