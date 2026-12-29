//! Configurazione del programma del cliente: file `ters-industry-cliente.cfg` accanto
//! al programma, preparato da chi installa. Il cliente non scrive percorsi né
//! indirizzi: inserisce la chiave TERS Industry e il PIN.
//!
//! Formato: una riga `chiave = valore`; righe vuote e righe che iniziano con
//! `#` ignorate. I percorsi relativi partono dalla cartella del file.

use std::path::{Path, PathBuf};

/// Nome del file di configurazione.
pub const FILE_NAME: &str = "ters-industry-cliente.cfg";

/// Impostazioni del programma del cliente.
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
    /// Schermo di prova e input solo stampato (sviluppo; automatico fuori da Windows).
    pub schermo_finto: bool,
    /// Schermo sempre nitido, senza video (più banda).
    pub senza_perdita: bool,
    /// Proxy HTTP CONNECT in uscita (`host:porta`).
    pub proxy: Option<String>,
    /// Tenuta della combinazione di stop, in millisecondi.
    pub stop_hold_ms: u64,
    /// Secondi per riprendere la sessione dopo una caduta di rete.
    pub resume_secs: u64,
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
                "TERS Industry: manca il file di configurazione {} ({e}). Chiedere a chi ha installato il programma. / TERS Industry: configuration file {} is missing ({e}). Ask whoever installed the program.",
                path.display(),
                path.display()
            )
        })?;
        let base = path.parent().unwrap_or(Path::new("."));
        Self::parse(&text, base).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// Interpreta il testo; `base` è la cartella per i percorsi relativi.
    pub fn parse(text: &str, base: &Path) -> Result<Self, String> {
        const KEYS: [&str; 15] = [
            "server",
            "cert-server",
            "radice",
            "revoche",
            "chiave-registri",
            "lingua",
            "lingua-ui",
            "cartella-file",
            "cartella-rapporti",
            "chiave",
            "schermo-finto",
            "senza-perdita",
            "proxy",
            "stop-hold-ms",
            "resume-secs",
        ];
        let mut get = std::collections::HashMap::new();
        for (n, raw) in text.lines().enumerate() {
            let line = raw.trim().trim_start_matches('\u{feff}');
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (k, v) = line
                .split_once('=')
                .ok_or_else(|| format!("line {}: missing «=»", n + 1))?;
            let (k, v) = (k.trim().to_lowercase(), v.trim().to_string());
            if !KEYS.contains(&k.as_str()) {
                return Err(format!("line {}: unknown key «{k}»", n + 1));
            }
            if v.is_empty() {
                return Err(format!("line {}: «{k}» has no value", n + 1));
            }
            if get.insert(k.clone(), v).is_some() {
                return Err(format!("line {}: «{k}» repeated", n + 1));
            }
        }
        let path = |v: &String| {
            let p = PathBuf::from(v);
            if p.is_absolute() { p } else { base.join(p) }
        };
        let need = |k: &str| get.get(k).ok_or_else(|| format!("missing «{k} = ...»"));
        let flag = |k: &str| -> Result<bool, String> {
            match get.get(k).map(|v| v.to_lowercase()).as_deref() {
                None | Some("no") => Ok(false),
                Some("si" | "sì") => Ok(true),
                Some(v) => Err(format!("«{k}»: write si or no (not «{v}»)")),
            }
        };
        let lingua = get.get("lingua").cloned().unwrap_or_else(|| "en".into());
        if !ters_industry_chat::CHAT_LANGUAGES.contains(&lingua.as_str()) {
            return Err(format!(
                "unsupported chat language: {lingua} ({})",
                ters_industry_chat::CHAT_LANGUAGES.join(", ")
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
            lingua,
            lingua_ui,
            cartella_file: get.get("cartella-file").map(path),
            cartella_rapporti: get.get("cartella-rapporti").map(path),
            chiave: get.get("chiave").map(path),
            schermo_finto: flag("schermo-finto")?,
            senza_perdita: flag("senza-perdita")?,
            proxy: get.get("proxy").cloned(),
            stop_hold_ms: match get.get("stop-hold-ms") {
                None => 2_000,
                Some(v) => v
                    .parse::<u64>()
                    .ok()
                    .filter(|n| (500..=10_000).contains(n))
                    .ok_or_else(|| "«stop-hold-ms»: write 500 to 10000".to_string())?,
            },
            resume_secs: match get.get("resume-secs") {
                None => 120,
                Some(v) => v
                    .parse::<u64>()
                    .ok()
                    .filter(|n| (30..=600).contains(n))
                    .ok_or_else(|| "«resume-secs»: write 30 to 600".to_string())?,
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
        assert_eq!(c.lingua, "en");
        assert_eq!(c.lingua_ui, "en");
        assert_eq!(c.chiave, None);
        assert!(!c.schermo_finto && !c.senza_perdita);
        assert_eq!(c.stop_hold_ms, 2_000);
        assert_eq!(c.resume_secs, 120);
    }

    #[test]
    fn facoltativi_e_bom_di_windows() {
        let text = format!(
            "\u{feff}# prova\n\n{BASE}  Lingua =  de \nchiave = E:\\\nschermo-finto = si\nchiave-registri = reg.pub\n"
        );
        let c = Config::parse(&text, Path::new("/b")).unwrap();
        assert_eq!(c.lingua, "de");
        assert!(c.schermo_finto);
        assert_eq!(c.chiave_registri.as_deref(), Some(Path::new("/b/reg.pub")));
    }

    #[test]
    fn errori_chiari() {
        let b = Path::new(".");
        let err = |t: &str| Config::parse(t, b).unwrap_err();
        assert!(err("server = x\n").contains("cert-server"));
        assert!(err(&format!("{BASE}porta = 1\n")).contains("unknown key"));
        assert!(err(&format!("{BASE}server = y\n")).contains("repeated"));
        assert!(err(&format!("{BASE}lingua = ja\n")).contains("unsupported"));
        assert!(err(&format!("{BASE}schermo-finto = forse\n")).contains("si or no"));
        assert!(err(&format!("{BASE}stop-hold-ms = 100\n")).contains("stop-hold-ms"));
        assert!(err("server\n").contains("line 1"));
    }

    #[test]
    fn configurazione_mancante_dice_ters_industry() {
        let err = Config::load(Path::new("/nessuna/ters-industry-cliente.cfg")).unwrap_err();
        assert!(err.contains("TERS Industry"));
        assert!(!err.contains("TERS Industry Industry"));
        assert!(err.contains("manca il file") || err.contains("missing"));
    }
}
