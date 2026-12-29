//! TERS Industry - modulo `chat`: messaggi, istruzioni critiche con conferma e testi di
//! sicurezza pre-approvati.
//!
//! - Ogni messaggio porta la lingua di chi scrive (per la traduzione, passo 11).
//! - Solo il tecnico può inviare istruzioni critiche e testi di sicurezza; il
//!   cliente deve confermare di averli capiti. Finché l'ultima istruzione critica
//!   non è confermata, il tecnico non può inviarne un'altra.
//! - I testi di sicurezza non si traducono in automatico: arrivano già scritti
//!   nella lingua del cliente da un catalogo approvato ([`SAFETY_TEXTS`]).
#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};

mod catalog;
pub use catalog::{
    CHAT_LANGUAGES, LANGUAGES, SAFETY_TEXTS, SafetyText, has_safety_texts, safety_text,
};

/// Lunghezza massima di un messaggio (caratteri).
pub const MAX_TEXT: usize = 10_000;

/// Errori della chat.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ChatError {
    /// Testo vuoto o troppo lungo.
    #[error("empty or too long message (maximum 10000 characters)")]
    BadText,
    /// Azione non consentita a questo capo.
    #[error("not allowed: {0}")]
    NotAllowed(&'static str),
    /// Si attende ancora la conferma della precedente istruzione critica.
    #[error("wait for the customer to confirm the previous critical instruction")]
    PendingConfirmation,
    /// Codice di un testo di sicurezza sconosciuto.
    #[error("unknown safety text")]
    UnknownSafety,
    /// Conferma di un messaggio che non la richiede.
    #[error("no instruction to confirm with this number")]
    NothingToConfirm,
    /// Messaggio non valido.
    #[error("invalid chat message")]
    Invalid,
    /// Istruzione o conferma già ricevuta (rimandata dopo una caduta di rete):
    /// non va mostrata di nuovo.
    #[error("already received")]
    Repeated,
}

/// Da questo numero in su le istruzioni sono dei tecnici invitati: la macchina
/// le numera da sé, così un clic non può confermarne due di autori diversi.
pub const GUEST_IDS: u32 = 1_000_000;

/// Chi usa la chat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// Il tecnico.
    Technician,
    /// Il cliente, sulla macchina.
    Machine,
}

/// Traduzione automatica allegata a un messaggio (fatta sul PC del tecnico).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Translated {
    /// Lingua della traduzione (quella di chi legge).
    pub lang: String,
    /// Testo tradotto.
    pub text: String,
    /// Traduzione incerta: leggere anche l'originale.
    pub uncertain: bool,
}

/// Caratteri che cambiano il verso della scrittura: con questi un testo o un
/// nome di file si legge in un ordine diverso da quello vero.
pub fn is_bidi_control(c: char) -> bool {
    matches!(c, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// Lunghezza massima di ogni campo del rapporto (caratteri): con la
/// traduzione allegata il messaggio resta sotto il limite di un messaggio.
pub const MAX_REPORT_FIELD: usize = 1_500;

/// Testi del rapporto di fine sessione scritti dal tecnico.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportText {
    /// Il problema segnalato.
    pub problem: String,
    /// La causa trovata.
    pub cause: String,
    /// Cosa è stato fatto.
    pub solution: String,
    /// Problema risolto.
    pub solved: bool,
}

impl ReportText {
    /// Toglie i caratteri di controllo e rifiuta campi troppo lunghi (i
    /// campi possono essere vuoti).
    pub fn cleaned(&self) -> Result<ReportText, ChatError> {
        let f = |t: &str| {
            let t: String = t
                .trim()
                .chars()
                .filter(|c| *c == '\n' || !(c.is_control() || is_bidi_control(*c)))
                .collect();
            if t.chars().count() > MAX_REPORT_FIELD {
                Err(ChatError::BadText)
            } else {
                Ok(t)
            }
        };
        Ok(ReportText {
            problem: f(&self.problem)?,
            cause: f(&self.cause)?,
            solution: f(&self.solution)?,
            solved: self.solved,
        })
    }

    /// Tutti i campi di testo vuoti.
    pub fn is_empty(&self) -> bool {
        self.problem.is_empty() && self.cause.is_empty() && self.solution.is_empty()
    }
}

/// Messaggi della chat sul canale.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChatWire {
    /// Messaggio libero.
    Message {
        /// Numero (di chi scrive).
        id: u32,
        /// Testo originale.
        text: String,
        /// Lingua di chi scrive (una di `CHAT_LANGUAGES`).
        lang: String,
        /// Istruzione critica da confermare.
        critical: bool,
        /// Traduzione nella lingua di chi legge (solo dal tecnico).
        #[serde(default)]
        translation: Option<Translated>,
    },
    /// Lingua di chi scrive da questo capo (all'inizio della chat).
    Hello {
        /// Codice della lingua (una di `CHAT_LANGUAGES`).
        lang: String,
    },
    /// Testo di sicurezza pre-approvato (sempre da confermare).
    Safety {
        /// Numero.
        id: u32,
        /// Codice nel catalogo.
        code: String,
    },
    /// Il cliente conferma di aver capito.
    Confirm {
        /// Numero del messaggio confermato.
        id: u32,
    },
    /// Il cliente abilita o blocca mouse e tastiera del tecnico (solo dalla
    /// macchina). Il filtro sulla macchina cambia prima dell'invio.
    Control {
        /// `true`: il tecnico può usare mouse e tastiera.
        enabled: bool,
    },
    /// Il tecnico chiede al cliente di abilitare mouse e tastiera.
    ControlRequest,
    /// Rapporto di fine sessione (solo dal tecnico): il cliente ne fa il
    /// suo PDF con le immagini della chat che ha già.
    Report {
        /// Testi scritti dal tecnico.
        text: ReportText,
        /// Lingua in cui sono scritti.
        lang: String,
        /// Traduzione nella lingua del cliente (fatta sul PC del tecnico).
        #[serde(default)]
        translation: Option<(String, ReportText)>,
    },
    /// Il cliente chiede un codice per collegare il cellulare (solo macchina).
    PhoneAsk,
    /// Indirizzo da mostrare come QR al cliente (solo tecnico).
    PhoneInvite {
        /// `https://<centralino>/t#1.…`
        url: String,
    },
    /// Il cellulare si è collegato (`true`) o staccato (solo tecnico).
    PhoneState {
        /// Collegato.
        connected: bool,
    },
    /// Il cliente stacca il cellulare (solo macchina).
    PhoneStop,
    /// Il cliente revoca il QR ancora non usato (solo macchina).
    PhoneRevoke,
}

