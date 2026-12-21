//! IRSS - parti comuni delle finestre di cliente e tecnico: caratteri di
//! sistema e chat in stile «finestra libera» (spostabile, nascondibile,
//! ridimensionabile, con immagini e file).
#![forbid(unsafe_code)]

use egui::{Color32, RichText};
use irss_chat::SAFETY_TEXTS;
use std::path::{Path, PathBuf};
use std::sync::Arc;

mod capture;
mod link;
mod record;
pub use capture::{MAX_FPS, send_screen};
pub use link::{ChatLink, LinkConfig, Show, parse_console};
pub use record::{Recorder, save_log};

/// Carica un carattere di sistema (nessun carattere incluso nel programma:
/// quelli di egui hanno licenze fuori dall'elenco consentito).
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

/// Chi usa la finestra.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// Tecnico: può inviare istruzioni critiche e testi di sicurezza.
    Technician,
    /// Cliente: conferma le istruzioni critiche.
    Customer,
}

/// Cosa chiede l'utente dalla chat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChatAction {
    /// Messaggio (critico solo per il tecnico).
    Text {
        /// Testo.
        text: String,
        /// Istruzione critica da confermare.
        critical: bool,
    },
    /// Testo di sicurezza dal catalogo (tecnico).
    Safety(String),
    /// Conferma di aver capito l'istruzione (cliente).
    Confirm(u32),
    /// Invio di un file (anche immagini).
    File(PathBuf),
}

/// Una riga della chat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
    /// Scritto da me.
    Me(String),
    /// Scritto dall'altro capo.
    Peer(String),
    /// Avviso del programma.
    System(String),
    /// Nota sotto il messaggio precedente (originale, traduzione...).
    Note(String),
    /// Istruzione critica o testo di sicurezza.
    Critical {
        /// Numero (per la conferma).
        id: u32,
        /// Testo.
        text: String,
        /// Inviata da me.
        mine: bool,
        /// Testo di sicurezza approvato.
        safety: bool,
    },
    /// L'istruzione indicata è stata confermata.
    Confirmed(u32),
    /// File ricevuto (se è un'immagine viene mostrata).
    FileIn(PathBuf),
    /// File inviato (se è un'immagine viene mostrata).
    FileOut(PathBuf),
}

impl Line {
    /// Testo per il terminale.
    pub fn console_text(&self, peer: &str) -> String {
        match self {
            Line::Me(t) => format!("[io] {t}"),
            Line::Peer(t) => format!("[{peer}] {t}"),
            Line::System(t) => t.clone(),
            Line::Note(t) => format!("    ({t})"),
            Line::Critical {
                id,
                text,
                mine: true,
                safety,
            } => {
                let k = if *safety { "SICUREZZA" } else { "CRITICA" };
                format!("[io] {k} n.{id}: {text} (in attesa di conferma)")
            }
            Line::Critical {
                id, text, safety, ..
            } => {
                let k = if *safety {
                    "SICUREZZA"
                } else {
                    "ISTRUZIONE CRITICA"
                };
                format!(
                    "!!! {k} n.{id} da {peer}: {text}\n!!! Quando hai capito scrivi /ok {id} e premi Invio."
                )
            }
            Line::Confirmed(id) => format!("[chat] Istruzione n.{id} confermata."),
            Line::FileIn(p) => format!("[file] Ricevuto: {}", p.display()),
            Line::FileOut(p) => format!("[file] Inviato: {}", p.display()),
        }
    }
}

/// Vero se il nome indica un'immagine da mostrare nella chat.
pub fn is_image(path: &Path) -> bool {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "gif" | "bmp")
}

/// Dimensione massima di un'immagine mostrata (byte e lato).
const MAX_IMAGE_BYTES: u64 = 30 * 1024 * 1024;
const MAX_IMAGE_SIDE: u32 = 10_000;

/// Lato massimo dell'immagine aperta a grandezza piena (limite delle texture).
const MAX_FULL_SIDE: u32 = 4096;

fn load_image(path: &Path) -> Option<egui::ColorImage> {
    load_image_max(path, 480, 360)
}

fn load_image_max(path: &Path, max_w: u32, max_h: u32) -> Option<egui::ColorImage> {
    if std::fs::metadata(path).ok()?.len() > MAX_IMAGE_BYTES {
        return None;
    }
    let reader = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?;
    let (w, h) = reader.into_dimensions().ok()?;
    if w > MAX_IMAGE_SIDE || h > MAX_IMAGE_SIDE {
        return None;
    }
    let mut img = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?
        .decode()
        .ok()?;
    if img.width() > max_w || img.height() > max_h {
        img = img.thumbnail(max_w, max_h);
    }
    let img = img.to_rgba8();
    Some(egui::ColorImage::from_rgba_unmultiplied(
        [img.width() as usize, img.height() as usize],
        img.as_raw(),
    ))
}

