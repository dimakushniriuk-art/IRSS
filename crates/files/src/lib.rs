//! TERS Industry - modulo `files`: trasferimento di file a blocchi con verifica SHA-256.
//!
//! Pensato per essere veloce con file di ogni dimensione, nei due sensi:
//! - Il mittente annuncia nome, dimensione e una **chiave di ripresa** (impronta
//!   di nome, dimensione, data di modifica, inizio e fine del file): si parte
//!   subito, senza leggere prima tutto il file.
//! - Il destinatario accetta (indicando da quale blocco riprendere) o rifiuta.
//! - I blocchi (1 MiB) arrivano in ordine, **compressi con LZ4 solo quando
//!   conviene** (testi, programmi PLC, registri, immagini disco); i file già
//!   compressi (zip, video, foto) passano così come sono, senza costo.
//! - Mittente e destinatario calcolano lo SHA-256 **mentre** i dati passano; alla
//!   fine il mittente invia il suo e il destinatario rende visibile il file solo
//!   se coincide con quello di ciò che ha scritto.
//! - Un trasferimento interrotto lascia un file parziale: la volta dopo, se lo
//!   stesso file viene offerto di nuovo, si riprende da lì.
//! - Ogni file concluso o fallito finisce nel registro dei file.
//! - Una cartella si invia file per file, con percorsi relativi sicuri: il
//!   destinatario ricrea le sottocartelle senza uscire dalla cartella di arrivo.
//! - Elenco e prelievo (`List` / `Pull`) restano dentro la cartella di arrivo.
#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

mod worker;
pub use worker::{FileWorker, Notice, QueueItem, WorkerConfig};

/// Dimensione di un blocco.
pub const CHUNK: u64 = 1024 * 1024;
/// Dimensione massima di un file (16 TiB: in pratica nessun limite).
pub const MAX_FILE: u64 = 1 << 44;
/// Lunghezza massima del nome (caratteri).
pub const MAX_NAME: usize = 150;
/// Lunghezza massima di un percorso relativo (caratteri).
pub const MAX_REL: usize = 400;
/// Massimo di file in un solo invio di cartella.
pub const MAX_TREE_FILES: usize = 10_000;
/// Cartella dei file parziali, dentro la cartella di destinazione.
pub const PARTIAL_DIR: &str = ".ters-industry-parziali";

