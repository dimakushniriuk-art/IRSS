//! Invio degli eventi a Windows (SendInput, tramite la libreria `enigo`).

use crate::{Button, Injector, InputError, InputEvent, KeyCode, NamedKey};
use enigo::{Axis, Coordinate, Direction, Enigo, Keyboard, Mouse, Settings};

/// Iniettore per Windows.
pub struct WindowsInjector {
    enigo: Enigo,
    width: i32,
    height: i32,
}

impl std::fmt::Debug for WindowsInjector {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WindowsInjector")
            .field("width", &self.width)
            .field("height", &self.height)
            .finish()
    }
}

impl WindowsInjector {
    /// Prepara l'invio sullo schermo principale.
    pub fn new() -> Result<Self, InputError> {
        let enigo =
            Enigo::new(&Settings::default()).map_err(|e| InputError::Inject(e.to_string()))?;
        let (width, height) = enigo
            .main_display()
            .map_err(|e| InputError::Inject(e.to_string()))?;
        Ok(WindowsInjector {
            enigo,
            width,
            height,
        })
    }
}

fn key(k: KeyCode) -> enigo::Key {
    use enigo::Key as E;
    match k {
        KeyCode::Char(c) => E::Unicode(c),
        KeyCode::Named(n) => match n {
            NamedKey::Enter => E::Return,
            NamedKey::Tab => E::Tab,
            NamedKey::Escape => E::Escape,
            NamedKey::Space => E::Space,
            NamedKey::Backspace => E::Backspace,
            NamedKey::Delete => E::Delete,
            NamedKey::Insert => E::Insert,
            NamedKey::Home => E::Home,
            NamedKey::End => E::End,
            NamedKey::PageUp => E::PageUp,
            NamedKey::PageDown => E::PageDown,
            NamedKey::Up => E::UpArrow,
            NamedKey::Down => E::DownArrow,
            NamedKey::Left => E::LeftArrow,
            NamedKey::Right => E::RightArrow,
            NamedKey::F(1) => E::F1,
            NamedKey::F(2) => E::F2,
            NamedKey::F(3) => E::F3,
            NamedKey::F(4) => E::F4,
            NamedKey::F(5) => E::F5,
            NamedKey::F(6) => E::F6,
            NamedKey::F(7) => E::F7,
            NamedKey::F(8) => E::F8,
            NamedKey::F(9) => E::F9,
            NamedKey::F(10) => E::F10,
            NamedKey::F(11) => E::F11,
            NamedKey::F(_) => E::F12,
            NamedKey::Ctrl => E::Control,
            NamedKey::Shift => E::Shift,
            NamedKey::Alt => E::Alt,
        },
    }
}

impl Injector for WindowsInjector {
    fn inject(&mut self, ev: &InputEvent) -> Result<(), InputError> {
        let err = |e: enigo::InputError| InputError::Inject(e.to_string());
        let dir = |down: bool| {
            if down {
                Direction::Press
            } else {
                Direction::Release
            }
        };
        match ev {
            InputEvent::MouseMove { x, y } => {
                let px = i32::from(*x) * (self.width - 1).max(0) / 65535;
                let py = i32::from(*y) * (self.height - 1).max(0) / 65535;
                self.enigo.move_mouse(px, py, Coordinate::Abs).map_err(err)
            }
            InputEvent::Button { button, down } => {
                let b = match button {
                    Button::Left => enigo::Button::Left,
                    Button::Right => enigo::Button::Right,
                    Button::Middle => enigo::Button::Middle,
                };
                self.enigo.button(b, dir(*down)).map_err(err)
            }
            InputEvent::Wheel { dy } => self
                .enigo
                .scroll(i32::from(*dy), Axis::Vertical)
                .map_err(err),
            InputEvent::Key { key: k, down } => self.enigo.key(key(*k), dir(*down)).map_err(err),
            InputEvent::Text(t) => self.enigo.text(t).map_err(err),
        }
    }
}
