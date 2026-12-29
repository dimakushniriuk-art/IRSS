//! Sessione condivisa: fino a 3 tecnici sulla stessa macchina.
//!
//! Ogni tecnico entra con un codice nuovo dato dal cliente. Lavorano tutti
//! insieme; uno è il responsabile dell'assistenza e può passarla a un collega.

use serde::{Deserialize, Serialize};

/// Massimo di tecnici nella stessa sessione (primo compreso).
pub const MAX_TECHS: usize = MAX_CONNECT_TECHS;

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
pub const INVITE_PREFIX: &str = "OLDJ-";

/// Un partecipante visto da macchina e tecnici.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Participant {
    /// Nome del tecnico, dal certificato. Due persone possono averlo uguale.
    pub name: String,
    /// Azienda o ruolo.
    pub org: String,
    /// ID della sua sessione sul relay: distingue due persone omonime.
    pub session_id: [u8; 16],
}

/// Elenco della stanza. Tutti i tecnici lavorano insieme: il comando dipende
/// solo dal consenso del cliente, non da chi è il responsabile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PartyView {
    /// ID della stanza (sessione del primo tecnico).
    pub room: [u8; 16],
    /// Macchina.
    pub machine: String,
    /// Sessione del tecnico responsabile dell'assistenza.
    pub responsible: Option<[u8; 16]>,
    /// Tecnici presenti.
    pub participants: Vec<Participant>,
}

impl PartyView {
    /// Il tecnico responsabile, se presente.
    pub fn responsible(&self) -> Option<&Participant> {
        let id = self.responsible?;
        self.participants.iter().find(|p| p.session_id == id)
    }

    /// Nome da mostrare: con due omonimi si aggiunge l'azienda, e se anche
    /// quella è uguale un numero.
    pub fn label(&self, session: &[u8; 16]) -> String {
        let Some(p) = self.participants.iter().find(|p| p.session_id == *session) else {
            return String::new();
        };
        let same: Vec<_> = self
            .participants
            .iter()
            .filter(|x| x.name == p.name)
            .collect();
        if same.len() < 2 {
            return p.name.clone();
        }
        let twins: Vec<_> = same.iter().filter(|x| x.org == p.org).collect();
        let n = twins
            .iter()
            .position(|x| x.session_id == p.session_id)
            .unwrap_or(0)
            + 1;
        match (p.org.is_empty(), twins.len() > 1) {
            (true, _) => format!("{} ({n})", p.name),
            (false, true) => format!("{} · {} ({n})", p.name, p.org),
            (false, false) => format!("{} · {}", p.name, p.org),
        }
    }
}

/// Azione sui partecipanti. Le persone si indicano con la sessione, non con il
/// nome: due omonimi restano distinti.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PartyOp {
    /// Il cliente toglie un tecnico (non chiude gli altri).
    Kick {
        /// Sessione del tecnico da togliere.
        session: [u8; 16],
    },
    /// Il responsabile passa la responsabilità a un collega già presente.
    /// Non cambia permessi e non fa uscire nessuno.
    Handover {
        /// Sessione del collega.
        to: [u8; 16],
    },
}

/// Codifica un invito nel vecchio testo. Il testo non si legge più.
pub fn invite_to_text(id: &[u8; 16]) -> String {
    format!("{INVITE_PREFIX}{}", data_encoding::BASE32_NOPAD.encode(id))
}

/// Il vecchio invito non si legge più.
pub fn invite_from_text(_code: &str) -> Option<[u8; 16]> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(name: &str, org: &str, id: u8) -> Participant {
        Participant {
            name: name.into(),
            org: org.into(),
            session_id: [id; 16],
        }
    }

    #[test]
    fn omonimi_si_distinguono() {
        let v = PartyView {
            room: [1; 16],
            machine: "MAC-1".into(),
            responsible: Some([2; 16]),
            participants: vec![
                p("Luca Bianchi", "Alfa", 1),
                p("Luca Bianchi", "Beta", 2),
                p("Anna Verdi", "Alfa", 3),
                p("Luca Bianchi", "Beta", 4),
            ],
        };
        assert_eq!(v.label(&[1; 16]), "Luca Bianchi · Alfa");
        assert_eq!(v.label(&[2; 16]), "Luca Bianchi · Beta (1)");
        assert_eq!(v.label(&[4; 16]), "Luca Bianchi · Beta (2)");
        assert_eq!(v.label(&[3; 16]), "Anna Verdi");
        assert_eq!(v.responsible().map(|x| x.org.as_str()), Some("Beta"));
    }
}
