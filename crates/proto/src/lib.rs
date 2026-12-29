//! TERS Industry - formati del protocollo: certificati, elenco di revoca, token del QR.
//!
//! Tutti i formati sono CBOR. Ogni oggetto firmato è `[corpo, firma]`, dove
//! `corpo` sono i byte CBOR esatti che sono stati firmati: la verifica non
//! dipende mai da una nuova serializzazione.
#![forbid(unsafe_code)]

pub mod api;
pub mod base45;
pub mod cert;
pub mod connect;
pub mod nonce;
pub mod party;
pub mod qr;
pub mod session;
pub mod session_log;

mod signed;

pub use api::{
    ApiRequest, ApiResponse, ApiState, ConnectWait, PendingConnectView, PendingView, SecretCode,
};
pub use cert::{
    CertBody, CertKind, Certificate, Env, RevocationBody, RevocationList, TrustAnchor,
    ambiente_del_programma, chiave_di_prova_ammessa, chiave_di_prova_per_ambiente,
    laboratorio_ammesso, laboratorio_per_ambiente, radice_da_bytes, radice_del_programma,
    radice_per_ambiente, testo_rifiuto_laboratorio,
};
pub use connect::{
    CodeBook, CodePart, CodePolicy, CodeRecord, CodeState, ConnectClaim, ConnectError, ConnectRole,
    ConsentGrant, LocalCheck, SecretBytes, local_challenge_ok,
};
pub use nonce::NonceStore;
pub use party::{
    INVITE_CTRL_PREFIX, INVITE_PREFIX, MAX_CONNECT_TECHS, MAX_TECHS, Participant, PartyOp,
    PartyView, invite_ctrl, invite_from_ctrl, invite_from_text, invite_to_text,
};
pub use qr::{QrPayload, QrPolicy, SignedQr, TEXT_PREFIX, VerifiedQr};
pub use session::{DecisionBody, Profile, SignedDecision};
pub use session_log::{LogEvent, SealedLog, SessionLog};

/// Versione dei formati.
pub const FORMAT_VERSION: u8 = 1;

/// Errori di formato e di verifica.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ProtoError {
    /// Dati CBOR non leggibili.
    #[error("invalid data: {0}")]
    Decode(String),
    /// Errore di serializzazione.
    #[error("serialization failed: {0}")]
    Encode(String),
    /// Versione del formato non supportata.
    #[error("unsupported version {0}")]
    Version(u8),
    /// Errore crittografico.
    #[error(transparent)]
    Crypto(#[from] ters_industry_core_crypto::CryptoError),
    /// Certificato emesso da un'altra CA.
    #[error("certificate not issued by this CA")]
    WrongIssuer,
    /// Ambiente (sviluppo/produzione) diverso da quello atteso.
    #[error("wrong environment: certificate is {found:?}, expected {expected:?}")]
    WrongEnv {
        /// Ambiente del certificato.
        found: cert::Env,
        /// Ambiente della CA di fiducia.
        expected: cert::Env,
    },
    /// Tipo di certificato non adatto all'uso.
    #[error("wrong certificate type")]
    WrongKind,
    /// Certificato non ancora valido o scaduto.
    #[error("certificate outside its validity period")]
    CertExpired,
    /// Certificato revocato.
    #[error("certificate revoked")]
    Revoked,
    /// Persona, dispositivo e certificato non sono distinti, o manca l'identificativo.
    #[error("person, device and certificate must be distinct")]
    BadIdentity,
    /// Elenco di revoca troppo vecchio.
    #[error("revocation list expired: an updated list is required")]
    StaleRevocationList,
    /// Il QR appartiene a un'altra macchina.
    #[error("QR does not match the machine certificate")]
    MachineMismatch,
    /// QR scaduto o con orari impossibili.
    #[error("QR expired or not yet valid")]
    QrExpired,
    /// QR con validità più lunga del consentito.
    #[error("QR lifetime too long")]
    QrLifetime,
    /// QR già usato.
    #[error("QR already used")]
    Replay,
    /// Impossibile salvare il registro: per sicurezza si rifiuta.
    #[error("log not writable: {0}")]
    Storage(String),
}

/// Segna che questo programma è aperto. L'aggiornamento lo legge.
pub fn marca_in_esecuzione() {
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let _ = std::fs::write(dir.join("in-esecuzione"), std::process::id().to_string());
    }
}

/// Una versione è un nome semplice: niente percorsi, niente cartelle superiori.
fn nome_versione_valido(ver: &str) -> bool {
    !ver.is_empty()
        && ver.len() <= 64
        && !ver.starts_with('.')
        && !ver.contains("..")
        && ver
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+'))
}

#[cfg(test)]
mod prove_versione {
    use super::nome_versione_valido;

    #[test]
    fn versione_con_percorso_si_rifiuta() {
        for buona in ["1.2.3", "0.0.0-prova_1", "2026.12+a"] {
            assert!(nome_versione_valido(buona), "{buona}");
        }
        for cattiva in [
            "", "..", "../x", r"..\x", "a/b", r"C:\x", "1..2", ".x", "a b",
        ] {
            assert!(!nome_versione_valido(cattiva), "{cattiva}");
        }
    }
}

/// Se `attiva.txt` indica un'altra cartella, riavvia da lì.
pub fn segui_versione_attiva() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let Some(dir) = exe.parent() else {
        return;
    };
    let roots = [dir.to_path_buf(), dir.parent().unwrap_or(dir).to_path_buf()];
    for root in roots {
        let Ok(ver) = std::fs::read_to_string(root.join("attiva.txt")) else {
            continue;
        };
        let ver = ver.trim();
        if !nome_versione_valido(ver) {
            continue;
        }
        let Some(name) = exe.file_name() else {
            return;
        };
        let target = root.join("versioni").join(ver).join(name);
        if target.is_file() && target != exe {
            let args: Vec<String> = std::env::args().skip(1).collect();
            let _ = std::process::Command::new(&target).args(args).spawn();
            std::process::exit(0);
        }
        return;
    }
}
