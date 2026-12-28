//! Cartella dei modelli: una sottocartella per coppia (`it-en`, `en-it`, ...)
//! con `config.json`, `model.safetensors`, `vocab.ters-industry.json`,
//! `ATTRIBUZIONE.txt` e `MANIFEST.sha256`. Prima di caricare un modello si
//! ricalcola lo SHA-256 di ogni file: un file alterato non viene usato.

use crate::TranslateError;
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};

/// File che ogni modello deve avere nel manifesto.
pub const REQUIRED: [&str; 4] = [
    "config.json",
    "model.safetensors",
    "vocab.ters-industry.json",
    "ATTRIBUZIONE.txt",
];

/// Modello installato.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelInfo {
    /// Lingua di partenza.
    pub from: String,
    /// Lingua di arrivo.
    pub to: String,
    /// Testo di attribuzione (licenza, autori, fonte).
    pub attribution: String,
}

/// Modelli installati in una cartella.
#[derive(Debug, Clone)]
pub struct ModelStore {
    root: PathBuf,
    models: Vec<ModelInfo>,
}

impl ModelStore {
    /// Elenca i modelli nella cartella (anche vuota o inesistente).
    pub fn open(root: &Path) -> Self {
        let mut models = Vec::new();
        for from in crate::LANGS {
            for to in crate::LANGS {
                if from == to {
                    continue;
                }
                let dir = root.join(format!("{from}-{to}"));
                if dir.join("MANIFEST.sha256").is_file() {
                    let attribution = std::fs::read_to_string(dir.join("ATTRIBUZIONE.txt"))
                        .unwrap_or_default()
                        .chars()
                        .take(2000)
                        .collect();
                    models.push(ModelInfo {
                        from: from.into(),
                        to: to.into(),
                        attribution,
                    });
                }
            }
        }
        ModelStore {
            root: root.into(),
            models,
        }
    }

    /// Cartella.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Modelli trovati.
    pub fn models(&self) -> &[ModelInfo] {
        &self.models
    }

    /// Vero se c'è il modello `from`→`to`.
    pub fn has(&self, from: &str, to: &str) -> bool {
        self.models.iter().any(|m| m.from == from && m.to == to)
    }

    /// Cartella del modello dopo aver verificato il manifesto.
    pub fn verified_dir(&self, from: &str, to: &str) -> Result<PathBuf, TranslateError> {
        if !self.has(from, to) {
            return Err(TranslateError::Missing(from.into(), to.into()));
        }
        let dir = self.root.join(format!("{from}-{to}"));
        verify_manifest(&dir)?;
        Ok(dir)
    }
}

/// Verifica il manifesto del pacchetto (`PACCHETTO.sha256`): ogni riga è
/// `impronta  cartella/MANIFEST.sha256`. Poi verifica ogni modello elencato.
pub fn verify_package(root: &Path) -> Result<(), TranslateError> {
    let path = root.join("PACCHETTO.sha256");
    let has_models = std::fs::read_dir(root)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .any(|e| e.path().join("MANIFEST.sha256").is_file());
    if !path.is_file() {
        if has_models {
            return Err(TranslateError::BadModel(
                path.display().to_string(),
                "package manifest missing".into(),
            ));
        }
        return Ok(());
    }
    let name = path.display().to_string();
    let bad = |m: String| TranslateError::BadModel(name.clone(), m);
    let text = std::fs::read_to_string(&path).map_err(|e| bad(e.to_string()))?;
    let mut listed = std::collections::HashSet::new();
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let (hash, file) = line
            .split_once("  ")
            .ok_or_else(|| bad("invalid manifest line".into()))?;
        let file = file.trim();
        if file.contains("..") || file.starts_with('/') || file.contains('\\') {
            return Err(bad(format!("invalid name: {file}")));
        }
        let got = sha256_file(&root.join(file)).map_err(|e| bad(format!("{file}: {e}")))?;
        if !got.eq_ignore_ascii_case(hash.trim()) {
            return Err(bad(format!("{file} altered")));
        }
        if let Some(dir) = Path::new(file).parent() {
            verify_manifest(&root.join(dir))?;
        }
        listed.insert(file.to_string());
    }
    // Un modello in cartella ma fuori dal pacchetto firmato non deve caricarsi.
    if let Ok(entries) = std::fs::read_dir(root) {
        for e in entries.flatten() {
            if e.path().join("MANIFEST.sha256").is_file() {
                let rel = format!("{}/MANIFEST.sha256", e.file_name().to_string_lossy());
                if !listed.contains(&rel) {
                    return Err(bad(format!("{rel} is not in the package manifest")));
                }
            }
        }
    }
    Ok(())
}

/// Ricalcola lo SHA-256 dei file elencati in `MANIFEST.sha256`
/// (righe `esadecimale  nome`). Tutti i file richiesti devono esserci.
pub fn verify_manifest(dir: &Path) -> Result<(), TranslateError> {
    let name = dir.display().to_string();
    let bad = |m: String| TranslateError::BadModel(name.clone(), m);
    let text = std::fs::read_to_string(dir.join("MANIFEST.sha256"))
        .map_err(|e| bad(format!("manifest unreadable: {e}")))?;
    let mut listed = Vec::new();
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let (hash, file) = line
            .split_once("  ")
            .ok_or_else(|| bad("invalid manifest line".into()))?;
        let file = file.trim();
        if file.contains('/') || file.contains('\\') || file.contains("..") {
            return Err(bad(format!("invalid name in the manifest: {file}")));
        }
        let got = sha256_file(&dir.join(file)).map_err(|e| bad(format!("{file}: {e}")))?;
        if !got.eq_ignore_ascii_case(hash.trim()) {
            return Err(bad(format!("{file} altered (SHA-256 mismatch)")));
        }
        listed.push(file.to_owned());
    }
    for r in REQUIRED {
        if !listed.iter().any(|f| f == r) {
            return Err(bad(format!("{r} is not in the manifest")));
        }
    }
    Ok(())
}

fn sha256_file(p: &Path) -> std::io::Result<String> {
    let mut f = std::fs::File::open(p)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}
