//! Finestra del tecnico: schermo del cliente, mouse e tastiera, chat e «Termina».

use crate::tools::{Action, COMMANDS, Tools, command};
use eframe::egui;
use irss_chat::SAFETY_TEXTS;
use irss_input::{Button, InputEvent, KeyCode, NamedKey};
use irss_screen::Decoder;
use irss_transport::Outgoing;
use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::mpsc;

/// Stato condiviso tra la rete e la finestra.
#[derive(Debug, Default)]
pub struct Shared {
    /// Schermo ricostruito.
    pub decoder: Decoder,
    /// Aumenta a ogni aggiornamento dello schermo.
    pub version: u64,
    /// Messaggi di chat (ultimi).
    pub chat: Vec<String>,
    /// Motivo di chiusura, quando la sessione è finita.
    pub closed: Option<String>,
    /// Per chiedere alla finestra di ridisegnarsi.
    pub ctx: Option<egui::Context>,
}

impl Shared {
    /// Aggiunge una riga di chat tenendo solo le ultime.
    pub fn push_chat(&mut self, line: String) {
        self.chat.push(line);
        let n = self.chat.len();
        if n > 8 {
            self.chat.drain(..n - 8);
        }
    }

    /// Chiede un nuovo disegno della finestra.
    pub fn repaint(&self) {
        if let Some(c) = &self.ctx {
            c.request_repaint();
        }
    }
}

/// Carica un carattere di sistema (nessun carattere incluso nel programma).
pub fn system_fonts() -> Option<egui::FontDefinitions> {
    const CANDIDATES: &[&str] = &[
        "C:\\Windows\\Fonts\\segoeui.ttf",
        "C:\\Windows\\Fonts\\arial.ttf",
        "/System/Library/Fonts/Supplemental/Arial.ttf",
        "/Library/Fonts/Arial.ttf",
        "/System/Library/Fonts/Geneva.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
    ];
    let data = CANDIDATES.iter().find_map(|p| std::fs::read(p).ok())?;
    let mut fonts = egui::FontDefinitions::empty();
    fonts
        .font_data
        .insert("sistema".into(), Arc::new(egui::FontData::from_owned(data)));
    for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        fonts.families.insert(family, vec!["sistema".into()]);
    }
    Some(fonts)
}

/// La finestra.
pub struct Viewer {
    shared: Arc<Mutex<Shared>>,
    out: mpsc::Sender<Outgoing>,
    title: String,
    permissions: String,
    control: bool,
    tex: Option<egui::TextureHandle>,
    seen: u64,
    chat_line: String,
    remote_focus: bool,
    mods: (bool, bool, bool),
    keys_down: HashSet<KeyCode>,
    buttons_down: HashSet<Button>,
    last_move: Option<(u16, u16)>,
    ended: bool,
    tools: Arc<Tools>,
    critical: bool,
    file_path: String,
    safety: usize,
}

impl Viewer {
    /// Nuova finestra.
    pub fn new(
        shared: Arc<Mutex<Shared>>,
        out: mpsc::Sender<Outgoing>,
        title: String,
        permissions: String,
        control: bool,
        tools: Arc<Tools>,
    ) -> Self {
        Viewer {
            shared,
            out,
            title,
            permissions,
            control,
            tex: None,
            seen: 0,
            chat_line: String::new(),
            remote_focus: false,
            mods: (false, false, false),
            keys_down: HashSet::new(),
            buttons_down: HashSet::new(),
            last_move: None,
            ended: false,
            tools,
            critical: false,
            file_path: String::new(),
            safety: 0,
        }
    }

    fn run_command(&mut self, line: &str, critical: bool) {
        let (echo, out) = match command(line, critical, &self.tools) {
            Action::Send { echo, out } => (echo, Some(out)),
            Action::Info(t) => (t, None),
            Action::None => return,
        };
        if let Ok(mut s) = self.shared.lock() {
            for l in echo.lines() {
                s.push_chat(l.to_owned());
            }
        }
        if let Some(o) = out {
            let _ = self.out.try_send(o);
        }
    }

    fn send_input(&self, ev: InputEvent) {
        // Coda piena: l'evento si perde invece di bloccare la finestra.
        let _ = self.out.try_send(Outgoing::Input(ev.to_bytes()));
    }

    fn end(&mut self) {
        if !self.ended {
            self.ended = true;
            let _ = self.out.try_send(Outgoing::End);
        }
    }

    fn key(&mut self, key: KeyCode, down: bool) {
        if down {
            self.keys_down.insert(key);
        } else if !self.keys_down.remove(&key) {
            return;
        }
        self.send_input(InputEvent::Key { key, down });
    }

