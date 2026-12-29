//! Aiuto elevato: cattura lo schermo e applica mouse e tastiera.
//! Accetta comandi solo dal processo di rete, in formato chiuso.

#![forbid(unsafe_code)]

use ters_industry_input::InputEvent;
use ters_industry_sessione_nt::{MSG_COMANDO, comando_aiuto_ok};

/// Decodifica un comando dell'aiuto. Formato, lunghezza o tipo sbagliati: si nega.
pub fn comando_da_tubo(tipo: u8, payload: &[u8]) -> Result<InputEvent, &'static str> {
    if !comando_aiuto_ok(tipo, payload) {
        return Err("comando aiuto rifiutato");
    }
    if tipo != MSG_COMANDO {
        return Err("tipo non comando");
    }
    InputEvent::from_bytes(payload).map_err(|_| "comando non valido")
}

/// Vero se l'aiuto può partire: solo consenso completo.
pub fn aiuto_ammesso(consenso_completo: bool) -> bool {
    consenso_completo
}

/// Stato dei modificatori iniettati dal tecnico.
#[derive(Debug, Default, Clone, Copy)]
pub struct TastiTecnico {
    /// Ctrl premuto dal tecnico.
    pub ctrl: bool,
    /// Maiusc premuto dal tecnico.
    pub shift: bool,
}

impl TastiTecnico {
    /// Aggiorna lo stato. Vero se questo evento completerebbe Ctrl+Maiusc+F12.
    pub fn stop_dal_tecnico(&mut self, ev: &InputEvent) -> bool {
        let InputEvent::Key { key, down } = ev else {
            return false;
        };
        match key {
            ters_industry_input::KeyCode::Named(ters_industry_input::NamedKey::Ctrl) => {
                self.ctrl = *down;
                false
            }
            ters_industry_input::KeyCode::Named(ters_industry_input::NamedKey::Shift) => {
                self.shift = *down;
                false
            }
            ters_industry_input::KeyCode::Named(ters_industry_input::NamedKey::F(12))
                if *down && self.ctrl && self.shift =>
            {
                true
            }
            _ => false,
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use ters_industry_input::{Button, InputEvent};
    use ters_industry_sessione_nt::{MSG_CHAT, MSG_COMANDO};

    #[test]
    fn comando_valido_passa() {
        let ev = InputEvent::MouseMove { x: 10, y: 20 };
        let bytes = ev.to_bytes();
        let letto = comando_da_tubo(MSG_COMANDO, &bytes).unwrap();
        assert_eq!(letto, ev);
        let click = InputEvent::Button {
            button: Button::Left,
            down: true,
        };
        assert!(comando_da_tubo(MSG_COMANDO, &click.to_bytes()).is_ok());
    }

    #[test]
    fn comando_rifiutato() {
        assert!(comando_da_tubo(MSG_CHAT, b"ciao").is_err());
        assert!(comando_da_tubo(MSG_COMANDO, b"SAS").is_err());
        assert!(comando_da_tubo(MSG_COMANDO, br"C:\Windows\notepad.exe").is_err());
        assert!(comando_da_tubo(MSG_COMANDO, b"non-cbor").is_err());
        assert!(!aiuto_ammesso(false));
        assert!(aiuto_ammesso(true));
    }

    #[test]
    fn combinazione_stop_del_tecnico_si_scarta() {
        let mut t = TastiTecnico::default();
        let ctrl = InputEvent::Key {
            key: ters_industry_input::KeyCode::Named(ters_industry_input::NamedKey::Ctrl),
            down: true,
        };
        let shift = InputEvent::Key {
            key: ters_industry_input::KeyCode::Named(ters_industry_input::NamedKey::Shift),
            down: true,
        };
        let f12 = InputEvent::Key {
            key: ters_industry_input::KeyCode::Named(ters_industry_input::NamedKey::F(12)),
            down: true,
        };
        assert!(!t.stop_dal_tecnico(&ctrl));
        assert!(!t.stop_dal_tecnico(&shift));
        assert!(t.stop_dal_tecnico(&f12));
        let meta = InputEvent::Key {
            key: ters_industry_input::KeyCode::Named(ters_industry_input::NamedKey::Meta),
            down: true,
        };
        assert!(!t.stop_dal_tecnico(&meta));
        assert!(comando_da_tubo(MSG_COMANDO, &meta.to_bytes()).is_ok());
    }
}
