//! TERS Industry - aggiornamenti firmati.
//!
//! - Ogni aggiornamento ha un **manifesto** firmato con la chiave offline degli
//!   aggiornamenti (diversa dalla chiave della CA): prodotto, componente,
//!   canale, versione, scadenza e SHA-256 di ogni file.
//! - Si installa solo una versione **più alta** di quella installata e di
//!   qualunque versione già vista (niente downgrade, niente ripetizioni).
//! - Un manifesto scaduto è rifiutato: chi controlla la rete non può tenere
//!   fermi gli aggiornamenti mostrando per sempre un manifesto vecchio.
//! - I file vengono verificati, copiati in `versioni/<versione>/` e solo alla
//!   fine si cambia la versione attiva (`attiva.txt`, sostituzione atomica).
//!   La versione precedente resta su disco: nulla si perde se qualcosa fallisce.
//! - Se un programma è aperto (`in-esecuzione` con un processo ancora vivo),
//!   l'aggiornamento si rifiuta: non si mescolano due versioni.
#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use ters_industry_core_crypto::{Domain, PublicKey, Signer, sha256};

pub mod fetch;

/// Massimo numero di file in un aggiornamento.
pub const MAX_FILES: usize = 64;
/// Dimensione massima di un file (512 MiB: comprende i modelli di traduzione).
pub const MAX_FILE: u64 = 512 << 20;
/// Validità massima di un manifesto (giorni).
pub const MAX_DAYS: u64 = 90;
/// Tolleranza sull'orologio (secondi).
pub const SKEW: u64 = 300;

/// Errori.
#[derive(Debug, thiserror::Error)]
pub enum UpdateError {
    /// Firma non valida o di un'altra chiave.
    #[error("manifest signature not valid")]
    BadSignature,
    /// Manifesto illeggibile o fuori dai limiti.
    #[error("invalid manifest: {0}")]
    Invalid(String),
    /// Prodotto, componente o canale diversi.
    #[error("update for a different {0}")]
    Mismatch(&'static str),
    /// Versione non più alta di quella installata o già vista.
    #[error("version {new} is not newer than {current}: update refused")]
    Downgrade {
        /// Versione proposta.
        new: Version,
        /// Versione installata (o più alta già vista).
        current: Version,
    },
    /// Manifesto scaduto o emesso nel futuro.
    #[error("manifest expired or with an invalid date")]
    Expired,
    /// File mancante o diverso dal manifesto.
    #[error("file {0} missing or altered")]
    BadFile(String),
    /// Errore su disco.
    #[error("disk error: {0}")]
    Io(String),
}

fn io(e: std::io::Error) -> UpdateError {
    UpdateError::Io(e.to_string())
}

/// Versione `maggiore.minore.correzione`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Version(pub u32, pub u32, pub u32);

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

impl std::str::FromStr for Version {
    type Err = UpdateError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let p: Vec<u32> = s
            .trim()
            .split('.')
            .map(|x| x.parse::<u32>())
            .collect::<Result<_, _>>()
            .map_err(|_| UpdateError::Invalid(format!("versione {s}")))?;
        match p.as_slice() {
            [a, b, c] => Ok(Version(*a, *b, *c)),
            _ => Err(UpdateError::Invalid(format!("versione {s}"))),
        }
    }
}

/// Un file dell'aggiornamento.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileEntry {
    /// Nome (senza cartelle).
    pub name: String,
    /// Dimensione in byte.
    pub size: u64,
    /// SHA-256.
    #[serde(with = "serde_bytes")]
    pub sha256: Vec<u8>,
}

/// Contenuto del manifesto.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    /// Formato.
    pub v: u8,
    /// Sempre `TERS Industry`.
    pub product: String,
    /// `tecnico`, `cliente` o `centralino`.
    pub component: String,
    /// `dev` o `prod`.
    pub channel: String,
    /// Versione.
    pub version: Version,
    /// Emesso (secondi Unix).
    pub issued: u64,
    /// Scade (secondi Unix).
    pub expires: u64,
    /// File.
    pub files: Vec<FileEntry>,
    /// Note per chi installa.
    pub notes: String,
}

#[derive(Serialize, Deserialize)]
struct Envelope(
    #[serde(with = "serde_bytes")] Vec<u8>,
    #[serde(with = "serde_bytes")] Vec<u8>,
);

