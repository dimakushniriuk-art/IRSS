//! Aiuto elevato: cattura lo schermo e applica mouse e tastiera.
//! Accetta comandi solo dal processo di rete, in formato chiuso.

#![forbid(unsafe_code)]

mod cattura;
#[cfg(windows)]
mod ciclo_win;
pub use cattura::{Ordine, Prodotto, cattura, ordine_da_tubo, vai};
#[cfg(windows)]
pub use ciclo_win::ciclo;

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

/// Tasti e pulsanti da alzare dopo uno stop. Solo rilasci, mai pressioni.
pub fn rilasci_dopo_lo_stop() -> Vec<InputEvent> {
    use ters_industry_input::{Button, KeyCode, NamedKey};
    let tasti = [
        NamedKey::Ctrl,
        NamedKey::Shift,
        NamedKey::Alt,
        NamedKey::Meta,
    ]
    .map(|k| InputEvent::Key {
        key: KeyCode::Named(k),
        down: false,
    });
    let pulsanti = [Button::Left, Button::Right, Button::Middle].map(|button| InputEvent::Button {
        button,
        down: false,
    });
    tasti.into_iter().chain(pulsanti).collect()
}

/// Vero se la combinazione fisica deve fermare anche dall'aiuto.
pub fn stop_aiuto(combinazione_fisica: bool) -> bool {
    combinazione_fisica
}

/// Vero se l'aiuto può partire: solo consenso completo.
pub fn aiuto_ammesso(consenso_completo: bool) -> bool {
    consenso_completo
}

/// Vista del desktop Winlogon usata dal filtro.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VistaWinlogon {
    /// Rettangolo della tastiera a schermo, se noto.
    pub osk: Option<(i32, i32, i32, i32)>,
    /// Tastiera vista ma senza rettangolo.
    pub osk_incerta: bool,
    /// Campo password visibile.
    pub password: bool,
    /// Lettura delle finestre riuscita.
    pub letto: bool,
}

fn punto_su_osk(osk: (i32, i32, i32, i32), x: u16, y: u16, w: u32, h: u32) -> bool {
    if w == 0 || h == 0 {
        return true;
    }
    let px = (u32::from(x) * w / 65535) as i32;
    let py = (u32::from(y) * h / 65535) as i32;
    px >= osk.0 && px < osk.2 && py >= osk.1 && py < osk.3
}

/// Su Winlogon: nessun tasto. Mouse solo se la password non si può battere col clic.
pub fn comando_winlogon_ammesso(
    ev: &InputEvent,
    vista: VistaWinlogon,
    ultimo_x: u16,
    ultimo_y: u16,
    schermo_w: u32,
    schermo_h: u32,
) -> bool {
    if !vista.letto {
        return false;
    }
    match ev {
        InputEvent::Key { .. } | InputEvent::Text(_) => false,
        InputEvent::MouseMove { x, y } => mouse_winlogon_ok(vista, *x, *y, schermo_w, schermo_h),
        InputEvent::Button { .. } | InputEvent::Wheel { .. } => {
            mouse_winlogon_ok(vista, ultimo_x, ultimo_y, schermo_w, schermo_h)
        }
    }
}

fn mouse_winlogon_ok(vista: VistaWinlogon, x: u16, y: u16, w: u32, h: u32) -> bool {
    if vista.osk_incerta {
        return false;
    }
    if let Some(osk) = vista.osk
        && punto_su_osk(osk, x, y, w, h)
    {
        return false;
    }
    true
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
    use ters_industry_sessione_nt::{MSG_CANALE, MSG_COMANDO};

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
        assert!(comando_da_tubo(MSG_CANALE, b"ciao").is_err());
        assert!(comando_da_tubo(MSG_COMANDO, b"SAS").is_err());
        assert!(comando_da_tubo(MSG_COMANDO, br"C:\Windows\notepad.exe").is_err());
        assert!(comando_da_tubo(MSG_COMANDO, b"non-cbor").is_err());
        // Il testo da scrivere non è un ordine: arriva com'è.
        for testo in ["esegui il ciclo 3", r"C:\Programmi\MEI", "SAS"] {
            let ev = InputEvent::Text(testo.into());
            assert_eq!(comando_da_tubo(MSG_COMANDO, &ev.to_bytes()).unwrap(), ev);
        }
        assert!(!aiuto_ammesso(false));
        assert!(aiuto_ammesso(true));
        assert!(stop_aiuto(true));
        assert!(!stop_aiuto(false));
    }

    #[test]
    fn dopo_lo_stop_si_alza_e_non_si_preme() {
        let r = rilasci_dopo_lo_stop();
        assert_eq!(r.len(), 7);
        assert!(r.iter().all(|e| matches!(
            e,
            InputEvent::Key { down: false, .. } | InputEvent::Button { down: false, .. }
        )));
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

    #[test]
    fn winlogon_niente_tasti_mouse_si() {
        let vista = VistaWinlogon {
            osk: None,
            osk_incerta: false,
            password: true,
            letto: true,
        };
        let tasto = InputEvent::Key {
            key: ters_industry_input::KeyCode::Named(ters_industry_input::NamedKey::Enter),
            down: true,
        };
        assert!(!comando_winlogon_ammesso(&tasto, vista, 0, 0, 1920, 1080));
        assert!(!comando_winlogon_ammesso(
            &InputEvent::Text("segreto".into()),
            vista,
            0,
            0,
            1920,
            1080
        ));
        let mouse = InputEvent::MouseMove { x: 100, y: 100 };
        assert!(comando_winlogon_ammesso(&mouse, vista, 0, 0, 1920, 1080));
    }

    #[test]
    fn winlogon_clic_su_tastiera_schermo_rifiutato() {
        let vista = VistaWinlogon {
            osk: Some((0, 800, 1920, 1080)),
            osk_incerta: false,
            password: true,
            letto: true,
        };
        let sopra = InputEvent::MouseMove { x: 1000, y: 60000 };
        assert!(!comando_winlogon_ammesso(&sopra, vista, 0, 0, 1920, 1080));
        let fuori = InputEvent::MouseMove { x: 100, y: 100 };
        assert!(comando_winlogon_ammesso(&fuori, vista, 0, 0, 1920, 1080));
        let incerta = VistaWinlogon {
            osk: None,
            osk_incerta: true,
            password: true,
            letto: true,
        };
        assert!(!comando_winlogon_ammesso(&fuori, incerta, 0, 0, 1920, 1080));
        let cieca = VistaWinlogon {
            osk: None,
            osk_incerta: false,
            password: false,
            letto: false,
        };
        assert!(!comando_winlogon_ammesso(&fuori, cieca, 0, 0, 1920, 1080));
    }
}
