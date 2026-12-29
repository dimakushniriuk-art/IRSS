//! Chiave simulata su chiavetta USB (solo sviluppo).
//!
//! Sulla chiavetta viene creata la cartella `TERS-INDUSTRY-SIM/` con:
//! - `key.cbor`: numero di serie, sale, hash del PIN e chiave privata;
//! - `machine.cert`: certificato della macchina (scritto dal `ca-tool`).
//!
//! Il PIN qui è solo un controllo di flusso: non cifra la chiave, che resta copiabile.

use crate::{HwKey, HwKeyError};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use ters_industry_core_crypto::{CryptoError, PublicKey, Signer, SoftKey};
use zeroize::Zeroizing;

/// Cartella della simulazione sulla chiavetta.
pub const SIM_DIR: &str = "TERS-INDUSTRY-SIM";
const KEY_FILE: &str = "key.cbor";
/// Nome del file del certificato macchina sulla chiavetta.
pub const CERT_FILE: &str = "machine.cert";
/// Nome del file del certificato tecnico sulla chiavetta.
pub const TECH_CERT_FILE: &str = "technician.cert";
/// Nome del file del certificato amministratore sulla chiavetta.
pub const ADMIN_CERT_FILE: &str = "admin.cert";
/// Nome del file del certificato master sulla chiavetta.
pub const MASTER_CERT_FILE: &str = "master.cert";

#[derive(Serialize, Deserialize)]
struct KeyFile {
    marker: String,
    serial: String,
    #[serde(with = "serde_bytes")]
    salt: Vec<u8>,
    #[serde(with = "serde_bytes")]
    pin_hash: Vec<u8>,
    #[serde(with = "serde_bytes")]
    secret: Vec<u8>,
}

const MARKER: &str = "TERS INDUSTRY SIMULATED KEY - DEVELOPMENT ONLY";

fn pin_hash(salt: &[u8], pin: &str) -> Vec<u8> {
    // Hash semplice: basta per la simulazione, la YubiKey gestisce il PIN in hardware.
    ters_industry_core_crypto::prehash(
        ters_industry_core_crypto::Domain::PresenceChallenge,
        &[salt, pin.as_bytes()].concat(),
    )
    .to_vec()
}

/// Chiave simulata aperta con il PIN.
pub struct SimUsbKey {
    root: PathBuf,
    serial: String,
    key: SoftKey,
}

impl SimUsbKey {
    /// Cartella della simulazione dentro la chiavetta.
    pub fn dir(usb_root: &Path) -> PathBuf {
        usb_root.join(SIM_DIR)
    }

    /// Prepara una chiavetta. Senza PIN (D11): `pin` vuoto. Un PIN non vuoto
    /// resta solo per aprire chiavi di prova già create.
    pub fn provision(usb_root: &Path, serial: &str, pin: &str) -> Result<Self, HwKeyError> {
        if !pin.is_empty() && pin.chars().count() < 6 {
            return Err(HwKeyError::Corrupt(
                "il PIN deve avere almeno 6 cifre".into(),
            ));
        }
        let dir = Self::dir(usb_root);
        if dir.join(KEY_FILE).exists() {
            return Err(HwKeyError::Corrupt(
                "la chiavetta contiene già una chiave".into(),
            ));
        }
        std::fs::create_dir_all(&dir)?;
        let key = SoftKey::generate()?;
        let salt = ters_industry_core_crypto::random_nonce()?.to_vec();
        let file = KeyFile {
            marker: MARKER.into(),
            serial: serial.into(),
            pin_hash: pin_hash(&salt, pin),
            salt,
            secret: key.secret().to_vec(),
        };
        let mut bytes = Zeroizing::new(Vec::new());
        ciborium::into_writer(&file, &mut *bytes)
            .map_err(|e| HwKeyError::Corrupt(e.to_string()))?;
        ters_industry_core_crypto::write_secret_file(&dir.join(KEY_FILE), &bytes)?;
        Ok(SimUsbKey {
            root: usb_root.to_path_buf(),
            serial: serial.into(),
            key,
        })
    }

    /// Apre la chiave simulata senza PIN. Solo sviluppo: la chiave resta un file copiabile.
    pub fn open_without_pin(usb_root: &Path) -> Result<Self, HwKeyError> {
        Self::open_inner(usb_root, None)
    }

