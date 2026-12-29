//! Configurazione del programma del tecnico: file `ters-industry-tecnico.cfg` accanto
//! al programma, preparato da chi installa. Il tecnico non deve scrivere
//! percorsi né indirizzi: inserisce la chiave, il PIN e il codice del cliente.
//!
//! Formato: una riga `chiave = valore`; righe vuote e righe che iniziano con
//! `#` ignorate. I percorsi relativi partono dalla cartella del file.

use std::path::{Path, PathBuf};

/// Nome del file di configurazione.
pub const FILE_NAME: &str = "ters-industry-tecnico.cfg";

/// Impostazioni del programma del tecnico.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    /// Indirizzo del centralino (`host:porta` o `IP:porta`).
    pub server: String,
    /// Certificato del centralino (fissato).
    pub cert_server: PathBuf,
    /// Radice di fiducia TERS Industry.
    pub radice: PathBuf,
    /// Elenco di revoca.
    pub revoche: PathBuf,
    /// Chiave pubblica dei registri (facoltativa).
    pub chiave_registri: Option<PathBuf>,
    /// Cartella dei modelli di traduzione (facoltativa).
    pub modelli: Option<PathBuf>,
    /// Lingua della chat.
    pub lingua: String,
    /// Lingua della finestra (`it` o `en`).
    pub lingua_ui: String,
    /// Cartella dei file ricevuti (facoltativa).
    pub cartella_file: Option<PathBuf>,
    /// Cartella dei rapporti PDF (facoltativa: `Documenti\Assistenza`).
    pub cartella_rapporti: Option<PathBuf>,
    /// Cartella della chiave (facoltativa: senza, la chiave si cerca da sola).
    pub chiave: Option<PathBuf>,
    /// Proxy HTTP CONNECT in uscita (`host:porta`).
    pub proxy: Option<String>,
    /// Secondi per riprendere la sessione dopo una caduta di rete.
    pub resume_secs: u64,
    /// Scorciatoia locale che rilascia mouse e tastiera. Predefinita: ctrl+shift+f9.
    pub rilascia: String,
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
                "Configuration {} not found ({e}). Ask whoever installed TERS Industry Industry to prepare it.",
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
            // Windows PowerShell 5.1 scrive UTF-8 con BOM: senza toglierlo la
            // prima riga `# commento` non è più un commento e manca «=».
            let line = raw.trim().trim_start_matches('\u{feff}');
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (k, v) = line
                .split_once('=')
                .ok_or_else(|| format!("line {}: missing «=»", n + 1))?;
            let (k, v) = (k.trim().to_lowercase(), v.trim().to_string());
            const KEYS: [&str; 14] = [
                "server",
                "cert-server",
                "radice",
                "revoche",
                "chiave-registri",
                "modelli",
                "lingua",
                "lingua-ui",
                "cartella-file",
                "cartella-rapporti",
                "chiave",
                "proxy",
                "resume-secs",
                "rilascia",
            ];
            if !KEYS.contains(&k.as_str()) {
                return Err(format!("line {}: unknown key «{k}»", n + 1));
            }
            if seen.contains(&k) {
                return Err(format!("line {}: «{k}» repeated", n + 1));
            }
            if v.is_empty() {
                return Err(format!("line {}: «{k}» has no value", n + 1));
            }
            seen.push(k.clone());
            get.insert(k, v);
        }
        let path = |v: &String| {
            let p = PathBuf::from(v);
            if p.is_absolute() { p } else { base.join(p) }
        };
        let need = |k: &str| get.get(k).ok_or_else(|| format!("missing «{k} = ...»"));
        let lingua = get.get("lingua").cloned().unwrap_or_else(|| "it".into());
        if !ters_industry_translate::is_supported(&lingua) {
            return Err(format!(
                "unsupported chat language: {lingua} ({})",
                ters_industry_translate::LANGS.join(", ")
            ));
        }
        let lingua_ui = get.get("lingua-ui").cloned().unwrap_or_else(|| "en".into());
        if lingua_ui != "it" && lingua_ui != "en" {
            return Err(format!("unsupported window language: {lingua_ui} (it, en)"));
        }
        Ok(Config {
            server: need("server")?.clone(),
            cert_server: path(need("cert-server")?),
            radice: path(need("radice")?),
            revoche: path(need("revoche")?),
            chiave_registri: get.get("chiave-registri").map(path),
            modelli: get.get("modelli").map(path),
            lingua,
            lingua_ui,
            cartella_file: get.get("cartella-file").map(path),
            cartella_rapporti: get.get("cartella-rapporti").map(path),
            chiave: get.get("chiave").map(path),
            proxy: get.get("proxy").cloned(),
            resume_secs: match get.get("resume-secs") {
                None => 120,
                Some(v) => v
                    .parse::<u64>()
                    .ok()
                    .filter(|n| (30..=600).contains(n))
                    .ok_or_else(|| "«resume-secs»: write 30 to 600".to_string())?,
            },
            rilascia: match get.get("rilascia") {
                None => "ctrl+shift+f9".into(),
                Some(v) => {
                    scorciatoia(v)?;
                    v.to_ascii_lowercase()
                }
            },
        })
    }

    /// Cartella dei file ricevuti (predefinita: `TERS-Industry-ricevuti` nella
    /// cartella dell'utente).
    pub fn files_dir(&self) -> PathBuf {
        self.cartella_file.clone().unwrap_or_else(default_files_dir)
    }

    /// Cartella dei rapporti PDF (predefinita: `Documenti\Assistenza`).
    pub fn reports_dir(&self) -> PathBuf {
        self.cartella_rapporti
            .clone()
            .unwrap_or_else(ters_industry_ui_common::report::documents_folder)
    }
}

