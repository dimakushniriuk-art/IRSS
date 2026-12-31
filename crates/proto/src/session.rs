//! Richiesta di sessione e risposta del cliente.

use crate::signed::{Signed, from_cbor, to_cbor};
use crate::{FORMAT_VERSION, ProtoError};
use serde::{Deserialize, Serialize};
use ters_industry_core_crypto::{Domain, PublicKey, Signer};

/// Profilo di accesso. Il cliente può solo ridurlo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    /// Vedere lo schermo (sempre vero in una sessione accettata).
    pub view: bool,
    /// Usare mouse e tastiera.
    pub control: bool,
    /// Trasferire file.
    pub files: bool,
}

impl Profile {
    /// Solo visualizzazione: il profilo predefinito.
    pub const VIEW_ONLY: Profile = Profile {
        view: true,
        control: false,
        files: false,
    };
    /// Tutto.
    pub const FULL: Profile = Profile {
        view: true,
        control: true,
        files: true,
    };

    /// Vero se `self` non concede nulla in più di `other`.
    pub fn is_within(&self, other: &Profile) -> bool {
        (!self.view || other.view)
            && (!self.control || other.control)
            && (!self.files || other.files)
    }

    /// Campo firmato della richiesta: vista, comandi, file.
    pub fn claim_field(self) -> String {
        format!(
            "{}{}{}",
            u8::from(self.view),
            u8::from(self.control),
            u8::from(self.files)
        )
    }

    /// Descrizione per l'utente.
    pub fn describe(&self) -> String {
        let mut parts = vec![];
        if self.view {
            parts.push("screen view");
        }
        if self.control {
            parts.push("mouse and keyboard control");
        }
        if self.files {
            parts.push("file transfer");
        }
        if parts.is_empty() {
            "no access".into()
        } else {
            parts.join(", ")
        }
    }
}

/// Risposta del cliente, firmata dalla chiave della macchina.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecisionBody {
    /// Versione del formato.
    pub v: u8,
    /// Richiesta a cui risponde.
    pub request_id: [u8; 16],
    /// ID macchina.
    pub machine: String,
    /// Vero = «Accetta».
    pub accept: bool,
    /// Profilo concesso (ignorato se rifiuta).
    pub profile: Profile,
    /// Lingua scelta dal cliente (es. "de").
    pub language: String,
    /// Momento della risposta (secondi Unix).
    pub at: u64,
}

/// Risposta firmata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedDecision(Signed);

impl SignedDecision {
    /// Il cliente firma la risposta con la sua chiave.
    pub fn sign(body: &DecisionBody, key: &dyn Signer) -> Result<Self, ProtoError> {
        Ok(SignedDecision(Signed::seal(
            body,
            Domain::SessionDecision,
            key,
        )?))
    }

    /// Verifica con la chiave della macchina.
    pub fn verify(&self, machine_key: &PublicKey) -> Result<DecisionBody, ProtoError> {
        let b: DecisionBody = self.0.open(Domain::SessionDecision, machine_key)?;
        if b.v != FORMAT_VERSION {
            return Err(ProtoError::Version(b.v));
        }
        Ok(b)
    }

    /// Richiesta dichiarata, non verificata.
    pub fn request_id_hint(&self) -> Result<[u8; 16], ProtoError> {
        Ok(self.0.peek::<DecisionBody>()?.request_id)
    }

    /// Macchina dichiarata, non verificata (per cercare il certificato).
    pub fn machine_hint(&self) -> Result<String, ProtoError> {
        Ok(self.0.peek::<DecisionBody>()?.machine)
    }

    /// Serializza in CBOR.
    pub fn to_bytes(&self) -> Result<Vec<u8>, ProtoError> {
        to_cbor(&self.0)
    }

    /// Legge da CBOR.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, ProtoError> {
        Ok(SignedDecision(from_cbor(bytes)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profili() {
        assert!(Profile::VIEW_ONLY.is_within(&Profile::FULL));
        assert!(!Profile::FULL.is_within(&Profile::VIEW_ONLY));
        let ctrl = Profile {
            view: true,
            control: true,
            files: false,
        };
        assert!(ctrl.is_within(&Profile::FULL));
        assert!(!Profile::FULL.is_within(&ctrl));
    }
}
