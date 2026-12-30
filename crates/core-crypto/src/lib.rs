//! TERS Industry - nucleo crittografico.
//!
//! Tutte le firme TERS Industry sono ECDSA P-256 su SHA-256 calcolato sopra
//! `dominio || 0x00 || messaggio`. Il dominio impedisce di riusare una firma
//! in un contesto diverso (per esempio una firma di QR come certificato).
//! La firma usa l'hash già calcolato (prehash), come fanno le chiavi PIV.
#![forbid(unsafe_code)]

mod seal;
pub use seal::{open_sealed, seal_to};

use p256::ecdsa::signature::hazmat::{PrehashSigner, PrehashVerifier};
use p256::ecdsa::{Signature as EcdsaSignature, SigningKey, VerifyingKey};
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

/// Lunghezza di una chiave pubblica compressa SEC1.
pub const PUBLIC_KEY_LEN: usize = 33;
/// Lunghezza di una firma (r || s).
pub const SIGNATURE_LEN: usize = 64;
/// Lunghezza dei numeri casuali monouso.
pub const NONCE_LEN: usize = 16;

/// Errori del nucleo crittografico.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum CryptoError {
    /// Chiave pubblica non valida.
    #[error("invalid public key")]
    InvalidPublicKey,
    /// Chiave privata non valida.
    #[error("invalid private key")]
    InvalidSecretKey,
    /// Firma malformata o non corrispondente.
    #[error("invalid signature")]
    InvalidSignature,
    /// Il generatore casuale del sistema non risponde.
    #[error("system random generator unavailable")]
    Random,
    /// La chiave non ha potuto firmare (rimossa, bloccata, PIN errato...).
    #[error("signing failed: {0}")]
    Signing(String),
}

/// Contesto di una firma. Ogni contesto ha un'etichetta diversa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Domain {
    /// Certificato emesso dalla CA.
    Certificate,
    /// Elenco di revoca emesso dalla CA.
    RevocationList,
    /// Token del QR firmato dalla chiave del cliente.
    QrToken,
    /// Sfida periodica di presenza della chiave.
    PresenceChallenge,
    /// Login del tecnico sul centralino.
    TechLogin,
    /// Risposta del cliente («Accetta» o «Rifiuta») a una richiesta di sessione.
    SessionDecision,
    /// Legame tra il canale cifrato (exporter TLS) e la chiave hardware.
    ChannelBinding,
    /// Manifesto di un aggiornamento (chiave offline degli aggiornamenti).
    UpdateManifest,
    /// Chiusura di un registro di sessione (chiave di chi l'ha scritto).
    SessionLog,
    /// Firma periodica della catena del registro eventi.
    AuditSeal,
    /// Manifesto del pacchetto modelli di traduzione.
    ModelPackage,
    /// Firma di presenza o di approvazione sul nuovo collegamento.
    Connect,
    /// Biglietto di ripresa dopo un riavvio.
    ResumeTicket,
    /// Prova che la chiave madre è inserita sul PC del server.
    MotherPresence,
}

impl Domain {
    fn label(self) -> &'static [u8] {
        match self {
            Domain::Certificate => b"TERS-INDUSTRY/v2/certificate",
            Domain::RevocationList => b"TERS-INDUSTRY/v2/revocation-list",
            Domain::QrToken => b"TERS-INDUSTRY/v2/qr-token",
            Domain::PresenceChallenge => b"TERS-INDUSTRY/v2/presence-challenge",
            Domain::TechLogin => b"TERS-INDUSTRY/v2/tech-login",
            Domain::SessionDecision => b"TERS-INDUSTRY/v2/session-decision",
            Domain::ChannelBinding => b"TERS-INDUSTRY/v2/channel-binding",
            Domain::UpdateManifest => b"TERS-INDUSTRY/v2/update-manifest",
            Domain::SessionLog => b"TERS-INDUSTRY/v2/session-log",
            Domain::ModelPackage => b"TERS-INDUSTRY/v2/model-package",
            Domain::AuditSeal => b"TERS-INDUSTRY/v2/audit-seal",
            Domain::Connect => b"TERS-INDUSTRY/v2/connect",
            Domain::ResumeTicket => b"TERS-INDUSTRY/v2/resume-ticket",
            Domain::MotherPresence => b"TERS-INDUSTRY/v2/mother-presence",
        }
    }
}

