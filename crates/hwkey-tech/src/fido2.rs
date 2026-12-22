//! Apertura della chiave FIDO2 del tecnico.
//!
//! Oggi inoltra a [`crate::Fido2Key::open`], che rifiuta finché manca l'hardware.

pub use crate::Fido2Key;

/// Apre la chiave FIDO2.
pub fn open() -> Result<Fido2Key, crate::TechKeyError> {
    Fido2Key::open()
}
