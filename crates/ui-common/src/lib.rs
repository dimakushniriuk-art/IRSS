//! TERS Industry - parti comuni delle finestre di cliente e tecnico: caratteri di
//! sistema e chat della sessione (colonna a destra, con immagini e file).
#![forbid(unsafe_code)]

use egui::RichText;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub mod art;
mod capture;
mod files_panel;
pub mod lingua;
mod link;
pub mod marchio;
pub mod party;
mod record;
pub mod report;
pub mod testi;
pub mod theme;
pub use capture::{MAX_FPS, ScreenCtl, send_screen};
pub use files_panel::FilesPanel;
pub use link::{ChatLink, FileEsito, FilesUi, LinkConfig, Show, parse_console, session_files_dir};
pub use record::{Recorder, save_log};

/// Famiglia del carattere grassetto di sistema (titoli, pulsanti principali).
pub const BOLD: &str = "grassetto";

pub use ters_industry_proto::{marca_in_esecuzione, segui_versione_attiva};

/// Caratteri normali di sistema, nell'ordine in cui si cercano.
pub(crate) const REGULAR: &[&str] = &[
    "C:\\Windows\\Fonts\\segoeui.ttf",
    "C:\\Windows\\Fonts\\arial.ttf",
    "/System/Library/Fonts/Supplemental/Arial.ttf",
    "/Library/Fonts/Arial.ttf",
    "/System/Library/Fonts/Geneva.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
];
/// Caratteri grassetto di sistema.
pub(crate) const BOLD_FILES: &[&str] = &[
    "C:\\Windows\\Fonts\\segoeuib.ttf",
    "C:\\Windows\\Fonts\\arialbd.ttf",
    "/System/Library/Fonts/Supplemental/Arial Bold.ttf",
    "/Library/Fonts/Arial Bold.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
];
/// Caratteri a spaziatura fissa.
const MONO: &[&str] = &[
    "C:\\Windows\\Fonts\\consola.ttf",
    "C:\\Windows\\Fonts\\cour.ttf",
    "/System/Library/Fonts/Menlo.ttc",
    "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationMono-Regular.ttf",
];
/// Di riserva per le lingue della chat che il carattere normale non copre
/// (cinese, hindi, arabo): uno per scrittura, se c'è sul PC.
pub(crate) const EXTRA: &[&[&str]] = &[
    &[
        "C:\\Windows\\Fonts\\msyh.ttc",
        "C:\\Windows\\Fonts\\simsun.ttc",
        "/System/Library/Fonts/PingFang.ttc",
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc",
    ],
    &[
        "C:\\Windows\\Fonts\\Nirmala.ttf",
        "/System/Library/Fonts/Kohinoor.ttc",
        "/usr/share/fonts/truetype/noto/NotoSansDevanagari-Regular.ttf",
        "/usr/share/fonts/truetype/freefont/FreeSans.ttf",
    ],
    &[
        "C:\\Windows\\Fonts\\segoeui.ttf",
        "/System/Library/Fonts/GeezaPro.ttc",
        "/usr/share/fonts/truetype/noto/NotoSansArabic-Regular.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    ],
];

/// Carica i caratteri di sistema: normale, grassetto e a spaziatura fissa
/// (nessun carattere incluso nel programma: quelli di egui hanno licenze fuori
/// dall'elenco consentito). Se manca il grassetto o il fisso si usa il normale.
pub fn system_fonts() -> Option<egui::FontDefinitions> {
    let load = |list: &[&str]| list.iter().find_map(|p| std::fs::read(p).ok());
    let regular = load(REGULAR)?;
    let mut fonts = egui::FontDefinitions::empty();
    let mut add = |name: &str, data: Vec<u8>| {
        fonts
            .font_data
            .insert(name.into(), Arc::new(egui::FontData::from_owned(data)));
    };
    add("sistema", regular);
    let bold = load(BOLD_FILES)
        .map(|d| add("sistema-grassetto", d))
        .is_some();
    let mono = load(MONO).map(|d| add("sistema-fisso", d)).is_some();
    let mut extra = Vec::new();
    for (i, list) in EXTRA.iter().enumerate() {
        if let Some(d) = load(list) {
            let name = format!("sistema-riserva-{i}");
            add(&name, d);
            extra.push(name);
        }
    }
    let pick = |yes: bool, name: &str| {
        let mut v = if yes {
            vec![name.to_string(), "sistema".into()]
        } else {
            vec!["sistema".into()]
        };
        v.extend(extra.iter().cloned());
        v
    };
    fonts
        .families
        .insert(egui::FontFamily::Proportional, pick(false, ""));
    fonts
        .families
        .insert(egui::FontFamily::Monospace, pick(mono, "sistema-fisso"));
    fonts.families.insert(
        egui::FontFamily::Name(BOLD.into()),
        pick(bold, "sistema-grassetto"),
    );
    Some(fonts)
}

/// Testo in grassetto di sistema della dimensione indicata.
pub fn bold(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text).font(egui::FontId::new(size, egui::FontFamily::Name(BOLD.into())))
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
    /// Invio di un file o di una cartella (anche immagini).
    File(PathBuf),
    /// Annulla il file in corso; la coda prosegue.
    CancelCurrent,
    /// Annulla il file in corso e svuota la coda.
    CancelAll,
    /// Cambia la cartella di arrivo.
    SetDest(PathBuf),
    /// Chiede l'elenco remoto.
    ListRemote(String),
    /// Chiede un file o una cartella dalla cartella di arrivo dell'altro capo.
    Pull(String),
    /// Il cliente abilita (`true`) o blocca mouse e tastiera del tecnico.
    Control(bool),
    /// Il tecnico chiede al cliente mouse e tastiera.
    RequestControl,
    /// Il cliente chiede il codice per collegare il cellulare.
    PhoneAsk,
    /// Il tecnico manda l'indirizzo per il QR del cellulare.
    PhoneInvite(String),
    /// Il tecnico avvisa che il cellulare si è collegato o staccato.
    PhoneState(bool),
    /// Il cliente stacca il cellulare.
    PhoneStop,
    /// Il cliente revoca il QR del cellulare ancora non usato.
    PhoneRevoke,
    /// Chi usa questo capo sceglie la propria lingua (anche a sessione aperta).
    Lang(String),
    /// Il cliente revoca i file per il resto della sessione.
    RevokeFiles,
}

