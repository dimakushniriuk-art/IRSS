//! Interfaccia unica della chiave hardware per il nuovo collegamento.
//!
//! Due firme: `presence` (avvio, server, codice) e `approval` (Consenti / Collegati).
//! Sulla simulazione il tocco è un flag di prova. Sulla YubiKey vera il tocco arriva in fase 6.

use crate::{HwKey, HwKeyError};
use ters_industry_core_crypto::{Domain, Signer};
use ters_industry_proto::{
    cert::{Certificate, RevocationList, TrustAnchor},
    connect::{ConnectRole, LocalCheck, local_challenge_ok},
};

/// Ruolo della chiave.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyRole {
    /// Chiave del cliente.
    Customer,
    /// Chiave del tecnico.
    Technician,
}

impl KeyRole {
    fn connect_role(self) -> ConnectRole {
        match self {
            Self::Customer => ConnectRole::Customer,
            Self::Technician => ConnectRole::Technician,
        }
    }
}

/// Chiave hardware: certificato, presenza, approvazione.
pub trait HardwareKey: HwKey {
    /// Certificato firmato dalla chiave madre, se presente sul dispositivo.
    fn certificate(&self) -> Result<Certificate, HwKeyError>;
    /// Firma senza PIN e senza tocco.
    fn sign_presence(&self, message: &[u8]) -> Result<Vec<u8>, HwKeyError>;
    /// Firma di approvazione. Sulla chiave vera richiede il tocco.
    fn sign_approval(&self, message: &[u8]) -> Result<Vec<u8>, HwKeyError>;
}

/// All'avvio: chiave presente, certificato valido, ruolo giusto, sfida firmata.
pub fn local_startup_check(
    key: &dyn HardwareKey,
    anchor: &TrustAnchor,
    role: KeyRole,
    crl: &RevocationList,
    now: u64,
) -> Result<Certificate, HwKeyError> {
    if !key.is_present() {
        return Err(HwKeyError::NotPresent);
    }
    let cert = key.certificate()?;
    let mut challenge = [0u8; 32];
    ters_industry_core_crypto::random_bytes(&mut challenge).map_err(HwKeyError::Crypto)?;
    let sig = key.sign_presence(&challenge)?;
    local_challenge_ok(LocalCheck {
        cert: &cert,
        anchor,
        role: role.connect_role(),
        crl,
        now,
        challenge: &challenge,
        signature: &sig,
        public: &key.public_key(),
    })
    .map_err(|_| HwKeyError::Corrupt("identity rejected".into()))?;
    Ok(cert)
}

/// Firma di presenza usata anche dal controllo periodico.
pub fn sign_presence_domain(key: &dyn Signer, message: &[u8]) -> Result<Vec<u8>, HwKeyError> {
    Ok(key.sign(Domain::PresenceChallenge, message)?)
}