fn safe_name(n: &str) -> bool {
    !n.is_empty()
        && n.len() <= 128
        && n != "."
        && n != ".."
        && n.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

impl Manifest {
    /// Prepara il manifesto per i file di una cartella (tutti i file, non le
    /// sottocartelle).
    pub fn for_dir(
        dir: &Path,
        component: &str,
        channel: &str,
        version: Version,
        issued: u64,
        days: u64,
        notes: &str,
    ) -> Result<Self, UpdateError> {
        if days == 0 || days > MAX_DAYS {
            return Err(UpdateError::Invalid(format!("durata 1-{MAX_DAYS} giorni")));
        }
        let mut files = Vec::new();
        let mut entries: Vec<_> = std::fs::read_dir(dir)
            .map_err(io)?
            .collect::<Result<_, _>>()
            .map_err(io)?;
        entries.sort_by_key(std::fs::DirEntry::file_name);
        for e in entries {
            if !e.file_type().map_err(io)?.is_file() {
                continue;
            }
            let name = e.file_name().to_string_lossy().into_owned();
            if !safe_name(&name) {
                return Err(UpdateError::Invalid(format!(
                    "nome di file non ammesso: {name}"
                )));
            }
            let data = std::fs::read(e.path()).map_err(io)?;
            files.push(FileEntry {
                name,
                size: data.len() as u64,
                sha256: sha256(&data).to_vec(),
            });
        }
        let m = Manifest {
            v: 1,
            product: "TERS Industry".into(),
            component: component.into(),
            channel: channel.into(),
            version,
            issued,
            expires: issued + days * 86_400,
            files,
            notes: notes.into(),
        };
        m.check_limits()?;
        Ok(m)
    }

    fn check_limits(&self) -> Result<(), UpdateError> {
        let bad = |m: &str| Err(UpdateError::Invalid(m.into()));
        if self.v != 1 {
            return bad("formato sconosciuto");
        }
        if self.files.is_empty() || self.files.len() > MAX_FILES {
            return bad("numero di file");
        }
        if self.expires <= self.issued || self.expires - self.issued > MAX_DAYS * 86_400 {
            return bad("durata");
        }
        if !matches!(
            self.component.as_str(),
            "tecnico" | "cliente" | "centralino"
        ) {
            return bad("componente");
        }
        if !matches!(self.channel.as_str(), "dev" | "prod") {
            return bad("canale");
        }
        if self.notes.len() > 4000 {
            return bad("note troppo lunghe");
        }
        let mut names = std::collections::HashSet::new();
        for f in &self.files {
            if !safe_name(&f.name) || !names.insert(f.name.to_ascii_lowercase()) {
                return bad("nome di file");
            }
            if f.size > MAX_FILE || f.sha256.len() != 32 {
                return bad("dimensione o impronta di un file");
            }
        }
        Ok(())
    }

    /// Firma con la chiave degli aggiornamenti.
    pub fn sign(&self, key: &dyn Signer) -> Result<Vec<u8>, UpdateError> {
        self.check_limits()?;
        let mut body = Vec::new();
        ciborium::into_writer(self, &mut body).map_err(|e| UpdateError::Invalid(e.to_string()))?;
        let sig = key
            .sign(Domain::UpdateManifest, &body)
            .map_err(|e| UpdateError::Invalid(e.to_string()))?;
        let mut out = Vec::new();
        ciborium::into_writer(&Envelope(body, sig), &mut out)
            .map_err(|e| UpdateError::Invalid(e.to_string()))?;
        Ok(out)
    }

    /// Verifica la firma e solo dopo legge il contenuto.
    pub fn open(bytes: &[u8], key: &PublicKey) -> Result<Self, UpdateError> {
        if bytes.len() > 64 * 1024 {
            return Err(UpdateError::Invalid("troppo grande".into()));
        }
        let Envelope(body, sig): Envelope =
            ciborium::from_reader(bytes).map_err(|e| UpdateError::Invalid(e.to_string()))?;
        key.verify(Domain::UpdateManifest, &body, &sig)
            .map_err(|_| UpdateError::BadSignature)?;
        let m: Manifest = ciborium::from_reader(body.as_slice())
            .map_err(|e| UpdateError::Invalid(e.to_string()))?;
        m.check_limits()?;
        Ok(m)
    }
}

/// Cosa deve accettare questa installazione.
#[derive(Debug, Clone)]
pub struct Policy {
    /// Chiave pubblica degli aggiornamenti (fissata nel programma in produzione).
    pub key: PublicKey,
    /// Componente installato.
    pub component: String,
    /// Canale (`dev` o `prod`).
    pub channel: String,
}

/// Cartella di installazione:
/// `versioni/<versione>/...`, `attiva.txt`, `massima-vista.txt`.
#[derive(Debug, Clone)]
pub struct Install {
    root: PathBuf,
}

impl Install {
    /// Apre (o prepara) la cartella.
    pub fn new(root: &Path) -> Self {
        Install { root: root.into() }
    }

    /// Versione attiva, se c'è.
    pub fn active(&self) -> Option<Version> {
        std::fs::read_to_string(self.root.join("attiva.txt"))
            .ok()?
            .parse()
            .ok()
    }

    /// Versione più alta mai installata (protezione dal downgrade).
    pub fn highest_seen(&self) -> Option<Version> {
        let a = self.active();
        let h = std::fs::read_to_string(self.root.join("massima-vista.txt"))
            .ok()
            .and_then(|s| s.parse().ok());
        a.max(h)
    }

    /// Cartella di una versione.
    pub fn version_dir(&self, v: Version) -> PathBuf {
        self.root.join("versioni").join(v.to_string())
    }

    /// Verifica il manifesto e i file in `src`, li copia in
    /// `versioni/<versione>/`, li riverifica e rende attiva la nuova versione.
    pub fn apply(
        &self,
        manifest_bytes: &[u8],
        src: &Path,
        policy: &Policy,
        now: u64,
    ) -> Result<Manifest, UpdateError> {
        let m = Manifest::open(manifest_bytes, &policy.key)?;
        if programma_aperto(&self.root) {
            return Err(UpdateError::Mismatch(
                "programma aperto: chiuderlo prima di aggiornare",
            ));
        }
        if m.product != "TERS Industry" {
            return Err(UpdateError::Mismatch("prodotto"));
        }
        if m.component != policy.component {
            return Err(UpdateError::Mismatch("componente"));
        }
        if m.channel != policy.channel {
            return Err(UpdateError::Mismatch("canale"));
        }
        if now + SKEW < m.issued || now >= m.expires {
            return Err(UpdateError::Expired);
        }
        if let Some(cur) = self.highest_seen()
            && m.version <= cur
        {
            return Err(UpdateError::Downgrade {
                new: m.version,
                current: cur,
            });
        }
        for f in &m.files {
            check_file(&src.join(&f.name), f)?;
        }
        let dir = self.version_dir(m.version);
        std::fs::create_dir_all(&dir).map_err(io)?;
        for f in &m.files {
            let dst = dir.join(&f.name);
            std::fs::copy(src.join(&f.name), &dst).map_err(io)?;
            // Riverifica dopo la copia: protegge da file cambiati nel frattempo.
            check_file(&dst, f)?;
            // Sul disco prima di renderla attiva: con un'interruzione di
            // corrente partirebbe una versione con file vuoti.
            if let Ok(f) = std::fs::OpenOptions::new().write(true).open(&dst) {
                f.sync_all().map_err(io)?;
            }
        }
        std::fs::write(dir.join("manifesto.ters-industry"), manifest_bytes).map_err(io)?;
        // Prima l'attiva: vale già come massima vista. Al contrario, fermandosi a
        // metà, la versione nuova non sarebbe attiva né più installabile.
        write_atomic(&self.root.join("attiva.txt"), &m.version.to_string())?;
        write_atomic(&self.root.join("massima-vista.txt"), &m.version.to_string())?;
        Ok(m)
    }
}

fn programma_aperto(root: &Path) -> bool {
    if lock_vivo(&root.join("in-esecuzione")) {
        return true;
    }
    let Ok(rd) = std::fs::read_dir(root.join("versioni")) else {
        return false;
    };
    rd.flatten()
        .any(|e| lock_vivo(&e.path().join("in-esecuzione")))
}

fn lock_vivo(path: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(path) else {
        return false;
    };
    let Ok(pid) = text.trim().parse::<u32>() else {
        return path.is_file();
    };
    pid_vivo(pid)
}

fn pid_vivo(pid: u32) -> bool {
    #[cfg(target_os = "linux")]
    {
        Path::new(&format!("/proc/{pid}")).exists()
    }
    #[cfg(windows)]
    {
        // Percorso pieno: Windows cercherebbe prima accanto al programma, dove
        // un file con lo stesso nome partirebbe al posto di quello vero.
        let radice = std::env::var_os("SystemRoot")
            .map_or_else(|| std::path::PathBuf::from(r"C:\Windows"), Into::into);
        std::process::Command::new(radice.join("System32").join("tasklist.exe"))
            .args(["/FI", &format!("PID eq {pid}"), "/NH"])
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).contains(&pid.to_string()))
            .unwrap_or(true)
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        let _ = pid;
        true
    }
}

fn check_file(p: &Path, f: &FileEntry) -> Result<(), UpdateError> {
    let meta = std::fs::metadata(p).map_err(|_| UpdateError::BadFile(f.name.clone()))?;
    if !meta.is_file() || meta.len() != f.size {
        return Err(UpdateError::BadFile(f.name.clone()));
    }
    let data = std::fs::read(p).map_err(|_| UpdateError::BadFile(f.name.clone()))?;
    if sha256(&data).as_slice() != f.sha256.as_slice() {
        return Err(UpdateError::BadFile(f.name.clone()));
    }
    Ok(())
}

fn write_atomic(p: &Path, text: &str) -> Result<(), UpdateError> {
    let tmp = p.with_extension("tmp");
    {
        use std::io::Write;
        let mut f = std::fs::File::create(&tmp).map_err(io)?;
        f.write_all(text.as_bytes()).map_err(io)?;
        f.sync_all().map_err(io)?;
    }
    std::fs::rename(&tmp, p).map_err(io)
}

#[cfg(test)]
mod tests;