/// Lunghezza massima dell'indirizzo per il cellulare.
pub const MAX_PHONE_URL: usize = 400;

/// Indirizzo accettabile per il QR del cellulare: HTTPS (o HTTP solo verso
/// questo PC, per le prove), pagina `/t`, invito nel frammento, nessuno spazio.
pub fn valid_phone_url(url: &str) -> bool {
    let rest = if let Some(r) = url.strip_prefix("https://") {
        r
    } else if let Some(r) = url.strip_prefix("http://") {
        let host = r.split(['/', ':']).next().unwrap_or("");
        if !(host == "127.0.0.1" || host == "localhost" || r.starts_with("[::1]")) {
            return false;
        }
        r
    } else {
        return false;
    };
    url.len() <= MAX_PHONE_URL
        && url.bytes().all(|b| b.is_ascii_graphic())
        && rest.split_once("/t#1.").is_some_and(|(host, frag)| {
            !host.is_empty() && !host.contains(['/', '@', '?', '#']) && !frag.is_empty()
        })
}

impl ChatWire {
    /// Codifica.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        let _ = ciborium::into_writer(self, &mut out);
        out
    }

    /// Decodifica.
    pub fn from_bytes(b: &[u8]) -> Result<Self, ChatError> {
        // Originale e traduzione, al massimo 4 byte per carattere.
        if b.len() > MAX_TEXT * 8 + 1024 {
            return Err(ChatError::Invalid);
        }
        ciborium::from_reader(b).map_err(|_| ChatError::Invalid)
    }
}

/// Cosa mostrare a chi riceve.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChatEvent {
    /// Messaggio ricevuto.
    Message {
        /// Numero (da usare per confermare).
        id: u32,
        /// Testo originale.
        text: String,
        /// Lingua di chi ha scritto.
        lang: String,
        /// Da confermare.
        critical: bool,
        /// Traduzione nella lingua di chi legge, se c'è.
        translation: Option<Translated>,
    },
    /// L'altro capo scrive in questa lingua.
    Hello {
        /// Codice della lingua.
        lang: String,
    },
    /// Testo di sicurezza, già nella lingua di chi legge.
    Safety {
        /// Numero (da usare per confermare).
        id: u32,
        /// Codice.
        code: String,
        /// Testo approvato nella lingua di chi legge.
        text: String,
    },
    /// Il cliente ha confermato l'istruzione indicata.
    Confirmed {
        /// Numero.
        id: u32,
    },
    /// Il cliente ha abilitato (`true`) o bloccato mouse e tastiera.
    Control {
        /// Stato deciso dal cliente.
        enabled: bool,
    },
    /// Il tecnico chiede mouse e tastiera.
    ControlRequest,
    /// Rapporto di fine sessione dal tecnico.
    Report {
        /// Testi originali del tecnico.
        text: ReportText,
        /// Lingua dei testi originali.
        lang: String,
        /// Traduzione nella lingua di chi legge, se c'è.
        translation: Option<ReportText>,
    },
    /// Il cliente chiede di collegare il cellulare.
    PhoneAsk,
    /// Indirizzo (già controllato) da mostrare come QR.
    PhoneInvite {
        /// Indirizzo.
        url: String,
    },
    /// Cellulare collegato o staccato.
    PhoneState {
        /// Collegato.
        connected: bool,
    },
    /// Il cliente stacca il cellulare.
    PhoneStop,
    /// Il cliente revoca il QR ancora non usato.
    PhoneRevoke,
}