/// Scorciatoia `ctrl+shift+f9`: ctrl, shift, alt e nome del tasto.
pub fn scorciatoia(text: &str) -> Result<(bool, bool, bool, String), String> {
    let mut ctrl = false;
    let mut shift = false;
    let mut alt = false;
    let mut key = None;
    for part in text.split('+') {
        let p = part.trim().to_ascii_lowercase();
        if p.is_empty() {
            return Err("«rilascia»: write a shortcut such as ctrl+shift+f9".into());
        }
        match p.as_str() {
            "ctrl" | "control" => ctrl = true,
            "shift" => shift = true,
            "alt" => alt = true,
            other => {
                if key.is_some() {
                    return Err("«rilascia»: one key only".into());
                }
                if !tasto_noto(other) {
                    return Err(format!("«rilascia»: unknown key «{other}»"));
                }
                key = Some(if other == "esc" {
                    "escape".into()
                } else {
                    other.to_string()
                });
            }
        }
    }
    let key = key.ok_or_else(|| "«rilascia»: missing key".to_string())?;
    if !ctrl && !alt && !shift {
        return Err("«rilascia»: add ctrl, shift or alt".into());
    }
    Ok((ctrl, shift, alt, key))
}

fn tasto_noto(name: &str) -> bool {
    matches!(
        name,
        "escape" | "esc" | "backspace" | "pause" | "f8" | "f9" | "f10"
    ) || (name.len() == 1 && name.chars().all(|c| c.is_ascii_alphabetic()))
}

/// `TERS-Industry-ricevuti` nella cartella dell'utente.
pub fn default_files_dir() -> PathBuf {
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .unwrap_or_else(|| ".".into());
    PathBuf::from(home).join("TERS-Industry-ricevuti")
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const BASE: &str = "server = 127.0.0.1:4433\ncert-server = server.der\nradice = ca/radice.anchor\nrevoche = ca/revoche.crl\n";

    #[test]
    fn minimo_con_percorsi_relativi() {
        let c = Config::parse(BASE, Path::new("/opt/ters-industry")).unwrap();
        assert_eq!(c.server, "127.0.0.1:4433");
        assert_eq!(c.cert_server, Path::new("/opt/ters-industry/server.der"));
        assert_eq!(c.radice, Path::new("/opt/ters-industry/ca/radice.anchor"));
        assert_eq!(c.lingua, "it");
        assert_eq!(c.lingua_ui, "en");
        assert_eq!(c.chiave, None);
        assert_eq!(c.resume_secs, 120);
        assert_eq!(c.rilascia, "ctrl+shift+f9");
        let custom =
            Config::parse(&format!("{BASE}rilascia = Ctrl+Alt+F10\n"), Path::new("/b")).unwrap();
        assert_eq!(custom.rilascia, "ctrl+alt+f10");
        assert!(scorciatoia("escape").is_err());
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
    fn bom_di_windows_con_commento_in_prima_riga() {
        let text = format!("\u{feff}# Scritto da prova-windows.ps1\n{BASE}chiave = E:\\\n");
        let c = Config::parse(&text, Path::new("/b")).unwrap();
        assert_eq!(c.server, "127.0.0.1:4433");
        assert!(c.chiave.is_some());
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
                .contains("unknown key")
        );
        assert!(
            Config::parse(&format!("{BASE}server = y\n"), b)
                .unwrap_err()
                .contains("repeated")
        );
        assert!(
            Config::parse(&format!("{BASE}lingua = ja\n"), b)
                .unwrap_err()
                .contains("unsupported")
        );
        assert!(Config::parse("server\n", b).unwrap_err().contains("line 1"));
    }
}
