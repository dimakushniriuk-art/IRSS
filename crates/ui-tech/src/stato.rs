//! Che cosa può fare il tecnico adesso. Le regole stanno qui, senza finestra:
//! barra, chat e invio dei comandi leggono la stessa risposta.

use ters_industry_proto::Profile;
use ters_industry_ui_common::lingua::{t, tm};

use crate::viewer::Shared;

/// Stato del comando, dal più grave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Comando {
    /// Sessione finita, con il motivo.
    Chiusa(String),
    /// Mouse e tastiera non funzionano sul PC del cliente.
    NonDisponibile,
    /// Rete caduta, ripresa in corso.
    Ripresa,
    /// Manca un'immagine aggiornata.
    SenzaImmagine,
    /// La macchina non ha ancora confermato l'ultimo comando di sessione.
    DaConfermare,
    /// Il cliente non ha concesso mouse e tastiera.
    NonConcesso,
    /// Il cliente li ha concessi ma adesso sono bloccati.
    Bloccato,
    /// Il tecnico può comandare con un clic sullo schermo.
    Pronto,
}

/// Regola unica: quale stato vale adesso.
pub fn comando(s: &Shared, concessi: Profile) -> Comando {
    if let Some(r) = &s.closed {
        Comando::Chiusa(r.clone())
    } else if s.input_down {
        Comando::NonDisponibile
    } else if s.reconnecting {
        Comando::Ripresa
    } else if !s.frame_ready || s.decoder.frame().is_none() {
        Comando::SenzaImmagine
    } else if s.session_sent != s.session {
        Comando::DaConfermare
    } else if !concessi.control {
        Comando::NonConcesso
    } else if !s.log.control_enabled() {
        Comando::Bloccato
    } else {
        Comando::Pronto
    }
}

impl Comando {
    /// Mouse e tastiera possono partire. In attesa di conferma (per esempio
    /// dopo aver acceso i file) si continua a comandare.
    pub fn ammesso(s: &Shared, concessi: Profile) -> bool {
        match comando(s, concessi) {
            Self::Pronto => true,
            Self::DaConfermare => concessi.control && s.log.control_enabled(),
            _ => false,
        }
    }

    /// Frase nella colonna della chat.
    pub fn avviso(&self, annota: bool, a_fuoco: bool) -> String {
        match self {
            Self::Chiusa(r) => tm(&format!("Session closed: {r}")),
            Self::NonDisponibile => {
                t("Mouse and keyboard are not available on this PC. View only.").into()
            }
            Self::Ripresa => t("Network lost: reconnecting · mouse and keyboard off").into(),
            Self::SenzaImmagine => {
                t("Waiting for an updated image · mouse and keyboard off").into()
            }
            Self::DaConfermare => t("Command sent · waiting for the machine to apply it").into(),
            Self::NonConcesso => {
                t("View only: the customer did not grant mouse and keyboard").into()
            }
            _ if annota => t("Annotating · mouse stays on this PC").into(),
            Self::Bloccato => t("Mouse blocked · Ask for control").into(),
            Self::Pronto if a_fuoco => t("Controlling · click outside to take back").into(),
            Self::Pronto => t("Click the screen to control").into(),
        }
    }

    /// Etichetta breve nella barra e destinazione dei tasti.
    pub fn etichetta(&self, collega: bool, a_fuoco: bool) -> (&'static str, &'static str) {
        let qui = t("Keys: this PC");
        match self {
            Self::Chiusa(_) => (t("Closed"), qui),
            Self::Ripresa => (t("Reconnecting"), qui),
            Self::SenzaImmagine => (t("Waiting for the image"), qui),
            Self::Pronto | Self::DaConfermare if a_fuoco => {
                (t("You are controlling"), t("Keys: customer"))
            }
            _ if collega => (t("Colleague controlling"), qui),
            Self::Pronto => (t("You can control"), qui),
            Self::Bloccato => (t("Mouse blocked"), qui),
            Self::DaConfermare => (t("Command sent"), qui),
            Self::NonDisponibile | Self::NonConcesso => (t("View only"), qui),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TUTTI: [Comando; 7] = [
        Comando::NonDisponibile,
        Comando::Ripresa,
        Comando::SenzaImmagine,
        Comando::DaConfermare,
        Comando::NonConcesso,
        Comando::Bloccato,
        Comando::Pronto,
    ];

    #[test]
    fn la_barra_non_dice_che_si_puo_comandare_se_non_e_vero() {
        for c in TUTTI {
            let (testo, tasti) = c.etichetta(false, false);
            assert_eq!(testo == "You can control", c == Comando::Pronto, "{c:?}");
            assert_eq!(tasti, "Keys: this PC");
        }
        for c in [
            Comando::Chiusa("x".into()),
            Comando::Ripresa,
            Comando::SenzaImmagine,
        ] {
            // Nemmeno se il mouse era sullo schermo o se comandava un collega.
            assert_ne!(c.etichetta(true, true).0, "You are controlling");
            assert_ne!(c.etichetta(true, true).0, "Colleague controlling");
        }
    }

    #[test]
    fn stato_distingue_fuoco_permesso_e_collega() {
        assert_eq!(
            Comando::Pronto.etichetta(false, true),
            ("You are controlling", "Keys: customer")
        );
        assert_eq!(
            Comando::Pronto.etichetta(true, false).0,
            "Colleague controlling"
        );
        assert_eq!(Comando::NonConcesso.etichetta(false, false).0, "View only");
    }

    #[test]
    fn un_guasto_si_dice_anche_mentre_si_annota() {
        assert!(Comando::Ripresa.avviso(true, true).contains("Network lost"));
        assert!(Comando::Pronto.avviso(true, true).contains("Annotating"));
    }
}