/// Errori del modulo file.
#[derive(Debug, thiserror::Error)]
pub enum FileError {
    /// Nome del file non accettabile.
    #[error("invalid file name")]
    BadName,
    /// File troppo grande.
    #[error("file too large (maximum 16 TiB)")]
    TooLarge,
    /// Messaggio fuori sequenza o non valido.
    #[error("invalid transfer: {0}")]
    Protocol(&'static str),
    /// Il contenuto ricevuto non corrisponde allo SHA-256 annunciato.
    #[error("content does not match the SHA-256 digest")]
    HashMismatch,
    /// Spazio insufficiente per il file proposto.
    #[error("not enough free disk space")]
    NoSpace,
    /// Errore del disco.
    #[error("disk error: {0}")]
    Io(#[from] std::io::Error),
}

/// Messaggi del trasferimento.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FileMsg {
    /// Mittente → destinatario: proposta di un file.
    Offer {
        /// Numero del trasferimento (del mittente).
        id: u32,
        /// Nome proposto.
        name: String,
        /// Dimensione in byte.
        size: u64,
        /// Chiave di ripresa (32 byte): stesso file, stessa chiave.
        #[serde(with = "serde_bytes")]
        key: Vec<u8>,
    },
    /// Destinatario → mittente: accettato, inviare dal blocco indicato.
    Accept {
        /// Numero del trasferimento.
        id: u32,
        /// Primo blocco da inviare (maggiore di 0 se si riprende).
        from_chunk: u64,
    },
    /// Destinatario → mittente: rifiutato.
    Reject {
        /// Numero del trasferimento.
        id: u32,
        /// Motivo.
        reason: String,
    },
    /// Mittente → destinatario: un blocco.
    Chunk {
        /// Numero del trasferimento.
        id: u32,
        /// Indice del blocco.
        index: u64,
        /// Dati compressi con LZ4 (blocco senza intestazione).
        lz4: bool,
        /// Dati.
        #[serde(with = "serde_bytes")]
        data: Vec<u8>,
    },
    /// Mittente → destinatario: tutti i blocchi inviati; SHA-256 del file intero.
    End {
        /// Numero del trasferimento.
        id: u32,
        /// SHA-256 calcolato dal mittente su ciò che ha inviato.
        #[serde(with = "serde_bytes")]
        sha256: Vec<u8>,
    },
    /// Destinatario → mittente: file completo e verificato.
    Done {
        /// Numero del trasferimento.
        id: u32,
    },
    /// Destinatario → mittente: trasferimento fallito.
    Failed {
        /// Numero del trasferimento.
        id: u32,
        /// Motivo.
        reason: String,
    },
    /// Mittente → destinatario: trasferimento annullato.
    Cancel {
        /// Numero del trasferimento.
        id: u32,
    },
    /// Chiede l'elenco di una cartella nella destinazione dell'altro capo.
    List {
        /// Numero della richiesta.
        id: u32,
        /// Percorso relativo (vuoto: radice della cartella di arrivo).
        path: String,
    },
    /// Elenco richiesto.
    Listed {
        /// Numero della richiesta.
        id: u32,
        /// Percorso relativo elencato.
        path: String,
        /// Voci.
        entries: Vec<DirEntry>,
    },
    /// Elenco rifiutato.
    ListFailed {
        /// Numero della richiesta.
        id: u32,
        /// Motivo.
        reason: String,
    },
    /// Chiede all'altro capo di inviare un file o una cartella dalla sua destinazione.
    Pull {
        /// Percorso relativo nella cartella di arrivo dell'altro capo.
        path: String,
    },
}

/// Voce di un elenco cartella.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirEntry {
    /// Nome (un solo componente).
    pub name: String,
    /// Vero se è una cartella.
    pub dir: bool,
    /// Dimensione (0 per le cartelle).
    pub size: u64,
}

impl FileMsg {
    /// Codifica.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        // La scrittura in un Vec non fallisce per questi tipi.
        let _ = ciborium::into_writer(self, &mut out);
        out
    }

    /// Decodifica.
    pub fn from_bytes(b: &[u8]) -> Result<Self, FileError> {
        if b.len() as u64 > CHUNK + 4096 {
            return Err(FileError::Protocol("message too large"));
        }
        ciborium::from_reader(b).map_err(|_| FileError::Protocol("format"))
    }
}

/// Direzione di un file nel registro.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// Ricevuto.
    In,
    /// Inviato.
    Out,
}

/// Una riga del registro dei file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileRecord {
    /// Nome (quello salvato, per i file ricevuti).
    pub name: String,
    /// Dimensione.
    pub size: u64,
    /// SHA-256 in esadecimale («-» se il trasferimento non è arrivato in fondo).
    pub sha256: String,
    /// Direzione.
    pub direction: Direction,
    /// Esito: «completato» o il motivo del fallimento.
    pub outcome: String,
    /// Durata del trasferimento in millisecondi (0 se non nota).
    pub millis: u64,
}

impl FileRecord {
    /// Riga di testo per il registro.
    pub fn line(&self, at_unix: u64) -> String {
        let dir = match self.direction {
            Direction::In => "ricevuto",
            Direction::Out => "inviato",
        };
        format!(
            "{at_unix}\t{dir}\t{}\t{}\t{}\t{}",
            self.name.replace(['\t', '\n'], " "),
            self.size,
            self.sha256,
            self.outcome
        )
    }

