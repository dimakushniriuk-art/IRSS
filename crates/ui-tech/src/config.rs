//! Configurazione del programma del tecnico: file `irss-tecnico.cfg` accanto
//! al programma, preparato da chi installa. Il tecnico non deve scrivere
//! percorsi né indirizzi: inserisce la chiave, il PIN e il codice del cliente.
//!
//! Formato: una riga `chiave = valore`; righe vuote e righe che iniziano con
//! `#` ignorate. I percorsi relativi partono dalla cartella del file.

use std::path::{Path, PathBuf};

/// Nome del file di configurazione.
pub const FILE_NAME: &str = "irss-tecnico.cfg";

/// Impostazioni del programma del tecnico.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    /// Indirizzo del centralino (`IP:PORTA`).
    pub server: String,
    /// Certificato del centralino (fissato).
    pub cert_server: PathBuf,
    /// Radice di fiducia IRSS.
    pub radice: PathBuf,
    /// Elenco di revoca.
    pub revoche: PathBuf,
    /// Chiave pubblica dei registri (facoltativa).
    pub chiave_registri: Option<PathBuf>,
    /// Cartella dei modelli di traduzione (facoltativa).
    pub modelli: Option<PathBuf>,
    /// Lingua del tecnico.
    pub lingua: String,
    /// Cartella dei file ricevuti (facoltativa).
    pub cartella_file: Option<PathBuf>,
    /// Cartella dei rapporti PDF (facoltativa: `Documenti\Assistenza`).
    pub cartella_rapporti: Option<PathBuf>,
    /// Cartella della chiave (facoltativa: senza, la chiave si cerca da sola).
    pub chiave: Option<PathBuf>,
}

impl Config {
    /// File predefinito: accanto al programma.
    pub fn default_path() -> PathBuf {
        std::env::current_exe()
            .ok()
            .and_then(|e| e.parent().map(|d| d.join(FILE_NAME)))
            .unwrap_or_else(|| PathBuf::from(FILE_NAME))
    }

    /// Legge il file.
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| {
            format!(
                "Non trovo la configurazione {} ({e}). Chiedi a chi ha installato IRSS di prepararla.",
                path.display()
            )
        })?;
        let base = path.parent().unwrap_or(Path::new("."));
        Self::parse(&text, base).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// Interpreta il testo; `base` è la cartella per i percorsi relativi.
    pub fn parse(text: &str, base: &Path) -> Result<Self, String> {
        let mut seen: Vec<String> = Vec::new();
        let mut get = std::collections::HashMap::new();
        for (n, raw) in text.lines().enumerate() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (k, v) = line
                .split_once('=')
                .ok_or_else(|| format!("riga {}: manca «=»", n + 1))?;
            let (k, v) = (k.trim().to_lowercase(), v.trim().to_string());
            const KEYS: [&str; 10] = [
                "server",
                "cert-server",
                "radice",
                "revoche",
                "chiave-registri",
                "modelli",
                "lingua",
                "cartella-file",
                "cartella-rapporti",
                "chiave",
            ];
            if !KEYS.contains(&k.as_str()) {
                return Err(format!("riga {}: voce sconosciuta «{k}»", n + 1));
            }
            if seen.contains(&k) {
                return Err(format!("riga {}: «{k}» ripetuta", n + 1));
            }
            if v.is_empty() {
                return Err(format!("riga {}: «{k}» senza valore", n + 1));
            }
            seen.push(k.clone());
            get.insert(k, v);
        }
        let path = |v: &String| {
            let p = PathBuf::from(v);
            if p.is_absolute() { p } else { base.join(p) }
        };
        let need = |k: &str| get.get(k).ok_or_else(|| format!("manca «{k} = ...»"));
        let lingua = get.get("lingua").cloned().unwrap_or_else(|| "it".into());
        if !irss_translate::is_supported(&lingua) {
            return Err(format!(
                "lingua non supportata: {lingua} ({})",
                irss_translate::LANGS.join(", ")
            ));
        }
        Ok(Config {
            server: need("server")?.clone(),
            cert_server: path(need("cert-server")?),
            radice: path(need("radice")?),
            revoche: path(need("revoche")?),
            chiave_registri: get.get("chiave-registri").map(path),
            modelli: get.get("modelli").map(path),
            lingua,
            cartella_file: get.get("cartella-file").map(path),
            cartella_rapporti: get.get("cartella-rapporti").map(path),
            chiave: get.get("chiave").map(path),
        })
    }

    /// Cartella dei file ricevuti (predefinita: `IRSS-ricevuti` nella
    /// cartella dell'utente).
    pub fn files_dir(&self) -> PathBuf {
        self.cartella_file.clone().unwrap_or_else(default_files_dir)
    }

    /// Cartella dei rapporti PDF (predefinita: `Documenti\Assistenza`).
    pub fn reports_dir(&self) -> PathBuf {
        self.cartella_rapporti
            .clone()
            .unwrap_or_else(irss_ui_common::report::documents_folder)
    }
}

/// `IRSS-ricevuti` nella cartella dell'utente.
pub fn default_files_dir() -> PathBuf {
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .unwrap_or_else(|| ".".into());
    PathBuf::from(home).join("IRSS-ricevuti")
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const BASE: &str = "server = 127.0.0.1:4433\ncert-server = server.der\nradice = ca/radice.anchor\nrevoche = ca/revoche.crl\n";

    #[test]
    fn minimo_con_percorsi_relativi() {
        let c = Config::parse(BASE, Path::new("/opt/irss")).unwrap();
        assert_eq!(c.server, "127.0.0.1:4433");
        assert_eq!(c.cert_server, Path::new("/opt/irss/server.der"));
        assert_eq!(c.radice, Path::new("/opt/irss/ca/radice.anchor"));
        assert_eq!(c.lingua, "it");
        assert_eq!(c.chiave, None);
    }

    #[test]
    fn commenti_spazi_e_facoltativi() {
        let text =
            format!("# prova\n\n{BASE}  Lingua =  de \nmodelli = /m\nchiave-registri = reg.pub\n");
        let c = Config::parse(&text, Path::new("/b")).unwrap();
        assert_eq!(c.lingua, "de");
        assert_eq!(c.modelli.as_deref(), Some(Path::new("/m")));
        assert_eq!(c.chiave_registri.as_deref(), Some(Path::new("/b/reg.pub")));
    }

    #[test]
    fn errori_chiari() {
        let b = Path::new(".");
        assert!(
            Config::parse("server = x\n", b)
                .unwrap_err()
                .contains("cert-server")
        );
        assert!(
            Config::parse(&format!("{BASE}porta = 1\n"), b)
                .unwrap_err()
                .contains("sconosciuta")
        );
        assert!(
            Config::parse(&format!("{BASE}server = y\n"), b)
                .unwrap_err()
                .contains("ripetuta")
        );
        assert!(
            Config::parse(&format!("{BASE}lingua = ja\n"), b)
                .unwrap_err()
                .contains("non supportata")
        );
        assert!(Config::parse("server\n", b).unwrap_err().contains("riga 1"));
    }
}
