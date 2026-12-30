//! Isolotto `unsafe` Windows: SID, DACL dei tubi, identità del processo connesso.
//!
//! Ogni blocco `unsafe` ha un commento SAFETY. Gli altri crate restano `forbid`.
//!
//! Nomi dei tubi:
//! - comandi rete/servizio: solo SYSTEM e `NT SERVICE\ters-industry-rete`
//! - chat: stesso, testi già decifrati verso il cliente su un tubo a parte
//! - stop: il cliente può chiedere «avvia» e «ferma»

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
/// Tubo dell'aiuto elevato: solo SYSTEM e rete.
pub const TUBO_AIUTO: &str = r"\\.\pipe\TERS-Industry-aiuto";
/// Tubo dell'aiuto Winlogon: solo SYSTEM e rete.
pub const TUBO_AIUTO_WINLOGON: &str = r"\\.\pipe\TERS-Industry-aiuto-winlogon";

/// Tubo tra la finestra dell'IT e il servizio del server: solo SYSTEM e amministratori.
pub const TUBO_SERVER_IT: &str = r"\\.\pipe\TERS-Industry-server-it";

/// Desktop di input della console.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesktopInput {
    /// Desktop normale dell'utente.
    Default,
    /// Accesso, blocco o UAC.
    Winlogon,
    /// Non letto: non si indovina.
    Sconosciuto,
}

/// Vero se SoftwareSASGeneration consente i servizi (1 o 3).
pub fn sas_servizi_ammesso(valore: Option<u32>) -> bool {
    matches!(valore, Some(1) | Some(3))
}

/// Valore da scrivere in installazione. `None` = lasciare com'è.
pub fn sas_valore_installazione(attuale: Option<u32>) -> Option<u32> {
    match attuale {
        Some(1) | Some(3) => None,
        Some(2) => Some(3),
        _ => Some(1),
    }
}

/// Quale aiuto accendere. Desktop sconosciuto: nessuno.
pub fn quale_aiuto(desktop: DesktopInput) -> Option<DesktopInput> {
    match desktop {
        DesktopInput::Default | DesktopInput::Winlogon => Some(desktop),
        DesktopInput::Sconosciuto => None,
    }
}

/// Nome del desktop di input.
pub fn desktop_da_nome(nome: &str) -> DesktopInput {
    if nome.eq_ignore_ascii_case("Winlogon") {
        DesktopInput::Winlogon
    } else if nome.eq_ignore_ascii_case("Default") {
        DesktopInput::Default
    } else {
        DesktopInput::Sconosciuto
    }
}

/// Argomento degli aiuti e di Consenti: solo vedere, niente mouse né tastiera.
pub const SOLO_VISTA: &str = "--solo-vista";

/// Risposta alla finestra Consenti.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Risposta {
    /// Rifiuto, scadenza o clic non valido.
    No,
    /// Il tecnico può solo vedere lo schermo.
    SoloVista,
    /// Accesso completo.
    Completo,
}

impl Risposta {
    /// Codice di uscita del processo Consenti.
    pub fn codice(self) -> u8 {
        match self {
            Risposta::Completo => 0,
            Risposta::No => 1,
            Risposta::SoloVista => 3,
        }
    }

    /// Dal codice di uscita. Tutto ciò che non si conosce è un no. Con
    /// `solo_vista` l'accesso completo non esiste.
    pub fn da_codice(codice: u32, solo_vista: bool) -> Self {
        match codice {
            0 if !solo_vista => Risposta::Completo,
            3 => Risposta::SoloVista,
            _ => Risposta::No,
        }
    }

    /// Testo sul tubo dei comandi.
    pub fn testo(self) -> &'static str {
        match self {
            Risposta::Completo => "SI",
            Risposta::SoloVista => "VEDE",
            Risposta::No => "NO",
        }
    }

    /// Dal testo sul tubo dei comandi.
    pub fn da_testo(b: &[u8]) -> Self {
        match b {
            b"SI" => Risposta::Completo,
            b"VEDE" => Risposta::SoloVista,
            _ => Risposta::No,
        }
    }
}

/// Attesa predefinita della finestra Consenti, in secondi.
pub const CONSENTI_SECS_PREDEFINITO: u64 = 120;
/// Minimo e massimo di `consenti-secs`.
pub const CONSENTI_SECS_MIN: u64 = 30;
/// Massimo di `consenti-secs`.
pub const CONSENTI_SECS_MAX: u64 = 600;

