//! Sessione nella finestra del tecnico: barra (cliente verificato, durata,
//! permessi, rete, «Termina»), schermo del cliente, mouse e tastiera, chat.

use eframe::egui;
use irss_input::{Button, InputEvent, KeyCode, NamedKey};
use irss_proto::Profile;
use irss_screen::Decoder;
use irss_transport::Outgoing;
use irss_ui_common::{ChatLink, ChatLog, ChatWindow, Line, Role, save_pasted_image};
use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

/// Stato condiviso tra la rete e la finestra.
#[derive(Debug, Default)]
pub struct Shared {
    /// Schermo ricostruito.
    pub decoder: Decoder,
    /// Aumenta a ogni aggiornamento dello schermo.
    pub version: u64,
    /// Chat (tutta la cronologia).
    pub log: ChatLog,
    /// Motivo di chiusura, quando la sessione è finita.
    pub closed: Option<String>,
    /// Per chiedere alla finestra di ridisegnarsi.
    pub ctx: Option<egui::Context>,
    /// Byte dello schermo ricevuti dall'ultima misura.
    pub rx_bytes: u64,
    rx_since: Option<Instant>,
    rx_bps: u64,
}

impl Shared {
    /// Aggiunge un avviso alla chat.
    pub fn push_chat(&mut self, line: String) {
        self.log.push(Line::System(line));
    }

    /// Banda dello schermo ricevuta (bit/s), media sull'ultimo secondo.
    pub fn rx_rate(&mut self) -> u64 {
        let now = Instant::now();
        let since = *self.rx_since.get_or_insert(now);
        let dt = now.duration_since(since).as_secs_f64();
        if dt >= 1.0 {
            self.rx_bps = (self.rx_bytes as f64 * 8.0 / dt) as u64;
            self.rx_bytes = 0;
            self.rx_since = Some(now);
        }
        self.rx_bps
    }

    /// Chiede un nuovo disegno della finestra.
    pub fn repaint(&self) {
        if let Some(c) = &self.ctx {
            c.request_repaint();
        }
    }
}

/// Scelta del tecnico dopo la fine della sessione.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndChoice {
    /// Torna alla schermata «Nuova assistenza».
    New,
    /// Chiude il programma.
    Exit,
}

/// Chi è dall'altra parte e cosa può fare il tecnico.
#[derive(Debug, Clone)]
pub struct SessionInfo {
    /// Nome verificato della macchina (dal certificato).
    pub machine: String,
    /// Cliente (organizzazione del certificato della macchina).
    pub customer: String,
    /// Profilo concesso dal cliente.
    pub granted: Profile,
    /// Profilo chiesto dal tecnico.
    pub requested: Profile,
}

/// Lo schermo del cliente con la barra della sessione.
pub struct Viewer {
    shared: Arc<Mutex<Shared>>,
    out: mpsc::Sender<Outgoing>,
    info: SessionInfo,
    tex: Option<egui::TextureHandle>,
    seen: u64,
    remote_focus: bool,
    mods: (bool, bool, bool),
    keys_down: HashSet<KeyCode>,
    buttons_down: HashSet<Button>,
    last_move: Option<(u16, u16)>,
    ended: bool,
    link: Arc<ChatLink>,
    chat: ChatWindow,
    pasted: u32,
    started: Instant,
    closed_after: Option<Duration>,
    real_size: bool,
    confirm_end: bool,
    end_dialog: bool,
    /// Messaggi da mostrare a fine sessione (registro salvato, consegnato…);
    /// `None` finché il salvataggio è in corso.
    pub notes: Option<Vec<String>>,
    /// Offrire «Nuova assistenza» a fine sessione (finestra completa).
    pub offer_new: bool,
}

