//! Involucro `[corpo, firma]` comune a tutti gli oggetti firmati.

use crate::ProtoError;
use ters_industry_core_crypto::{Domain, PublicKey, Signer};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Signed(
    #[serde(with = "serde_bytes")] pub(crate) Vec<u8>,
    #[serde(with = "serde_bytes")] pub(crate) Vec<u8>,
);

pub(crate) fn to_cbor<T: Serialize>(v: &T) -> Result<Vec<u8>, ProtoError> {
    let mut out = Vec::new();
    ciborium::into_writer(v, &mut out).map_err(|e| ProtoError::Encode(e.to_string()))?;
    Ok(out)
}

pub(crate) fn from_cbor<T: for<'de> Deserialize<'de>>(bytes: &[u8]) -> Result<T, ProtoError> {
    ciborium::from_reader(bytes).map_err(|e| ProtoError::Decode(e.to_string()))
}

impl Signed {
    pub(crate) fn seal<T: Serialize>(
        body: &T,
        domain: Domain,
        signer: &dyn Signer,
    ) -> Result<Self, ProtoError> {
        let bytes = to_cbor(body)?;
        let sig = signer.sign(domain, &bytes)?;
        Ok(Signed(bytes, sig))
    }

    /// Verifica la firma e solo dopo legge il corpo.
    pub(crate) fn open<T: for<'de> Deserialize<'de>>(
        &self,
        domain: Domain,
        key: &PublicKey,
    ) -> Result<T, ProtoError> {
        key.verify(domain, &self.0, &self.1)?;
        from_cbor(&self.0)
    }

    /// Legge il corpo senza verificare: solo per sapere chi dovrebbe averlo firmato.
    pub(crate) fn peek<T: for<'de> Deserialize<'de>>(&self) -> Result<T, ProtoError> {
        from_cbor(&self.0)
    }
}