/// Legge `consenti-secs` dal testo del file di configurazione.
/// Valore assente, non numerico o fuori intervallo: 120 secondi.
pub fn consenti_secs_da_testo(testo: &str) -> u64 {
    for line in testo.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some(v) = line.strip_prefix("consenti-secs") else {
            continue;
        };
        let v = v.trim().trim_start_matches('=').trim();
        if let Ok(n) = v.parse::<u64>()
            && (CONSENTI_SECS_MIN..=CONSENTI_SECS_MAX).contains(&n)
        {
            return n;
        }
        return CONSENTI_SECS_PREDEFINITO;
    }
    CONSENTI_SECS_PREDEFINITO
}

/// Secondi di attesa Consenti dal file accanto all'eseguibile.
pub fn consenti_secs_da_cfg(exe: &std::path::Path) -> u64 {
    let Some(dir) = exe.parent() else {
        return CONSENTI_SECS_PREDEFINITO;
    };
    let cfg = dir.join("ters-industry-servizio.cfg");
    match std::fs::read_to_string(cfg) {
        Ok(t) => consenti_secs_da_testo(&t),
        Err(_) => CONSENTI_SECS_PREDEFINITO,
    }
}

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

/// Tipo: codice di assistenza. Non è testo di chat.
pub const MSG_CODICE: u8 = 1;
/// Tipo: nome verificato del tecnico.
pub const MSG_NOME: u8 = 2;
/// Tipo: messaggio di chat.
pub const MSG_CHAT: u8 = 3;
/// Tipo: aggiornamento schermo dall'aiuto.
pub const MSG_SCHERMO: u8 = 4;
/// Tipo: comando mouse o tastiera verso l'aiuto.
pub const MSG_COMANDO: u8 = 5;
/// Tipo: la rete ha posto per un'immagine (1 byte: intera sì/no, 4 byte: bit al secondo).
pub const MSG_VAI: u8 = 6;
/// Tipo: schermo scelto dal tecnico (4 byte).
pub const MSG_SCEGLI: u8 = 7;
/// Tipo: alzare tasti e pulsanti rimasti premuti.
pub const MSG_LASCIA: u8 = 8;
/// Tipo: elenco degli schermi, dall'aiuto.
pub const MSG_MONITOR: u8 = 9;
/// Tipo: l'immagine chiesta è finita, anche se non c'era nulla di nuovo.
pub const MSG_FATTO: u8 = 10;
/// Tipo: voce della sessione tra rete e programma del cliente.
pub const MSG_CANALE: u8 = 11;
/// Massimo del corpo (tipo + dati) sul tubo a byte.
pub const TUBO_MSG_MAX: usize = 16 * 1024;
/// Massimo di un messaggio schermo o comando sul tubo dell'aiuto.
pub const AIUTO_MSG_MAX: usize = (4 << 20) + 64;

/// Mette lunghezza, tipo e dati. Il tubo può unire o spezzare i byte.
pub fn incornicia_tubo(tipo: u8, payload: &[u8]) -> Result<Vec<u8>, &'static str> {
    incornicia_con_max(tipo, payload, TUBO_MSG_MAX)
}

/// Come [`incornicia_tubo`], con il tetto del tubo aiuto.
pub fn incornicia_aiuto(tipo: u8, payload: &[u8]) -> Result<Vec<u8>, &'static str> {
    incornicia_con_max(tipo, payload, AIUTO_MSG_MAX)
}

fn incornicia_con_max(tipo: u8, payload: &[u8], max: usize) -> Result<Vec<u8>, &'static str> {
    if payload.len() > max.saturating_sub(1) {
        return Err("messaggio tubo troppo lungo");
    }
    let n = (1 + payload.len()) as u32;
    let mut out = Vec::with_capacity(4 + n as usize);
    out.extend_from_slice(&n.to_le_bytes());
    out.push(tipo);
    out.extend_from_slice(payload);
    Ok(out)
}

/// Ricompone i messaggi da un tubo a byte.
#[derive(Debug)]
pub struct AssemblaTubo {
    buf: Vec<u8>,
    max: usize,
}

impl Default for AssemblaTubo {
    fn default() -> Self {
        Self {
            buf: Vec::new(),
            max: TUBO_MSG_MAX,
        }
    }
}

impl AssemblaTubo {
    /// Assemblatore del tubo aiuto, con messaggi schermo più lunghi.
    pub fn aiuto() -> Self {
        Self {
            buf: Vec::new(),
            max: AIUTO_MSG_MAX,
        }
    }

    /// Aggiunge i byte appena letti.
    pub fn push(&mut self, bytes: &[u8]) {
        self.buf.extend_from_slice(bytes);
    }