/// Hash da firmare per un messaggio in un dominio.
pub fn prehash(domain: Domain, msg: &[u8]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(domain.label());
    h.update([0u8]);
    h.update(msg);
    h.finalize().into()
}

/// Chiave pubblica P-256.
#[derive(Clone, PartialEq, Eq)]
pub struct PublicKey(VerifyingKey);

impl std::fmt::Debug for PublicKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "PublicKey({})", hex(&self.key_id()))
    }
}

impl PublicKey {
    /// Legge una chiave SEC1 (compressa o no).
    pub fn from_sec1(bytes: &[u8]) -> Result<Self, CryptoError> {
        VerifyingKey::from_sec1_bytes(bytes)
            .map(PublicKey)
            .map_err(|_| CryptoError::InvalidPublicKey)
    }

    /// Chiave in forma SEC1 compressa (33 byte).
    pub fn to_sec1(&self) -> Vec<u8> {
        self.0.to_sec1_point(true).as_bytes().to_vec()
    }

    /// Identificativo breve: primi 8 byte di SHA-256 della chiave compressa.
    pub fn key_id(&self) -> [u8; 8] {
        let d: [u8; 32] = Sha256::digest(self.to_sec1()).into();
        let mut id = [0u8; 8];
        id.copy_from_slice(&d[..8]);
        id
    }

    /// Verifica una firma di 64 byte nel dominio indicato.
    pub fn verify(&self, domain: Domain, msg: &[u8], sig: &[u8]) -> Result<(), CryptoError> {
        let sig = EcdsaSignature::from_slice(sig).map_err(|_| CryptoError::InvalidSignature)?;
        // Si accettano solo firme in forma "low-S" per evitare la malleabilità.
        if sig.normalize_s() != sig {
            return Err(CryptoError::InvalidSignature);
        }
        self.0
            .verify_prehash(&prehash(domain, msg), &sig)
            .map_err(|_| CryptoError::InvalidSignature)
    }
}

/// Qualunque cosa sappia firmare: chiave PIV, chiave simulata, CA.
pub trait Signer {
    /// Chiave pubblica corrispondente.
    fn public_key(&self) -> PublicKey;
    /// Firma un hash già calcolato con [`prehash`]. Restituisce 64 byte low-S.
    fn sign_prehash(&self, digest: &[u8; 32]) -> Result<Vec<u8>, CryptoError>;

    /// Firma un messaggio in un dominio.
    fn sign(&self, domain: Domain, msg: &[u8]) -> Result<Vec<u8>, CryptoError> {
        self.sign_prehash(&prehash(domain, msg))
    }
}

/// Chiave privata in memoria. Usata per la simulazione e per la CA di sviluppo:
/// in produzione le chiavi private stanno solo nell'hardware.
pub struct SoftKey(SigningKey);

impl SoftKey {
    /// Genera una nuova chiave casuale.
    pub fn generate() -> Result<Self, CryptoError> {
        loop {
            let mut bytes = Zeroizing::new([0u8; 32]);
            getrandom::fill(bytes.as_mut()).map_err(|_| CryptoError::Random)?;
            if let Ok(k) = SigningKey::from_slice(bytes.as_ref()) {
                return Ok(SoftKey(k));
            }
        }
    }

    /// Ricostruisce la chiave dai 32 byte segreti.
    pub fn from_secret(bytes: &[u8]) -> Result<Self, CryptoError> {
        SigningKey::from_slice(bytes)
            .map(SoftKey)
            .map_err(|_| CryptoError::InvalidSecretKey)
    }

