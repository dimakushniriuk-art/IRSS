//! Rapporto di fine sessione in PDF: data, cliente, macchina, tecnico,
//! problema, causa, soluzione, esito e tutte le immagini scambiate in chat.
//!
//! Lo stesso rapporto si crea su entrambi i PC: il tecnico scrive i testi,
//! il cliente li riceve in chat (non come file) e crea il suo PDF con le
//! immagini che ha già. Si salva in `Documenti\Assistenza`.
//!
//! I caratteri sono quelli di sistema (come le finestre); nel PDF entra solo
//! il sottoinsieme dei caratteri usati.

use krilla::Document;
use krilla::color::rgb;
use krilla::geom::{PathBuilder, Point, Rect, Size, Transform};
use krilla::image::Image;
use krilla::metadata::{DateTime, Metadata};
use krilla::num::NormalizedF32;
use krilla::page::PageSettings;
use krilla::paint::Fill;
use krilla::surface::Surface;
use krilla::text::{Font, TextDirection};
use skrifa::MetadataProvider;
use skrifa::instance::{LocationRef, Size as FontSize};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use ters_industry_chat::ReportText;

/// Pagina A4 in punti.
const PAGE_W: f32 = 595.28;
const PAGE_H: f32 = 841.89;
const MARGIN: f32 = 50.0;
const BOTTOM: f32 = PAGE_H - 60.0;
/// Lato massimo delle immagini nel PDF (pixel): basta per leggere uno
/// schermo e tiene il file piccolo.
const MAX_IMAGE_SIDE: u32 = 1600;
/// Immagini al massimo in un rapporto.
const MAX_IMAGES: usize = 60;

/// Nome della cartella dei rapporti dentro i documenti.
pub const REPORT_FOLDER: &str = "Assistenza";
/// Nome esteso nel rapporto PDF.
pub const NOME_ESTESO: &str = "Technical Equipment Remote Support";

/// Dati di una sessione noti al programma (il resto lo scrive il tecnico).
#[derive(Debug, Clone, Default)]
pub struct ReportContext {
    /// Cartella in cui salvare il PDF.
    pub dir: PathBuf,
    /// Lingua delle etichette del PDF (it, en, de, fr, es; altrimenti inglese).
    pub lang: String,
    /// Cliente.
    pub customer: String,
    /// Macchina.
    pub machine: String,
    /// Tecnico.
    pub technician: String,
    /// Permessi concessi.
    pub perms: String,
    /// Inizio della sessione (secondi Unix).
    pub started: i64,
}

/// Tutto ciò che va nel PDF.
#[derive(Debug, Clone, Default)]
pub struct ReportData {
    /// Dati della sessione.
    pub ctx: ReportContext,
    /// Fine della sessione (secondi Unix).
    pub ended: i64,
    /// Testi da mostrare (tradotti per il cliente, se c'è la traduzione).
    pub text: ReportText,
    /// Testi originali del tecnico, quando `text` è una traduzione.
    pub original: Option<(String, ReportText)>,
    /// Immagini della chat, in ordine.
    pub images: Vec<PathBuf>,
    /// Altri file scambiati (nomi).
    pub files: Vec<String>,
}

/// Etichette del PDF in una lingua.
struct Labels {
    title: &'static str,
    date: &'static str,
    duration: &'static str,
    customer: &'static str,
    machine: &'static str,
    technician: &'static str,
    perms: &'static str,
    outcome: &'static str,
    solved: &'static str,
    not_solved: &'static str,
    problem: &'static str,
    cause: &'static str,
    solution: &'static str,
    not_given: &'static str,
    original: &'static str,
    translated: &'static str,
    files: &'static str,
    images: &'static str,
    page: &'static str,
    perm_view: &'static str,
    perm_control: &'static str,
    perm_files: &'static str,
}

const IT: Labels = Labels {
    title: "Rapporto di assistenza",
    date: "Data",
    duration: "Durata",
    customer: "Cliente",
    machine: "Macchina",
    technician: "Tecnico",
    perms: "Permessi",
    outcome: "Esito",
    solved: "Risolto",
    not_solved: "Non risolto",
    problem: "Problema",
    cause: "Causa",
    solution: "Soluzione",
    not_given: "Non indicato",
    original: "Testo originale del tecnico",
    translated: "Testi tradotti automaticamente sul PC del tecnico.",
    files: "File scambiati",
    images: "Immagini della chat",
    page: "Pagina",
    perm_view: "vedere lo schermo",
    perm_control: "mouse e tastiera",
    perm_files: "file",
};

