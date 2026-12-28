//! Sessione condivisa: fino a 10 tecnici sulla stessa macchina.
//!
//! Il primo tecnico apre la sessione con il QR e l'«Accetta». Gli altri
//! entrano con un invito, un nuovo «Accetta» e sola visione. Un solo
//! gettone di comando: richiesta, passaggio, rilascio.

use serde::{Deserialize, Serialize};

/// Massimo di tecnici nella stessa sessione (primo compreso).
pub const MAX_TECHS: usize = 10;

/// Tecnici insieme nel nuovo collegamento. Valore proposto dalla specifica.
pub const MAX_CONNECT_TECHS: usize = 3;

/// Prefisso del codice di invito sul canale cifrato (`InviteCode`).
pub const INVITE_CTRL_PREFIX: &[u8] = b"TERS-INDUSTRY-INVITE:";

/// Codice di invito da mandare sul canale cifrato.
pub fn invite_ctrl(code: &str) -> Vec<u8> {
    let mut out = INVITE_CTRL_PREFIX.to_vec();
    out.extend_from_slice(code.as_bytes());
    out
}

/// Legge il codice di invito da un messaggio di controllo.
pub fn invite_from_ctrl(bytes: &[u8]) -> Option<String> {
    let rest = bytes.strip_prefix(INVITE_CTRL_PREFIX)?;
    let code = std::str::from_utf8(rest).ok()?.trim();
    if code.is_empty() {
        None
    } else {
        Some(code.to_string())
    }
}

/// Prefisso del codice di invito (testo).
pub const INVITE_PREFIX: &str = "IRSSJ-";

/// Un partecipante visto da macchina, tecnici e console.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Participant {
    /// Nome del tecnico, dal certificato.
    pub name: String,
    /// Ruolo o azienda.
    pub org: String,
    /// ID della sua sessione sul relay (il primo coincide con la stanza).
    pub session_id: [u8; 16],
    /// Ha il gettone di comando.
    pub command: bool,
    /// Solo visione (sempre vero all'ingresso di un invitato).
    pub view_only: bool,
}

/// Elenco della stanza.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartyView {
    /// ID della stanza (sessione del primo tecnico).
    pub room: [u8; 16],
    /// Macchina.
    pub machine: String,
    /// Chi ha il gettone, se qualcuno.
    pub commander: Option<String>,
    /// Tecnici presenti o invitati e già accettati.
    pub participants: Vec<Participant>,
    /// Nuovo collegamento: tutti lavorano insieme, senza gettone.
    #[serde(default)]
    pub together: bool,
}

/// Azione sul gettone o sui partecipanti.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PartyOp {
    /// Chiede il gettone (resta in sola visione finché non viene dato).
    RequestCommand,
    /// Il detentore passa il gettone a un collega.
    PassCommand {
        /// Nome del collega.
        to: String,
    },
    /// Il detentore rilascia il gettone: nessuno comanda.
    ReleaseCommand,
    /// L'operatore toglie il comando a chi lo ha.
    RevokeCommand,
    /// L'operatore dà il gettone a un tecnico che l'ha chiesto.
    GrantCommand {
        /// Nome del tecnico.
        to: String,
    },
    /// L'operatore caccia un tecnico (non chiude gli altri).
    Kick {
        /// Nome del tecnico da cacciare.
        who: String,
    },
    /// Passaggio della sessione: il collega riceve il gettone.
    Handover {
        /// Nome del collega.
        to: String,
    },
}

/// Codifica un invito in testo `IRSSJ-…`.
pub fn invite_to_text(id: &[u8; 16]) -> String {
    format!("{INVITE_PREFIX}{}", data_encoding::BASE32_NOPAD.encode(id))
}

/// Legge un codice di invito. `None` se non è un invito.
pub fn invite_from_text(code: &str) -> Option<[u8; 16]> {
    let t = code.trim().to_ascii_uppercase();
    let rest = t.strip_prefix(INVITE_PREFIX)?;
    let bytes = data_encoding::BASE32_NOPAD.decode(rest.as_bytes()).ok()?;
    bytes.try_into().ok()
}