    /// I 32 byte segreti, cancellati dalla memoria quando escono di scope.
    pub fn secret(&self) -> Zeroizing<Vec<u8>> {
        Zeroizing::new(self.0.to_bytes().to_vec())
    }
}

impl Signer for SoftKey {
    fn public_key(&self) -> PublicKey {
        PublicKey(*self.0.verifying_key())
    }

    fn sign_prehash(&self, digest: &[u8; 32]) -> Result<Vec<u8>, CryptoError> {
        let sig: EcdsaSignature = self
            .0
            .sign_prehash(digest)
            .map_err(|e| CryptoError::Signing(e.to_string()))?;
        Ok(sig.normalize_s().to_bytes().to_vec())
    }
}

/// Numero casuale monouso di 128 bit.
pub fn random_nonce() -> Result<[u8; NONCE_LEN], CryptoError> {
    let mut n = [0u8; NONCE_LEN];
    getrandom::fill(&mut n).map_err(|_| CryptoError::Random)?;
    Ok(n)
}

/// Byte casuali dal generatore del sistema.
pub fn random_bytes(buf: &mut [u8]) -> Result<(), CryptoError> {
    getrandom::fill(buf).map_err(|_| CryptoError::Random)
}

/// SHA-256 semplice (per registri a catena e impronte).
pub fn sha256(data: &[u8]) -> [u8; 32] {
    Sha256::digest(data).into()
}

/// Scrive un file di chiave privata. Su Unix resta leggibile solo dal proprietario (`0600`).
pub fn write_secret_file(path: &std::path::Path, data: &[u8]) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(path)?;
        file.write_all(data)?;
        file.sync_all()?;
        drop(file);
        restrict_secret_file(path)
    }
    #[cfg(not(unix))]
    {
        std::fs::write(path, data)?;
        restrict_secret_file(path)
    }
}

/// Su Unix toglie lettura e scrittura a gruppo e altri. Su Windows non cambia le ACL.
pub fn restrict_secret_file(path: &std::path::Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = std::fs::metadata(path)?.permissions();
        perms.set_mode(0o600);
        std::fs::set_permissions(path, perms)?;
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
    Ok(())
}

/// Esadecimale minuscolo, per messaggi e nomi di file.
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn firma_e_verifica() {
        let k = SoftKey::generate().unwrap();
        let sig = k.sign(Domain::QrToken, b"ciao").unwrap();
        assert_eq!(sig.len(), SIGNATURE_LEN);
        k.public_key()
            .verify(Domain::QrToken, b"ciao", &sig)
            .unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn chiave_privata_solo_proprietario() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("ters-industry-secret-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("prova.key");
        write_secret_file(&path, b"segreto").unwrap();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn dominio_diverso_rifiutato() {
        let k = SoftKey::generate().unwrap();
        let sig = k.sign(Domain::QrToken, b"ciao").unwrap();
        assert_eq!(
            k.public_key().verify(Domain::Certificate, b"ciao", &sig),
            Err(CryptoError::InvalidSignature)
        );
    }

    #[test]
    fn messaggio_alterato_rifiutato() {
        let k = SoftKey::generate().unwrap();
        let sig = k.sign(Domain::QrToken, b"ciao").unwrap();
        assert!(
            k.public_key()
                .verify(Domain::QrToken, b"ciaO", &sig)
                .is_err()
        );
    }

    #[test]
    fn chiave_pubblica_andata_e_ritorno() {
        let k = SoftKey::generate().unwrap();
        let pk = k.public_key();
        let bytes = pk.to_sec1();
        assert_eq!(bytes.len(), PUBLIC_KEY_LEN);
        assert_eq!(PublicKey::from_sec1(&bytes).unwrap(), pk);
    }

    #[test]
    fn segreto_andata_e_ritorno() {
        let k = SoftKey::generate().unwrap();
        let k2 = SoftKey::from_secret(&k.secret()).unwrap();
        assert_eq!(k.public_key(), k2.public_key());
    }

    #[test]
    fn nonce_diversi() {
        assert_ne!(random_nonce().unwrap(), random_nonce().unwrap());
    }
}
