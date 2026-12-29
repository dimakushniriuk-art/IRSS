//! Invio degli eventi a Windows (SendInput, tramite la libreria `enigo`).
//!
//! Il testo digitato usa Unicode (`enigo::text`): il carattere arriva uguale
//! anche se tecnico e macchina hanno layout di tastiera diversi. Le scorciatoie
//! (Ctrl+C) usano il tasto virtuale della lettera, non il carattere del layout.

use crate::{Button, Injector, InputError, InputEvent, KeyCode, NamedKey};
use enigo::{Axis, Coordinate, Direction, Enigo, Keyboard, Mouse, Settings};

/// Iniettore per Windows.
pub struct WindowsInjector {
    enigo: Enigo,
    origin_x: i32,
    origin_y: i32,
    width: i32,
    height: i32,
}

impl std::fmt::Debug for WindowsInjector {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WindowsInjector")
            .field("origin_x", &self.origin_x)
            .field("origin_y", &self.origin_y)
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
            origin_x: 0,
            origin_y: 0,
            width,
            height,
        })
    }

    fn target(&self, x: u16, y: u16) -> (i32, i32) {
        let px = self.origin_x + i32::from(x) * (self.width - 1).max(0) / 65535;
        let py = self.origin_y + i32::from(y) * (self.height - 1).max(0) / 65535;
        (px, py)
    }

    /// Porta il puntatore sul punto del desktop virtuale. Su uno schermo
    /// secondario l'assoluto di `enigo` copre solo lo schermo principale:
    /// si corregge a piccoli passi relativi, senza `unsafe`.
    fn move_to(&mut self, tx: i32, ty: i32) -> Result<(), InputError> {
        let err = |e: enigo::InputError| InputError::Inject(e.to_string());
        if self.origin_x == 0 && self.origin_y == 0 {
            return self.enigo.move_mouse(tx, ty, Coordinate::Abs).map_err(err);
        }
        for _ in 0..24 {
            let (cx, cy) = self.enigo.location().map_err(err)?;
            if (cx - tx).abs() <= 1 && (cy - ty).abs() <= 1 {
                return Ok(());
            }
            self.enigo
                .move_mouse(tx - cx, ty - cy, Coordinate::Rel)
                .map_err(err)?;
        }
        Ok(())
    }
}

fn letter_key(c: char) -> Option<enigo::Key> {
    use enigo::Key as E;
    Some(match c.to_ascii_uppercase() {
        'A' => E::A,
        'B' => E::B,
        'C' => E::C,
        'D' => E::D,
        'E' => E::E,
        'F' => E::F,
        'G' => E::G,
        'H' => E::H,
        'I' => E::I,
        'J' => E::J,
        'K' => E::K,
        'L' => E::L,
        'M' => E::M,
        'N' => E::N,
        'O' => E::O,
        'P' => E::P,
        'Q' => E::Q,
        'R' => E::R,
        'S' => E::S,
        'T' => E::T,
        'U' => E::U,
        'V' => E::V,
        'W' => E::W,
        'X' => E::X,
        'Y' => E::Y,
        'Z' => E::Z,
        '0' => E::Num0,
        '1' => E::Num1,
        '2' => E::Num2,
        '3' => E::Num3,
        '4' => E::Num4,
        '5' => E::Num5,
        '6' => E::Num6,
        '7' => E::Num7,
        '8' => E::Num8,
        '9' => E::Num9,
        _ => return None,
    })
}

fn key(k: KeyCode) -> enigo::Key {
    use enigo::Key as E;
    match k {
        KeyCode::Char(c) => letter_key(c).unwrap_or(E::Unicode(c)),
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
            NamedKey::Meta => E::Meta,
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
                let (px, py) = self.target(*x, *y);
                self.move_to(px, py)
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

    fn set_monitor(&mut self, x: i32, y: i32, w: u32, h: u32) {
        self.origin_x = x;
        self.origin_y = y;
        self.width = w as i32;
        self.height = h as i32;
    }
}
