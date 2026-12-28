//! Token del QR: firmato dalla chiave del cliente, monouso, valido pochi minuti.

use crate::cert::{CertKind, Certificate, RevocationList, TrustAnchor};
use crate::signed::{Signed, from_cbor, to_cbor};
use crate::{FORMAT_VERSION, NonceStore, ProtoError, base45};
use data_encoding::BASE32_NOPAD;
use ters_industry_core_crypto::{Domain, NONCE_LEN, Signer, random_nonce};
use serde::{Deserialize, Serialize};

/// Prefisso della forma testuale, per riconoscere un codice TERS Industry a colpo d'occhio.
pub const TEXT_PREFIX: &str = "IRSS1-";

/// Contenuto del QR. Serializzato come array CBOR `[v, m, n, iat, exp]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QrPayload(
    /// Versione del formato.
    pub u8,
    /// ID macchina.
    pub String,
    /// Numero casuale monouso di 128 bit.
    #[serde(with = "serde_bytes")]
    pub Vec<u8>,
    /// Creazione (secondi Unix).
    pub u64,
    /// Scadenza (secondi Unix).
    pub u64,
);

impl QrPayload {
    /// ID macchina.
    pub fn machine(&self) -> &str {
        &self.1
    }
    /// Creazione.
    pub fn issued_at(&self) -> u64 {
        self.3
    }
    /// Scadenza.
    pub fn expires_at(&self) -> u64 {
        self.4
    }
}

/// Regole di validità applicate dal server.
#[derive(Debug, Clone, Copy)]
pub struct QrPolicy {
    /// Durata massima tra creazione e scadenza (secondi).
    pub max_lifetime: u64,
    /// Tolleranza sull'orologio della macchina (secondi).
    pub clock_skew: u64,
}

impl Default for QrPolicy {
    fn default() -> Self {
        QrPolicy {
            max_lifetime: 600,
            clock_skew: 120,
        }
    }
}

/// QR firmato.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedQr(Signed);

/// Risultato di una verifica riuscita.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedQr {
    /// Contenuto del QR.
    pub payload: QrPayload,
    /// Certificato della macchina verificato.
    pub machine: crate::CertBody,
}

impl SignedQr {
    /// Crea e firma un QR con la chiave del cliente.
    pub fn create(
        machine_id: &str,
        now: u64,
        lifetime: u64,
        key: &dyn Signer,
    ) -> Result<Self, ProtoError> {
        let payload = QrPayload(
            FORMAT_VERSION,
            machine_id.to_owned(),
            random_nonce()?.to_vec(),
            now,
            now.saturating_add(lifetime),
        );
        Ok(SignedQr(Signed::seal(&payload, Domain::QrToken, key)?))
    }

    /// Forma testuale da incollare (base32 con prefisso).
    pub fn to_text(&self) -> Result<String, ProtoError> {
        Ok(format!(
            "{TEXT_PREFIX}{}",
            BASE32_NOPAD.encode(&to_cbor(&self.0)?)
        ))
    }

    /// Forma per il QR (base45, modo alfanumerico).
    pub fn to_qr_string(&self) -> Result<String, ProtoError> {
        Ok(base45::encode(&to_cbor(&self.0)?))
    }

    /// Legge la forma testuale o la forma QR.
    pub fn parse(input: &str) -> Result<Self, ProtoError> {
        let s = input.trim();
        let bytes = if let Some(rest) = s.strip_prefix(TEXT_PREFIX) {
            let clean: String = rest.chars().filter(|c| !c.is_whitespace()).collect();
            BASE32_NOPAD
                .decode(clean.to_ascii_uppercase().as_bytes())
                .map_err(|e| ProtoError::Decode(e.to_string()))?
        } else {
            base45::decode(s).ok_or_else(|| ProtoError::Decode("invalid base45".into()))?
        };
        Ok(SignedQr(from_cbor(&bytes)?))
    }

    /// ID macchina dichiarato nel QR, **non verificato**: serve solo a cercare
    /// il certificato della macchina prima della verifica.
    pub fn machine_hint(&self) -> Result<String, ProtoError> {
        let p: QrPayload = self.0.peek()?;
        Ok(p.1)
    }

    /// Contenuto del QR **non verificato** (macchina, scadenza): serve solo
    /// all'interfaccia del tecnico per un primo controllo prima dell'invio.
    /// La verifica vera la fa il centralino.
    pub fn payload_unverified(&self) -> Result<QrPayload, ProtoError> {
        self.0.peek()
    }

    /// Verifica completa lato server. Il numero casuale viene registrato solo
    /// se tutti gli altri controlli sono passati.
    pub fn verify(
        &self,
        machine_cert: &Certificate,
        anchor: &TrustAnchor,
        crl: &RevocationList,
        now: u64,
        policy: QrPolicy,
        nonces: &mut NonceStore,
    ) -> Result<VerifiedQr, ProtoError> {
        let machine = machine_cert.verify(anchor, CertKind::Machine, crl, now)?;
        let key = Certificate::subject_key(&machine)?;
        let payload: QrPayload = self.0.open(Domain::QrToken, &key)?;
        if payload.0 != FORMAT_VERSION {
            return Err(ProtoError::Version(payload.0));
        }
        if payload.machine() != machine.subject {
            return Err(ProtoError::MachineMismatch);
        }
        let (iat, exp) = (payload.issued_at(), payload.expires_at());
        if exp <= iat || exp - iat > policy.max_lifetime {
            return Err(ProtoError::QrLifetime);
        }
        if now.saturating_add(policy.clock_skew) < iat
            || now > exp.saturating_add(policy.clock_skew)
        {
            return Err(ProtoError::QrExpired);
        }
        let nonce: [u8; NONCE_LEN] = payload
            .2
            .as_slice()
            .try_into()
            .map_err(|_| ProtoError::Decode("nonce length is wrong".into()))?;
        match nonces.insert(nonce, exp.saturating_add(policy.clock_skew), now) {
            Ok(true) => {}
            Ok(false) => return Err(ProtoError::Replay),
            Err(e) => return Err(ProtoError::Storage(e.to_string())),
        }
        Ok(VerifiedQr { payload, machine })
    }
}