const EN: Labels = Labels {
    title: "Support report",
    date: "Date",
    duration: "Duration",
    customer: "Customer",
    machine: "Machine",
    technician: "Technician",
    perms: "Permissions",
    outcome: "Outcome",
    solved: "Solved",
    not_solved: "Not solved",
    problem: "Problem",
    cause: "Cause",
    solution: "Solution",
    not_given: "Not given",
    original: "Technician's original text",
    translated: "Texts translated automatically on the technician's PC.",
    files: "Files exchanged",
    images: "Chat images",
    page: "Page",
    perm_view: "view the screen",
    perm_control: "mouse and keyboard",
    perm_files: "files",
};

const DE: Labels = Labels {
    title: "Servicebericht",
    date: "Datum",
    duration: "Dauer",
    customer: "Kunde",
    machine: "Maschine",
    technician: "Techniker",
    perms: "Berechtigungen",
    outcome: "Ergebnis",
    solved: "Gelöst",
    not_solved: "Nicht gelöst",
    problem: "Problem",
    cause: "Ursache",
    solution: "Lösung",
    not_given: "Nicht angegeben",
    original: "Originaltext des Technikers",
    translated: "Texte automatisch auf dem PC des Technikers übersetzt.",
    files: "Ausgetauschte Dateien",
    images: "Bilder aus dem Chat",
    page: "Seite",
    perm_view: "Bildschirm sehen",
    perm_control: "Maus und Tastatur",
    perm_files: "Dateien",
};

const FR: Labels = Labels {
    title: "Rapport d'assistance",
    date: "Date",
    duration: "Durée",
    customer: "Client",
    machine: "Machine",
    technician: "Technicien",
    perms: "Autorisations",
    outcome: "Résultat",
    solved: "Résolu",
    not_solved: "Non résolu",
    problem: "Problème",
    cause: "Cause",
    solution: "Solution",
    not_given: "Non indiqué",
    original: "Texte original du technicien",
    translated: "Textes traduits automatiquement sur le PC du technicien.",
    files: "Fichiers échangés",
    images: "Images du chat",
    page: "Page",
    perm_view: "voir l'écran",
    perm_control: "souris et clavier",
    perm_files: "fichiers",
};

const ES: Labels = Labels {
    title: "Informe de asistencia",
    date: "Fecha",
    duration: "Duración",
    customer: "Cliente",
    machine: "Máquina",
    technician: "Técnico",
    perms: "Permisos",
    outcome: "Resultado",
    solved: "Resuelto",
    not_solved: "No resuelto",
    problem: "Problema",
    cause: "Causa",
    solution: "Solución",
    not_given: "No indicado",
    original: "Texto original del técnico",
    translated: "Textos traducidos automáticamente en el PC del técnico.",
    files: "Archivos intercambiados",
    images: "Imágenes del chat",
    page: "Página",
    perm_view: "ver la pantalla",
    perm_control: "ratón y teclado",
    perm_files: "archivos",
};

fn labels(lang: &str) -> &'static Labels {
    match lang {
        "it" => &IT,
        "de" => &DE,
        "fr" => &FR,
        "es" => &ES,
        _ => &EN,
    }
}

/// Permessi concessi, nella lingua indicata.
pub fn perms_text(lang: &str, view: bool, control: bool, files: bool) -> String {
    let lb = labels(lang);
    [
        (view, lb.perm_view),
        (control, lb.perm_control),
        (files, lb.perm_files),
    ]
    .iter()
    .filter(|(on, _)| *on)
    .map(|(_, t)| *t)
    .collect::<Vec<_>>()
    .join(", ")
}

/// Cartella dei rapporti: `Documenti\Assistenza` (cartella dell'utente se
/// i documenti non si trovano).
pub fn documents_folder() -> PathBuf {
    documents().join(REPORT_FOLDER)
}