    fn forward(&mut self, events: &[egui::Event], rect: egui::Rect) {
        let norm = |p: egui::Pos2| {
            let x = ((p.x - rect.min.x) / rect.width()).clamp(0.0, 1.0);
            let y = ((p.y - rect.min.y) / rect.height()).clamp(0.0, 1.0);
            ((x * 65535.0) as u16, (y * 65535.0) as u16)
        };
        for ev in events {
            match ev {
                egui::Event::PointerMoved(p) if rect.contains(*p) => {
                    let (x, y) = norm(*p);
                    if self.last_move != Some((x, y)) {
                        self.last_move = Some((x, y));
                        self.send_input(InputEvent::MouseMove { x, y });
                    }
                }
                egui::Event::PointerButton {
                    pos,
                    button,
                    pressed,
                    ..
                } => {
                    let button = match button {
                        egui::PointerButton::Primary => Button::Left,
                        egui::PointerButton::Secondary => Button::Right,
                        egui::PointerButton::Middle => Button::Middle,
                        _ => continue,
                    };
                    // Pressione solo sull'immagine; rilascio solo se la pressione è stata inviata.
                    let send = if *pressed {
                        rect.contains(*pos) && self.buttons_down.insert(button)
                    } else {
                        self.buttons_down.remove(&button)
                    };
                    if !send {
                        continue;
                    }
                    let (x, y) = norm(*pos);
                    self.send_input(InputEvent::MouseMove { x, y });
                    self.send_input(InputEvent::Button {
                        button,
                        down: *pressed,
                    });
                }
                egui::Event::MouseWheel { unit, delta, .. } if self.remote_focus => {
                    let lines = match unit {
                        egui::MouseWheelUnit::Line => delta.y,
                        egui::MouseWheelUnit::Point => delta.y / 40.0,
                        egui::MouseWheelUnit::Page => delta.y * 10.0,
                    };
                    let dy = (-lines.round()).clamp(-10.0, 10.0) as i8;
                    if dy != 0 {
                        self.send_input(InputEvent::Wheel { dy });
                    }
                }
                egui::Event::ModifiersChanged(m) if self.remote_focus => {
                    let now = (m.ctrl || m.mac_cmd, m.shift, m.alt);
                    // Ctrl o Alt rilasciati: si rilasciano anche le lettere delle scorciatoie.
                    if (self.mods.0 && !now.0) || (self.mods.2 && !now.2) {
                        let chars: Vec<KeyCode> = self
                            .keys_down
                            .iter()
                            .filter(|k| matches!(k, KeyCode::Char(_)))
                            .copied()
                            .collect();
                        for k in chars {
                            self.key(k, false);
                        }
                    }
                    let pairs = [
                        (self.mods.0, now.0, NamedKey::Ctrl),
                        (self.mods.1, now.1, NamedKey::Shift),
                        (self.mods.2, now.2, NamedKey::Alt),
                    ];
                    for (before, after, k) in pairs {
                        if before != after {
                            self.key(KeyCode::Named(k), after);
                        }
                    }
                    self.mods = now;
                }
                egui::Event::Copy | egui::Event::Cut | egui::Event::Paste(_)
                    if self.remote_focus =>
                {
                    // Scorciatoie: si inviano i tasti, non il contenuto degli appunti.
                    let c = match ev {
                        egui::Event::Copy => 'c',
                        egui::Event::Cut => 'x',
                        _ => 'v',
                    };
                    self.key(KeyCode::Char(c), true);
                }
                egui::Event::Key { key, pressed, .. } if self.remote_focus => {
                    if let Some(k) = map_key(*key, self.mods.0 || self.mods.2) {
                        self.key(k, *pressed);
                    }
                }
                egui::Event::Text(t) if self.remote_focus && !self.mods.0 => {
                    self.send_input(InputEvent::Text(t.clone()));
                }
                _ => {}
            }
        }
    }
}

/// Tasti speciali sempre; lettere e cifre solo con Ctrl o Alt (altrimenti
/// arrivano come testo).
fn map_key(key: egui::Key, with_command: bool) -> Option<KeyCode> {
    use egui::Key as K;
    let named = match key {
        K::Enter => NamedKey::Enter,
        K::Tab => NamedKey::Tab,
        K::Escape => NamedKey::Escape,
        K::Backspace => NamedKey::Backspace,
        K::Delete => NamedKey::Delete,
        K::Insert => NamedKey::Insert,
        K::Home => NamedKey::Home,
        K::End => NamedKey::End,
        K::PageUp => NamedKey::PageUp,
        K::PageDown => NamedKey::PageDown,
        K::ArrowUp => NamedKey::Up,
        K::ArrowDown => NamedKey::Down,
        K::ArrowLeft => NamedKey::Left,
        K::ArrowRight => NamedKey::Right,
        K::F1 => NamedKey::F(1),
        K::F2 => NamedKey::F(2),
        K::F3 => NamedKey::F(3),
        K::F4 => NamedKey::F(4),
        K::F5 => NamedKey::F(5),
        K::F6 => NamedKey::F(6),
        K::F7 => NamedKey::F(7),
        K::F8 => NamedKey::F(8),
        K::F9 => NamedKey::F(9),
        K::F10 => NamedKey::F(10),
        K::F11 => NamedKey::F(11),
        K::F12 => NamedKey::F(12),
        other => {
            let name = other.name();
            let mut chars = name.chars();
            return match (chars.next(), chars.next()) {
                (Some(c), None) if with_command && c.is_ascii_alphanumeric() => {
                    Some(KeyCode::Char(c.to_ascii_lowercase()))
                }
                _ => None,
            };
        }
    };
    Some(KeyCode::Named(named))
}