/// Eventi del cellulare del cliente nella chat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PhoneLine {
    /// Il cliente chiede il codice.
    Ask,
    /// Indirizzo da mostrare come QR (contiene il segreto: mai nel registro).
    Invite(String),
    /// Collegato o staccato.
    State(bool),
    /// The customer disconnected the phone.
    Stop,
    /// The customer revoked the unused phone code.
    Revoke,
}

/// Lingue della chat, con il nome nella lingua stessa (stesso ordine di
/// `ters_industry_chat::CHAT_LANGUAGES`).
pub const LANG_CHOICES: [(&str, &str); 15] = [
    ("en", "English"),
    ("it", "Italiano"),
    ("de", "Deutsch"),
    ("fr", "Français"),
    ("es", "Español"),
    ("pt", "Português"),
    ("pl", "Polski"),
    ("ro", "Română"),
    ("nl", "Nederlands"),
    ("ru", "Русский"),
    ("uk", "Українська"),
    ("tr", "Türkçe"),
    ("zh", "中文"),
    ("hi", "हिन्दी"),
    ("sw", "Kiswahili"),
];

/// Nome di una lingua nella lingua stessa («Deutsch»); il codice se sconosciuta.
pub fn lang_native(code: &str) -> &str {
    LANG_CHOICES
        .iter()
        .find(|(c, _)| *c == code)
        .map_or(code, |(_, n)| n)
}

/// Una riga della chat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
    /// Scritto da me.
    Me(String),
    /// Scritto dall'altro capo.
    Peer(String),
    /// Scritto da un tecnico invitato (nome dal suo certificato).
    Guest {
        /// Chi scrive.
        name: String,
        /// Testo.
        text: String,
    },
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
    /// Il cliente ha abilitato (`true`) o bloccato mouse e tastiera.
    Control(bool),
    /// Il tecnico chiede mouse e tastiera.
    ControlRequest,
    /// Cellulare del cliente.
    Phone(PhoneLine),
    /// Lingua della chat scelta da questo capo (`mine`) o comunicata
    /// dall'altro capo.
    Lang {
        /// Scelta da chi usa questo capo.
        mine: bool,
        /// Codice della lingua.
        code: String,
    },
}

impl Line {
    /// Testo per il terminale.
    pub fn console_text(&self, peer: &str) -> String {
        match self {
            Line::Me(t) => format!("[io] {t}"),
            Line::Peer(t) => format!("[{peer}] {t}"),
            Line::Guest { name, text } => format!("[{name}] {text}"),
            Line::System(t) => t.clone(),
            Line::Note(t) => format!("    ({t})"),
            Line::Critical {
                id,
                text,
                mine: true,
                safety,
            } => {
                let k = if *safety { "SAFETY" } else { "CRITICAL" };
                format!("[me] {k} no.{id}: {text} (waiting for confirmation)")
            }
            Line::Critical {
                id, text, safety, ..
            } => {
                let k = if *safety {
                    "SAFETY"
                } else {
                    "CRITICAL INSTRUCTION"
                };
                format!(
                    "!!! {k} no.{id} from {peer}: {text}\n!!! When you have understood, type /ok {id} and press Enter."
                )
            }
            Line::Confirmed(id) => format!("[chat] Instruction no.{id} confirmed."),
            Line::FileIn(p) => format!("[file] Received: {}", p.display()),
            Line::FileOut(p) => format!("[file] Sent: {}", p.display()),
            Line::Control(true) => {
                "[control] Technician's mouse and keyboard ENABLED by the customer.".into()
            }
            Line::Control(false) => {
                "[control] Technician's mouse and keyboard BLOCKED by the customer.".into()
            }
            Line::ControlRequest => format!(
                "[control] {peer} asks to use mouse and keyboard. To enable them type /comando si"
            ),
            Line::Phone(PhoneLine::Ask) => "[phone] The customer asks to connect the phone.".into(),
            Line::Phone(PhoneLine::Invite(_)) => {
                "[phone] Phone code ready (QR in the window).".into()
            }
            Line::Phone(PhoneLine::State(true)) => "[phone] Phone connected.".into(),
            Line::Phone(PhoneLine::State(false)) => "[phone] Phone disconnected.".into(),
            Line::Phone(PhoneLine::Stop) => "[phone] The customer disconnected the phone.".into(),
            Line::Phone(PhoneLine::Revoke) => "[phone] The customer revoked the phone code.".into(),
            Line::Lang { mine: true, code } => {
                format!("[chat] Chat language: {}", lang_native(code))
            }
            Line::Lang { mine: false, code } => {
                format!("[chat] {peer} writes in {}", lang_native(code))
            }
        }
    }
}

/// Cartelle in cui può trovarsi una chiavetta TERS Industry (unità rimovibili):
/// D:\\ ... Z:\\ su Windows, `/media`, `/run/media`, `/mnt`, `/Volumes` altrove.
pub fn removable_roots() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if cfg!(windows) {
        out.extend(('D'..='Z').map(|c| PathBuf::from(format!("{c}:\\"))));
    } else {
        let user = std::env::var("USER").unwrap_or_default();
        for base in [
            format!("/media/{user}"),
            "/media".into(),
            format!("/run/media/{user}"),
            "/mnt".into(),
            "/Volumes".into(),
        ] {
            if let Ok(rd) = std::fs::read_dir(&base) {
                out.extend(rd.flatten().map(|e| e.path()));
            }
        }
    }
    out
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