    /// Prossimo messaggio completo, se c'è.
    pub fn prossimo(&mut self) -> Result<Option<(u8, Vec<u8>)>, &'static str> {
        if self.buf.len() < 4 {
            return Ok(None);
        }
        let mut len = [0u8; 4];
        len.copy_from_slice(&self.buf[..4]);
        let n = u32::from_le_bytes(len) as usize;
        if n == 0 || n > self.max {
            return Err("messaggio tubo non valido");
        }
        if self.buf.len() < 4 + n {
            return Ok(None);
        }
        let tipo = self.buf[4];
        let payload = self.buf[5..4 + n].to_vec();
        self.buf.drain(..4 + n);
        Ok(Some((tipo, payload)))
    }
}

/// Un comando verso l'aiuto: solo tipi schermo/comando, niente percorso né SAS.
pub fn comando_aiuto_ok(tipo: u8, payload: &[u8]) -> bool {
    if tipo != MSG_COMANDO {
        return false;
    }
    if payload.is_empty() || payload.len() > 1024 {
        return false;
    }
    // Un evento vero è una mappa CBOR: dentro può esserci qualunque testo da
    // scrivere, anche un percorso. Tutto il resto non deve somigliare a un ordine.
    if payload[0] == 0xA1 {
        return true;
    }
    if payload.windows(2).any(|w| w == b":\\" || w == b":/") {
        return false;
    }
    let testo = String::from_utf8_lossy(payload);
    if testo.contains("SAS") || testo.contains("esegui") || testo.contains("\\\\") {
        return false;
    }
    true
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

mod cartelle;
pub use cartelle::*;
#[cfg(windows)]
mod consenti_win;
#[cfg(windows)]
mod sas_win;
#[cfg(windows)]
mod win;
#[cfg(windows)]
mod winlogon_win;

#[cfg(windows)]
pub use sas_win::{
    applica_sas, prepara_sas_installazione, riavvia_windows, ripristina_sas, sas_politica_letta,
};
#[cfg(windows)]
pub use winlogon_win::{StatoWinlogon, desktop_input, stato_winlogon};

#[cfg(windows)]
pub use consenti_win::{
    EsitoClick, Processo, attendi_processo, attendi_processo_finche, chiedi_consenti,
    chiedi_riavvio, chiedi_ripresa, chiedi_sas, ferma_processo, integrita_alta,
    integrita_corrente_alta, lancia_aiuto_alto, lancia_aiuto_winlogon, lancia_consenti_alto,
    lancia_rilascio, manda_avvia, manda_ferma, mostra_consenti, usb_da_cfg, usb_macchina_presente,
};
#[cfg(windows)]
pub use win::{
    Tubo, connetti_tubo, connetti_tubo_senza_delega, crea_tubo, crea_tubo_primo, crea_tubo_solo,
    identita_corrente, in_program_files, installazione_ammessa, scrivibile_da_utenti, sddl_aiuto,
    sddl_ferma, sddl_system_e_rete, servizio_installato, servizio_verificato,
    sid_corrente_e_system, sid_rete, tubo_presente,
};

#[cfg(not(windows))]
/// Su Unix il desktop di input non si legge.
pub fn desktop_input() -> DesktopInput {
    DesktopInput::Sconosciuto
}

#[cfg(not(windows))]
/// Su Unix Ctrl+Alt+Canc remoto non esiste.
pub fn chiedi_sas() -> Result<&'static str, NtError> {
    Err(NtError::SoloWindows)
}

#[cfg(not(windows))]
/// Su Unix il riavvio assistito non esiste.
pub fn chiedi_riavvio(
    _sessione: &str,
    _tecnico: &str,
    _macchina: &str,
) -> Result<&'static str, NtError> {
    Err(NtError::SoloWindows)
}

