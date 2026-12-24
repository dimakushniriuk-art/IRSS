//! IRSS - modulo `input`: mouse e tastiera del tecnico, filtrati sulla macchina.
//!
//! Il tecnico invia eventi; la macchina li fa passare da [`InputGate`], che
//! applica il profilo accettato dal cliente (senza «controllo» nessun evento
//! passa) e il consenso dato durante la sessione (mouse e tastiera abilitati
//! dal cliente con un clic, bloccabili in ogni momento), accetta solo tasti di un elenco chiuso, limita la frequenza e
//! rilascia tutti i tasti premuti a fine sessione.
#![forbid(unsafe_code)]

use irss_proto::session::Profile;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::time::{Duration, Instant};

/// Massimo di eventi al secondo accettati dal tecnico.
pub const MAX_EVENTS_PER_SECOND: u32 = 400;
/// Lunghezza massima di un testo digitato in un solo evento.
pub const MAX_TEXT: usize = 64;

/// Errori del modulo input.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum InputError {
    /// Evento rifiutato dal filtro.
    #[error("event rejected: {0}")]
    Rejected(&'static str),
    /// Messaggio non valido.
    #[error("invalid event")]
    Invalid,
    /// Il sistema non ha accettato l'evento.
    #[error("event inject failed: {0}")]
    Inject(String),
}

/// Pulsante del mouse.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Button {
    /// Sinistro.
    Left,
    /// Destro.
    Right,
    /// Centrale.
    Middle,
}

/// Tasti speciali consentiti. Il tasto Windows non c'è di proposito.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[allow(missing_docs)]
pub enum NamedKey {
    Enter,
    Tab,
    Escape,
    Space,
    Backspace,
    Delete,
    Insert,
    Home,
    End,
    PageUp,
    PageDown,
    Up,
    Down,
    Left,
    Right,
    /// Tasti funzione F1-F12.
    F(u8),
    Ctrl,
    Shift,
    Alt,
}

/// Un tasto: speciale o carattere.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum KeyCode {
    /// Tasto speciale.
    Named(NamedKey),
    /// Carattere (per scorciatoie come Ctrl+C).
    Char(char),
}

/// Evento di mouse o tastiera.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum InputEvent {
    /// Posizione assoluta, 0..=65535 su tutta la larghezza e l'altezza dello schermo.
    MouseMove {
        /// Orizzontale.
        x: u16,
        /// Verticale.
        y: u16,
    },
    /// Pulsante premuto o rilasciato.
    Button {
        /// Quale pulsante.
        button: Button,
        /// Premuto (`true`) o rilasciato.
        down: bool,
    },
    /// Rotellina: scatti verso l'alto (negativi) o il basso (positivi).
    Wheel {
        /// Scatti.
        dy: i8,
    },
    /// Tasto premuto o rilasciato.
    Key {
        /// Quale tasto.
        key: KeyCode,
        /// Premuto (`true`) o rilasciato.
        down: bool,
    },
    /// Testo digitato.
    Text(String),
}

impl InputEvent {
    /// Codifica per il canale.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        // La scrittura in un Vec non può fallire per questi tipi.
        let _ = ciborium::into_writer(self, &mut out);
        out
    }

    /// Decodifica dal canale.
    pub fn from_bytes(b: &[u8]) -> Result<Self, InputError> {
        if b.len() > 1024 {
            return Err(InputError::Invalid);
        }
        ciborium::from_reader(b).map_err(|_| InputError::Invalid)
    }
}

/// Filtro sulla macchina: profilo, elenco dei tasti, frequenza, tasti premuti.
#[derive(Debug)]
pub struct InputGate {
    profile: Profile,
    enabled: bool,
    keys_down: HashSet<KeyCode>,
    buttons_down: HashSet<Button>,
    window_start: Option<Instant>,
    in_window: u32,
}

impl InputGate {
    /// Nuovo filtro per il profilo accettato dal cliente, già abilitato
    /// (prove e terminale). Il programma del cliente usa [`InputGate::paused`].
    pub fn new(profile: Profile) -> Self {
        let mut g = Self::paused(profile);
        g.enabled = profile.control;
        g
    }

    /// Nuovo filtro che non lascia passare nulla finché il cliente non abilita
    /// mouse e tastiera con [`InputGate::set_enabled`].
    pub fn paused(profile: Profile) -> Self {
        InputGate {
            profile,
            enabled: false,
            keys_down: HashSet::new(),
            buttons_down: HashSet::new(),
            window_start: None,
            in_window: 0,
        }
    }