/// Codifica un'immagine incollata (Ctrl+V) in PNG in una cartella temporanea.
pub fn save_pasted_image(img: &egui::ColorImage, dir: &Path, n: u32) -> Option<PathBuf> {
    let [w, h] = img.resolution();
    let mut rgba = Vec::with_capacity(w * h * 4);
    for p in img.pixels() {
        rgba.extend_from_slice(&p.to_srgba_unmultiplied());
    }
    let buf = image::RgbaImage::from_raw(w as u32, h as u32, rgba)?;
    std::fs::create_dir_all(dir).ok()?;
    let path = dir.join(format!("immagine-incollata-{n}.png"));
    buf.save_with_format(&path, image::ImageFormat::Png).ok()?;
    Some(path)
}

struct Entry {
    line: Line,
    confirmed: bool,
    texture: Option<Option<egui::TextureHandle>>,
}

/// Cronologia della chat (nessun limite al numero di messaggi).
#[derive(Default)]
pub struct ChatLog {
    entries: Vec<Entry>,
    unread: usize,
}

impl std::fmt::Debug for ChatLog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ChatLog")
            .field("entries", &self.entries.len())
            .field("unread", &self.unread)
            .finish()
    }
}

impl ChatLog {
    /// Aggiunge una riga.
    pub fn push(&mut self, line: Line) {
        if let Line::Confirmed(id) = line {
            for e in &mut self.entries {
                if matches!(e.line, Line::Critical { id: x, .. } if x == id) {
                    e.confirmed = true;
                }
            }
        }
        if !matches!(line, Line::Me(_) | Line::FileOut(_) | Line::Note(_)) {
            self.unread += 1;
        }
        self.entries.push(Entry {
            line,
            confirmed: false,
            texture: None,
        });
    }

    /// Numero di righe.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Vero se vuota.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Istruzioni ricevute ancora da confermare.
    pub fn pending_confirmations(&self) -> Vec<u32> {
        self.entries
            .iter()
            .filter_map(|e| match e.line {
                Line::Critical {
                    id, mine: false, ..
                } if !e.confirmed => Some(id),
                _ => None,
            })
            .collect()
    }
}

/// Finestra della chat: si sposta, si ridimensiona, si riduce e si chiude;
/// si riapre con il pulsante «Chat».
#[derive(Debug)]
pub struct ChatWindow {
    role: Role,
    peer: String,
    /// Finestra aperta.
    pub open: bool,
    input: String,
    critical: bool,
    safety: usize,
    file_path: String,
    seen: usize,
    zoom: Option<Zoom>,
}

/// Immagine aperta a grandezza piena (clic sull'anteprima).
struct Zoom {
    path: PathBuf,
    texture: Option<egui::TextureHandle>,
    real_size: bool,
}

impl std::fmt::Debug for Zoom {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Zoom").field("path", &self.path).finish()
    }
}

impl ChatWindow {
    /// Nuova finestra, aperta.
    pub fn new(role: Role, peer: &str) -> Self {
        ChatWindow {
            role,
            peer: peer.into(),
            open: true,
            input: String::new(),
            critical: false,
            safety: 0,
            file_path: String::new(),
            seen: 0,
            zoom: None,
        }
    }

    /// Pulsante per aprire/chiudere la chat, con i messaggi non letti.
    pub fn toggle_button(&mut self, ui: &mut egui::Ui, log: &ChatLog) {
        let unread = log.unread.saturating_sub(self.seen);
        let label = if unread > 0 && !self.open {
            RichText::new(format!("Chat ({unread} nuovi)"))
                .strong()
                .color(Color32::from_rgb(230, 140, 0))
        } else {
            RichText::new("Chat")
        };
        if ui.button(label).clicked() {
            self.open = !self.open;
        }
    }