/// Cartella «Documenti» dell'utente. Su Windows si legge dal registro, così
/// vale anche se è spostata (per esempio in OneDrive).
fn documents() -> PathBuf {
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map_or_else(|| PathBuf::from("."), PathBuf::from);
    #[cfg(windows)]
    {
        let shell = r"Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders";
        if let Some(p) = windows_registry::CURRENT_USER
            .open(shell)
            .and_then(|k| k.get_string("Personal"))
            .ok()
            .map(|v| expand_env(&v))
            .filter(|p| !p.is_empty())
        {
            return PathBuf::from(p);
        }
    }
    let docs = home.join("Documents");
    if docs.is_dir() { docs } else { home }
}

/// Sostituisce `%NOME%` con la variabile d'ambiente (se esiste).
#[cfg_attr(not(windows), allow(dead_code))]
fn expand_env(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('%') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        match after.find('%') {
            Some(j) => {
                let name = &after[..j];
                match std::env::var(name) {
                    Ok(v) if !name.is_empty() => out.push_str(&v),
                    _ => {
                        out.push('%');
                        out.push_str(name);
                        out.push('%');
                    }
                }
                rest = &after[j + 1..];
            }
            None => {
                out.push('%');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Nome sicuro per una cartella o un file (niente separatori o caratteri
/// vietati su Windows).
pub fn safe_name(s: &str) -> String {
    let t: String = s
        .chars()
        .map(|c| {
            if c.is_control() || "\\/:*?\"<>|".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let t = t.trim().trim_matches('.').trim();
    let t: String = t.chars().take(60).collect();
    if t.is_empty() { "sessione".into() } else { t }
}

fn local(t: i64) -> jiff::ZonedDateTime {
    let ts = jiff::Timestamp::from_second(t).unwrap_or_else(|_| jiff::Timestamp::now());
    ts.to_zoned_datetime(jiff::tz::TimeZone::system())
}

fn duration_text(s: i64) -> String {
    let s = s.max(0);
    if s >= 3600 {
        format!("{} h {:02} min", s / 3600, (s % 3600) / 60)
    } else {
        format!("{} min {:02} s", s / 60, s % 60)
    }
}

/// Un carattere caricato: per disegnare (krilla) e per misurare (skrifa).
struct Face {
    font: Font,
    data: Arc<Vec<u8>>,
}

impl Face {
    fn load(list: &[&str]) -> Option<Face> {
        list.iter().find_map(|p| {
            let data = Arc::new(std::fs::read(p).ok()?);
            skrifa::FontRef::from_index(&data, 0).ok()?;
            let font = Font::new(data.clone().into(), 0)?;
            Some(Face { font, data })
        })
    }

    fn has(&self, c: char) -> bool {
        skrifa::FontRef::from_index(&self.data, 0)
            .ok()
            .and_then(|f| f.charmap().map(c))
            .is_some()
    }

    fn width(&self, text: &str, size: f32) -> f32 {
        let Ok(f) = skrifa::FontRef::from_index(&self.data, 0) else {
            return 0.0;
        };
        let cmap = f.charmap();
        let m = f.glyph_metrics(FontSize::new(size), LocationRef::default());
        text.chars()
            .map(|c| {
                cmap.map(c)
                    .and_then(|g| m.advance_width(g))
                    .unwrap_or(size * 0.5)
            })
            .sum()
    }
}

/// Caratteri del rapporto: normale, grassetto e di riserva (cinese, hindi...).
struct Fonts {
    regular: Face,
    bold: Option<Face>,
    extra: Vec<Face>,
}

impl Fonts {
    fn load() -> Result<Fonts, String> {
        let regular =
            Face::load(crate::REGULAR).ok_or_else(|| "no system font found".to_string())?;
        Ok(Fonts {
            regular,
            bold: Face::load(crate::BOLD_FILES),
            extra: crate::EXTRA.iter().filter_map(|l| Face::load(l)).collect(),
        })
    }

    /// Divide il testo in pezzi, ciascuno con il carattere che lo contiene.
    fn runs<'a>(&'a self, text: &str, bold: bool) -> Vec<(&'a Face, String)> {
        let main = match (&self.bold, bold) {
            (Some(b), true) => b,
            _ => &self.regular,
        };
        let mut out: Vec<(&Face, String)> = Vec::new();
        for c in text.chars() {
            let face = if c.is_whitespace() || main.has(c) {
                out.last().map_or(main, |l| l.0)
            } else {
                self.extra.iter().find(|f| f.has(c)).unwrap_or(main)
            };
            match out.last_mut() {
                Some((f, s)) if std::ptr::eq(*f, face) => s.push(c),
                _ => out.push((face, c.to_string())),
            }
        }
        out
    }

    fn width(&self, text: &str, size: f32, bold: bool) -> f32 {
        self.runs(text, bold)
            .iter()
            .map(|(f, s)| f.width(s, size))
            .sum()
    }

    /// Righe che stanno in `max` punti (a capo tra le parole; parole troppo
    /// lunghe, come in cinese, divise tra i caratteri).
    fn wrap(&self, text: &str, size: f32, bold: bool, max: f32) -> Vec<String> {
        let mut lines = Vec::new();
        for para in text.split('\n') {
            let mut line = String::new();
            for word in para.split(' ') {
                let candidate = if line.is_empty() {
                    word.to_string()
                } else {
                    format!("{line} {word}")
                };
                if self.width(&candidate, size, bold) <= max {
                    line = candidate;
                    continue;
                }
                if !line.is_empty() {
                    lines.push(std::mem::take(&mut line));
                }
                for c in word.chars() {
                    line.push(c);
                    if self.width(&line, size, bold) > max && line.chars().count() > 1 {
                        line.pop();
                        lines.push(std::mem::take(&mut line));
                        line.push(c);
                    }
                }
            }
            lines.push(line);
        }
        lines
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Color(u8, u8, u8);

const INK: Color = Color(0x0d, 0x0d, 0x0d);
const MUTED: Color = Color(0x67, 0x67, 0x67);
const ACCENT: Color = Color(0x0d, 0x0d, 0x0d);
const OK: Color = Color(0x10, 0x84, 0x62);
const SOFT: Color = Color(0xf4, 0xf4, 0xf4);
const LINE: Color = Color(0xe5, 0xe5, 0xe5);

/// Cosa disegnare su una pagina (prima si impagina, poi si disegna).
enum Op {
    Text {
        x: f32,
        y: f32,
        size: f32,
        bold: bool,
        color: Color,
        text: String,
    },
    Rect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        color: Color,
    },
    Image {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        image: Image,
    },
}

/// Impaginazione: pagine di operazioni e posizione attuale.
struct Layout<'a> {
    fonts: &'a Fonts,
    pages: Vec<Vec<Op>>,
    y: f32,
}

impl Layout<'_> {
    fn page(&mut self) -> &mut Vec<Op> {
        if self.pages.is_empty() {
            self.pages.push(Vec::new());
        }
        let n = self.pages.len() - 1;
        &mut self.pages[n]
    }

    fn new_page(&mut self) {
        self.pages.push(Vec::new());
        self.y = MARGIN;
    }

    /// Fa spazio per `h` punti, passando alla pagina seguente se serve.
    fn room(&mut self, h: f32) {
        if self.y + h > BOTTOM && self.y > MARGIN + 1.0 {
            self.new_page();
        }
    }

    fn text(&mut self, x: f32, size: f32, bold: bool, color: Color, text: &str) {
        let y = self.y + size;
        self.page().push(Op::Text {
            x,
            y,
            size,
            bold,
            color,
            text: text.into(),
        });
    }

    fn paragraph(&mut self, text: &str, size: f32, bold: bool, color: Color, x: f32, w: f32) {
        let lead = size * 1.4;
        for l in self.fonts.wrap(text, size, bold, w) {
            self.room(lead);
            self.text(x, size, bold, color, &l);
            self.y += lead;
        }
    }

    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: Color) {
        self.page().push(Op::Rect { x, y, w, h, color });
    }
}

/// Carica un'immagine per il PDF, ridotta se troppo grande.
fn pdf_image(path: &Path) -> Option<Image> {
    let bytes = std::fs::read(path).ok()?;
    let reader = image::ImageReader::new(std::io::Cursor::new(&bytes))
        .with_guessed_format()
        .ok()?;
    let format = reader.format();
    let (w, h) = reader.into_dimensions().ok()?;
    if format == Some(image::ImageFormat::Jpeg) && w.max(h) <= MAX_IMAGE_SIDE {
        // JPEG già compresso: entra com'è.
        return Image::from_jpeg(bytes.into(), true).ok();
    }
    let mut img = image::load_from_memory(&bytes).ok()?;
    if w.max(h) > MAX_IMAGE_SIDE {
        img = img.resize(
            MAX_IMAGE_SIDE,
            MAX_IMAGE_SIDE,
            image::imageops::FilterType::Triangle,
        );
    }
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    Some(Image::from_rgba8(rgba.into_raw(), w, h))
}

/// Crea il PDF del rapporto.
pub fn render(r: &ReportData) -> Result<Vec<u8>, String> {
    let fonts = Fonts::load()?;
    let lb = labels(&r.ctx.lang);
    let mut l = Layout {
        fonts: &fonts,
        pages: Vec::new(),
        y: MARGIN,
    };
    let content_w = PAGE_W - 2.0 * MARGIN;

    // Intestazione: titolo, data e problema.
    l.rect(0.0, 0.0, PAGE_W, 6.0, ACCENT);
    // Logo del kit 2.0: contiene già il nome esteso. Se non si legge, resta il testo.
    if let Ok(img) = image::load_from_memory(crate::marchio::ORIZZONTALE) {
        let rgba = img.to_rgba8();
        let (iw, ih) = rgba.dimensions();
        let w = 200.0;
        let h = w / crate::marchio::ORIZZONTALE_RAPPORTO;
        let y = l.y;
        l.page().push(Op::Image {
            x: MARGIN,
            y,
            w,
            h,
            image: Image::from_rgba8(rgba.into_raw(), iw, ih),
        });
        l.y += h + 16.0;
    } else {
        l.text(MARGIN, 11.0, true, ACCENT, "TERS Industry");
        l.y += 14.0;
        l.text(MARGIN, 10.0, false, MUTED, NOME_ESTESO);
        l.y += 20.0;
    }
    l.text(MARGIN, 24.0, true, INK, lb.title);
    l.y += 34.0;
    let start = local(r.ctx.started);
    l.text(
        MARGIN,
        12.0,
        false,
        MUTED,
        &format!("{} · {}", start.strftime("%d/%m/%Y %H:%M"), r.ctx.machine),
    );
    l.y += 24.0;

    // Problema in evidenza.
    let problem = if r.text.problem.is_empty() {
        lb.not_given
    } else {
        &r.text.problem
    };
    let lines = fonts.wrap(problem, 13.0, true, content_w - 28.0);
    let box_h = 30.0 + 14.0 + lines.len() as f32 * 18.2;
    l.room(box_h);
    let top = l.y;
    l.rect(MARGIN, top, content_w, box_h, SOFT);
    l.rect(MARGIN, top, 4.0, box_h, ACCENT);
    l.y += 12.0;
    l.text(MARGIN + 16.0, 9.5, true, ACCENT, &lb.problem.to_uppercase());
    l.y += 18.0;
    for line in &lines {
        l.text(MARGIN + 16.0, 13.0, true, INK, line);
        l.y += 18.2;
    }
    l.y = top + box_h + 18.0;

    // Dati della sessione su due colonne.
    let (solved_text, solved_color) = if r.text.solved {
        (lb.solved, OK)
    } else {
        (lb.not_solved, ACCENT)
    };
    let end = local(r.ended);
    let facts: Vec<(&str, String, Color)> = vec![
        (
            lb.date,
            format!(
                "{} {}-{}",
                start.strftime("%d/%m/%Y"),
                start.strftime("%H:%M"),
                end.strftime("%H:%M")
            ),
            INK,
        ),
        (lb.duration, duration_text(r.ended - r.ctx.started), INK),
        (lb.customer, r.ctx.customer.clone(), INK),
        (lb.machine, r.ctx.machine.clone(), INK),
        (lb.technician, r.ctx.technician.clone(), INK),
        (lb.outcome, solved_text.into(), solved_color),
        (lb.perms, r.ctx.perms.clone(), INK),
    ];
    let col_w = content_w / 2.0;
    for pair in facts.chunks(2) {
        let h = pair
            .iter()
            .map(|(_, v, _)| fonts.wrap(v, 11.0, false, col_w - 12.0).len())
            .max()
            .unwrap_or(1) as f32
            * 15.4
            + 16.0;
        l.room(h);
        let top = l.y;
        for (i, (k, v, c)) in pair.iter().enumerate() {
            let x = MARGIN + i as f32 * col_w;
            l.y = top;
            l.text(x, 8.5, true, MUTED, &k.to_uppercase());
            l.y += 13.0;
            for line in fonts.wrap(v, 11.0, *c != INK, col_w - 12.0) {
                l.text(x, 11.0, *c != INK, *c, &line);
                l.y += 15.4;
            }
        }
        l.y = top + h + 4.0;
    }
    l.rect(MARGIN, l.y, content_w, 1.0, LINE);
    l.y += 16.0;

    // Causa e soluzione.
    for (title, body) in [(lb.cause, &r.text.cause), (lb.solution, &r.text.solution)] {
        l.room(50.0);
        l.text(MARGIN, 14.0, true, INK, title);
        l.y += 22.0;
        let (body, color) = if body.is_empty() {
            (lb.not_given, MUTED)
        } else {
            (body.as_str(), INK)
        };
        l.paragraph(body, 11.0, false, color, MARGIN, content_w);
        l.y += 12.0;
    }

    // Testo originale, se quello sopra è tradotto.
    if let Some((lang, o)) = &r.original {
        l.room(40.0);
        l.paragraph(lb.translated, 9.0, false, MUTED, MARGIN, content_w);
        l.y += 4.0;
        l.paragraph(
            &format!("{} ({lang})", lb.original),
            9.5,
            true,
            MUTED,
            MARGIN,
            content_w,
        );
        for (k, v) in [
            (lb.problem, &o.problem),
            (lb.cause, &o.cause),
            (lb.solution, &o.solution),
        ] {
            if !v.is_empty() {
                l.paragraph(&format!("{k}: {v}"), 9.5, false, MUTED, MARGIN, content_w);
            }
        }
        l.y += 12.0;
    }

    // Altri file.
    if !r.files.is_empty() {
        l.room(40.0);
        l.text(MARGIN, 14.0, true, INK, lb.files);
        l.y += 22.0;
        for f in &r.files {
            l.paragraph(&format!("• {f}"), 10.5, false, INK, MARGIN, content_w);
        }
        l.y += 12.0;
    }

    // Immagini della chat.
    let images: Vec<(String, Image)> = r
        .images
        .iter()
        .take(MAX_IMAGES)
        .filter_map(|p| {
            let name = p.file_name()?.to_string_lossy().into_owned();
            Some((name, pdf_image(p)?))
        })
        .collect();
    if !images.is_empty() {
        l.room(80.0);
        l.text(
            MARGIN,
            14.0,
            true,
            INK,
            &format!("{} ({})", lb.images, images.len()),
        );
        l.y += 26.0;
        for (name, image) in images {
            let (iw, ih) = image.size();
            let (iw, ih) = (iw.max(1) as f32, ih.max(1) as f32);
            let max_h = 330.0;
            let scale = (content_w / iw).min(max_h / ih).min(1.0);
            let (w, h) = (iw * scale, ih * scale);
            l.room(h + 30.0);
            let x = MARGIN + (content_w - w) / 2.0;
            let y = l.y;
            l.rect(x - 1.0, y - 1.0, w + 2.0, h + 2.0, LINE);
            l.page().push(Op::Image { x, y, w, h, image });
            l.y += h + 6.0;
            l.paragraph(&name, 8.5, false, MUTED, MARGIN, content_w);
            l.y += 12.0;
        }
    }

    draw(&fonts, lb, r, l.pages)
}

fn set_color(s: &mut Surface<'_>, c: Color) {
    s.set_fill(Some(Fill {
        paint: rgb::Color::new(c.0, c.1, c.2).into(),
        opacity: NormalizedF32::ONE,
        ..Fill::default()
    }));
}

fn draw(
    fonts: &Fonts,
    lb: &Labels,
    r: &ReportData,
    pages: Vec<Vec<Op>>,
) -> Result<Vec<u8>, String> {
    let mut doc = Document::new();
    let start = local(r.ctx.started);
    let total = pages.len();
    {
        let date = DateTime::new(u16::try_from(start.year()).unwrap_or(2026))
            .month(u8::try_from(start.month()).unwrap_or(1))
            .day(u8::try_from(start.day()).unwrap_or(1))
            .hour(u8::try_from(start.hour()).unwrap_or(0))
            .minute(u8::try_from(start.minute()).unwrap_or(0));
        doc.set_metadata(
            Metadata::new()
                .title(format!("{} - {}", lb.title, r.ctx.machine))
                .authors(vec![r.ctx.technician.clone()])
                .creator("TERS Industry".into())
                .creation_date(date),
        );
    }
    let footer = format!(
        "TERS Industry · {} · {} · {}",
        NOME_ESTESO, r.ctx.customer, r.ctx.machine
    );
    for (n, ops) in pages.into_iter().enumerate() {
        let settings =
            PageSettings::from_wh(PAGE_W, PAGE_H).ok_or_else(|| "invalid page".to_string())?;
        let mut page = doc.start_page_with(settings);
        let mut s = page.surface();
        let mut ops = ops;
        ops.push(Op::Text {
            x: MARGIN,
            y: PAGE_H - 30.0,
            size: 8.0,
            bold: false,
            color: MUTED,
            text: footer.clone(),
        });
        let num = format!("{} {} / {total}", lb.page, n + 1);
        ops.push(Op::Text {
            x: PAGE_W - MARGIN - fonts.width(&num, 8.0, false),
            y: PAGE_H - 30.0,
            size: 8.0,
            bold: false,
            color: MUTED,
            text: num,
        });
        for op in ops {
            match op {
                Op::Text {
                    x,
                    y,
                    size,
                    bold,
                    color,
                    text,
                } => {
                    set_color(&mut s, color);
                    let mut x = x;
                    for (face, run) in fonts.runs(&text, bold) {
                        s.draw_text(
                            Point::from_xy(x, y),
                            face.font.clone(),
                            size,
                            &run,
                            false,
                            TextDirection::Auto,
                        );
                        x += face.width(&run, size);
                    }
                }
                Op::Rect { x, y, w, h, color } => {
                    let Some(rect) = Rect::from_xywh(x, y, w, h) else {
                        continue;
                    };
                    let mut pb = PathBuilder::new();
                    pb.push_rect(rect);
                    if let Some(path) = pb.finish() {
                        set_color(&mut s, color);
                        s.draw_path(&path);
                    }
                }
                Op::Image { x, y, w, h, image } => {
                    let Some(size) = Size::from_wh(w, h) else {
                        continue;
                    };
                    s.push_transform(&Transform::from_translate(x, y));
                    s.draw_image(image, size);
                    s.pop();
                }
            }
        }
        s.finish();
        page.finish();
    }
    doc.finish().map_err(|e| format!("PDF not created: {e:?}"))
}

/// Crea il PDF e lo salva nella cartella del rapporto con il nome
/// `AAAA-MM-GG HHMM Macchina.pdf` (senza sovrascrivere).
pub fn save(r: &ReportData) -> Result<PathBuf, String> {
    let pdf = render(r)?;
    std::fs::create_dir_all(&r.ctx.dir)
        .map_err(|e| format!("folder {} not created: {e}", r.ctx.dir.display()))?;
    let base = format!(
        "{} {}",
        local(r.ctx.started).strftime("%Y-%m-%d %H%M"),
        safe_name(&r.ctx.machine)
    );
    let mut path = r.ctx.dir.join(format!("{base}.pdf"));
    let mut n = 2;
    while path.exists() {
        path = r.ctx.dir.join(format!("{base} ({n}).pdf"));
        n += 1;
    }
    std::fs::write(&path, pdf).map_err(|e| format!("{} not saved: {e}", path.display()))?;
    Ok(path)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn count(pdf: &[u8], what: &[u8]) -> usize {
        pdf.windows(what.len()).filter(|w| *w == what).count()
    }

    fn sample(dir: &Path) -> ReportData {
        let img = dir.join("schermata 1.png");
        image::RgbaImage::from_fn(1800, 900, |x, y| {
            image::Rgba([(x % 256) as u8, (y % 256) as u8, 120, 255])
        })
        .save(&img)
        .unwrap();
        let jpg = dir.join("foto.jpg");
        image::RgbImage::from_pixel(640, 480, image::Rgb([10, 200, 30]))
            .save(&jpg)
            .unwrap();
        ReportData {
            ctx: ReportContext {
                dir: dir.join("Assistenza").join("Cliente Prova"),
                lang: "it".into(),
                customer: "Cliente Prova".into(),
                machine: "MAC-0001".into(),
                technician: "Mario Rossi".into(),
                perms: "vedere, comandare".into(),
                started: 1_766_390_000,
            },
            ended: 1_766_390_000 + 1_500,
            text: ReportText {
                problem: "La pressa si ferma con allarme E42 all'avvio del ciclo".into(),
                cause: "Sensore di posizione S3 sporco: segnale instabile. ".repeat(20),
                solution: "Pulito il sensore, controllato il cablaggio, ciclo provato 3 volte."
                    .into(),
                solved: true,
            },
            original: Some(("it".into(), ReportText::default())),
            images: vec![img, jpg, dir.join("manca.png")],
            files: vec!["parametri.csv".into()],
        }
    }

    #[test]
    fn pdf_con_testi_e_immagini() {
        if Fonts::load().is_err() {
            eprintln!("nessun carattere di sistema: prova saltata");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let r = sample(dir.path());
        let p1 = save(&r).unwrap();
        let p2 = save(&r).unwrap();
        assert_ne!(p1, p2, "un secondo rapporto non sovrascrive il primo");
        let name = p1.file_name().unwrap().to_string_lossy().into_owned();
        assert!(name.ends_with(" MAC-0001.pdf"), "{name}");
        let pdf = std::fs::read(&p1).unwrap();
        if let Some(copy) = std::env::var_os("TERS_INDUSTRY_RAPPORTO_PROVA") {
            std::fs::write(copy, &pdf).unwrap();
        }
        assert!(pdf.starts_with(b"%PDF-"));
        assert_eq!(NOME_ESTESO, "Technical Equipment Remote Support");
        // Due immagini (quella mancante si salta), ridotte: il file resta piccolo.
        let images = count(&pdf, b"/Subtype/Image");
        assert!(images >= 2, "{images}");
        assert!(pdf.len() < 3_000_000, "{}", pdf.len());
    }

    #[test]
    fn testo_lungo_su_piu_pagine_e_a_capo() {
        let Ok(fonts) = Fonts::load() else {
            return;
        };
        let lines = fonts.wrap(&"parola ".repeat(400), 11.0, false, 300.0);
        assert!(lines.len() > 20);
        assert!(
            lines
                .iter()
                .all(|l| fonts.width(l.trim_end(), 11.0, false) <= 300.5)
        );
        // Una «parola» senza spazi più lunga della riga si divide.
        let lines = fonts.wrap(&"x".repeat(500), 11.0, false, 200.0);
        assert!(lines.len() > 3);
        let dir = tempfile::tempdir().unwrap();
        let mut r = sample(dir.path());
        r.text.solution = "Riga di prova.\n".repeat(200);
        r.images.clear();
        let pdf = render(&r).unwrap();
        let pages = count(&pdf, b"/Type/Page") - count(&pdf, b"/Type/Pages");
        assert!(pages >= 3, "{pages}");
    }

    #[test]
    fn nomi_sicuri() {
        assert_eq!(safe_name("A/B:C*?"), "A_B_C__");
        assert_eq!(safe_name("  ..  "), "sessione");
        assert_eq!(safe_name("Cliente Prova"), "Cliente Prova");
        assert_eq!(duration_text(3725), "1 h 02 min");
        assert_eq!(duration_text(65), "1 min 05 s");
        let home = std::env::var("PATH").unwrap_or_default();
        assert_eq!(expand_env("%PATH%\\x"), format!("{home}\\x"));
        assert_eq!(
            expand_env("100% %NON_ESISTE_TERS Industry%"),
            "100% %NON_ESISTE_TERS Industry%"
        );
    }
}
