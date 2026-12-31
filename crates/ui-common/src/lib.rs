//! TERS Industry - parti comuni delle finestre di cliente e tecnico: caratteri di
//! sistema e chat della sessione (colonna a destra, con immagini e file).
#![forbid(unsafe_code)]

use egui::RichText;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub mod art;
pub mod aspetto;
mod capture;
mod chat;
mod files_panel;
pub mod forma;
pub mod lingua;
mod link;
pub mod marchio;
pub mod party;
mod record;
pub mod report;
pub mod scena;
pub mod segni;
pub mod testi;
pub mod theme;
pub use capture::{MAX_FPS, ScreenCtl, send_screen};
pub use chat::{ChatWindow, Persona};
pub use files_panel::FilesPanel;
pub use link::{ChatLink, FileEsito, FilesUi, LinkConfig, Show, parse_console, session_files_dir};
pub use record::{Recorder, save_log};

/// Famiglia del carattere grassetto di sistema (titoli, pulsanti principali).
pub const BOLD: &str = "grassetto";
/// Famiglia del carattere medio (comandi).
pub const MEDIO: &str = "medio";

pub use ters_industry_chat::{Area, CLIENTE, Forma, Parte, Passo, Segno};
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

/// Caratteri delle finestre: Geist (licenza OFL 1.1, incluso nel programma) e,
/// per le scritture che non copre, i caratteri di sistema.
pub fn system_fonts() -> Option<egui::FontDefinitions> {
    let load = |list: &[&str]| list.iter().find_map(|p| std::fs::read(p).ok());
    let mut fonts = egui::FontDefinitions::empty();
    let mut riserva = Vec::new();
    for (nome, dati) in [
        ("geist", &include_bytes!("../assets/Geist-Regular.ttf")[..]),
        (
            "geist-medio",
            &include_bytes!("../assets/Geist-Medium.ttf")[..],
        ),
        (
            "geist-forte",
            &include_bytes!("../assets/Geist-SemiBold.ttf")[..],
        ),
    ] {
        fonts
            .font_data
            .insert(nome.into(), Arc::new(egui::FontData::from_static(dati)));
    }
    let mut add = |name: &str, data: Vec<u8>| {
        fonts
            .font_data
            .insert(name.into(), Arc::new(egui::FontData::from_owned(data)));
    };
    if let Some(d) = load(REGULAR) {
        add("sistema", d);
        riserva.push("sistema".to_owned());
    }
    for (i, list) in EXTRA.iter().enumerate() {
        if let Some(d) = load(list) {
            let name = format!("sistema-riserva-{i}");
            add(&name, d);
            riserva.push(name);
        }
    }
    let mono = load(MONO).map(|d| add("sistema-fisso", d)).is_some();
    let con = |primo: &str| {
        let mut v = vec![primo.to_owned()];
        v.extend(riserva.iter().cloned());
        v
    };
    use egui::FontFamily as F;
    fonts.families.insert(F::Proportional, con("geist"));
    fonts
        .families
        .insert(F::Name(MEDIO.into()), con("geist-medio"));
    fonts
        .families
        .insert(F::Name(BOLD.into()), con("geist-forte"));
    fonts.families.insert(
        F::Monospace,
        con(if mono { "sistema-fisso" } else { "geist" }),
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
    /// Il tecnico manda la lista dei passi.
    Passi(Vec<Passo>),
    /// Il cliente segna un passo.
    PassoFatto(u32, bool),
    /// Il tecnico chiede conferma prima di un movimento.
    Movimento(Parte),
    /// Il tecnico ritira la richiesta.
    AnnullaMovimento,
    /// Il cliente risponde alla richiesta di movimento.
    RispondiMovimento(bool),
    /// Segni sullo schermo del cliente (lista vuota: via tutti).
    Segni(Area, Vec<Segno>),
    /// Messaggio per una sola persona: sessione o [`CLIENTE`].
    Riservato {
        /// Per chi è.
        a: [u8; 16],
        /// Testo.
        testo: String,
    },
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
    /// Lista dei passi scritta dal tecnico.
    Passi(Vec<Passo>),
    /// Il cliente ha segnato un passo (posto da zero).
    PassoFatto(u32, bool),
    /// Richiesta di conferma prima di un movimento.
    Movimento(Parte),
    /// Richiesta ritirata.
    MovimentoAnnullato,
    /// Risposta del cliente alla richiesta di movimento.
    EsitoMovimento(bool),
    /// Segni sullo schermo.
    Segni(Area, Vec<Segno>),
    /// Messaggio per una sola persona.
    Riservato {
        /// L'altra persona: sessione o [`CLIENTE`].
        con: [u8; 16],
        /// Nome di chi scrive (vuoto se l'ho scritto io).
        nome: String,
        /// Testo.
        testo: String,
        /// Scritto da me.
        mio: bool,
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
            Line::Passi(p) => format!("[steps] {} steps", p.len()),
            Line::PassoFatto(n, fatto) => format!(
                "[steps] Step {} {}",
                n + 1,
                if *fatto { "done" } else { "to do" }
            ),
            Line::Movimento(p) => format!("[movement] Confirmation asked: {}", nome_parte(*p)),
            Line::MovimentoAnnullato => "[movement] Request withdrawn.".into(),
            Line::EsitoMovimento(true) => "[movement] Confirmed by the customer.".into(),
            Line::EsitoMovimento(false) => "[movement] Refused by the customer.".into(),
            Line::Segni(_, s) => format!("[drawings] {} on the customer's screen", s.len()),
            Line::Riservato {
                nome, testo, mio, ..
            } => {
                if *mio {
                    format!("[me, private] {testo}")
                } else {
                    format!("[{nome}, private] {testo}")
                }
            }
        }
    }
}