    /// Disegna la finestra e restituisce le azioni richieste.
    /// File trascinati sulla finestra del programma vengono inviati.
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        log: &mut ChatLog,
        enabled: bool,
    ) -> Vec<ChatAction> {
        let mut actions = Vec::new();
        // File trascinati sul programma (anche a chat chiusa).
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        if enabled {
            for p in dropped {
                actions.push(ChatAction::File(p));
            }
        }
        self.zoom_window(ctx);
        if !self.open {
            return actions;
        }
        self.seen = log.unread;
        let mut open = self.open;
        egui::Window::new(format!("Chat con {}", self.peer))
            .open(&mut open)
            .collapsible(true)
            .resizable(true)
            .default_size([380.0, 420.0])
            .default_pos(ctx.content_rect().right_top() + egui::vec2(-400.0, 40.0))
            .show(ctx, |ui| self.contents(ui, log, enabled, &mut actions));
        self.open = open;
        actions
    }

    /// Finestra con l'immagine a grandezza piena: si sposta, si ridimensiona,
    /// si chiude; «Dimensione reale» mostra i pixel 1:1 con lo scorrimento.
    fn zoom_window(&mut self, ctx: &egui::Context) {
        let Some(z) = &mut self.zoom else {
            return;
        };
        if z.texture.is_none() {
            z.texture = load_image_max(&z.path, MAX_FULL_SIDE, MAX_FULL_SIDE).map(|img| {
                ctx.load_texture(
                    format!("zoom-{}", z.path.display()),
                    img,
                    Default::default(),
                )
            });
        }
        let name = z
            .path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("immagine")
            .to_string();
        let mut open = true;
        egui::Window::new(format!("Immagine: {name}"))
            .open(&mut open)
            .collapsible(true)
            .resizable(true)
            .default_size([720.0, 540.0])
            .show(ctx, |ui| {
                let Some(t) = &z.texture else {
                    ui.label("Impossibile aprire l'immagine.");
                    return;
                };
                let [w, h] = t.resolution();
                ui.horizontal(|ui| {
                    ui.label(format!("{w} × {h} pixel"));
                    ui.checkbox(&mut z.real_size, "Dimensione reale");
                });
                ui.label(RichText::new(z.path.display().to_string()).small().weak());
                egui::ScrollArea::both()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let size = t.resolution_vec2();
                        let size = if z.real_size {
                            size
                        } else {
                            let avail = ui.available_size();
                            let k = (avail.x / size.x).min(avail.y / size.y).min(1.0);
                            size * k.max(0.05)
                        };
                        ui.image((t.id(), size));
                    });
            });
        if !open {
            self.zoom = None;
        }
    }

    fn contents(
        &mut self,
        ui: &mut egui::Ui,
        log: &mut ChatLog,
        enabled: bool,
        actions: &mut Vec<ChatAction>,
    ) {
        let bottom_height = if self.role == Role::Technician {
            96.0
        } else {
            70.0
        };
        let mut zoom = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .stick_to_bottom(true)
            .max_height((ui.available_height() - bottom_height).max(60.0))
            .show(ui, |ui| {
                for e in &mut log.entries {
                    entry_ui(ui, e, &self.peer, self.role, enabled, actions, &mut zoom);
                }
            });
        if let Some(path) = zoom {
            self.zoom = Some(Zoom {
                path,
                texture: None,
                real_size: false,
            });
        }
        ui.separator();
        ui.add_enabled_ui(enabled, |ui| {
            ui.horizontal(|ui| {
                let r = ui.add(
                    egui::TextEdit::singleline(&mut self.input)
                        .desired_width(ui.available_width() - 70.0)
                        .hint_text("Scrivi un messaggio"),
                );
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if (ui.button("Invia").clicked() || enter) && !self.input.trim().is_empty() {
                    actions.push(ChatAction::Text {
                        text: std::mem::take(&mut self.input),
                        critical: std::mem::take(&mut self.critical),
                    });
                    r.request_focus();
                }
            });
            if self.role == Role::Technician {
                ui.horizontal(|ui| {
                    ui.checkbox(&mut self.critical, "Istruzione critica")
                        .on_hover_text("Il cliente deve confermare di averla capita");
                    let current = SAFETY_TEXTS.get(self.safety).map_or("", |s| s.code);
                    egui::ComboBox::from_id_salt("sicurezza")
                        .selected_text(current)
                        .show_ui(ui, |ui| {
                            for (i, s) in SAFETY_TEXTS.iter().enumerate() {
                                ui.selectable_value(&mut self.safety, i, s.texts[0]);
                            }
                        })
                        .response
                        .on_hover_text("Testi di sicurezza approvati");
                    if ui.button("Invia testo di sicurezza").clicked()
                        && let Some(s) = SAFETY_TEXTS.get(self.safety)
                    {
                        actions.push(ChatAction::Safety(s.code.into()));
                    }
                });
            }
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.file_path)
                        .desired_width(ui.available_width() - 90.0)
                        .hint_text("Percorso del file (o trascinalo qui)"),
                );
                if ui.button("Invia file").clicked() && !self.file_path.trim().is_empty() {
                    let p = std::mem::take(&mut self.file_path);
                    actions.push(ChatAction::File(PathBuf::from(p.trim().trim_matches('"'))));
                }
            });
        });
    }
}