    /// Aggiunge la riga al registro su disco.
    pub fn append_to(&self, log: &Path, at_unix: u64) -> std::io::Result<()> {
        let mut f = OpenOptions::new().create(true).append(true).open(log)?;
        writeln!(f, "{}", self.line(at_unix))?;
        f.sync_data()
    }
}

/// Esadecimale minuscolo.
pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Numero di blocchi di un file (almeno 1, anche per file vuoti).
pub fn chunk_count(size: u64) -> u64 {
    size.div_ceil(CHUNK).max(1)
}

fn chunk_len(size: u64, index: u64) -> u64 {
    size.saturating_sub(index * CHUNK).min(CHUNK)
}

/// Rende sicuro un nome ricevuto: niente cartelle, niente caratteri vietati
/// su Windows, niente nomi riservati (CON, NUL, COM1...).
pub fn safe_name(name: &str) -> Result<String, FileError> {
    let base = name.rsplit(['/', '\\']).next().unwrap_or("");
    safe_component(base)
}

fn safe_component(base: &str) -> Result<String, FileError> {
    let base = base.trim().trim_end_matches(['.', ' ']);
    if base.is_empty()
        || base == "."
        || base == ".."
        || base.chars().count() > MAX_NAME
        || base
            .chars()
            .any(|c| c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*'))
    {
        return Err(FileError::BadName);
    }
    let stem = base.split('.').next().unwrap_or("").to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.len() == 4
            && stem.as_bytes()[3].is_ascii_digit());
    Ok(if reserved {
        format!("_{base}")
    } else {
        base.to_owned()
    })
}

/// Percorso relativo sicuro: niente radice, niente `..`, ogni pezzo come [`safe_name`].
/// Stringa vuota = radice della cartella di arrivo.
pub fn safe_rel_path(name: &str) -> Result<String, FileError> {
    let name = name.trim();
    if name.is_empty() {
        return Ok(String::new());
    }
    if name.starts_with(['/', '\\']) || name.chars().nth(1) == Some(':') {
        return Err(FileError::BadName);
    }
    let mut parts = Vec::new();
    for raw in name.split(['/', '\\']) {
        if raw.is_empty() {
            continue;
        }
        parts.push(safe_component(raw)?);
    }
    if parts.is_empty() {
        return Err(FileError::BadName);
    }
    let joined = parts.join("/");
    if joined.chars().count() > MAX_REL {
        return Err(FileError::BadName);
    }
    Ok(joined)
}

/// File da inviare: percorso locale e nome relativo annunciato.
pub fn collect_send(path: &Path) -> Result<Vec<(PathBuf, String)>, FileError> {
    let meta = std::fs::symlink_metadata(path)?;
    if meta.file_type().is_symlink() {
        return Err(FileError::BadName);
    }
    if meta.is_file() {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or(FileError::BadName)
            .and_then(safe_name)?;
        return Ok(vec![(path.to_path_buf(), name)]);
    }
    if !meta.is_dir() {
        return Err(FileError::BadName);
    }
    let root_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or(FileError::BadName)
        .and_then(safe_name)?;
    let mut out = Vec::new();
    walk_dir(path, &root_name, &mut out)?;
    if out.is_empty() {
        return Err(FileError::Protocol("empty folder"));
    }
    Ok(out)
}

fn walk_dir(dir: &Path, prefix: &str, out: &mut Vec<(PathBuf, String)>) -> Result<(), FileError> {
    let mut entries: Vec<_> = std::fs::read_dir(dir)?.collect::<Result<_, _>>()?;
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let p = e.path();
        let meta = std::fs::symlink_metadata(&p)?;
        if meta.file_type().is_symlink() {
            continue;
        }
        let Some(name) = e.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        let Ok(safe) = safe_component(&name) else {
            continue;
        };
        let rel = format!("{prefix}/{safe}");
        if meta.is_dir() {
            walk_dir(&p, &rel, out)?;
        } else if meta.is_file() {
            if out.len() >= MAX_TREE_FILES {
                return Err(FileError::Protocol("too many files in the folder"));
            }
            if rel.chars().count() > MAX_REL {
                return Err(FileError::BadName);
            }
            out.push((p, rel));
        }
    }
    Ok(())
}