    /// Il cliente abilita o blocca mouse e tastiera. Abilitare è possibile solo
    /// se il profilo accettato comprende il controllo. Bloccando, restituisce
    /// gli eventi per rilasciare tasti e pulsanti rimasti premuti.
    pub fn set_enabled(&mut self, on: bool) -> Result<Vec<InputEvent>, InputError> {
        if on && !self.profile.control {
            return Err(InputError::Rejected("the customer granted view only"));
        }
        self.enabled = on;
        Ok(if on { Vec::new() } else { self.release_all() })
    }

    /// Vero se mouse e tastiera del tecnico passano.
    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Controlla un evento. Se passa, lo restituisce pronto per l'invio al sistema.
    pub fn check(&mut self, ev: InputEvent, now: Instant) -> Result<InputEvent, InputError> {
        if !self.profile.control {
            return Err(InputError::Rejected("the customer granted view only"));
        }
        if !self.enabled {
            return Err(InputError::Rejected(
                "the customer has not enabled mouse and keyboard",
            ));
        }
        // Un rilascio scartato lascerebbe il pulsante premuto sulla macchina.
        let release = match &ev {
            InputEvent::Button {
                button,
                down: false,
            } => self.buttons_down.contains(button),
            InputEvent::Key { key, down: false } => self.keys_down.contains(key),
            _ => false,
        };
        match self.window_start {
            _ if release => {}
            Some(s) if now.duration_since(s) < Duration::from_secs(1) => {
                self.in_window += 1;
                if self.in_window > MAX_EVENTS_PER_SECOND {
                    return Err(InputError::Rejected("too many events per second"));
                }
            }
            _ => {
                self.window_start = Some(now);
                self.in_window = 1;
            }
        }
        match &ev {
            InputEvent::MouseMove { .. } => {}
            InputEvent::Button { button, down } => {
                if *down {
                    self.buttons_down.insert(*button);
                } else {
                    self.buttons_down.remove(button);
                }
            }
            InputEvent::Wheel { dy } => {
                if !(-10..=10).contains(dy) {
                    return Err(InputError::Rejected("wheel"));
                }
            }
            InputEvent::Key { key, down } => {
                match key {
                    KeyCode::Named(NamedKey::F(n)) if !(1..=12).contains(n) => {
                        return Err(InputError::Rejected("function key"));
                    }
                    KeyCode::Char(c) if c.is_control() => {
                        return Err(InputError::Rejected("control character"));
                    }
                    _ => {}
                }
                if *down {
                    self.keys_down.insert(*key);
                } else {
                    self.keys_down.remove(key);
                }
            }
            InputEvent::Text(t) => {
                if t.chars().count() > MAX_TEXT || t.chars().any(char::is_control) {
                    return Err(InputError::Rejected("text"));
                }
            }
        }
        Ok(ev)
    }

    /// Eventi per rilasciare tutto ciò che il tecnico ha lasciato premuto.
    /// Da inviare al sistema quando la sessione si chiude.
    pub fn release_all(&mut self) -> Vec<InputEvent> {
        let mut out: Vec<InputEvent> = self
            .keys_down
            .drain()
            .map(|key| InputEvent::Key { key, down: false })
            .collect();
        out.extend(self.buttons_down.drain().map(|button| InputEvent::Button {
            button,
            down: false,
        }));
        out
    }
}

/// Invia gli eventi al sistema operativo.
pub trait Injector {
    /// Invia un evento già filtrato.
    fn inject(&mut self, ev: &InputEvent) -> Result<(), InputError>;
    /// Schermo su cui mappare il mouse (origine e dimensione nel desktop virtuale).
    fn set_monitor(&mut self, _x: i32, _y: i32, _w: u32, _h: u32) {}
}

/// Iniettore di prova: scrive gli eventi nel terminale invece di inviarli.
#[derive(Debug, Default)]
pub struct LogInjector;

impl Injector for LogInjector {
    fn inject(&mut self, ev: &InputEvent) -> Result<(), InputError> {
        match ev {
            InputEvent::MouseMove { .. } => {}
            other => println!("[input simulato] {other:?}"),
        }
        Ok(())
    }
}