fn entry_ui(
    ui: &mut egui::Ui,
    e: &mut Entry,
    peer: &str,
    role: Role,
    enabled: bool,
    actions: &mut Vec<ChatAction>,
    zoom: &mut Option<PathBuf>,
) {
    let red = Color32::from_rgb(220, 60, 60);
    let green = Color32::from_rgb(60, 170, 90);
    match &e.line {
        Line::Me(t) => {
            ui.label(RichText::new(format!("Io: {t}")).color(Color32::from_rgb(120, 170, 255)));
        }
        Line::Peer(t) => {
            ui.label(format!("{peer}: {t}"));
        }
        Line::System(t) => {
            ui.label(RichText::new(t).italics().weak());
        }
        Line::Note(t) => {
            ui.label(RichText::new(t).small().weak());
        }
        Line::Critical {
            id,
            text,
            mine,
            safety,
        } => {
            let kind = if *safety {
                "SICUREZZA"
            } else {
                "ISTRUZIONE CRITICA"
            };
            egui::Frame::group(ui.style())
                .stroke((1.5, if e.confirmed { green } else { red }))
                .show(ui, |ui| {
                    ui.label(RichText::new(format!("{kind} n.{id}")).strong().color(red));
                    ui.label(RichText::new(text).strong());
                    if e.confirmed {
                        ui.label(RichText::new("Confermata").color(green));
                    } else if *mine {
                        ui.label(RichText::new("In attesa di conferma del cliente").weak());
                    } else if role == Role::Customer
                        && ui
                            .add_enabled(enabled, egui::Button::new("Ho capito, confermo"))
                            .clicked()
                    {
                        actions.push(ChatAction::Confirm(*id));
                    }
                });
        }
        Line::Confirmed(id) => {
            ui.label(RichText::new(format!("Istruzione n.{id} confermata")).color(green));
        }
        Line::FileIn(p) | Line::FileOut(p) => {
            let incoming = matches!(e.line, Line::FileIn(_));
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            let who = if incoming {
                format!("{peer} ha inviato")
            } else {
                "Hai inviato".into()
            };
            ui.label(format!("{who}: {name}"));
            if is_image(p) {
                let ctx = ui.ctx().clone();
                let tex = e.texture.get_or_insert_with(|| {
                    load_image(p).map(|img| {
                        ctx.load_texture(format!("chat-{}", p.display()), img, Default::default())
                    })
                });
                if let Some(t) = tex {
                    let r = ui
                        .add(
                            egui::Image::new((t.id(), t.resolution_vec2()))
                                .sense(egui::Sense::click()),
                        )
                        .on_hover_cursor(egui::CursorIcon::ZoomIn)
                        .on_hover_text("Clic per aprire a grandezza piena");
                    if r.clicked() {
                        *zoom = Some(p.clone());
                    }
                }
            }
            if incoming {
                ui.label(RichText::new(p.display().to_string()).small().weak());
            }
        }
    }
    ui.add_space(4.0);
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn conferme_e_non_letti() {
        let mut log = ChatLog::default();
        log.push(Line::Critical {
            id: 3,
            text: "x".into(),
            mine: false,
            safety: false,
        });
        log.push(Line::Peer("ciao".into()));
        log.push(Line::Me("ok".into()));
        assert_eq!(log.pending_confirmations(), vec![3]);
        assert_eq!(log.unread, 2);
        log.push(Line::Confirmed(3));
        assert!(log.pending_confirmations().is_empty());
    }

    #[test]
    fn nessun_limite_di_messaggi() {
        let mut log = ChatLog::default();
        for i in 0..5000 {
            log.push(Line::Me(format!("messaggio {i}")));
        }
        assert_eq!(log.len(), 5000);
    }

    #[test]
    fn immagine_incollata_salvata_e_riletta() {
        let dir = std::env::temp_dir().join(format!("irss-test-img-{}", std::process::id()));
        let img = egui::ColorImage::filled([40, 30], Color32::from_rgb(200, 10, 10));
        let p = save_pasted_image(&img, &dir, 1).unwrap();
        assert!(is_image(&p));
        let back = load_image(&p).unwrap();
        let full = load_image_max(&p, MAX_FULL_SIDE, MAX_FULL_SIDE).unwrap();
        assert_eq!(full.resolution(), back.resolution());
        assert_eq!(back.resolution(), [40, 30]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn testo_per_il_terminale() {
        let l = Line::Critical {
            id: 2,
            text: "Premere".into(),
            mine: false,
            safety: false,
        };
        assert!(l.console_text("Mario").contains("/ok 2"));
    }
}