/// Elenco di una cartella, solo nomi sicuri.
pub fn list_dir(dir: &Path) -> Result<Vec<DirEntry>, FileError> {
    let mut entries = Vec::new();
    if !dir.is_dir() {
        return Err(FileError::Protocol("folder missing"));
    }
    for e in std::fs::read_dir(dir)? {
        let e = e?;
        let meta = std::fs::symlink_metadata(e.path())?;
        if meta.file_type().is_symlink() {
            continue;
        }
        let Some(name) = e.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        let Ok(safe) = safe_component(&name) else {
            continue;
        };
        if safe.starts_with('.') {
            continue;
        }
        entries.push(DirEntry {
            name: safe,
            dir: meta.is_dir(),
            size: if meta.is_file() { meta.len() } else { 0 },
        });
        if entries.len() >= 500 {
            break;
        }
    }
    entries.sort_by(|a, b| b.dir.cmp(&a.dir).then(a.name.cmp(&b.name)));
    Ok(entries)
}

/// Registri di TERS Industry dentro la cartella di arrivo: contengono nomi e fatti di
/// altre assistenze, quindi non si elencano, non si inviano e non si ricevono.
const PRIVATE: [&str; 3] = ["registri-sessione", "registro-file.log", PARTIAL_DIR];

/// Percorso chiesto o proposto dall'altro capo: come [`safe_rel_path`], senza i
/// registri e i parziali.
pub fn shared_rel_path(name: &str) -> Result<String, FileError> {
    let rel = safe_rel_path(name)?;
    let first = rel.split('/').next().unwrap_or("");
    if PRIVATE.iter().any(|p| first.eq_ignore_ascii_case(p)) {
        return Err(FileError::BadName);
    }
    Ok(rel)
}

/// Percorso vero di una voce esistente di `root` chiesta dall'altro capo. Si
/// guarda il percorso risolto: un collegamento o un nome breve di Windows
/// (`REGIST~1`) porterebbe fuori dalla cartella o dentro i registri.
pub fn shared_path(root: &Path, rel: &str) -> Result<PathBuf, FileError> {
    let real = std::fs::canonicalize(under_root(root, &shared_rel_path(rel)?)?)?;
    let base = std::fs::canonicalize(root)?;
    let inside = real.strip_prefix(&base).map_err(|_| FileError::BadName)?;
    shared_rel_path(&inside.to_string_lossy())?;
    Ok(real)
}

/// Unisce un percorso relativo sicuro sotto `root`, senza uscire.
pub fn under_root(root: &Path, rel: &str) -> Result<PathBuf, FileError> {
    let rel = safe_rel_path(rel)?;
    let mut p = root.to_path_buf();
    if !rel.is_empty() {
        for c in rel.split('/') {
            p.push(c);
        }
    }
    Ok(p)
}

/// Vero per i tipi di file che si possono eseguire: il cliente viene avvisato.
pub fn is_executable(name: &str) -> bool {
    let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    matches!(
        ext.as_str(),
        "exe"
            | "msi"
            | "bat"
            | "cmd"
            | "com"
            | "ps1"
            | "vbs"
            | "js"
            | "jse"
            | "wsf"
            | "scr"
            | "lnk"
            | "dll"
            | "reg"
            | "hta"
            | "cpl"
            | "msc"
            | "jar"
    )
}

/// Percorso di arrivo sotto `dir`, creando le sottocartelle. Non esce dalla radice.
fn place_file(dir: &Path, rel: &str) -> Result<PathBuf, FileError> {
    let rel = safe_rel_path(rel)?;
    let mut parent = dir.to_path_buf();
    let mut parts = rel.split('/');
    let file = parts.next_back().ok_or(FileError::BadName)?;
    for c in parts {
        parent.push(c);
    }
    std::fs::create_dir_all(&parent)?;
    let dest = unique_path(&parent, file);
    if !dest.starts_with(dir) {
        return Err(FileError::BadName);
    }
    Ok(dest)
}