/// Nome della parte che si muove, in inglese (chiave delle traduzioni).
pub fn nome_parte(p: Parte) -> &'static str {
    match p {
        Parte::Asse => "Axis",
        Parte::Mandrino => "Spindle",
        Parte::Ciclo => "Full cycle",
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

/// Ora locale «10:22», per i messaggi e la storia dell'intervento.
pub fn ora_adesso() -> String {
    jiff::Timestamp::now()
        .to_zoned_datetime(jiff::tz::TimeZone::system())
        .strftime("%H:%M")
        .to_string()
}

/// Un fatto dell'intervento, per la linea del tempo del tecnico.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fatto {
    /// Ora locale.
    pub ora: String,
    /// Che cosa è successo, in inglese (si traduce quando si mostra).
    pub testo: String,
    /// Peso del fatto, per il colore.
    pub tono: Tono,
}

/// Colore di un fatto.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tono {
    /// Normale.
    Neutro,
    /// Passo fatto, conferma.
    Bene,
    /// Movimento.
    Attenzione,
    /// Registrazione, blocco.
    Rosso,
    /// Foto o file.
    Dato,
}

/// Fatti tenuti nella linea del tempo.
const MAX_FATTI: usize = 40;

struct Entry {
    line: Line,
    ora: String,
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
    passi: Vec<Passo>,
    fatti_alle: Vec<Option<String>>,
    movimento: Option<Parte>,
    esito_movimento: Option<(Parte, bool)>,
    segni: Option<(Area, Arc<Vec<Segno>>)>,
    fatti: Vec<Fatto>,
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
            Line::Passi(p) => {
                self.metti_passi(p.clone());
                return;
            }
            Line::PassoFatto(n, fatto) => {
                self.segna_passo(*n, *fatto);
                return;
            }
            Line::Movimento(p) => {
                self.movimento = Some(*p);
                self.esito_movimento = None;
            }
            Line::MovimentoAnnullato => {
                self.movimento = None;
            }
            Line::EsitoMovimento(ok) => {
                if let Some(p) = self.movimento.take() {
                    self.esito_movimento = Some((p, *ok));
                    self.fatto(
                        if *ok {
                            "Movement confirmed"
                        } else {
                            "Movement refused"
                        },
                        Tono::Attenzione,
                    );
                }
            }
            Line::Segni(area, segni) => {
                self.segni = (!segni.is_empty()).then(|| (*area, Arc::new(segni.clone())));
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
        match &line {
            Line::Control(true) => self.fatto("Customer enabled mouse and keyboard", Tono::Bene),
            Line::Control(false) => self.fatto("Customer blocked mouse and keyboard", Tono::Rosso),
            Line::FileIn(p) if is_image(p) => self.fatto("Photo received", Tono::Dato),
            Line::FileIn(_) => self.fatto("File received", Tono::Dato),
            Line::FileOut(_) => self.fatto("File sent", Tono::Dato),
            Line::Phone(PhoneLine::State(true)) => self.fatto("Phone connected", Tono::Dato),
            Line::Critical { .. } => self.fatto("Critical instruction", Tono::Attenzione),
            Line::Confirmed(_) => self.fatto("Instruction confirmed", Tono::Bene),
            _ => {}
        }
        if !matches!(
            line,
            Line::Me(_)
                | Line::FileOut(_)
                | Line::Note(_)
                | Line::Lang { .. }
                | Line::System(_)
                | Line::Riservato { mio: true, .. }
                | Line::Movimento(_)
                | Line::MovimentoAnnullato
                | Line::EsitoMovimento(_)
        ) {
            self.unread += 1;
        }
        self.entries.push(Entry {
            line,
            ora: ora_adesso(),
            confirmed: false,
            texture: None,
        });
    }