fn open_receive_folder(path: &Path) {
    #[cfg(windows)]
    let cmd = "explorer";
    #[cfg(not(windows))]
    let cmd = "xdg-open";
    let _ = std::process::Command::new(cmd).arg(path).spawn();
}

/// Codifica un'immagine incollata (Ctrl+V) in PNG in una cartella temporanea.
/// Il nome è unico anche tra sessioni e programmi aperti insieme: l'invio legge
/// il file più tardi, e un nome ripetuto manderebbe a un cliente l'immagine di
/// un altro.
pub fn save_pasted_image(img: &egui::ColorImage) -> Option<PathBuf> {
    static COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
    let n = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir()
        .join("ters-industry-incollate")
        .join(std::process::id().to_string());
    let [w, h] = img.resolution();
    let mut rgba = Vec::with_capacity(w * h * 4);
    for p in img.pixels() {
        rgba.extend_from_slice(&p.to_srgba_unmultiplied());
    }
    let buf = image::RgbaImage::from_raw(w as u32, h as u32, rgba)?;
    std::fs::create_dir_all(&dir).ok()?;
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
    control: bool,
    control_asks: u32,
    phone: PhoneStatus,
    peer_lang: Option<String>,
}

/// Stato del cellulare del cliente, ricavato dalla chat.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PhoneStatus {
    /// Il cliente ha chiesto il codice e lo sta aspettando.
    pub waiting: bool,
    /// Indirizzo da mostrare come QR (finché il telefono non si collega).
    pub url: Option<String>,
    /// Cellulare collegato.
    pub connected: bool,
    /// Richieste del cliente ricevute (lato tecnico).
    pub asks: u32,
    /// The customer disconnected the phone (lato tecnico).
    pub stops: u32,
    /// The customer revoked the unused phone code (lato tecnico).
    pub revokes: u32,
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
        match &line {
            Line::Control(on) => self.control = *on,
            Line::ControlRequest => self.control_asks += 1,
            Line::Lang { mine: false, code } => {
                // Solo memorizzata (la mostra l'intestazione della chat).
                self.peer_lang = Some(code.clone());
                return;
            }
            Line::Phone(p) => {
                let st = &mut self.phone;
                match p {
                    PhoneLine::Ask => {
                        st.waiting = true;
                        st.asks += 1;
                    }
                    PhoneLine::Invite(url) => {
                        st.waiting = false;
                        st.url = Some(url.clone());
                        // L'indirizzo contiene il segreto: non va in cronologia.
                        return;
                    }
                    PhoneLine::State(on) => {
                        st.connected = *on;
                        st.url = None;
                        st.waiting = false;
                    }
                    PhoneLine::Stop => {
                        st.stops += 1;
                        st.connected = false;
                        st.url = None;
                    }
                    PhoneLine::Revoke => {
                        st.revokes += 1;
                        st.connected = false;
                        st.url = None;
                        st.waiting = false;
                    }
                }
            }
            _ => {}
        }
        if let Line::Confirmed(id) = line {
            for e in &mut self.entries {
                if matches!(e.line, Line::Critical { id: x, .. } if x == id) {
                    e.confirmed = true;
                }
            }
        }
        if !matches!(
            line,
            Line::Me(_) | Line::FileOut(_) | Line::Note(_) | Line::Lang { .. }
        ) {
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

    /// Riepilogo per la fine della sessione: (istruzioni critiche e testi di
    /// sicurezza inviati da me, di cui confermati, file ricevuti, file inviati).
    pub fn summary(&self) -> (usize, usize, usize, usize) {
        let mut out = (0, 0, 0, 0);
        for e in &self.entries {
            match e.line {
                Line::Critical { mine: true, .. } => {
                    out.0 += 1;
                    if e.confirmed {
                        out.1 += 1;
                    }
                }
                Line::FileIn(_) => out.2 += 1,
                Line::FileOut(_) => out.3 += 1,
                _ => {}
            }
        }
        out
    }

    /// Vero se il cliente ha abilitato mouse e tastiera del tecnico (ultimo
    /// stato comunicato nella sessione).
    pub fn control_enabled(&self) -> bool {
        self.control
    }

    /// Stato del cellulare del cliente.
    pub fn phone(&self) -> &PhoneStatus {
        &self.phone
    }

    /// Nasconde il QR del cellulare (il codice resta valido finché scade).
    pub fn hide_phone_code(&mut self) {
        self.phone.url = None;
    }

    /// Toglie il QR dalla finestra dopo la revoca.
    pub fn revoke_phone_code(&mut self) {
        self.phone.url = None;
        self.phone.waiting = false;
        self.phone.revokes += 1;
    }

    /// Lingua comunicata dall'altro capo (l'ultima, se l'ha cambiata).
    pub fn peer_lang(&self) -> Option<&str> {
        self.peer_lang.as_deref()
    }

    /// Quante volte il tecnico ha chiesto mouse e tastiera.
    pub fn control_requests(&self) -> u32 {
        self.control_asks
    }

    /// Istruzioni critiche e testi di sicurezza ricevuti e già confermati.
    pub fn confirmed_received(&self) -> usize {
        self.entries
            .iter()
            .filter(|e| e.confirmed && matches!(e.line, Line::Critical { mine: false, .. }))
            .count()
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

/// Larghezza della colonna chat nella sessione, come nel modello TERS.
pub const CHAT_DOCK: f32 = 416.0;

/// Striscia per riaprire la chat: il pulsante da 40 px resta intero, con margine.
pub const CHAT_RAIL: f32 = 56.0;

/// Chat della sessione: colonna a destra, richiudibile, con immagini e file.
#[derive(Debug)]
pub struct ChatWindow {
    role: Role,
    peer: String,
    /// Finestra aperta.
    pub open: bool,
    input: String,
    file_path: String,
    seen: usize,
    zoom: Option<Zoom>,
    focus_input: bool,
    /// Altezza dei comandi sotto i messaggi, misurata al disegno precedente:
    /// cambia con la larghezza, la coda dei file e la lingua.
    bottom_h: f32,
    /// Conferme delle istruzioni critiche sospese (lato cliente: il tecnico
    /// sta usando mouse e tastiera e non deve poter confermare al suo posto).
    pub lock_confirm: bool,
    /// Testi nella lingua di chi usa la finestra.
    tx: &'static testi::Testi,
    /// Lingua della chat di chi usa la finestra.
    lang: String,
    /// Stato dei file.
    files: FilesUi,
    /// Gestore file.
    panel: FilesPanel,
    /// Scelta file in corso: la finestra resta viva.
    pick: Option<std::sync::mpsc::Receiver<PickEsito>>,
}

enum PickEsito {
    Files(Vec<PathBuf>),
    Dest(PathBuf),
}

enum PickKind {
    Files,
    Folder,
    Dest,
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
            file_path: String::new(),
            seen: 0,
            zoom: None,
            focus_input: false,
            bottom_h: 230.0,
            lock_confirm: false,
            tx: &testi::EN,
            lang: "it".into(),
            files: FilesUi {
                allowed: true,
                ..FilesUi::default()
            },
            panel: FilesPanel::default(),
            pick: None,
        }
    }

    /// Aggiorna coda, cartella e permesso file.
    pub fn set_files(&mut self, files: FilesUi) {
        self.files = files;
    }

    /// Svuota la casella se contiene ancora il testo appena partito.
    pub fn clear_sent(&mut self, text: &str) {
        if self.input.trim() == text.trim() {
            self.input.clear();
        }
    }

    /// Rimette nella casella un testo che non è partito.
    pub fn restore_text(&mut self, text: String) {
        if self.input.trim().is_empty() {
            self.input = text;
        } else {
            self.input = format!("{text} {}", self.input);
        }
    }

    /// Lingua dei pulsanti e degli avvisi, se diversa da quella della chat.
    pub fn lingua_finestra(&mut self, lang: &str) {
        self.tx = testi::ui(lang);
    }

    /// Lingua iniziale della chat. Se la finestra è in italiano o inglese,
    /// anche i comandi della chat seguono quella lingua.
    pub fn with_lang(mut self, lang: &str) -> Self {
        self.lang = lang.into();
        if self.role == Role::Customer && (lang == "it" || lang == "en") {
            self.tx = testi::ui(lang);
        }
        self
    }

    /// Lingua della chat scelta da chi usa la finestra.
    pub fn lang(&self) -> &str {
        &self.lang
    }

    /// Pulsante per aprire/chiudere la chat, con i messaggi non letti.
    pub fn toggle_button(&mut self, ui: &mut egui::Ui, log: &ChatLog) {
        let unread = log.unread.saturating_sub(self.seen);
        let label = if unread > 0 && !self.open {
            RichText::new(testi::f1(self.tx.chat_nuovi, unread))
                .strong()
                .color(theme::warning())
        } else {
            RichText::new(self.tx.chat)
        };
        if ui.button(label).clicked() {
            self.open = !self.open;
        }
    }

    /// Larghezza della colonna, dentro la finestra.
    pub fn dock_width(available: f32) -> f32 {
        CHAT_DOCK.min((available - 280.0).max(280.0))
    }

    /// Colonna a destra. `header` disegna partecipanti e stato sopra i messaggi.
    pub fn show_dock(
        &mut self,
        ui: &mut egui::Ui,
        log: &mut ChatLog,
        enabled: bool,
        header: impl FnOnce(&mut egui::Ui),
    ) -> Vec<ChatAction> {
        let mut actions = self.common(ui.ctx(), enabled);
        self.seen = log.unread;
        ui.horizontal(|ui| {
            ui.label(crate::bold(self.tx.chat, 16.0));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add(
                        egui::Button::new(crate::bold(self.tx.nascondi_chat, 13.0))
                            .fill(theme::PANEL())
                            .stroke(egui::Stroke::new(1.0, theme::LINE()))
                            .corner_radius(egui::CornerRadius::same(255))
                            .min_size(egui::vec2(64.0, 32.0)),
                    )
                    .on_hover_text(self.tx.nascondi_chat_aiuto)
                    .clicked()
                {
                    self.open = false;
                }
            });
        });
        ui.separator();
        header(ui);
        ui.separator();
        self.contents(ui, log, enabled, &mut actions);
        actions
    }

    /// Striscia per riaprire la chat, con i messaggi non letti.
    pub fn show_rail(&mut self, ui: &mut egui::Ui, log: &ChatLog) {
        let unread = self.unread(log);
        ui.vertical_centered(|ui| {
            ui.add_space(8.0);
            let tip = if unread > 0 {
                format!("{} ({})", self.tx.apri_chat, unread.min(99))
            } else {
                self.tx.apri_chat.into()
            };
            if crate::art::icon_button(
                ui,
                crate::art::Icon::Chat,
                theme::NAVY(),
                theme::ON_ACCENT(),
                &tip,
            )
            .clicked()
            {
                self.open = true;
            }
            if unread > 0 {
                ui.label(
                    egui::RichText::new(unread.min(99).to_string())
                        .small()
                        .color(theme::ACCENT_TEXT()),
                );
            }
        });
    }

    /// Disegna la finestra e restituisce le azioni richieste.
    /// File trascinati sulla finestra del programma vengono inviati.
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        log: &mut ChatLog,
        enabled: bool,
    ) -> Vec<ChatAction> {
        let mut actions = self.common(ctx, enabled);
        if !self.open {
            return actions;
        }
        self.seen = log.unread;
        let mut open = self.open;
        egui::Window::new(format!(
            "{} {}",
            self.tx.chat,
            testi::f1(self.tx.con, &self.peer)
        ))
        .open(&mut open)
        .collapsible(true)
        .resizable(true)
        .constrain(true)
        .constrain_to(ctx.content_rect().shrink(8.0))
        .max_size([
            (ctx.content_rect().width() - 24.0).clamp(280.0, 560.0),
            (ctx.content_rect().height() - 140.0).max(240.0),
        ])
        .default_size([500.0, 340.0])
        .default_pos({
            let area = ctx.content_rect();
            let w = 500.0_f32.min((area.width() - 24.0).clamp(280.0, 560.0));
            // In basso a destra: il consenso a mouse e tastiera resta visibile.
            let y = (area.bottom() - 352.0).max(area.top() + 72.0);
            egui::pos2(area.right() - w - 12.0, y)
        })
        .show(ctx, |ui| self.contents(ui, log, enabled, &mut actions));
        self.open = open;
        actions
    }

    /// La chat dentro un pannello già pronto (per esempio un pannello laterale)
    /// invece che in una finestra libera.
    pub fn show_in(
        &mut self,
        ui: &mut egui::Ui,
        log: &mut ChatLog,
        enabled: bool,
    ) -> Vec<ChatAction> {
        let mut actions = self.common(ui.ctx(), enabled);
        self.seen = log.unread;
        self.contents(ui, log, enabled, &mut actions);
        actions
    }

    /// Messaggi non letti (chat chiusa).
    pub fn unread(&self, log: &ChatLog) -> usize {
        log.unread.saturating_sub(self.seen)
    }

    /// File trascinati sul programma (anche a chat chiusa) e immagine aperta.
    fn common(&mut self, ctx: &egui::Context, enabled: bool) -> Vec<ChatAction> {
        let mut actions = Vec::new();
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        if enabled && self.files.allowed {
            for p in dropped {
                actions.push(ChatAction::File(p));
            }
        }
        if let Some(rx) = &self.pick {
            match rx.try_recv() {
                Ok(PickEsito::Files(paths)) => {
                    self.pick = None;
                    for p in paths {
                        actions.push(ChatAction::File(p));
                    }
                }
                Ok(PickEsito::Dest(p)) => {
                    self.pick = None;
                    actions.push(ChatAction::SetDest(p));
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint();
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.pick = None;
                }
            }
        }
        self.zoom_window(ctx);
        actions
    }

    fn avvia_scelta(&mut self, kind: PickKind) {
        if self.pick.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.pick = Some(rx);
        std::thread::spawn(move || {
            let esito = match kind {
                PickKind::Files => rfd::FileDialog::new().pick_files().map(PickEsito::Files),
                PickKind::Folder => rfd::FileDialog::new()
                    .pick_folder()
                    .map(|p| PickEsito::Files(vec![p])),
                PickKind::Dest => rfd::FileDialog::new().pick_folder().map(PickEsito::Dest),
            };
            if let Some(esito) = esito {
                let _ = tx.send(esito);
            }
        });
    }

    /// Gestore file, anche a chat chiusa.
    pub fn file_actions(&mut self, ctx: &egui::Context) -> Vec<ChatAction> {
        self.panel.show(ctx, &self.files, self.tx)
    }

    /// Finestra con l'immagine a grandezza piena: si sposta, si ridimensiona,
    /// si chiude; «Dimensione reale» mostra i pixel 1:1 con lo scorrimento.
    fn zoom_window(&mut self, ctx: &egui::Context) {
        let tx = self.tx;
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
        egui::Window::new(crate::testi::f1(tx.immagine_titolo, &name))
            .open(&mut open)
            .collapsible(true)
            .resizable(true)
            .default_size([720.0, 540.0])
            .show(ctx, |ui| {
                let Some(t) = &z.texture else {
                    ui.label(tx.immagine_ko);
                    return;
                };
                let [w, h] = t.resolution();
                ui.horizontal(|ui| {
                    ui.label(format!("{w} × {h} pixel"));
                    ui.checkbox(&mut z.real_size, tx.dimensione_reale);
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
        let short = ui.available_height() < 520.0;
        if short {
            egui::ScrollArea::vertical()
                .id_salt("chat-corta")
                .auto_shrink([false, false])
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    self.contents_body(ui, log, enabled, actions, true);
                });
            return;
        }
        self.contents_body(ui, log, enabled, actions, false);
    }

    fn contents_body(
        &mut self,
        ui: &mut egui::Ui,
        log: &mut ChatLog,
        enabled: bool,
        actions: &mut Vec<ChatAction>,
        short: bool,
    ) {
        self.lang_row(ui, log, enabled && !self.lock_confirm, actions);
        let mut zoom = None;
        if short {
            for e in &mut log.entries {
                entry_ui(
                    ui,
                    e,
                    &self.peer,
                    (self.role, self.tx),
                    enabled && !self.lock_confirm,
                    actions,
                    &mut zoom,
                );
            }
        } else {
            let msg_h = (ui.available_height() - self.bottom_h).max(60.0);
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .stick_to_bottom(true)
                .max_height(msg_h)
                .show(ui, |ui| {
                    for e in &mut log.entries {
                        entry_ui(
                            ui,
                            e,
                            &self.peer,
                            (self.role, self.tx),
                            enabled && !self.lock_confirm,
                            actions,
                            &mut zoom,
                        );
                    }
                });
        }
        if let Some(path) = zoom {
            self.zoom = Some(Zoom {
                path,
                texture: None,
                real_size: false,
            });
        }
        let top = ui.cursor().top();
        ui.separator();
        ui.add_enabled_ui(enabled, |ui| {
            // Pulsante a destra per primo: il campo prende lo spazio che resta,
            // qualunque sia la lunghezza del testo del pulsante nella lingua.
            let rtl = egui::Layout::right_to_left(egui::Align::Center);
            ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 36.0), rtl, |ui| {
                let hint = self.tx.scrivi_messaggio;
                let send = ui
                    .add(theme::primary(self.tx.invia, 13.0).min_size(egui::vec2(44.0, 34.0)))
                    .clicked();
                let r = ui.add(
                    egui::TextEdit::singleline(&mut self.input)
                        .desired_width(ui.available_width())
                        .min_size(egui::vec2(0.0, 34.0))
                        .hint_text(hint),
                );
                theme::focus_ring(ui, &r);
                if std::mem::take(&mut self.focus_input) {
                    r.request_focus();
                }
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if (send || enter) && !self.input.trim().is_empty() {
                    actions.push(ChatAction::Text {
                        text: std::mem::take(&mut self.input),
                        critical: false,
                    });
                    r.request_focus();
                }
            });
            ui.add_enabled_ui(self.files.allowed, |ui| {
                ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 36.0), rtl, |ui| {
                    let send = ui.button(self.tx.invia_file).clicked();
                    let path = ui.add(
                        egui::TextEdit::singleline(&mut self.file_path)
                            .desired_width(ui.available_width().max(80.0))
                            .hint_text(self.tx.percorso_file),
                    );
                    theme::focus_ring(ui, &path);
                    if send && !self.file_path.trim().is_empty() {
                        let p = std::mem::take(&mut self.file_path);
                        actions.push(ChatAction::File(PathBuf::from(p.trim().trim_matches('"'))));
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    if art::icon_button(
                        ui,
                        art::Icon::File,
                        theme::BG_DEEP(),
                        theme::TEXT(),
                        self.tx.scegli_file,
                    )
                    .clicked()
                    {
                        self.avvia_scelta(PickKind::Files);
                    }
                    if art::icon_button(
                        ui,
                        art::Icon::Folder,
                        theme::BG_DEEP(),
                        theme::TEXT(),
                        self.tx.scegli_cartella,
                    )
                    .clicked()
                    {
                        self.avvia_scelta(PickKind::Folder);
                    }
                    if art::icon_button(
                        ui,
                        art::Icon::Upload,
                        theme::BG_DEEP(),
                        theme::TEXT(),
                        self.tx.cartella_ricevuti,
                    )
                    .clicked()
                    {
                        self.avvia_scelta(PickKind::Dest);
                    }
                    if art::icon_button(
                        ui,
                        art::Icon::Clip,
                        theme::BG_DEEP(),
                        theme::TEXT(),
                        self.tx.file_gestore,
                    )
                    .clicked()
                    {
                        self.panel.open = !self.panel.open;
                    }
                });
                if !self.files.dest.as_os_str().is_empty() {
                    ui.label(
                        RichText::new(format!(
                            "{}: {}",
                            self.tx.cartella_ricevuti,
                            self.files.dest.display()
                        ))
                        .small()
                        .weak(),
                    );
                    if ui.button(self.tx.apri_cartella).clicked() {
                        open_receive_folder(&self.files.dest);
                    }
                }
                self.queue_ui(ui, actions);
            });
        });
        let used = ui.cursor().top() - top + ui.spacing().item_spacing.y;
        if (used - self.bottom_h).abs() > 0.5 {
            self.bottom_h = used;
            ui.ctx().request_repaint();
        }
    }

    fn queue_ui(&self, ui: &mut egui::Ui, actions: &mut Vec<ChatAction>) {
        if let Some(name) = &self.files.incoming {
            ui.label(crate::testi::f2(
                self.tx.in_ricezione,
                name,
                self.files.incoming_pct,
            ));
        }
        if let Some(last) = self.files.esiti.last()
            && last.stato == crate::link::StatoFile::Completato
        {
            ui.label(format!("{}: {}", self.tx.file_completato, last.name));
        }
        if self.files.queue.is_empty() {
            return;
        }
        let total = self.files.queue.len();
        let done_pct: u64 = self.files.queue.iter().map(|q| q.percent).sum::<u64>() / total as u64;
        ui.label(crate::testi::f2(self.tx.in_invio_n, total, done_pct));
        for q in &self.files.queue {
            let stato = if q.active {
                self.tx.in_invio
            } else {
                self.tx.in_coda
            };
            let mark = if q.active { "▸" } else { "·" };
            ui.label(format!("{mark} {}  {}% · {stato}", q.name, q.percent));
        }
        ui.horizontal(|ui| {
            if ui.button(self.tx.annulla_corrente).clicked() {
                actions.push(ChatAction::CancelCurrent);
            }
            if ui.button(self.tx.annulla_tutti).clicked() {
                actions.push(ChatAction::CancelAll);
            }
        });
    }
}