/// Primo nome libero nella cartella: «nome.ext», «nome (1).ext», ...
fn unique_path(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    };
    (1u32..)
        .map(|n| dir.join(format!("{stem} ({n}){ext}")))
        .find(|p| !p.exists())
        .unwrap_or(first)
}

/// SHA-256 di un file letto dal disco.
pub fn sha256_file(path: &Path) -> std::io::Result<[u8; 32]> {
    let mut f = File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().into())
}

/// Estensioni di file già compressi: inutile provare LZ4.
fn already_compressed(name: &str) -> bool {
    let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    matches!(
        ext.as_str(),
        "zip"
            | "7z"
            | "rar"
            | "gz"
            | "tgz"
            | "xz"
            | "bz2"
            | "zst"
            | "lz4"
            | "cab"
            | "jpg"
            | "jpeg"
            | "png"
            | "gif"
            | "webp"
            | "heic"
            | "mp4"
            | "mkv"
            | "mov"
            | "avi"
            | "mp3"
            | "aac"
            | "ogg"
            | "docx"
            | "xlsx"
            | "pptx"
            | "jar"
            | "apk"
            | "msi"
    )
}

/// Chiave di ripresa: impronta di nome, dimensione, data di modifica, primo e
/// ultimo blocco. Si calcola leggendo al massimo 2 MiB, anche per file enormi.
fn resume_key(file: &mut File, name: &str, size: u64, mtime: u64) -> std::io::Result<[u8; 32]> {
    let mut h = Sha256::new();
    h.update(b"TERS-INDUSTRY/v2/file-resume-key\0");
    h.update(name.as_bytes());
    h.update([0]);
    h.update(size.to_be_bytes());
    h.update(mtime.to_be_bytes());
    let mut buf = vec![0u8; chunk_len(size, 0) as usize];
    file.seek(SeekFrom::Start(0))?;
    file.read_exact(&mut buf)?;
    h.update(&buf);
    let last = chunk_count(size) - 1;
    if last > 0 {
        let mut buf = vec![0u8; chunk_len(size, last) as usize];
        file.seek(SeekFrom::Start(last * CHUNK))?;
        file.read_exact(&mut buf)?;
        h.update(&buf);
    }
    Ok(h.finalize().into())
}

/// Aggiunge all'impronta i primi `chunks` blocchi del file (per la ripresa).
fn hash_prefix(file: &mut File, size: u64, chunks: u64, h: &mut Sha256) -> std::io::Result<()> {
    let mut left = (chunks * CHUNK).min(size);
    file.seek(SeekFrom::Start(0))?;
    let mut buf = vec![0u8; CHUNK as usize];
    while left > 0 {
        let n = left.min(CHUNK) as usize;
        file.read_exact(&mut buf[..n])?;
        h.update(&buf[..n]);
        left -= n as u64;
    }
    Ok(())
}

fn mtime_of(meta: &std::fs::Metadata) -> u64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos() as u64)
}

#[derive(Debug)]
enum OutState {
    /// In attesa di «Accept».
    Offered,
    /// Invio del blocco indicato.
    Sending(u64),
    /// Tutti i blocchi e l'impronta inviati: si attende «Done».
    Ended,
}

/// Un file in uscita.
#[derive(Debug)]
pub struct OutgoingFile {
    id: u32,
    name: String,
    size: u64,
    key: [u8; 32],
    hasher: Sha256,
    sha256: Option<[u8; 32]>,
    file: File,
    /// Data di modifica all'apertura (nanosecondi).
    mtime: u64,
    state: OutState,
    /// Si prova LZ4 su ogni blocco (costa poco: oltre 2 GB/s anche sui dati
    /// che non si comprimono), tranne per i file già compressi.
    compress: bool,
    buf: Vec<u8>,
    sent_bytes: u64,
}

