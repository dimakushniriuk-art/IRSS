//! IRSS - modulo `files`: trasferimento di file a blocchi con verifica SHA-256.
//!
//! - Il mittente annuncia nome, dimensione e SHA-256 del file intero.
//! - Il destinatario accetta (indicando da quale blocco riprendere) o rifiuta.
//! - I blocchi (256 KiB) arrivano in ordine; alla fine il destinatario ricalcola
//!   lo SHA-256 dal disco e solo se coincide rende visibile il file.
//! - Un trasferimento interrotto lascia un file parziale: la volta dopo, se lo
//!   stesso file (stesso SHA-256) viene offerto di nuovo, si riprende da lì.
//! - Ogni file concluso o fallito finisce nel registro dei file.
#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

mod worker;
pub use worker::{FileWorker, Notice, WorkerConfig};

/// Dimensione di un blocco.
pub const CHUNK: u64 = 256 * 1024;
/// Dimensione massima di un file (4 GiB).
pub const MAX_FILE: u64 = 4 * 1024 * 1024 * 1024;
/// Lunghezza massima del nome (caratteri).
pub const MAX_NAME: usize = 150;
/// Cartella dei file parziali, dentro la cartella di destinazione.
pub const PARTIAL_DIR: &str = ".irss-parziali";

/// Errori del modulo file.
#[derive(Debug, thiserror::Error)]
pub enum FileError {
    /// Nome del file non accettabile.
    #[error("nome del file non valido")]
    BadName,
    /// File troppo grande.
    #[error("file troppo grande (massimo 4 GiB)")]
    TooLarge,
    /// Messaggio fuori sequenza o non valido.
    #[error("trasferimento non valido: {0}")]
    Protocol(&'static str),
    /// Il contenuto ricevuto non corrisponde allo SHA-256 annunciato.
    #[error("il contenuto non corrisponde all'impronta SHA-256")]
    HashMismatch,
    /// Errore del disco.
    #[error("errore del disco: {0}")]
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
        /// SHA-256 del file intero.
        #[serde(with = "serde_bytes")]
        sha256: Vec<u8>,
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
        /// Dati.
        #[serde(with = "serde_bytes")]
        data: Vec<u8>,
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
            return Err(FileError::Protocol("messaggio troppo grande"));
        }
        ciborium::from_reader(b).map_err(|_| FileError::Protocol("formato"))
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
    /// SHA-256 in esadecimale.
    pub sha256: String,
    /// Direzione.
    pub direction: Direction,
    /// Esito: «completato» o il motivo del fallimento.
    pub outcome: String,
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
    let base = base.trim().trim_end_matches(['.', ' ']);
    if base.is_empty()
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

/// Un file in uscita.
#[derive(Debug)]
pub struct OutgoingFile {
    id: u32,
    name: String,
    size: u64,
    sha256: [u8; 32],
    file: File,
    next: Option<u64>,
}

impl OutgoingFile {
    /// Apre il file e ne calcola lo SHA-256.
    pub fn open(id: u32, path: &Path) -> Result<Self, FileError> {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or(FileError::BadName)
            .and_then(safe_name)?;
        let file = File::open(path)?;
        let size = file.metadata()?.len();
        if size > MAX_FILE {
            return Err(FileError::TooLarge);
        }
        Ok(OutgoingFile {
            id,
            name,
            size,
            sha256: sha256_file(path)?,
            file,
            next: None,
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

    /// Messaggio di proposta.
    pub fn offer(&self) -> FileMsg {
        FileMsg::Offer {
            id: self.id,
            name: self.name.clone(),
            size: self.size,
            sha256: self.sha256.to_vec(),
        }
    }

    /// Il destinatario ha accettato: si parte dal blocco indicato.
    pub fn start(&mut self, from_chunk: u64) -> Result<(), FileError> {
        if from_chunk > chunk_count(self.size) {
            return Err(FileError::Protocol("blocco di ripresa"));
        }
        self.next = Some(from_chunk);
        Ok(())
    }

    /// Vero se l'invio è partito e restano blocchi da inviare.
    pub fn sending(&self) -> bool {
        self.next.is_some_and(|n| n < chunk_count(self.size))
    }

    /// Prossimo blocco da inviare, se ce ne sono.
    pub fn next_chunk(&mut self) -> Result<Option<FileMsg>, FileError> {
        let Some(index) = self.next.filter(|n| *n < chunk_count(self.size)) else {
            return Ok(None);
        };
        let len = chunk_len(self.size, index);
        let mut data = vec![0u8; len as usize];
        self.file.seek(SeekFrom::Start(index * CHUNK))?;
        self.file.read_exact(&mut data)?;
        self.next = Some(index + 1);
        Ok(Some(FileMsg::Chunk {
            id: self.id,
            index,
            data,
        }))
    }

    /// Percentuale inviata.
    pub fn percent(&self) -> u64 {
        self.next.unwrap_or(0) * 100 / chunk_count(self.size)
    }

    /// Riga di registro.
    pub fn record(&self, outcome: &str) -> FileRecord {
        FileRecord {
            name: self.name.clone(),
            size: self.size,
            sha256: hex(&self.sha256),
            direction: Direction::Out,
            outcome: outcome.into(),
        }
    }
}

/// Un file in arrivo.
#[derive(Debug)]
struct Incoming {
    id: u32,
    name: String,
    size: u64,
    sha256: [u8; 32],
    partial: PathBuf,
    file: File,
    next: u64,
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

    /// Valuta una proposta. Restituisce `Accept` (con il blocco di ripresa) o
    /// un errore da comunicare con `Reject`.
    pub fn offer(
        &mut self,
        id: u32,
        name: &str,
        size: u64,
        sha256: &[u8],
    ) -> Result<FileMsg, FileError> {
        if self.current.is_some() {
            return Err(FileError::Protocol("un altro file è in arrivo"));
        }
        let name = safe_name(name)?;
        if size > MAX_FILE {
            return Err(FileError::TooLarge);
        }
        let sha256: [u8; 32] = sha256
            .try_into()
            .map_err(|_| FileError::Protocol("impronta"))?;
        let partial = self
            .dir
            .join(PARTIAL_DIR)
            .join(format!("{}.parziale", hex(&sha256)));
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(&partial)?;
        // Si tengono solo i blocchi interi già scritti.
        let have = (file.metadata()?.len() / CHUNK).min(chunk_count(size) - 1);
        file.set_len(have * CHUNK)?;
        self.current = Some(Incoming {
            id,
            name,
            size,
            sha256,
            partial,
            file,
            next: have,
        });
        Ok(FileMsg::Accept {
            id,
            from_chunk: have,
        })
    }

    /// Riceve un blocco. Al termine verifica l'impronta e restituisce il
    /// percorso finale e la riga di registro.
    pub fn chunk(
        &mut self,
        id: u32,
        index: u64,
        data: &[u8],
    ) -> Result<Option<(PathBuf, FileRecord)>, FileError> {
        let cur = self
            .current
            .as_mut()
            .filter(|c| c.id == id)
            .ok_or(FileError::Protocol("blocco senza proposta"))?;
        if index != cur.next {
            return Err(FileError::Protocol("blocco fuori ordine"));
        }
        if data.len() as u64 != chunk_len(cur.size, index) {
            return Err(FileError::Protocol("lunghezza del blocco"));
        }
        cur.file.seek(SeekFrom::Start(index * CHUNK))?;
        cur.file.write_all(data)?;
        cur.next += 1;
        if cur.next < chunk_count(cur.size) {
            return Ok(None);
        }
        // Ultimo blocco: verifica dal disco.
        cur.file.sync_all()?;
        let Some(cur) = self.current.take() else {
            return Err(FileError::Protocol("stato"));
        };
        drop(cur.file);
        if sha256_file(&cur.partial)? != cur.sha256 {
            let _ = std::fs::remove_file(&cur.partial);
            return Err(FileError::HashMismatch);
        }
        let dest = unique_path(&self.dir, &cur.name);
        std::fs::rename(&cur.partial, &dest)?;
        let saved = dest
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(&cur.name)
            .to_owned();
        Ok(Some((
            dest,
            FileRecord {
                name: saved,
                size: cur.size,
                sha256: hex(&cur.sha256),
                direction: Direction::In,
                outcome: "completato".into(),
            },
        )))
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
            sha256: hex(&c.sha256),
            direction: Direction::In,
            outcome: "interrotto (riprendibile)".into(),
        })
    }

    /// Scarta il file in corso dopo un errore. Il parziale resta solo se
    /// l'errore non riguarda il contenuto.
    pub fn fail(&mut self, err: &FileError) -> Option<FileRecord> {
        let c = self.current.take()?;
        if matches!(err, FileError::HashMismatch) {
            let _ = std::fs::remove_file(&c.partial);
        }
        Some(FileRecord {
            name: c.name,
            size: c.size,
            sha256: hex(&c.sha256),
            direction: Direction::In,
            outcome: format!("fallito: {err}"),
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests;
