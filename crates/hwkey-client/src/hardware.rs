//! Interfaccia unica della chiave hardware per il nuovo collegamento.
//!
//! Due firme: `presence` (avvio, server, codice) e `approval` (Consenti / Collegati).
//! Sulla simulazione il tocco è un flag di prova. Sulla chiave PIV vera il tocco arriva dopo.

use crate::{HwKey, HwKeyError};
use ters_industry_core_crypto::{Domain, Signer};
use ters_industry_proto::{
    CertKind,
    cert::{Certificate, RevocationList, TrustAnchor},
    connect::{ConnectRole, LocalCheck, local_challenge_ok},
};

/// Compito chiesto alla chiave.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyDuty {
    /// Apertura e presenza della macchina, o della master dello stesso cliente.
    MachineOpen,
    /// Consenti del cliente.
    MachineConsent,
    /// Apertura e presenza del tecnico.
    TechOpen,
    /// Collegati del tecnico.
    TechConnect,
}

/// La chiave può fare solo i compiti del suo certificato.
pub fn duty_ok(kind: CertKind, duty: KeyDuty) -> Result<(), String> {
    let ok = match duty {
        KeyDuty::MachineOpen | KeyDuty::MachineConsent => {
            matches!(kind, CertKind::Machine | CertKind::Master)
        }
        KeyDuty::TechOpen | KeyDuty::TechConnect => kind == CertKind::Technician,
    };
    if ok {
        Ok(())
    } else {
        Err(
            "TERS Industry: questa chiave non può fare questo. / TERS Industry: this key cannot do that."
                .into(),
        )
    }
}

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

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn compiti_macchina_e_tecnico_separati() {
        duty_ok(CertKind::Machine, KeyDuty::MachineOpen).unwrap();
        duty_ok(CertKind::Machine, KeyDuty::MachineConsent).unwrap();
        duty_ok(CertKind::Master, KeyDuty::MachineConsent).unwrap();
        duty_ok(CertKind::Technician, KeyDuty::TechOpen).unwrap();
        duty_ok(CertKind::Technician, KeyDuty::TechConnect).unwrap();
        let err = duty_ok(CertKind::Technician, KeyDuty::MachineConsent).unwrap_err();
        assert!(err.contains("TERS Industry"), "{err}");
        assert!(duty_ok(CertKind::Machine, KeyDuty::TechConnect).is_err());
        assert!(duty_ok(CertKind::Administrator, KeyDuty::MachineOpen).is_err());
        assert!(duty_ok(CertKind::Administrator, KeyDuty::TechOpen).is_err());
    }
}