impl OutgoingFile {
    /// Apre il file e ne calcola la chiave di ripresa (senza leggerlo tutto).
    pub fn open(id: u32, path: &Path) -> Result<Self, FileError> {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or(FileError::BadName)
            .and_then(safe_name)?;
        Self::open_as(id, path, &name)
    }

    /// Come [`Self::open`], con il nome relativo annunciato (cartelle).
    pub fn open_as(id: u32, path: &Path, remote_name: &str) -> Result<Self, FileError> {
        let name = safe_rel_path(remote_name)?;
        if name.is_empty() || name.ends_with('/') {
            return Err(FileError::BadName);
        }
        let mut file = File::open(path)?;
        let meta = file.metadata()?;
        if !meta.is_file() {
            return Err(FileError::BadName);
        }
        let size = meta.len();
        if size > MAX_FILE {
            return Err(FileError::TooLarge);
        }
        let mtime = mtime_of(&meta);
        let key = resume_key(&mut file, &name, size, mtime)?;
        Ok(OutgoingFile {
            id,
            compress: !already_compressed(&name),
            name,
            size,
            key,
            hasher: Sha256::new(),
            sha256: None,
            file,
            mtime,
            state: OutState::Offered,
            buf: vec![0u8; CHUNK as usize],
            sent_bytes: 0,
        })
    }

    /// Numero del trasferimento.
    pub fn id(&self) -> u32 {
        self.id
    }

    /// Nome annunciato.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Dimensione.
    pub fn size(&self) -> u64 {
        self.size
    }

    /// Byte messi sul canale finora (dopo la compressione).
    pub fn sent_bytes(&self) -> u64 {
        self.sent_bytes
    }

    /// Messaggio di proposta.
    pub fn offer(&self) -> FileMsg {
        FileMsg::Offer {
            id: self.id,
            name: self.name.clone(),
            size: self.size,
            key: self.key.to_vec(),
        }
    }

    /// Il destinatario ha accettato: si parte dal blocco indicato. I blocchi
    /// già presenti dall'altra parte entrano comunque nell'impronta.
    pub fn start(&mut self, from_chunk: u64) -> Result<(), FileError> {
        if !matches!(self.state, OutState::Offered) || from_chunk >= chunk_count(self.size) {
            return Err(FileError::Protocol("resume block"));
        }
        hash_prefix(&mut self.file, self.size, from_chunk, &mut self.hasher)?;
        self.file.seek(SeekFrom::Start(from_chunk * CHUNK))?;
        self.state = OutState::Sending(from_chunk);
        Ok(())
    }

    /// Vero se l'invio è partito e resta qualcosa da inviare.
    pub fn sending(&self) -> bool {
        matches!(self.state, OutState::Sending(_))
    }

    /// Prossimo messaggio da inviare: un blocco, oppure alla fine l'impronta.
    pub fn next_chunk(&mut self) -> Result<Option<FileMsg>, FileError> {
        let OutState::Sending(index) = self.state else {
            return Ok(None);
        };
        if index >= chunk_count(self.size) {
            // Salvato da un programma durante l'invio: metà vecchio e metà
            // nuovo, con un'impronta giusta.
            let meta = self.file.metadata()?;
            if meta.len() != self.size || mtime_of(&meta) != self.mtime {
                return Err(FileError::Protocol("the file changed while being sent"));
            }
            let sha: [u8; 32] = std::mem::take(&mut self.hasher).finalize().into();
            self.sha256 = Some(sha);
            self.state = OutState::Ended;
            return Ok(Some(FileMsg::End {
                id: self.id,
                sha256: sha.to_vec(),
            }));
        }
        let len = chunk_len(self.size, index) as usize;
        let raw = &mut self.buf[..len];
        // Lettura in sequenza: il sistema legge in anticipo da solo.
        self.file.read_exact(raw)?;
        self.hasher.update(&*raw);
        let mut lz4 = false;
        let data = match self.compress.then(|| lz4_flex::block::compress(raw)) {
            // Solo se si risparmia almeno il 10%.
            Some(c) if c.len() < len - len / 10 => {
                lz4 = true;
                c
            }
            _ => raw.to_vec(),
        };
        self.sent_bytes += data.len() as u64;
        self.state = OutState::Sending(index + 1);
        Ok(Some(FileMsg::Chunk {
            id: self.id,
            index,
            lz4,
            data,
        }))
    }