    /// Copia della chiave software, solo simulazione. Serve a cifrare il biglietto.
    pub fn chiave_software(&self) -> Result<SoftKey, HwKeyError> {
        SoftKey::from_secret(&self.key.secret()).map_err(HwKeyError::from)
    }

    /// Apre la chiave con il PIN. Resta per il flusso attuale, fino alla fase interfaccia.
    pub fn open(usb_root: &Path, pin: &str) -> Result<Self, HwKeyError> {
        Self::open_inner(usb_root, Some(pin))
    }

    fn open_inner(usb_root: &Path, pin: Option<&str>) -> Result<Self, HwKeyError> {
        let path = Self::dir(usb_root).join(KEY_FILE);
        if !path.exists() {
            return Err(HwKeyError::NotPresent);
        }
        ters_industry_core_crypto::restrict_secret_file(&path)?;
        let bytes = Zeroizing::new(std::fs::read(&path)?);
        let file: KeyFile =
            ciborium::from_reader(&bytes[..]).map_err(|e| HwKeyError::Corrupt(e.to_string()))?;
        let secret = Zeroizing::new(file.secret);
        if file.marker != MARKER {
            return Err(HwKeyError::Corrupt(
                "non è una chiave simulata TERS Industry".into(),
            ));
        }
        if let Some(pin) = pin
            && pin_hash(&file.salt, pin) != file.pin_hash
        {
            return Err(HwKeyError::WrongPin);
        }
        let key = SoftKey::from_secret(&secret)?;
        Ok(SimUsbKey {
            root: usb_root.to_path_buf(),
            serial: file.serial,
            key,
        })
    }

    /// Percorso del certificato macchina sulla chiavetta.
    pub fn cert_path(&self) -> PathBuf {
        Self::dir(&self.root).join(CERT_FILE)
    }

    /// Percorso del certificato tecnico sulla chiavetta.
    pub fn tech_cert_path(&self) -> PathBuf {
        Self::dir(&self.root).join(TECH_CERT_FILE)
    }

    /// Percorso del certificato amministratore sulla chiavetta.
    pub fn admin_cert_path(&self) -> PathBuf {
        Self::dir(&self.root).join(ADMIN_CERT_FILE)
    }

    /// Percorso del certificato master sulla chiavetta.
    pub fn master_cert_path(&self) -> PathBuf {
        Self::dir(&self.root).join(MASTER_CERT_FILE)
    }
}

impl Signer for SimUsbKey {
    fn public_key(&self) -> PublicKey {
        self.key.public_key()
    }

    fn sign_prehash(&self, digest: &[u8; 32]) -> Result<Vec<u8>, CryptoError> {
        if !self.is_present() {
            return Err(CryptoError::Signing("chiave rimossa".into()));
        }
        self.key.sign_prehash(digest)
    }
}

impl crate::HardwareKey for SimUsbKey {
    fn certificate(&self) -> Result<ters_industry_proto::Certificate, HwKeyError> {
        let path = if self.tech_cert_path().is_file() {
            self.tech_cert_path()
        } else if self.master_cert_path().is_file() {
            self.master_cert_path()
        } else {
            self.cert_path()
        };
        let bytes = std::fs::read(path)?;
        ters_industry_proto::Certificate::from_bytes(&bytes)
            .map_err(|e| HwKeyError::Corrupt(e.to_string()))
    }

    fn sign_presence(&self, message: &[u8]) -> Result<Vec<u8>, HwKeyError> {
        crate::hardware::sign_presence_domain(self, message)
    }

    fn sign_approval(&self, message: &[u8]) -> Result<Vec<u8>, HwKeyError> {
        // Simulazione: nessun tocco hardware. Il limite va in documentazione.
        Ok(self.sign(ters_industry_core_crypto::Domain::Connect, message)?)
    }
}

impl HwKey for SimUsbKey {
    fn serial(&self) -> &str {
        &self.serial
    }

    fn is_present(&self) -> bool {
        Self::dir(&self.root).join(KEY_FILE).is_file()
    }

    fn is_simulated(&self) -> bool {
        true
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::presence_check;

    fn tmp(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "ters-industry-test-{name}-{}",
            ters_industry_core_crypto::hex(&ters_industry_core_crypto::random_nonce().unwrap())
        ));
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    fn pin_prova() -> String {
        let mut b = [0u8; 4];
        ters_industry_core_crypto::random_bytes(&mut b).unwrap();
        format!("{:06}", u32::from_le_bytes(b) % 1_000_000)
    }