impl ChatWindow {
    /// Riga «Lingua»: ognuno sceglie solo la propria. Il tecnico vede anche
    /// quella del cliente. Sospesa mentre il tecnico usa mouse e tastiera del
    /// cliente, perché non possa cambiare la lingua al posto suo.
    fn lang_row(
        &mut self,
        ui: &mut egui::Ui,
        log: &ChatLog,
        enabled: bool,
        actions: &mut Vec<ChatAction>,
    ) {
        let mut chosen = self.lang.clone();
        ui.horizontal_wrapped(|ui| {
            art::icon(ui, art::Icon::Chat, 14.0, theme::MUTED());
            ui.label(RichText::new(self.tx.lingua).small().color(theme::MUTED()));
            ui.add_enabled_ui(enabled, |ui| {
                egui::ComboBox::from_id_salt("lingua-chat")
                    .selected_text(lang_native(&self.lang))
                    .height(320.0)
                    .show_ui(ui, |ui| {
                        for (code, name) in LANG_CHOICES {
                            ui.selectable_value(&mut chosen, code.to_string(), name);
                        }
                    })
                    .response
                    .on_hover_text(self.tx.lingua_aiuto);
            });
            if self.role == Role::Technician
                && let Some(p) = log.peer_lang()
            {
                ui.label(
                    RichText::new(testi::f1(
                        lingua::come(self.tx.lang, "customer: {}"),
                        lang_native(p),
                    ))
                    .small()
                    .color(theme::MUTED()),
                );
            }
        });
        if chosen != self.lang {
            self.lang.clone_from(&chosen);
            actions.push(ChatAction::Lang(chosen));
        }
    }
}