    /// Percentuale inviata.
    pub fn percent(&self) -> u64 {
        match self.state {
            OutState::Offered => 0,
            OutState::Sending(n) => n * 100 / chunk_count(self.size),
            OutState::Ended => 100,
        }
    }

    /// Riga di registro.
    pub fn record(&self, outcome: &str) -> FileRecord {
        FileRecord {
            name: self.name.clone(),
            size: self.size,
            sha256: self.sha256.map_or_else(|| "-".into(), |h| hex(&h)),
            direction: Direction::Out,
            outcome: outcome.into(),
            millis: 0,
        }
    }
}

/// Un file in arrivo.
#[derive(Debug)]
struct Incoming {
    id: u32,
    name: String,
    size: u64,
    partial: PathBuf,
    file: File,
    hasher: Sha256,
    next: u64,
    buf: Vec<u8>,
}

/// Destinatario: riceve un file alla volta nella cartella indicata.
#[derive(Debug)]
pub struct Receiver {
    dir: PathBuf,
    current: Option<Incoming>,
}

impl Receiver {
    /// Nuovo destinatario. La cartella viene creata se manca.
    pub fn new(dir: &Path) -> Result<Self, FileError> {
        std::fs::create_dir_all(dir.join(PARTIAL_DIR))?;
        Ok(Receiver {
            dir: dir.to_path_buf(),
            current: None,
        })
    }

    /// Nome e dimensione del file in arrivo.
    pub fn current(&self) -> Option<(&str, u64)> {
        self.current.as_ref().map(|c| (c.name.as_str(), c.size))
    }

    /// Vero se il messaggio riguarda il file in arrivo adesso.
    pub fn is_current(&self, id: u32) -> bool {
        self.current.as_ref().is_some_and(|c| c.id == id)
    }

    /// Valuta una proposta. Restituisce `Accept` (con il blocco di ripresa) o
    /// un errore da comunicare con `Reject`.
    pub fn offer(
        &mut self,
        id: u32,
        name: &str,
        size: u64,
        key: &[u8],
    ) -> Result<FileMsg, FileError> {
        if self.current.is_some() {
            return Err(FileError::Protocol("another file is arriving"));
        }
        let name = safe_rel_path(name)?;
        if name.is_empty() {
            return Err(FileError::BadName);
        }
        if size > MAX_FILE {
            return Err(FileError::TooLarge);
        }
        let key: [u8; 32] = key.try_into().map_err(|_| FileError::Protocol("key"))?;
        let partial = self
            .dir
            .join(PARTIAL_DIR)
            .join(format!("{}.parziale", hex(&key)));
        let mut file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(&partial)?;
        // Si tengono solo i blocchi interi già scritti, e rientrano nell'impronta.
        let have = (file.metadata()?.len() / CHUNK).min(chunk_count(size) - 1);
        // Si lascia libero un ventesimo: un disco pieno ferma la macchina.
        if let Ok(free) = fs4::available_space(&self.dir)
            && size - (have * CHUNK).min(size) > free - free / 20
        {
            return Err(FileError::NoSpace);
        }
        file.set_len(have * CHUNK)?;
        let mut hasher = Sha256::new();
        hash_prefix(&mut file, size, have, &mut hasher)?;
        file.seek(SeekFrom::Start(have * CHUNK))?;
        self.current = Some(Incoming {
            id,
            name,
            size,
            partial,
            file,
            hasher,
            next: have,
            buf: vec![0u8; CHUNK as usize],
        });
        Ok(FileMsg::Accept {
            id,
            from_chunk: have,
        })
    }