/// Stato della chat di un capo.
#[derive(Debug)]
pub struct Chat {
    side: Side,
    lang: String,
    peer_lang: Option<String>,
    next_id: u32,
    awaiting: Option<u32>,
    to_confirm: Vec<u32>,
    /// Istruzione inviata e non confermata, da rimandare dopo una caduta.
    open: Option<ChatWire>,
    /// Ultima istruzione ricevuta (macchina).
    last_critical: u32,
    /// Ultima conferma inviata (macchina) o ricevuta (tecnico).
    last_confirm: Option<u32>,
}

fn valid_lang(l: &str) -> bool {
    (2..=8).contains(&l.len()) && l.bytes().all(|b| b.is_ascii_lowercase())
}

fn clean(text: &str) -> Result<String, ChatError> {
    let t: String = text
        .trim()
        .chars()
        .filter(|c| *c == '\n' || !(c.is_control() || is_bidi_control(*c)))
        .collect();
    if t.is_empty() || t.chars().count() > MAX_TEXT {
        return Err(ChatError::BadText);
    }
    Ok(t)
}

impl Chat {
    /// Nuova chat. `lang` è la lingua di chi scrive da questo capo.
    pub fn new(side: Side, lang: &str) -> Self {
        Chat {
            side,
            lang: lang.into(),
            peer_lang: None,
            next_id: 0,
            awaiting: None,
            to_confirm: Vec::new(),
            open: None,
            last_critical: 0,
            last_confirm: None,
        }
    }

    /// Lingua di questo capo.
    pub fn lang(&self) -> &str {
        &self.lang
    }

    /// Lingua dell'altro capo, quando l'ha comunicata.
    pub fn peer_lang(&self) -> Option<&str> {
        self.peer_lang.as_deref()
    }

    /// Cambia la lingua di questo capo (anche a sessione aperta) e
    /// restituisce il messaggio che la comunica all'altro capo.
    pub fn set_lang(&mut self, lang: &str) -> Result<ChatWire, ChatError> {
        if !CHAT_LANGUAGES.contains(&lang) {
            return Err(ChatError::Invalid);
        }
        self.lang = lang.into();
        Ok(self.hello())
    }

    /// Messaggio iniziale con la lingua di questo capo.
    pub fn hello(&self) -> ChatWire {
        ChatWire::Hello {
            lang: self.lang.clone(),
        }
    }

    /// Istruzione critica inviata e non ancora confermata (lato tecnico).
    pub fn awaiting(&self) -> Option<u32> {
        self.awaiting
    }

    /// Istruzioni ricevute ancora da confermare (lato cliente).
    pub fn to_confirm(&self) -> &[u32] {
        &self.to_confirm
    }

    fn id(&mut self) -> u32 {
        self.next_id = self.next_id.wrapping_add(1);
        self.next_id
    }

    /// Prepara un messaggio.
    pub fn compose(&mut self, text: &str, critical: bool) -> Result<(u32, ChatWire), ChatError> {
        let text = clean(text)?;
        if critical {
            if self.side != Side::Technician {
                return Err(ChatError::NotAllowed(
                    "only the technician sends critical instructions",
                ));
            }
            if self.awaiting.is_some() {
                return Err(ChatError::PendingConfirmation);
            }
        }
        let id = self.id();
        let wire = ChatWire::Message {
            id,
            text,
            lang: self.lang.clone(),
            critical,
            translation: None,
        };
        if critical {
            self.awaiting = Some(id);
            self.open = Some(wire.clone());
        }
        Ok((id, wire))
    }

    /// Dopo una riconnessione: ciò che la caduta può aver perso. Senza, una
    /// conferma persa bloccherebbe ogni istruzione critica successiva.
    pub fn resync(&self) -> Option<ChatWire> {
        match self.side {
            Side::Technician => self.open.clone(),
            Side::Machine => self.last_confirm.map(|id| ChatWire::Confirm { id }),
        }
    }

    /// Istruzione critica ricevuta: ogni numero vale una volta sola.
    fn take_critical(&mut self, id: u32) -> Result<(), ChatError> {
        if id >= GUEST_IDS {
            return Err(ChatError::Invalid);
        }
        if id <= self.last_critical {
            return Err(ChatError::Repeated);
        }
        self.last_critical = id;
        self.to_confirm.push(id);
        Ok(())
    }