    /// Aggiunge un fatto alla linea del tempo.
    pub fn fatto(&mut self, testo: &str, tono: Tono) {
        if self.fatti.len() >= MAX_FATTI {
            self.fatti.remove(0);
        }
        self.fatti.push(Fatto {
            ora: ora_adesso(),
            testo: testo.to_owned(),
            tono,
        });
    }

    /// Fatti dell'intervento, dal primo.
    pub fn fatti(&self) -> &[Fatto] {
        &self.fatti
    }

    fn metti_passi(&mut self, passi: Vec<Passo>) {
        // Un passo già fatto tiene la sua ora anche se la lista cambia.
        let ore: Vec<Option<String>> = passi
            .iter()
            .map(|p| {
                let prima = self
                    .passi
                    .iter()
                    .position(|q| q.testo == p.testo)
                    .and_then(|i| self.fatti_alle.get(i).cloned().flatten());
                p.fatto.then(|| prima.unwrap_or_else(ora_adesso))
            })
            .collect();
        let nuovi = passi.iter().filter(|p| p.fatto).count();
        let prima = self.passi.iter().filter(|p| p.fatto).count();
        self.passi = passi;
        self.fatti_alle = ore;
        if nuovi > prima {
            self.fatto(&format!("Step {nuovi} done"), Tono::Bene);
        }
    }

    fn segna_passo(&mut self, n: u32, fatto: bool) {
        let i = n as usize;
        if let Some(p) = self.passi.get_mut(i)
            && p.fatto != fatto
        {
            p.fatto = fatto;
            if let Some(o) = self.fatti_alle.get_mut(i) {
                *o = fatto.then(ora_adesso);
            }
            if fatto {
                self.fatto(&format!("Step {} done", i + 1), Tono::Bene);
            }
        }
    }

    /// Passi da fare.
    pub fn passi(&self) -> &[Passo] {
        &self.passi
    }

    /// Movimento in attesa della conferma del cliente.
    pub fn movimento(&self) -> Option<Parte> {
        self.movimento
    }

    /// Risposta all'ultimo movimento, finché non si toglie l'avviso.
    pub fn esito_movimento(&self) -> Option<(Parte, bool)> {
        self.esito_movimento
    }

    /// Toglie l'avviso della risposta.
    pub fn togli_esito_movimento(&mut self) {
        self.esito_movimento = None;
    }

    /// Segni del tecnico sullo schermo di questo PC.
    pub fn segni(&self) -> Option<&(Area, Arc<Vec<Segno>>)> {
        self.segni.as_ref()
    }

    /// Il cliente nasconde i segni.
    pub fn togli_segni(&mut self) {
        self.segni = None;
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