    /// Riceve un blocco (in ordine) e lo scrive.
    pub fn chunk(&mut self, id: u32, index: u64, lz4: bool, data: &[u8]) -> Result<(), FileError> {
        let cur = self
            .current
            .as_mut()
            .filter(|c| c.id == id)
            .ok_or(FileError::Protocol("block without offer"))?;
        if index != cur.next || index >= chunk_count(cur.size) {
            return Err(FileError::Protocol("block out of order"));
        }
        let len = chunk_len(cur.size, index) as usize;
        let plain: &[u8] = if lz4 {
            // Decompressione limitata alla lunghezza attesa del blocco.
            let out = &mut cur.buf[..len];
            match lz4_flex::block::decompress_into(data, out) {
                Ok(n) if n == len => out,
                _ => return Err(FileError::Protocol("invalid compressed block")),
            }
        } else {
            data
        };
        if plain.len() != len {
            return Err(FileError::Protocol("block length"));
        }
        cur.file.write_all(plain)?;
        cur.hasher.update(plain);
        cur.next += 1;
        Ok(())
    }

    /// Fine dell'invio: confronta l'impronta di ciò che è stato scritto con
    /// quella del mittente e solo se coincide rende visibile il file.
    pub fn end(&mut self, id: u32, sha256: &[u8]) -> Result<(PathBuf, FileRecord), FileError> {
        let cur = self
            .current
            .as_mut()
            .filter(|c| c.id == id)
            .ok_or(FileError::Protocol("end without offer"))?;
        if cur.next != chunk_count(cur.size) {
            return Err(FileError::Protocol("end before the last block"));
        }
        cur.file.sync_all()?;
        let Some(cur) = self.current.take() else {
            return Err(FileError::Protocol("state"));
        };
        drop(cur.file);
        let got: [u8; 32] = cur.hasher.finalize().into();
        if got.as_slice() != sha256 {
            let _ = std::fs::remove_file(&cur.partial);
            return Err(FileError::HashMismatch);
        }
        let dest = place_file(&self.dir, &cur.name)?;
        std::fs::rename(&cur.partial, &dest)?;
        let saved = dest
            .strip_prefix(&self.dir)
            .ok()
            .and_then(|p| p.to_str())
            .unwrap_or(&cur.name)
            .replace('\\', "/");
        Ok((
            dest,
            FileRecord {
                name: saved,
                size: cur.size,
                sha256: hex(&got),
                direction: Direction::In,
                outcome: "completato".into(),
                millis: 0,
            },
        ))
    }

    /// Percentuale ricevuta del file in corso.
    pub fn percent(&self) -> u64 {
        self.current
            .as_ref()
            .map_or(0, |c| c.next * 100 / chunk_count(c.size))
    }

    /// Interrompe il file in corso. Il parziale resta per una ripresa futura.
    pub fn abort(&mut self) -> Option<FileRecord> {
        self.current.take().map(|c| FileRecord {
            name: c.name,
            size: c.size,
            sha256: "-".into(),
            direction: Direction::In,
            outcome: "interrotto (riprendibile)".into(),
            millis: 0,
        })
    }

    /// Scarta il file in corso dopo un errore. Il parziale resta solo se
    /// l'errore non riguarda il contenuto.
    pub fn fail(&mut self, err: &FileError) -> Option<FileRecord> {
        let c = self.current.take()?;
        if matches!(err, FileError::HashMismatch | FileError::Protocol(_)) {
            let _ = std::fs::remove_file(&c.partial);
        }
        Some(FileRecord {
            name: c.name,
            size: c.size,
            sha256: "-".into(),
            direction: Direction::In,
            outcome: format!("fallito: {err}"),
            millis: 0,
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests;
