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

    /// Identità di questo PC. Sta nel profilo dell'utente, non sulla chiavetta:
    /// spostare la chiave su un altro PC vuol dire un PC nuovo da approvare.
    /// Una chiavetta di laboratorio che ha già la sua identità la conserva.
    pub fn di_questo_pc(usb_root: &Path) -> Result<Self, HwKeyError> {
        let base = if cfg!(windows) {
            std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
        } else {
            std::env::var_os("XDG_DATA_HOME")
                .map(PathBuf::from)
                .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        }
        .ok_or_else(|| HwKeyError::Corrupt("manca la cartella dell'utente".into()))?;
        Self::in_cartella(usb_root, &base.join("TERS-Industry"))
    }

    /// Come [`Self::di_questo_pc`], in una cartella scelta da chi chiama. Il
    /// servizio di rete non ha un profilo utente: usa la sua cartella dati.
    pub fn in_cartella(usb_root: &Path, base: &Path) -> Result<Self, HwKeyError> {
        let laboratorio = Self::sim_dir(usb_root);
        if laboratorio.join(ID_FILE).is_file() {
            return Self::load_or_create(&laboratorio);
        }
        Self::load_or_create(&base.join("installazione"))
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