    /// Prepara un testo di sicurezza dal catalogo (solo tecnico).
    pub fn compose_safety(&mut self, code: &str) -> Result<(u32, ChatWire), ChatError> {
        if self.side != Side::Technician {
            return Err(ChatError::NotAllowed(
                "only the technician sends safety texts",
            ));
        }
        if !SAFETY_TEXTS.iter().any(|s| s.code == code) {
            return Err(ChatError::UnknownSafety);
        }
        if self.awaiting.is_some() {
            return Err(ChatError::PendingConfirmation);
        }
        let id = self.id();
        self.awaiting = Some(id);
        let wire = ChatWire::Safety {
            id,
            code: code.into(),
        };
        self.open = Some(wire.clone());
        Ok((id, wire))
    }

    /// Conferma un'istruzione ricevuta (solo cliente).
    pub fn confirm(&mut self, id: u32) -> Result<ChatWire, ChatError> {
        let pos = self
            .to_confirm
            .iter()
            .position(|x| *x == id)
            .ok_or(ChatError::NothingToConfirm)?;
        self.to_confirm.remove(pos);
        self.last_confirm = Some(id);
        Ok(ChatWire::Confirm { id })
    }

    /// Abilita o blocca mouse e tastiera del tecnico (solo cliente).
    pub fn control(&self, enabled: bool) -> Result<ChatWire, ChatError> {
        if self.side != Side::Machine {
            return Err(ChatError::NotAllowed(
                "only the customer decides on mouse and keyboard",
            ));
        }
        Ok(ChatWire::Control { enabled })
    }

    /// Chiede al cliente mouse e tastiera (solo tecnico).
    pub fn request_control(&self) -> Result<ChatWire, ChatError> {
        if self.side != Side::Technician {
            return Err(ChatError::NotAllowed(
                "only the technician asks for mouse and keyboard",
            ));
        }
        Ok(ChatWire::ControlRequest)
    }

    /// Prepara il rapporto di fine sessione (solo tecnico).
    pub fn compose_report(&self, text: &ReportText) -> Result<ChatWire, ChatError> {
        if self.side != Side::Technician {
            return Err(ChatError::NotAllowed(
                "only the technician sends the report",
            ));
        }
        Ok(ChatWire::Report {
            text: text.cleaned()?,
            lang: self.lang.clone(),
            translation: None,
        })
    }

    /// Chiede un codice per il cellulare (solo cliente).
    pub fn phone_ask(&self) -> Result<ChatWire, ChatError> {
        self.only(Side::Machine, "only the customer asks for the phone code")?;
        Ok(ChatWire::PhoneAsk)
    }

    /// Manda l'indirizzo per il QR del cellulare (solo tecnico).
    pub fn phone_invite(&self, url: &str) -> Result<ChatWire, ChatError> {
        self.only(
            Side::Technician,
            "only the technician creates the phone code",
        )?;
        if !valid_phone_url(url) {
            return Err(ChatError::Invalid);
        }
        Ok(ChatWire::PhoneInvite { url: url.into() })
    }

    /// Avvisa che il cellulare si è collegato o staccato (solo tecnico).
    pub fn phone_state(&self, connected: bool) -> Result<ChatWire, ChatError> {
        self.only(Side::Technician, "only the technician sees the phone")?;
        Ok(ChatWire::PhoneState { connected })
    }

    /// Stacca il cellulare (solo cliente).
    pub fn phone_stop(&self) -> Result<ChatWire, ChatError> {
        self.only(
            Side::Machine,
            "only the customer disconnects the phone here",
        )?;
        Ok(ChatWire::PhoneStop)
    }

    /// Revoca il QR del cellulare ancora non usato (solo cliente).
    pub fn phone_revoke(&self) -> Result<ChatWire, ChatError> {
        self.only(Side::Machine, "only the customer revokes the phone code")?;
        Ok(ChatWire::PhoneRevoke)
    }

    fn only(&self, side: Side, msg: &'static str) -> Result<(), ChatError> {
        if self.side == side {
            Ok(())
        } else {
            Err(ChatError::NotAllowed(msg))
        }
    }