impl Viewer {
    /// Nuova vista della sessione.
    pub fn new(
        shared: Arc<Mutex<Shared>>,
        out: mpsc::Sender<Outgoing>,
        info: SessionInfo,
        link: Arc<ChatLink>,
    ) -> Self {
        let chat = ChatWindow::new(Role::Technician, &info.machine);
        if let Ok(mut s) = shared.lock() {
            let (r, g) = (info.requested, info.granted);
            if (r.control && !g.control) || (r.files && !g.files) {
                s.push_chat(format!(
                    "Il cliente ha concesso meno di quanto chiesto: {}.",
                    g.describe()
                ));
            }
        }
        Viewer {
            shared,
            out,
            info,
            tex: None,
            seen: 0,
            remote_focus: false,
            mods: (false, false, false),
            keys_down: HashSet::new(),
            buttons_down: HashSet::new(),
            last_move: None,
            ended: false,
            link,
            chat,
            pasted: 0,
            started: Instant::now(),
            closed_after: None,
            real_size: false,
            confirm_end: false,
            end_dialog: true,
            notes: None,
            offer_new: false,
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

    /// `over(p)`: il punto è sull'immagine e non sotto la chat.
    /// `typing`: un campo di testo ha la tastiera.
    fn forward(
        &mut self,
        events: &[egui::Event],
        rect: egui::Rect,
        over: &dyn Fn(egui::Pos2) -> bool,
        typing: bool,
    ) {
        let kb = self.remote_focus && !typing;
        let norm = |p: egui::Pos2| {
            let x = ((p.x - rect.min.x) / rect.width()).clamp(0.0, 1.0);
            let y = ((p.y - rect.min.y) / rect.height()).clamp(0.0, 1.0);
            ((x * 65535.0) as u16, (y * 65535.0) as u16)
        };
        for ev in events {
            match ev {
                egui::Event::PointerMoved(p) if over(*p) => {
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
                        over(*pos) && self.buttons_down.insert(button)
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
                egui::Event::ModifiersChanged(m) if kb => {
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
                egui::Event::Copy | egui::Event::Cut | egui::Event::Paste(_) if kb => {
                    // Scorciatoie: si inviano i tasti, non il contenuto degli appunti.
                    let c = match ev {
                        egui::Event::Copy => 'c',
                        egui::Event::Cut => 'x',
                        _ => 'v',
                    };
                    self.key(KeyCode::Char(c), true);
                }
                egui::Event::Key { key, pressed, .. } if kb => {
                    if let Some(k) = map_key(*key, self.mods.0 || self.mods.2) {
                        self.key(k, *pressed);
                    }
                }
                egui::Event::Text(t) if kb && !self.mods.0 => {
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

/// Durata come «m:ss» oppure «h:mm:ss».
pub fn clock(d: Duration) -> String {
    let s = d.as_secs();
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

const GREEN: egui::Color32 = egui::Color32::from_rgb(0, 140, 60);
const RED: egui::Color32 = egui::Color32::from_rgb(180, 30, 30);
const ORANGE: egui::Color32 = egui::Color32::from_rgb(210, 110, 0);

/// Permesso concesso (verde) o no (grigio, barrato).
fn badge(ui: &mut egui::Ui, name: &str, on: bool) {
    let t = egui::RichText::new(name);
    let t = if on {
        t.color(GREEN).strong()
    } else {
        t.weak().strikethrough()
    };
    ui.label(t).on_hover_text(if on {
        "Concesso dal cliente"
    } else {
        "Non concesso dal cliente"
    });
}

/// Pulsante rosso.
fn red_button(text: &str) -> egui::Button<'static> {
    egui::Button::new(
        egui::RichText::new(text.to_string())
            .strong()
            .color(egui::Color32::WHITE),
    )
    .fill(RED)
}

impl Viewer {
    /// Rilascia tasti e pulsanti tenuti premuti (cambio di fuoco, fine).
    fn release_all(&mut self) {
        for k in self.keys_down.clone() {
            self.key(k, false);
        }
        for b in std::mem::take(&mut self.buttons_down) {
            self.send_input(InputEvent::Button {
                button: b,
                down: false,
            });
        }
        self.mods = (false, false, false);
    }

    /// Disegna la sessione. A sessione chiusa restituisce la scelta del tecnico.
    pub fn draw(&mut self, ui: &mut egui::Ui) -> Option<EndChoice> {
        let ctx = ui.ctx().clone();
        let shared_arc = self.shared.clone();
        let Ok(mut shared) = shared_arc.lock() else {
            return None;
        };
        if shared.version != self.seen {
            self.seen = shared.version;
            if let Some(f) = shared.decoder.frame() {
                let img = egui::ColorImage::from_rgba_unmultiplied(
                    [f.width as usize, f.height as usize],
                    &f.rgba,
                );
                match &mut self.tex {
                    Some(t) => t.set(img, egui::TextureOptions::LINEAR),
                    None => {
                        self.tex =
                            Some(ctx.load_texture("schermo", img, egui::TextureOptions::LINEAR));
                    }
                }
            }
        }
        let rate = shared.rx_rate();
        let closed = shared.closed.clone();
        let active = closed.is_none();
        if !active && self.closed_after.is_none() {
            self.closed_after = Some(self.started.elapsed());
            self.remote_focus = false;
        }
        if ctx.input(|i| i.viewport().close_requested()) && active {
            // Chiudere la finestra a sessione aperta chiede conferma.
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.confirm_end = true;
        }
        let elapsed = self.closed_after.unwrap_or_else(|| self.started.elapsed());
        let g = self.info.granted;

        egui::Panel::top("barra").show(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if active {
                    ui.label(egui::RichText::new("● In sessione").strong().color(GREEN));
                } else {
                    ui.label(egui::RichText::new("● Sessione chiusa").strong().color(RED));
                }
                ui.label(
                    egui::RichText::new(format!("{} · {}", self.info.customer, self.info.machine))
                        .strong(),
                )
                .on_hover_text(
                    "Cliente e macchina verificati dal certificato della macchina (CA IRSS).",
                );
                ui.label(clock(elapsed)).on_hover_text("Durata della sessione");
                ui.separator();
                badge(ui, "Schermo", g.view);
                badge(ui, "Mouse e tastiera", g.control);
                badge(ui, "File", g.files);
                if active {
                    ui.separator();
                    ui.label(format!("Rete: {}", rate_text(rate)))
                        .on_hover_text("Dati dello schermo ricevuti al secondo");
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if active {
                        if ui.add(red_button("Termina")).clicked() {
                            self.confirm_end = true;
                        }
                    } else if ui.button("Riepilogo").clicked() {
                        self.end_dialog = true;
                    }
                    self.chat.toggle_button(ui, &shared.log);
                    if self.tex.is_some() {
                        let label = if self.real_size {
                            "Adatta alla finestra"
                        } else {
                            "Dimensione reale"
                        };
                        if ui.button(label).clicked() {
                            self.real_size = !self.real_size;
                        }
                    }
                });
            });
            let (hint, color) = match &closed {
                Some(r) => (format!("Sessione chiusa: {r}"), RED),
                None if !g.control => (
                    "Solo visualizzazione: il cliente non ha concesso mouse e tastiera.".into(),
                    ui.visuals().weak_text_color(),
                ),
                None if self.remote_focus => (
                    "Mouse e tastiera comandano la macchina del cliente. Clic fuori dallo schermo per riprenderli."
                        .into(),
                    ORANGE,
                ),
                None => (
                    "Clic sullo schermo per comandare la macchina del cliente.".into(),
                    ui.visuals().weak_text_color(),
                ),
            };
            ui.label(egui::RichText::new(hint).color(color));
            ui.add_space(2.0);
        });

        let mut central = None;
        egui::CentralPanel::default_margins().show(ui, |ui| {
            let Some(tex) = &self.tex else {
                ui.centered_and_justified(|ui| {
                    ui.label(if active {
                        "In attesa dello schermo del cliente..."
                    } else {
                        "Nessuna immagine ricevuta."
                    })
                });
                return;
            };
            let img = tex.resolution_vec2();
            let sense = egui::Sense::click_and_drag();
            let clip = ui.clip_rect();
            let resp = if self.real_size {
                let source = if self.remote_focus {
                    egui::scroll_area::ScrollSource::SCROLL_BAR
                } else {
                    egui::scroll_area::ScrollSource::ALL
                };
                egui::ScrollArea::both()
                    .auto_shrink(false)
                    .scroll_source(source)
                    .show(ui, |ui| {
                        ui.add(egui::Image::new((tex.id(), img)).sense(sense))
                    })
                    .inner
            } else {
                let avail = ui.available_size();
                let scale = (avail.x / img.x).min(avail.y / img.y).min(1.0);
                ui.add(egui::Image::new((tex.id(), img * scale)).sense(sense))
            };
            if (resp.clicked() || resp.drag_started()) && g.control && active {
                self.remote_focus = true;
                ui.memory_mut(|m| m.stop_text_input());
            }
            central = Some((resp.rect, resp.rect.intersect(clip), ui.layer_id()));
        });

        // Chat: finestra libera sopra lo schermo.
        let actions = self.chat.show(&ctx, &mut shared.log, active);
        drop(shared);
        for a in actions {
            if let Some(o) = self.link.apply(a) {
                let _ = self.out.try_send(o);
            }
        }

        let typing = ctx.egui_wants_keyboard_input();
        let events = ctx.input(|i| i.events.clone());
        // Immagine incollata (Ctrl+V) mentre si scrive in chat: si invia come file.
        if active && (typing || !self.remote_focus) {
            for ev in &events {
                if let egui::Event::PasteImage(img) = ev {
                    self.pasted += 1;
                    let dir = std::env::temp_dir().join("irss-incollate");
                    if let Some(p) = save_pasted_image(img, &dir, self.pasted)
                        && let Some(o) = self.link.apply(irss_ui_common::ChatAction::File(p))
                    {
                        let _ = self.out.try_send(o);
                    }
                }
            }
        }
        let modal_open = self.confirm_end || (!active && self.end_dialog);
        if let Some((rect, visible, layer)) = central
            && g.control
            && active
            && !modal_open
        {
            let over = |p: egui::Pos2| visible.contains(p) && ctx.layer_id_at(p) == Some(layer);
            // Clic fuori dallo schermo: mouse e tastiera tornano al tecnico.
            if self.remote_focus
                && ctx.input(|i| i.pointer.any_pressed())
                && let Some(p) = ctx.input(|i| i.pointer.interact_pos())
                && !over(p)
            {
                self.release_all();
                self.remote_focus = false;
            }
            self.forward(&events, rect, &over, typing);
        } else if self.remote_focus && modal_open {
            self.release_all();
            self.remote_focus = false;
        }

        if self.confirm_end && active {
            let m = egui::Modal::new(egui::Id::unique("conferma-termina")).show(&ctx, |ui| {
                ui.heading("Terminare la sessione?");
                ui.label("Per collegarti di nuovo il cliente dovrà creare un nuovo codice.");
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.add(red_button("Termina")).clicked() {
                        self.confirm_end = false;
                        self.release_all();
                        self.end();
                    }
                    if ui.button("Continua la sessione").clicked() {
                        self.confirm_end = false;
                    }
                });
            });
            if m.should_close() {
                self.confirm_end = false;
            }
        }

        let mut choice = None;
        if let Some(reason) = &closed
            && self.end_dialog
        {
            let m = egui::Modal::new(egui::Id::unique("fine-sessione")).show(&ctx, |ui| {
                ui.set_max_width(520.0);
                ui.heading("Sessione chiusa");
                ui.label(format!("{} · {}", self.info.customer, self.info.machine));
                ui.label(format!("Motivo: {reason}"));
                ui.label(format!("Durata: {}", clock(elapsed)));
                ui.add_space(6.0);
                match &self.notes {
                    None => {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label("Salvataggio del registro di sessione...");
                        });
                    }
                    Some(n) => {
                        for line in n {
                            ui.label(egui::RichText::new(line).small());
                        }
                    }
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    let ready = self.notes.is_some();
                    if self.offer_new
                        && ui
                            .add_enabled(ready, egui::Button::new("Nuova assistenza"))
                            .clicked()
                    {
                        choice = Some(EndChoice::New);
                    }
                    if ui.button("Rileggi la chat").clicked() {
                        self.end_dialog = false;
                        self.chat.open = true;
                    }
                    if ui.add_enabled(ready, egui::Button::new("Esci")).clicked() {
                        choice = Some(EndChoice::Exit);
                    }
                });
            });
            if m.should_close() {
                self.end_dialog = false;
            }
        }
        ctx.request_repaint_after(Duration::from_millis(100));
        choice
    }
}

/// Banda ricevuta in forma leggibile.
fn rate_text(bps: u64) -> String {
    if bps >= 1_000_000 {
        format!("{:.1} Mbit/s", bps as f64 / 1e6)
    } else {
        format!("{} kbit/s", bps / 1000)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn durata_e_banda_leggibili() {
        assert_eq!(clock(Duration::from_secs(5)), "0:05");
        assert_eq!(clock(Duration::from_secs(754)), "12:34");
        assert_eq!(clock(Duration::from_secs(3_725)), "1:02:05");
        assert_eq!(rate_text(2_150_000), "2.1 Mbit/s");
        assert_eq!(rate_text(256_000), "256 kbit/s");
    }
}