/// Fumetto della chat, a destra (miei) o a sinistra (dell'altro capo).
fn bubble(ui: &mut egui::Ui, mine: bool, add: impl FnOnce(&mut egui::Ui)) {
    let layout = if mine {
        egui::Layout::right_to_left(egui::Align::TOP)
    } else {
        egui::Layout::left_to_right(egui::Align::TOP)
    };
    ui.with_layout(layout, |ui| {
        let max = (ui.available_width() * 0.85).max(120.0);
        egui::Frame::new()
            .fill(if mine { theme::MINE() } else { theme::THEIRS() })
            .corner_radius(if mine {
                egui::CornerRadius {
                    nw: 18,
                    ne: 18,
                    sw: 18,
                    se: 4,
                }
            } else {
                egui::CornerRadius {
                    nw: 18,
                    ne: 18,
                    sw: 4,
                    se: 18,
                }
            })
            .inner_margin(egui::Margin::symmetric(14, 10))
            .show(ui, |ui| {
                ui.set_max_width(max);
                if mine {
                    ui.visuals_mut().override_text_color = Some(theme::TEXT());
                }
                ui.with_layout(egui::Layout::top_down(egui::Align::LEFT), add);
            });
    });
}

fn entry_ui(
    ui: &mut egui::Ui,
    e: &mut Entry,
    peer: &str,
    (role, tx): (Role, &testi::Testi),
    can_confirm: bool,
    actions: &mut Vec<ChatAction>,
    zoom: &mut Option<PathBuf>,
) {
    match &e.line {
        Line::Me(t) => bubble(ui, true, |ui| {
            ui.label(t);
        }),
        Line::Peer(t) => bubble(ui, false, |ui| {
            ui.label(RichText::new(peer).small().color(theme::MUTED()));
            ui.label(t);
        }),
        Line::Guest { name, text } => bubble(ui, false, |ui| {
            ui.label(RichText::new(name).small().color(theme::ACCENT_TEXT()));
            ui.label(text);
        }),
        Line::System(t) => {
            let shown = testi::riga_sistema(tx, t);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(shown).small().italics().color(theme::MUTED()));
            });
        }
        Line::Lang { code, .. } => {
            let t = match role {
                Role::Customer => testi::f1(tx.lingua_ora, lang_native(code)),
                Role::Technician => testi::f1(
                    lingua::come(tx.lang, "You now write in {}."),
                    lang_native(code),
                ),
            };
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(t).small().italics().color(theme::MUTED()));
            });
        }
        Line::Note(t) => {
            ui.add_space(-4.0);
            let shown = testi::riga_sistema(tx, t);
            ui.label(RichText::new(shown).small().italics().color(theme::MUTED()));
        }
        Line::Critical {
            id,
            text,
            mine,
            safety,
        } => {
            let kind = if *safety {
                tx.testo_sicurezza
            } else {
                tx.istruzione_critica
            };
            let (fill, stroke) = if e.confirmed {
                (theme::OK_SOFT(), theme::OK())
            } else {
                (theme::DANGER_SOFT(), theme::DANGER())
            };
            egui::Frame::new()
                .fill(fill)
                .stroke(egui::Stroke::new(2.0, stroke))
                .corner_radius(egui::CornerRadius::same(18))
                .inner_margin(egui::Margin::same(14))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        // Scudo pieno: verde con la spunta se confermata, rosso con «!».
                        let (r, _) =
                            ui.allocate_exact_size(egui::vec2(30.0, 30.0), egui::Sense::hover());
                        let fill_c = if e.confirmed {
                            theme::OK_BRIGHT()
                        } else {
                            theme::DANGER()
                        };
                        ui.painter()
                            .rect_filled(r, egui::CornerRadius::same(10), fill_c);
                        art::paint_icon(
                            ui.painter(),
                            r.shrink(7.0),
                            if e.confirmed {
                                art::Icon::Check
                            } else {
                                art::Icon::Alert
                            },
                            theme::on_fill(fill_c),
                        );
                        ui.label(theme::kicker(
                            &format!("{kind} no. {id}"),
                            if e.confirmed {
                                theme::OK_TEXT()
                            } else {
                                theme::DANGER_TEXT()
                            },
                        ));
                    });
                    ui.label(bold(text.clone(), 14.5));
                    if e.confirmed {
                        ui.label(RichText::new(tx.confermata).color(theme::OK_TEXT()));
                    } else if *mine {
                        ui.horizontal(|ui| {
                            theme::dot(ui, theme::ACCENT(), 4.0);
                            ui.label(
                                RichText::new(lingua::come(
                                    tx.lang,
                                    "Waiting for the customer's confirmation",
                                ))
                                .small()
                                .color(theme::ACCENT_TEXT()),
                            );
                        });
                    } else if role == Role::Customer
                        && ui
                            .add_enabled(can_confirm, theme::primary(tx.ho_capito, 14.0))
                            .on_disabled_hover_text(tx.conferma_sospesa)
                            .clicked()
                    {
                        actions.push(ChatAction::Confirm(*id));
                    }
                });
        }
        Line::Confirmed(id) => {
            ui.label(
                RichText::new(testi::f1(tx.istruzione_confermata, id)).color(theme::OK_TEXT()),
            );
        }
        Line::Control(on) => {
            let (t, c) = match (role, *on) {
                (Role::Customer, true) => (tx.ctl_on, theme::ACCENT_TEXT()),
                (Role::Customer, false) => (tx.ctl_off, theme::MUTED()),
                (Role::Technician, true) => (
                    lingua::come(
                        tx.lang,
                        "Technician's mouse and keyboard enabled by the customer",
                    ),
                    theme::ACCENT_TEXT(),
                ),
                (Role::Technician, false) => (
                    lingua::come(
                        tx.lang,
                        "Technician's mouse and keyboard blocked by the customer",
                    ),
                    theme::MUTED(),
                ),
            };
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(t).small().strong().color(c));
            });
        }
        Line::ControlRequest => {
            let t = match role {
                Role::Customer => testi::f1(tx.ctl_chiede, peer),
                Role::Technician => {
                    lingua::come(tx.lang, "You asked the customer for mouse and keyboard").into()
                }
            };
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new(t)
                        .small()
                        .strong()
                        .color(theme::ACCENT_TEXT()),
                );
            });
        }
        Line::Phone(p) => {
            let t = match (role, p) {
                (_, PhoneLine::Invite(_)) => return,
                (Role::Customer, PhoneLine::Ask) => tx.tel_chiesto,
                (Role::Customer, PhoneLine::State(true)) => tx.tel_collegato,
                (Role::Customer, PhoneLine::State(false) | PhoneLine::Stop) => tx.tel_staccato,
                (Role::Customer, PhoneLine::Revoke) => tx.tel_revocato,
                (Role::Technician, PhoneLine::Ask) => {
                    lingua::come(tx.lang, "The customer wants to connect the phone")
                }
                (Role::Technician, PhoneLine::State(true)) => {
                    lingua::come(tx.lang, "Customer's phone connected")
                }
                (Role::Technician, PhoneLine::State(false)) => {
                    lingua::come(tx.lang, "Customer's phone disconnected")
                }
                (Role::Technician, PhoneLine::Stop) => {
                    lingua::come(tx.lang, "The customer disconnected the phone")
                }
                (Role::Technician, PhoneLine::Revoke) => {
                    lingua::come(tx.lang, "The customer revoked the phone code")
                }
            };
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(t).small().strong().color(theme::INFO()));
            });
        }
        Line::FileIn(p) | Line::FileOut(p) => {
            let incoming = matches!(e.line, Line::FileIn(_));
            let name = p
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_string();
            let who = if incoming {
                testi::f1(tx.ha_inviato, peer)
            } else {
                tx.hai_inviato.to_string()
            };
            let image = is_image(p);
            let ctx = ui.ctx().clone();
            let tex = if image {
                e.texture
                    .get_or_insert_with(|| {
                        load_image(p).map(|img| {
                            ctx.load_texture(
                                format!("chat-{}", p.display()),
                                img,
                                Default::default(),
                            )
                        })
                    })
                    .clone()
            } else {
                None
            };
            bubble(ui, !incoming, |ui| {
                ui.label(RichText::new(who).small().color(theme::MUTED()));
                ui.label(RichText::new(&name).color(theme::INFO()));
                if let Some(t) = &tex {
                    let r = ui
                        .add(
                            egui::Image::new((t.id(), t.resolution_vec2()))
                                .sense(egui::Sense::click().union(egui::Sense::FOCUSABLE)),
                        )
                        .on_hover_cursor(egui::CursorIcon::ZoomIn)
                        .on_hover_text(tx.apri_immagine);
                    theme::focus_ring(ui, &r);
                    if r.clicked()
                        || (r.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                    {
                        *zoom = Some(p.clone());
                    }
                }
                if incoming {
                    ui.label(
                        RichText::new(p.display().to_string())
                            .small()
                            .color(theme::MUTED()),
                    );
                }
            });
        }
    }
    ui.add_space(6.0);
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn lingua_dell_altro_capo() {
        let mut log = ChatLog::default();
        assert_eq!(log.peer_lang(), None);
        log.push(Line::Lang {
            mine: false,
            code: "de".into(),
        });
        log.push(Line::Lang {
            mine: false,
            code: "fr".into(),
        });
        assert_eq!(log.peer_lang(), Some("fr"));
        // Quella dell'altro capo non è una riga; la mia sì, ma non «non letta».
        assert!(log.is_empty());
        log.push(Line::Lang {
            mine: true,
            code: "en".into(),
        });
        assert_eq!(log.len(), 1);
        assert_eq!(log.unread, 0);
        assert_eq!(lang_native("de"), "Deutsch");
        assert_eq!(lang_native("xx"), "xx");
        let codes: Vec<&str> = LANG_CHOICES.iter().map(|(c, _)| *c).collect();
        assert_eq!(codes, ters_industry_chat::CHAT_LANGUAGES);
        assert_eq!(codes, ters_industry_translate::LANGS);
    }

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
        let img = egui::ColorImage::filled([40, 30], egui::Color32::from_rgb(200, 10, 10));
        let p = save_pasted_image(&img).unwrap();
        assert_ne!(p, save_pasted_image(&img).unwrap());
        assert!(is_image(&p));
        let back = load_image(&p).unwrap();
        let full = load_image_max(&p, MAX_FULL_SIDE, MAX_FULL_SIDE).unwrap();
        assert_eq!(full.resolution(), back.resolution());
        assert_eq!(back.resolution(), [40, 30]);
        let _ = std::fs::remove_dir_all(p.parent().unwrap());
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
