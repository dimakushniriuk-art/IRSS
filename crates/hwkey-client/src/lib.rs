//! TERS Industry - chiave hardware del cliente.
//!
//! Tutto il codice passa dall'interfaccia [`HwKey`]. Implementazioni:
//! - `sim` (feature `sim-usb`): chiavetta USB normale che simula la chiave.
//!   La chiave privata è un file e si può copiare: **solo sviluppo**.
//! - `piv`: chiave PIV P-256, senza marca (interfaccia pronta; hardware dopo).
#![forbid(unsafe_code)]

#[cfg(all(feature = "sim-usb", not(debug_assertions)))]
compile_error!(
    "La feature `sim-usb` è vietata nei rilasci: le chiavi simulate non danno nessuna protezione."
);

use ters_industry_core_crypto::{CryptoError, Signer};

pub mod hardware;
pub mod install;
pub mod macchina;
pub mod piv;

#[cfg(feature = "sim-usb")]
pub mod sim;

pub use hardware::{HardwareKey, KeyDuty, KeyRole, duty_ok, local_startup_check};
pub use install::InstallIdentity;
pub use macchina::ChiaveMacchina;

/// Nome della cartella della simulazione, anche senza la feature.
pub fn sim_dir_name() -> &'static str {
    "TERS-INDUSTRY-SIM"
}

/// Errori delle chiavi hardware.
#[derive(Debug, thiserror::Error)]
pub enum HwKeyError {
    /// Nessuna chiave inserita.
    #[error("insert the support key")]
    NotPresent,
    /// PIN errato.
    #[error("wrong PIN")]
    WrongPin,
    /// Dati della chiave illeggibili.
    #[error("key not readable: {0}")]
    Corrupt(String),
    /// Errore di lettura o scrittura.
    #[error("key access error: {0}")]
    Io(#[from] std::io::Error),
    /// Errore crittografico.
    #[error(transparent)]
    Crypto(#[from] CryptoError),
}

/// Chiave hardware del cliente: firma dentro il dispositivo e sa dire se è inserita.
pub trait HwKey: Signer {
    /// Numero di serie del dispositivo.
    fn serial(&self) -> &str;
    /// Vero se il dispositivo è ancora collegato.
    fn is_present(&self) -> bool;
    /// Vero se è una simulazione (mai accettata in produzione).
    fn is_simulated(&self) -> bool;
}

/// Prova di presenza: la chiave firma una sfida casuale e la firma viene verificata.
/// Più forte che leggere il numero di serie, che si può falsificare.
pub fn presence_check(key: &dyn HwKey) -> Result<(), HwKeyError> {
    use ters_industry_core_crypto::{Domain, random_nonce};
    ters_industry_proto::chiave_di_prova_ammessa(key.is_simulated())
        .map_err(HwKeyError::Corrupt)?;
    if !key.is_present() {
        return Err(HwKeyError::NotPresent);
    }
    let challenge = random_nonce()?;
    let sig = key.sign(Domain::PresenceChallenge, &challenge)?;
    key.public_key()
        .verify(Domain::PresenceChallenge, &challenge, &sig)?;
    Ok(())
}