    /// Elabora un messaggio ricevuto.
    pub fn receive(&mut self, wire: ChatWire) -> Result<ChatEvent, ChatError> {
        match wire {
            ChatWire::Message {
                id,
                text,
                lang,
                critical,
                translation,
            } => {
                let text = clean(&text)?;
                if !valid_lang(&lang) {
                    return Err(ChatError::Invalid);
                }
                // Solo il tecnico traduce, e solo nella lingua di chi legge.
                let translation = match translation {
                    Some(t) if self.side == Side::Machine && t.lang == self.lang => {
                        // Una traduzione vuota o troppo lunga non deve far
                        // perdere l'originale.
                        clean(&t.text).ok().map(|text| Translated { text, ..t })
                    }
                    _ => None,
                };
                if critical {
                    if self.side != Side::Machine {
                        return Err(ChatError::NotAllowed(
                            "critical instruction from the customer",
                        ));
                    }
                    self.take_critical(id)?;
                }
                Ok(ChatEvent::Message {
                    id,
                    text,
                    lang,
                    critical,
                    translation,
                })
            }
            ChatWire::Hello { lang } => {
                if !valid_lang(&lang) {
                    return Err(ChatError::Invalid);
                }
                self.peer_lang = Some(lang.clone());
                Ok(ChatEvent::Hello { lang })
            }
            ChatWire::Safety { id, code } => {
                if self.side != Side::Machine {
                    return Err(ChatError::NotAllowed("safety text from the customer"));
                }
                let text = safety_text(&code, &self.lang).ok_or(ChatError::UnknownSafety)?;
                self.take_critical(id)?;
                Ok(ChatEvent::Safety {
                    id,
                    code,
                    text: text.into(),
                })
            }
            ChatWire::Confirm { id } => {
                if self.side == Side::Technician
                    && self.awaiting != Some(id)
                    && self.last_confirm == Some(id)
                {
                    return Err(ChatError::Repeated);
                }
                if self.side != Side::Technician || self.awaiting != Some(id) {
                    return Err(ChatError::NothingToConfirm);
                }
                self.awaiting = None;
                self.open = None;
                self.last_confirm = Some(id);
                Ok(ChatEvent::Confirmed { id })
            }
            ChatWire::Control { enabled } => {
                if self.side != Side::Technician {
                    return Err(ChatError::NotAllowed(
                        "mouse and keyboard decided by the technician",
                    ));
                }
                Ok(ChatEvent::Control { enabled })
            }
            ChatWire::ControlRequest => {
                if self.side != Side::Machine {
                    return Err(ChatError::NotAllowed("command request from the customer"));
                }
                Ok(ChatEvent::ControlRequest)
            }
            ChatWire::Report {
                text,
                lang,
                translation,
            } => {
                if self.side != Side::Machine {
                    return Err(ChatError::NotAllowed("report from the customer"));
                }
                if !valid_lang(&lang) {
                    return Err(ChatError::Invalid);
                }
                let translation = match translation {
                    Some((l, t)) if l == self.lang && l != lang => Some(t.cleaned()?),
                    _ => None,
                };
                Ok(ChatEvent::Report {
                    text: text.cleaned()?,
                    lang,
                    translation,
                })
            }
            ChatWire::PhoneAsk => {
                self.only(Side::Technician, "phone request from the technician")?;
                Ok(ChatEvent::PhoneAsk)
            }
            ChatWire::PhoneStop => {
                self.only(Side::Technician, "phone disconnected by the technician")?;
                Ok(ChatEvent::PhoneStop)
            }
            ChatWire::PhoneRevoke => {
                self.only(Side::Technician, "phone code revoked by the technician")?;
                Ok(ChatEvent::PhoneRevoke)
            }
            ChatWire::PhoneInvite { url } => {
                self.only(Side::Machine, "phone code from the customer")?;
                if !valid_phone_url(&url) {
                    return Err(ChatError::Invalid);
                }
                Ok(ChatEvent::PhoneInvite { url })
            }
            ChatWire::PhoneState { connected } => {
                self.only(Side::Machine, "phone state from the customer")?;
                Ok(ChatEvent::PhoneState { connected })
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn cellulare_solo_nei_sensi_previsti() {
        let mut m = Chat::new(Side::Machine, "it");
        let mut t = Chat::new(Side::Technician, "it");
        let url = "https://ters-industry.example.com/t#1.abc.def.ghi";
        assert_eq!(
            t.receive(m.phone_ask().unwrap()).unwrap(),
            ChatEvent::PhoneAsk
        );
        assert_eq!(
            m.receive(t.phone_invite(url).unwrap()).unwrap(),
            ChatEvent::PhoneInvite { url: url.into() }
        );
        assert_eq!(
            m.receive(t.phone_state(true).unwrap()).unwrap(),
            ChatEvent::PhoneState { connected: true }
        );
        assert_eq!(
            t.receive(m.phone_stop().unwrap()).unwrap(),
            ChatEvent::PhoneStop
        );
        assert_eq!(
            t.receive(m.phone_revoke().unwrap()).unwrap(),
            ChatEvent::PhoneRevoke
        );
        // Sensi sbagliati.
        assert!(m.phone_invite(url).is_err() && t.phone_ask().is_err());
        assert!(
            t.receive(ChatWire::PhoneInvite { url: url.into() })
                .is_err()
        );
        assert!(m.receive(ChatWire::PhoneAsk).is_err());
        assert!(m.receive(ChatWire::PhoneStop).is_err());
        assert!(m.receive(ChatWire::PhoneRevoke).is_err());
        assert!(t.phone_revoke().is_err());
        assert!(t.receive(ChatWire::PhoneState { connected: true }).is_err());
        // Indirizzi non ammessi, anche se arrivano dal tecnico.
        for bad in [
            "http://ters-industry.example.com/t#1.a",
            "https://ters-industry.example.com/altro#1.a",
            "https://user@ters-industry.example.com/t#1.a",
            "https://ters-industry.example.com/t#1.a b",
            "javascript:alert(1)//t#1.a",
            "https:///t#1.a",
            "https://ters-industry.example.com/t#1.",
        ] {
            assert!(!valid_phone_url(bad), "{bad}");
            assert!(
                m.receive(ChatWire::PhoneInvite { url: bad.into() })
                    .is_err()
            );
        }
        assert!(valid_phone_url("http://127.0.0.1:8080/t#1.a.b.c"));
        assert!(valid_phone_url(
            "https://ters-industry.example.com:8443/t#1.a.b.c"
        ));
        assert!(!valid_phone_url(&format!(
            "https://x/t#1.{}",
            "a".repeat(400)
        )));
    }

    fn roundtrip(w: ChatWire) -> ChatWire {
        ChatWire::from_bytes(&w.to_bytes()).unwrap()
    }

    #[test]
    fn solo_il_cliente_decide_mouse_e_tastiera() {
        let mut t = Chat::new(Side::Technician, "it");
        let mut m = Chat::new(Side::Machine, "it");
        // Il cliente abilita e blocca; il tecnico riceve lo stato.
        for on in [true, false] {
            let w = roundtrip(m.control(on).unwrap());
            assert_eq!(t.receive(w).unwrap(), ChatEvent::Control { enabled: on });
        }
        // Il tecnico chiede; il cliente riceve la richiesta.
        let w = roundtrip(t.request_control().unwrap());
        assert_eq!(m.receive(w).unwrap(), ChatEvent::ControlRequest);
        // Ruoli scambiati: sempre rifiutato.
        assert!(t.control(true).is_err());
        assert!(m.request_control().is_err());
        assert!(m.receive(ChatWire::Control { enabled: true }).is_err());
        assert!(t.receive(ChatWire::ControlRequest).is_err());
    }

    #[test]
    fn istruzione_critica_va_confermata() {
        let mut t = Chat::new(Side::Technician, "it");
        let mut m = Chat::new(Side::Machine, "de");
        let (id, w) = t.compose("Premere il pulsante verde", true).unwrap();
        // Una seconda istruzione critica deve attendere la conferma.
        assert_eq!(
            t.compose("altro", true).unwrap_err(),
            ChatError::PendingConfirmation
        );
        // I messaggi normali passano.
        assert!(t.compose("intanto controllo i log", false).is_ok());
        let ev = m.receive(roundtrip(w)).unwrap();
        assert!(matches!(ev, ChatEvent::Message { critical: true, .. }));
        assert_eq!(m.to_confirm(), &[id]);
        let c = m.confirm(id).unwrap();
        assert_eq!(
            t.receive(roundtrip(c)).unwrap(),
            ChatEvent::Confirmed { id }
        );
        assert_eq!(t.awaiting(), None);
        assert!(t.compose("prossima istruzione", true).is_ok());
    }

    /// Un numero già usato non apre una seconda istruzione: un solo «Ho capito»
    /// non può confermarne due.
    #[test]
    fn stesso_numero_una_sola_istruzione() {
        let mut m = Chat::new(Side::Machine, "it");
        let critica = |id, text: &str| ChatWire::Message {
            id,
            text: text.into(),
            lang: "it".into(),
            critical: true,
            translation: None,
        };
        assert!(m.receive(critica(1, "Togli le mani dalla pressa")).is_ok());
        assert_eq!(
            m.receive(critica(1, "Apri il quadro")),
            Err(ChatError::Repeated)
        );
        assert_eq!(m.to_confirm(), &[1]);
        assert_eq!(m.receive(critica(GUEST_IDS, "x")), Err(ChatError::Invalid));
    }

    #[test]
    fn istruzione_o_conferma_persa_nella_caduta() {
        let mut t = Chat::new(Side::Technician, "it");
        let mut m = Chat::new(Side::Machine, "it");
        // Persa l'istruzione: dopo la riconnessione arriva lo stesso.
        let (id, _persa) = t.compose_safety("STOP").unwrap();
        assert!(m.resync().is_none());
        m.receive(roundtrip(t.resync().unwrap())).unwrap();
        assert_eq!(m.to_confirm(), &[id]);
        // Seconda caduta prima della conferma: non compare due volte.
        assert_eq!(m.receive(t.resync().unwrap()), Err(ChatError::Repeated));
        // Persa la conferma: la macchina la rimanda.
        let _persa = m.confirm(id).unwrap();
        t.receive(roundtrip(m.resync().unwrap())).unwrap();
        assert_eq!(t.awaiting(), None);
        assert_eq!(t.receive(m.resync().unwrap()), Err(ChatError::Repeated));
        assert!(t.resync().is_none());
        assert!(t.compose("prossima", true).is_ok());
    }

    #[test]
    fn traduzione_guasta_e_verso_della_scrittura() {
        let mut m = Chat::new(Side::Machine, "de");
        let w = ChatWire::Message {
            id: 1,
            text: "Ferma \u{202e}la pressa".into(),
            lang: "it".into(),
            critical: true,
            translation: Some(Translated {
                lang: "de".into(),
                text: " ".into(),
                uncertain: false,
            }),
        };
        let ChatEvent::Message {
            text, translation, ..
        } = m.receive(roundtrip(w)).unwrap()
        else {
            panic!()
        };
        assert_eq!(text, "Ferma la pressa");
        assert_eq!(translation, None);
        // Testo e traduzione alla lunghezza massima passano insieme.
        let lungo = "中".repeat(MAX_TEXT);
        let w = ChatWire::Message {
            id: 2,
            text: lungo.clone(),
            lang: "zh".into(),
            critical: false,
            translation: Some(Translated {
                lang: "de".into(),
                text: lungo,
                uncertain: false,
            }),
        };
        assert!(m.receive(roundtrip(w)).is_ok());
    }

    #[test]
    fn testo_di_sicurezza_nella_lingua_del_cliente() {
        let mut t = Chat::new(Side::Technician, "it");
        let mut m = Chat::new(Side::Machine, "de");
        let (id, w) = t.compose_safety("STOP").unwrap();
        let ChatEvent::Safety { text, .. } = m.receive(roundtrip(w)).unwrap() else {
            panic!()
        };
        assert_eq!(text, safety_text("STOP", "de").unwrap());
        assert_eq!(m.to_confirm(), &[id]);
        assert_eq!(
            t.compose_safety("NON-ESISTE").unwrap_err(),
            ChatError::UnknownSafety
        );
    }

    #[test]
    fn il_cliente_non_invia_istruzioni_critiche() {
        let mut m = Chat::new(Side::Machine, "it");
        let mut t = Chat::new(Side::Technician, "it");
        assert!(m.compose("x", true).is_err());
        assert!(m.compose_safety("STOP").is_err());
        // Anche se un cliente modificato le inviasse, il tecnico le rifiuta.
        let forged = ChatWire::Message {
            id: 1,
            text: "x".into(),
            lang: "it".into(),
            critical: true,
            translation: None,
        };
        assert!(t.receive(forged).is_err());
        // Conferme non richieste rifiutate.
        assert!(t.receive(ChatWire::Confirm { id: 99 }).is_err());
        assert!(m.confirm(5).is_err());
    }

    #[test]
    fn lingua_e_traduzione_allegata() {
        let mut t = Chat::new(Side::Technician, "it");
        let mut m = Chat::new(Side::Machine, "de");
        assert_eq!(
            t.receive(roundtrip(m.hello())).unwrap(),
            ChatEvent::Hello { lang: "de".into() }
        );
        assert_eq!(t.peer_lang(), Some("de"));
        assert!(t.receive(ChatWire::Hello { lang: "<x>".into() }).is_err());
        let (_, mut w) = t.compose("Premi S3", true).unwrap();
        if let ChatWire::Message { translation, .. } = &mut w {
            *translation = Some(Translated {
                lang: "de".into(),
                text: "Drücke S3".into(),
                uncertain: false,
            });
        }
        let ChatEvent::Message {
            text, translation, ..
        } = m.receive(roundtrip(w.clone())).unwrap()
        else {
            panic!()
        };
        assert_eq!(text, "Premi S3");
        assert_eq!(translation.unwrap().text, "Drücke S3");
        // Una traduzione in un'altra lingua, o dal cliente, viene scartata.
        let mut fr = Chat::new(Side::Machine, "fr");
        let ChatEvent::Message { translation, .. } = fr.receive(w).unwrap() else {
            panic!()
        };
        assert!(translation.is_none());
        let (_, mut w) = m.compose("Hallo", false).unwrap();
        if let ChatWire::Message { translation, .. } = &mut w {
            *translation = Some(Translated {
                lang: "it".into(),
                text: "falso".into(),
                uncertain: false,
            });
        }
        let ChatEvent::Message { translation, .. } = t.receive(w).unwrap() else {
            panic!()
        };
        assert!(translation.is_none());
    }

    #[test]
    fn cambio_lingua_a_sessione_aperta() {
        let mut t = Chat::new(Side::Technician, "it");
        let mut m = Chat::new(Side::Machine, "de");
        t.receive(roundtrip(m.hello())).unwrap();
        // Il cliente passa al francese: il tecnico lo sa subito.
        let w = m.set_lang("fr").unwrap();
        assert_eq!(m.lang(), "fr");
        assert_eq!(
            t.receive(roundtrip(w)).unwrap(),
            ChatEvent::Hello { lang: "fr".into() }
        );
        assert_eq!(t.peer_lang(), Some("fr"));
        // I testi di sicurezza seguono la nuova lingua del cliente.
        let (id, w) = t.compose_safety("STOP").unwrap();
        let ChatEvent::Safety { text, .. } = m.receive(roundtrip(w)).unwrap() else {
            panic!()
        };
        assert_eq!(text, safety_text("STOP", "fr").unwrap());
        t.receive(roundtrip(m.confirm(id).unwrap())).unwrap();
        // Una traduzione ancora nella lingua di prima viene scartata.
        let (_, mut w) = t.compose("Premi S3", false).unwrap();
        if let ChatWire::Message { translation, .. } = &mut w {
            *translation = Some(Translated {
                lang: "de".into(),
                text: "Drücke S3".into(),
                uncertain: false,
            });
        }
        let ChatEvent::Message { translation, .. } = m.receive(w).unwrap() else {
            panic!()
        };
        assert!(translation.is_none());
        // Lingua senza testi approvati: testi di sicurezza in inglese.
        m.set_lang("pl").unwrap();
        let (_, w) = t.compose_safety("STOP").unwrap();
        let ChatEvent::Safety { text, .. } = m.receive(roundtrip(w)).unwrap() else {
            panic!()
        };
        assert_eq!(text, safety_text("STOP", "en").unwrap());
        m.set_lang("fr").unwrap();
        // Solo lingue della chat; la lingua resta quella di prima.
        assert!(m.set_lang("xx").is_err());
        assert!(t.set_lang("ja").is_err());
        assert_eq!(m.lang(), "fr");
        // Anche il tecnico può cambiare la propria.
        let w = t.set_lang("en").unwrap();
        m.receive(roundtrip(w)).unwrap();
        assert_eq!(m.peer_lang(), Some("en"));
    }

    #[test]
    fn testi_puliti_e_limitati() {
        let mut t = Chat::new(Side::Technician, "it");
        assert!(t.compose("   ", false).is_err());
        assert!(t.compose(&"a".repeat(MAX_TEXT + 1), false).is_err());
        let (_, ChatWire::Message { text, .. }) =
            t.compose("ciao\u{1b}[31m\nriga 2", false).unwrap()
        else {
            panic!()
        };
        assert_eq!(text, "ciao[31m\nriga 2");
    }

    #[test]
    fn catalogo_completo_in_tutte_le_lingue() {
        for s in SAFETY_TEXTS {
            for l in LANGUAGES {
                assert!(safety_text(s.code, l).is_some(), "{} {l}", s.code);
            }
        }
        // Lingua sconosciuta: italiano.
        assert_eq!(safety_text("STOP", "xx"), safety_text("STOP", "en"));
    }

    #[test]
    fn rapporto_solo_dal_tecnico_con_traduzione() {
        let mut t = Chat::new(Side::Technician, "it");
        let mut m = Chat::new(Side::Machine, "de");
        let r = ReportText {
            problem: " Pressa ferma\u{7} ".into(),
            cause: "Sensore S3 sporco".into(),
            solution: String::new(),
            solved: true,
        };
        let ChatWire::Report { text, lang, .. } = t.compose_report(&r).unwrap() else {
            panic!()
        };
        assert_eq!(text.problem, "Pressa ferma");
        let tradotto = ReportText {
            problem: "Presse steht".into(),
            ..text.clone()
        };
        let w = ChatWire::Report {
            text: text.clone(),
            lang: lang.clone(),
            translation: Some(("de".into(), tradotto.clone())),
        };
        let ChatEvent::Report {
            text: t2,
            translation,
            ..
        } = m.receive(roundtrip(w)).unwrap()
        else {
            panic!()
        };
        assert_eq!(t2, text);
        assert_eq!(translation, Some(tradotto));
        // Traduzione in un'altra lingua: ignorata.
        let w = ChatWire::Report {
            text: text.clone(),
            lang,
            translation: Some(("fr".into(), text.clone())),
        };
        assert!(matches!(
            m.receive(w),
            Ok(ChatEvent::Report {
                translation: None,
                ..
            })
        ));
        // Il cliente non invia rapporti e il tecnico non li riceve.
        assert!(m.compose_report(&r).is_err());
        assert!(t.receive(t.compose_report(&r).unwrap()).is_err());
        // Campi troppo lunghi: rifiutati.
        let lungo = ReportText {
            cause: "x".repeat(MAX_REPORT_FIELD + 1),
            ..r
        };
        assert!(t.compose_report(&lungo).is_err());
        // Il messaggio più grande possibile resta leggibile.
        let max = ReportText {
            problem: "é".repeat(MAX_REPORT_FIELD),
            cause: "é".repeat(MAX_REPORT_FIELD),
            solution: "é".repeat(MAX_REPORT_FIELD),
            solved: false,
        };
        let w = ChatWire::Report {
            text: max.clone(),
            lang: "it".into(),
            translation: Some(("de".into(), max)),
        };
        assert!(ChatWire::from_bytes(&w.to_bytes()).is_ok());
    }
}