#[cfg(not(windows))]
/// Su Unix la ripresa non esiste.
pub fn chiedi_ripresa(_tecnico: &str, _macchina: &str) -> Result<&'static str, NtError> {
    Err(NtError::SoloWindows)
}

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
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn risposta_di_consenti() {
        for r in [Risposta::No, Risposta::SoloVista, Risposta::Completo] {
            assert_eq!(Risposta::da_codice(u32::from(r.codice()), false), r);
            assert_eq!(Risposta::da_testo(r.testo().as_bytes()), r);
        }
        assert_eq!(Risposta::da_codice(0, true), Risposta::No);
        assert_eq!(Risposta::da_codice(0xC000_0005, false), Risposta::No);
        assert_eq!(Risposta::da_testo(b""), Risposta::No);
    }

    #[test]
    fn sas_politica() {
        assert!(!sas_servizi_ammesso(None));
        assert!(!sas_servizi_ammesso(Some(0)));
        assert!(sas_servizi_ammesso(Some(1)));
        assert!(!sas_servizi_ammesso(Some(2)));
        assert!(sas_servizi_ammesso(Some(3)));
        assert_eq!(sas_valore_installazione(Some(1)), None);
        assert_eq!(sas_valore_installazione(Some(3)), None);
        assert_eq!(sas_valore_installazione(Some(2)), Some(3));
        assert_eq!(sas_valore_installazione(Some(0)), Some(1));
        assert_eq!(sas_valore_installazione(None), Some(1));
    }

    #[test]
    fn desktop_e_aiuto() {
        assert_eq!(desktop_da_nome("Winlogon"), DesktopInput::Winlogon);
        assert_eq!(desktop_da_nome("Default"), DesktopInput::Default);
        assert_eq!(desktop_da_nome("Screen-saver"), DesktopInput::Sconosciuto);
        assert_eq!(
            quale_aiuto(DesktopInput::Winlogon),
            Some(DesktopInput::Winlogon)
        );
        assert_eq!(quale_aiuto(DesktopInput::Sconosciuto), None);
    }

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
    fn tubo_ricompone_messaggi_spezzati_o_uniti() {
        let Ok(a) = incornicia_tubo(MSG_CODICE, b"K7M4X9PR") else {
            panic!("codice");
        };
        let Ok(b) = incornicia_tubo(MSG_CHAT, b"CODICE non e un tipo") else {
            panic!("chat");
        };
        let mut asm = AssemblaTubo::default();
        asm.push(&a[..3]);
        assert!(matches!(asm.prossimo(), Ok(None)));
        asm.push(&a[3..]);
        asm.push(&b);
        match asm.prossimo() {
            Ok(Some((t1, p1))) => {
                assert_eq!(t1, MSG_CODICE);
                assert_eq!(p1, b"K7M4X9PR");
            }
            other => panic!("primo: {other:?}"),
        }
        match asm.prossimo() {
            Ok(Some((t2, p2))) => {
                assert_eq!(t2, MSG_CHAT);
                assert_eq!(p2, b"CODICE non e un tipo");
            }
            other => panic!("secondo: {other:?}"),
        }
        assert!(matches!(asm.prossimo(), Ok(None)));
    }

    #[test]
    fn tocco_si_legge_dall_extra_windows() {
        assert!(tocco_da_extra(0xFF51_5780));
        assert!(tocco_da_extra(0xFF51_5700));
        assert!(!tocco_da_extra(0));
        assert!(!tocco_da_extra(1));
    }

    #[test]
    fn consenti_secs_predefinito_e_modificabile() {
        assert_eq!(consenti_secs_da_testo(""), CONSENTI_SECS_PREDEFINITO);
        assert_eq!(
            consenti_secs_da_testo("usb = C:\\chiave\n"),
            CONSENTI_SECS_PREDEFINITO
        );
        assert_eq!(consenti_secs_da_testo("consenti-secs = 180\n"), 180);
        assert_eq!(
            consenti_secs_da_testo("consenti-secs = 10\n"),
            CONSENTI_SECS_PREDEFINITO
        );
        assert_eq!(
            consenti_secs_da_testo("consenti-secs = 900\n"),
            CONSENTI_SECS_PREDEFINITO
        );
        assert_eq!(
            consenti_secs_da_testo("consenti-secs = abc\n"),
            CONSENTI_SECS_PREDEFINITO
        );
    }

    #[test]
    fn comando_aiuto_accetta_e_rifiuta() {
        assert!(comando_aiuto_ok(MSG_COMANDO, b"cbor-ok"));
        assert!(!comando_aiuto_ok(MSG_CHAT, b"cbor-ok"));
        assert!(!comando_aiuto_ok(MSG_COMANDO, b""));
        assert!(!comando_aiuto_ok(MSG_COMANDO, b"SAS"));
        assert!(!comando_aiuto_ok(MSG_COMANDO, br"C:\Windows\notepad.exe"));
        assert!(!comando_aiuto_ok(MSG_COMANDO, b"esegui calc"));
        assert!(!comando_aiuto_ok(MSG_CHAT, &[0xA1, 1, 2]));
        let lungo = vec![b'a'; 1025];
        assert!(!comando_aiuto_ok(MSG_COMANDO, &lungo));
    }

    #[test]
    fn assembla_aiuto_tiene_un_fotogramma() {
        let payload = vec![7u8; 20_000];
        let Ok(frame) = incornicia_aiuto(MSG_SCHERMO, &payload) else {
            panic!("incornicia");
        };
        assert!(incornicia_tubo(MSG_SCHERMO, &payload).is_err());
        let mut asm = AssemblaTubo::aiuto();
        asm.push(&frame);
        match asm.prossimo() {
            Ok(Some((t, p))) => {
                assert_eq!(t, MSG_SCHERMO);
                assert_eq!(p, payload);
            }
            other => panic!("{other:?}"),
        }
    }
}