    fn pin_diverso(giusto: &str) -> String {
        loop {
            let p = pin_prova();
            if p != giusto {
                return p;
            }
        }
    }

    #[test]
    fn prepara_apri_e_firma() {
        let usb = tmp("ok");
        let pin = pin_prova();
        let k = SimUsbKey::provision(&usb, "SIM-1", &pin).unwrap();
        let k2 = SimUsbKey::open(&usb, &pin).unwrap();
        assert_eq!(k.public_key(), k2.public_key());
        assert_eq!(k2.serial(), "SIM-1");
        presence_check(&k2).unwrap();
    }

    #[test]
    fn apre_senza_pin() {
        let usb = tmp("nopin");
        SimUsbKey::provision(&usb, "SIM-1", &pin_prova()).unwrap();
        let k = SimUsbKey::open_without_pin(&usb).unwrap();
        assert_eq!(k.serial(), "SIM-1");
        presence_check(&k).unwrap();
        let msg = b"approve";
        let sig = crate::HardwareKey::sign_approval(&k, msg).unwrap();
        k.public_key()
            .verify(ters_industry_core_crypto::Domain::Connect, msg, &sig)
            .unwrap();
    }

    #[test]
    fn controllo_avvio_con_certificato() {
        use ters_industry_core_crypto::SoftKey;
        use ters_industry_proto::cert::{CertBody, Env, RevocationList, TrustAnchor};
        use ters_industry_proto::{CertKind, Certificate, FORMAT_VERSION};

        let usb = tmp("avvio");
        let k = SimUsbKey::provision(&usb, "SIM-1", &pin_prova()).unwrap();
        let ca = SoftKey::generate().unwrap();
        let now = 1_800_000_000;
        let body = CertBody {
            v: FORMAT_VERSION,
            env: Env::Dev,
            kind: CertKind::Machine,
            serial: [7; 16],
            subject: "MAC-0001".into(),
            person_id: "prs-mac-0001".into(),
            organization: "Cliente Srl".into(),
            company: String::new(),
            customers: vec![],
            key_serial: "SIM-1".into(),
            public_key: k.public_key().to_sec1(),
            not_before: now - 60,
            not_after: now + 86_400,
            issuer: [0; 8],
        };
        let cert = Certificate::issue(body, &ca).unwrap();
        std::fs::write(k.cert_path(), cert.to_bytes().unwrap()).unwrap();
        let k = SimUsbKey::open_without_pin(&usb).unwrap();
        let anchor = TrustAnchor::new(Env::Dev, &ca.public_key());
        let crl = RevocationList::issue(Env::Dev, vec![], now - 60, now + 86_400, &ca).unwrap();
        crate::local_startup_check(&k, &anchor, crate::KeyRole::Customer, &crl, now).unwrap();
        assert!(
            crate::local_startup_check(&k, &anchor, crate::KeyRole::Technician, &crl, now).is_err()
        );
    }

    #[test]
    fn pin_errato() {
        let usb = tmp("pin");
        let pin = pin_prova();
        SimUsbKey::provision(&usb, "SIM-1", &pin).unwrap();
        assert!(matches!(
            SimUsbKey::open(&usb, &pin_diverso(&pin)),
            Err(HwKeyError::WrongPin)
        ));
    }

    #[test]
    fn chiave_rimossa() {
        let usb = tmp("rimossa");
        let k = SimUsbKey::provision(&usb, "SIM-1", &pin_prova()).unwrap();
        std::fs::remove_dir_all(&usb).unwrap();
        assert!(!k.is_present());
        assert!(matches!(presence_check(&k), Err(HwKeyError::NotPresent)));
        assert!(
            k.sign(ters_industry_core_crypto::Domain::QrToken, b"x")
                .is_err()
        );
    }

    #[test]
    fn non_sovrascrive_chiave_esistente() {
        let usb = tmp("doppia");
        let pin = pin_prova();
        SimUsbKey::provision(&usb, "SIM-1", &pin).unwrap();
        assert!(SimUsbKey::provision(&usb, "SIM-2", &pin).is_err());
    }
}
