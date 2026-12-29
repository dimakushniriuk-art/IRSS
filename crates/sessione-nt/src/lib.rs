//! Isolotto `unsafe` Windows: SID, DACL dei tubi, identità del processo connesso.
//!
//! Ogni blocco `unsafe` ha un commento SAFETY. Gli altri crate restano `forbid`.
//!
//! Nomi dei tubi:
//! - comandi rete/servizio: solo SYSTEM e `NT SERVICE\ters-industry-rete`
//! - chat: stesso, testi già decifrati verso il cliente su un tubo a parte
//! - stop: il cliente può chiedere solo «ferma»

#![cfg_attr(not(windows), forbid(unsafe_code))]

use thiserror::Error;

/// Account virtuale del processo di rete.
pub const ACCOUNT_RETE: &str = r"NT SERVICE\ters-industry-rete";
/// Nome del servizio di rete (coincide con l'account virtuale).
pub const NOME_SERVIZIO_RETE: &str = "ters-industry-rete";
/// Nome del servizio SYSTEM.
pub const NOME_SERVIZIO: &str = "ters-industry-servizio";

#[cfg(windows)]
fn super_nome_servizio() -> &'static str {
    NOME_SERVIZIO
}

/// Prefisso dei tubi named pipe.
pub const PREFISSO_TUBO: &str = r"\\.\pipe\TERS-Industry-";
/// Tubo comandi: solo SYSTEM e rete.
pub const TUBO_COMANDI: &str = r"\\.\pipe\TERS-Industry-comandi";
/// Tubo «ferma» del cliente.
pub const TUBO_FERMA: &str = r"\\.\pipe\TERS-Industry-ferma";
/// Tubo chat, solo testo.
pub const TUBO_CHAT: &str = r"\\.\pipe\TERS-Industry-chat";

/// Firma nei messaggi mouse di tocco o penna (`GetMessageExtraInfo`).
pub const MI_WP_SIGNATURE: u32 = 0xFF51_5700;

/// Vero se l'extra del messaggio viene da tocco o penna, non da un clic iniettato.
pub fn tocco_da_extra(extra: u32) -> bool {
    extra & 0xFFFF_FF00 == MI_WP_SIGNATURE
}

/// Errori dell'isolotto NT.
#[derive(Debug, Error)]
pub enum NtError {
    /// API disponibile solo su Windows.
    #[error("solo Windows")]
    SoloWindows,
    /// La funzione Windows ha fallito.
    #[error("windows: {0}")]
    Windows(String),
    /// Identità non ammessa sul tubo.
    #[error("identità rifiutata")]
    IdentitaRifiutata,
}

/// Chi è dall'altra parte del tubo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Identita {
    /// LocalSystem (servizio).
    System,
    /// `NT SERVICE\ters-industry-rete`.
    Rete,
    /// Processo nella sessione utente (programma del cliente).
    Cliente,
    /// Chiunque altro: si nega.
    Sconosciuto,
}

/// Comandi che possono arrivare su un tubo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComandoTubo {
    /// Stop richiesto dal cliente.
    Ferma,
    /// Qualsiasi altro comando (schermo, mouse, SAS, riavvio).
    Altro,
}

/// Testo di chat: lunghezza e frequenza limitate; niente comandi.
pub const CHAT_MAX_BYTE: usize = 4096;

/// Un frame di chat è solo testo UTF-8, niente prefisso di comando.
pub fn frame_chat_ok(bytes: &[u8]) -> bool {
    if bytes.is_empty() || bytes.len() > CHAT_MAX_BYTE {
        return false;
    }
    if bytes.starts_with(b"CMD:") || bytes.starts_with(b"SAS") || bytes.contains(&0) {
        return false;
    }
    std::str::from_utf8(bytes).is_ok()
}

/// Accetta il comando solo se l'identità è quella prevista. Altrimenti nega.
pub fn accetta_comando(chi: Identita, cmd: ComandoTubo) -> bool {
    matches!(
        (chi, cmd),
        (Identita::Cliente, ComandoTubo::Ferma)
            | (Identita::Rete, ComandoTubo::Ferma)
            | (Identita::Rete, ComandoTubo::Altro)
            | (Identita::System, _)
    )
}

#[cfg(windows)]
mod consenti_win;
#[cfg(windows)]
mod win;

#[cfg(windows)]
pub use consenti_win::{
    EsitoClick, Processo, attendi_processo, chiedi_consenti, ferma_processo, integrita_alta,
    integrita_corrente_alta, lancia_consenti_alto, manda_ferma, mostra_consenti, usb_da_cfg,
    usb_macchina_presente,
};
#[cfg(windows)]
pub use win::{
    Tubo, connetti_tubo, crea_tubo_solo, identita_corrente, in_program_files,
    installazione_ammessa, scrivibile_da_utenti, sddl_ferma, sddl_system_e_rete,
    servizio_installato, servizio_verificato, sid_corrente_e_system, sid_rete, tubo_presente,
};

#[cfg(not(windows))]
/// Su Unix il tubo NT non esiste.
pub fn crea_tubo_solo(_sddl: &str, _nome: &str) -> Result<(), NtError> {
    Err(NtError::SoloWindows)
}

#[cfg(not(windows))]
/// Su Unix l'account virtuale non esiste.
pub fn sid_rete() -> Result<String, NtError> {
    Err(NtError::SoloWindows)
}

#[cfg(not(windows))]
/// Su Unix l'installazione del servizio non esiste.
pub fn installazione_ammessa(_exe: &std::path::Path) -> Result<(), NtError> {
    Err(NtError::SoloWindows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cliente_non_manda_comandi() {
        assert!(!accetta_comando(Identita::Cliente, ComandoTubo::Altro));
        assert!(!accetta_comando(Identita::Sconosciuto, ComandoTubo::Altro));
        assert!(!accetta_comando(Identita::Sconosciuto, ComandoTubo::Ferma));
        assert!(accetta_comando(Identita::Cliente, ComandoTubo::Ferma));
        assert!(accetta_comando(Identita::Rete, ComandoTubo::Altro));
    }

    #[test]
    fn chat_solo_testo() {
        assert!(frame_chat_ok(b"ciao"));
        assert!(!frame_chat_ok(b""));
        assert!(!frame_chat_ok(b"CMD:sas"));
        assert!(!frame_chat_ok(&[0, 1, 2]));
        assert!(!frame_chat_ok(&vec![b'a'; CHAT_MAX_BYTE + 1]));
    }

    #[test]
    fn tocco_si_legge_dall_extra_windows() {
        assert!(tocco_da_extra(0xFF51_5780));
        assert!(tocco_da_extra(0xFF51_5700));
        assert!(!tocco_da_extra(0));
        assert!(!tocco_da_extra(1));
    }
}