impl eframe::App for Viewer {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let (chat, closed) = {
            let Ok(s) = self.shared.lock() else {
                return;
            };
            if s.version != self.seen {
                self.seen = s.version;
                if let Some(f) = s.decoder.frame() {
                    let img = egui::ColorImage::from_rgba_unmultiplied(
                        [f.width as usize, f.height as usize],
                        &f.rgba,
                    );
                    match &mut self.tex {
                        Some(t) => t.set(img, egui::TextureOptions::LINEAR),
                        None => {
                            self.tex = Some(ctx.load_texture(
                                "schermo",
                                img,
                                egui::TextureOptions::LINEAR,
                            ));
                        }
                    }
                }
            }
            (s.chat.clone(), s.closed.clone())
        };
        if ctx.input(|i| i.viewport().close_requested()) {
            self.end();
        }

        egui::Panel::top("barra").show(ui, |ui| {
            ui.horizontal(|ui| {
                match &closed {
                    None => {
                        ui.label(
                            egui::RichText::new(format!("● Sessione attiva con {}", self.title))
                                .strong()
                                .color(egui::Color32::from_rgb(0, 140, 60)),
                        );
                    }
                    Some(r) => {
                        ui.label(
                            egui::RichText::new(format!("Sessione chiusa: {r}"))
                                .strong()
                                .color(egui::Color32::from_rgb(180, 30, 30)),
                        );
                    }
                }
                ui.label(&self.permissions);
                if closed.is_none() && ui.button("Termina").clicked() {
                    self.end();
                }
            });
        });

        let mut chat_focus = false;
        let open = closed.is_none();
        egui::Panel::bottom("chat").show(ui, |ui| {
            for line in &chat {
                ui.label(line);
            }
            ui.horizontal(|ui| {
                ui.label("Chat:");
                let r = ui.add(
                    egui::TextEdit::singleline(&mut self.chat_line)
                        .desired_width(420.0)
                        .hint_text("messaggio o /comando"),
                );
                chat_focus = r.has_focus();
                ui.checkbox(&mut self.critical, "Istruzione critica")
                    .on_hover_text("Il cliente deve confermare di averla capita");
                if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && open {
                    let t = std::mem::take(&mut self.chat_line);
                    let critical = std::mem::take(&mut self.critical);
                    self.run_command(&t, critical);
                }
            });
            ui.horizontal(|ui| {
                ui.label("Sicurezza:");
                let current = SAFETY_TEXTS.get(self.safety).map_or("", |s| s.texts[0]);
                egui::ComboBox::from_id_salt("sicurezza")
                    .width(420.0)
                    .selected_text(current)
                    .show_ui(ui, |ui| {
                        for (i, s) in SAFETY_TEXTS.iter().enumerate() {
                            ui.selectable_value(&mut self.safety, i, s.texts[0]);
                        }
                    });
                if ui.add_enabled(open, egui::Button::new("Invia")).clicked()
                    && let Some(s) = SAFETY_TEXTS.get(self.safety)
                {
                    self.run_command(&format!("/sicurezza {}", s.code), false);
                }
            });
            ui.horizontal(|ui| {
                ui.label("File:");
                let r = ui.add(
                    egui::TextEdit::singleline(&mut self.file_path)
                        .desired_width(420.0)
                        .hint_text("percorso del file da inviare"),
                );
                chat_focus |= r.has_focus();
                if ui
                    .add_enabled(open, egui::Button::new("Invia file"))
                    .clicked()
                {
                    let p = std::mem::take(&mut self.file_path);
                    self.run_command(&format!("/invia {p}"), false);
                }
                ui.label("?").on_hover_text(COMMANDS);
            });
        });
        if chat_focus {
            self.remote_focus = false;
        }

        egui::CentralPanel::default_margins().show(ui, |ui| {
            let Some(tex) = &self.tex else {
                ui.centered_and_justified(|ui| ui.label("In attesa dello schermo del cliente..."));
                return;
            };
            let avail = ui.available_size();
            let img = tex.resolution_vec2();
            let scale = (avail.x / img.x).min(avail.y / img.y).min(1.0);
            let resp = ui.add(
                egui::Image::new((tex.id(), img * scale)).sense(egui::Sense::click_and_drag()),
            );
            if resp.clicked() || resp.drag_started() {
                self.remote_focus = true;
                ui.memory_mut(|m| m.stop_text_input());
            }
            if self.control && closed.is_none() {
                let events = ui.input(|i| i.events.clone());
                self.forward(&events, resp.rect);
            }
        });
        ctx.request_repaint_after(Duration::from_millis(100));
    }
}