mod local;
pub use local::set_local_blocked;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::WindowsInjector;

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn full() -> Profile {
        Profile {
            view: true,
            control: true,
            files: false,
        }
    }

    #[test]
    fn solo_visualizzazione_blocca_tutto() {
        let mut g = InputGate::new(Profile::VIEW_ONLY);
        let now = Instant::now();
        for ev in [
            InputEvent::MouseMove { x: 1, y: 1 },
            InputEvent::Text("ciao".into()),
            InputEvent::Key {
                key: KeyCode::Named(NamedKey::Enter),
                down: true,
            },
        ] {
            assert!(g.check(ev, now).is_err());
        }
    }

    #[test]
    fn mouse_e_tastiera_solo_dopo_il_consenso_del_cliente() {
        let now = Instant::now();
        let click = InputEvent::Button {
            button: Button::Left,
            down: true,
        };
        let mut g = InputGate::paused(full());
        assert!(!g.is_enabled());
        assert!(g.check(click.clone(), now).is_err());
        assert!(g.set_enabled(true).unwrap().is_empty());
        assert!(g.check(click.clone(), now).is_ok());
        // Bloccando, il pulsante rimasto premuto viene rilasciato.
        assert_eq!(
            g.set_enabled(false).unwrap(),
            vec![InputEvent::Button {
                button: Button::Left,
                down: false
            }]
        );
        assert!(g.check(click, now).is_err());
        // Senza «controllo» nel profilo firmato il cliente non può abilitare.
        let mut v = InputGate::paused(Profile::VIEW_ONLY);
        assert!(v.set_enabled(true).is_err());
        assert!(!v.is_enabled());
    }

    #[test]
    fn eventi_validi_passano_e_si_codificano() {
        let mut g = InputGate::new(full());
        let ev = InputEvent::Key {
            key: KeyCode::Char('c'),
            down: true,
        };
        let back = InputEvent::from_bytes(&ev.to_bytes()).unwrap();
        assert_eq!(g.check(back, Instant::now()).unwrap(), ev);
    }

    #[test]
    fn tasti_e_testi_non_consentiti() {
        let mut g = InputGate::new(full());
        let now = Instant::now();
        let bad = [
            InputEvent::Key {
                key: KeyCode::Named(NamedKey::F(13)),
                down: true,
            },
            InputEvent::Key {
                key: KeyCode::Char('\u{1b}'),
                down: true,
            },
            InputEvent::Text("a\nb".into()),
            InputEvent::Text("x".repeat(MAX_TEXT + 1)),
            InputEvent::Wheel { dy: 100 },
        ];
        for ev in bad {
            assert!(g.check(ev, now).is_err());
        }
        assert!(InputEvent::from_bytes(&[0xff; 2000]).is_err());
    }

    #[test]
    fn limite_di_frequenza() {
        let mut g = InputGate::new(full());
        let now = Instant::now();
        let mv = InputEvent::MouseMove { x: 5, y: 5 };
        for _ in 0..MAX_EVENTS_PER_SECOND {
            g.check(mv.clone(), now).unwrap();
        }
        assert!(g.check(mv.clone(), now).is_err());
        assert!(g.check(mv, now + Duration::from_secs(1)).is_ok());
    }

    #[test]
    fn il_rilascio_passa_anche_oltre_il_limite() {
        let mut g = InputGate::new(full());
        let now = Instant::now();
        let button = |down| InputEvent::Button {
            button: Button::Left,
            down,
        };
        g.check(button(true), now).unwrap();
        while g.check(InputEvent::MouseMove { x: 1, y: 1 }, now).is_ok() {}
        assert!(g.check(button(false), now).is_ok());
        assert!(g.release_all().is_empty());
        // Un rilascio senza pressione conta come gli altri eventi.
        assert!(g.check(button(false), now).is_err());
    }

    #[test]
    fn a_fine_sessione_si_rilascia_tutto() {
        let mut g = InputGate::new(full());
        let now = Instant::now();
        let ctrl = KeyCode::Named(NamedKey::Ctrl);
        g.check(
            InputEvent::Key {
                key: ctrl,
                down: true,
            },
            now,
        )
        .unwrap();
        g.check(
            InputEvent::Button {
                button: Button::Left,
                down: true,
            },
            now,
        )
        .unwrap();
        let rel = g.release_all();
        assert_eq!(rel.len(), 2);
        assert!(rel.contains(&InputEvent::Key {
            key: ctrl,
            down: false
        }));
        assert!(rel.contains(&InputEvent::Button {
            button: Button::Left,
            down: false
        }));
        assert!(g.release_all().is_empty());
    }
}
