//! Configurazione della finestra del centralino: `ters-industry-server.cfg` accanto
//! al programma. Senza file si usano i percorsi della cartella del programma.

use std::path::{Path, PathBuf};

/// Nome del file di configurazione.
pub const FILE_NAME: &str = "ters-industry-server.cfg";

/// Impostazioni della finestra del centralino.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    /// Indirizzo di ascolto (`IP:porta`).
    pub ascolta: String,
    /// Certificato del centralino.
    pub cert_server: PathBuf,
    /// Radice di fiducia TERS Industry.
    pub radice: PathBuf,
    /// Elenco di revoca.
    pub revoche: PathBuf,
    /// Cartella dei dati (archivio, registro, copie).
    pub dati: PathBuf,
    /// Secondi senza battito di entrambi i capi prima di chiudere la sessione.
    pub abbandono_secs: u64,
}

impl Config {
    /// File predefinito: accanto al programma.
    pub fn default_path() -> PathBuf {
        exe_dir().join(FILE_NAME)
    }

    /// Valori della cartella del programma, per le prove in locale.
    pub fn lab_defaults(base: &Path) -> Self {
        Self {
            ascolta: "127.0.0.1:4433".into(),
            cert_server: base.join("server.der"),
            radice: base.join("ca").join("radice.anchor"),
            revoche: base.join("ca").join("revoche.crl"),
            dati: base.join("dati"),
            abbandono_secs: ters_industry_server::ABANDON_DEFAULT,
        }
    }

    /// Legge il file, oppure i valori di laboratorio se il file manca.
    pub fn load_or_lab(path: &Path) -> Result<Self, String> {
        let base = path.parent().unwrap_or(Path::new("."));
        if path.is_file() {
            let text =
                std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
            Self::parse(&text, base).map_err(|e| format!("{}: {e}", path.display()))
        } else {
            Ok(Self::lab_defaults(base))
        }
    }

    /// Interpreta il testo; `base` è la cartella per i percorsi relativi.
    pub fn parse(text: &str, base: &Path) -> Result<Self, String> {
        const KEYS: [&str; 6] = [
            "ascolta",
            "cert-server",
            "radice",
            "revoche",
            "dati",
            "abbandono-secs",
        ];
        let mut get = std::collections::HashMap::new();
        for (n, raw) in text.lines().enumerate() {
            let line = raw.trim().trim_start_matches('\u{feff}');
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((k, v)) = line.split_once('=') else {
                return Err(format!("riga {}: manca '='", n + 1));
            };
            let k = k.trim().to_lowercase();
            if !KEYS.contains(&k.as_str()) {
                return Err(format!("riga {}: chiave sconosciuta «{k}»", n + 1));
            }
            let v = v.trim().to_string();
            if v.is_empty() {
                return Err(format!("riga {}: «{k}» senza valore", n + 1));
            }
            if get.insert(k.clone(), v).is_some() {
                return Err(format!("riga {}: «{k}» ripetuta", n + 1));
            }
        }
        let mut cfg = Self::lab_defaults(base);
        if let Some(v) = get.get("ascolta") {
            if v.is_empty() {
                return Err("ascolta: valore vuoto".into());
            }
            cfg.ascolta = v.clone();
        }
        if let Some(v) = get.get("cert-server") {
            cfg.cert_server = resolve(base, v);
        }
        if let Some(v) = get.get("radice") {
            cfg.radice = resolve(base, v);
        }
        if let Some(v) = get.get("revoche") {
            cfg.revoche = resolve(base, v);
        }
        if let Some(v) = get.get("dati") {
            cfg.dati = resolve(base, v);
        }
        if let Some(v) = get.get("abbandono-secs") {
            let secs: u64 = v
                .parse()
                .map_err(|_| "abbandono-secs: numero non valido".to_string())?;
            if secs < ters_industry_server::ABANDON_MIN {
                return Err(format!(
                    "abbandono-secs: minimo {}, sopra resume-secs",
                    ters_industry_server::ABANDON_MIN
                ));
            }
            cfg.abbandono_secs = secs;
        }
        Ok(cfg)
    }
}

fn resolve(base: &Path, value: &str) -> PathBuf {
    let p = PathBuf::from(value);
    if p.is_absolute() { p } else { base.join(p) }
}

/// Cartella del programma, o la cartella corrente.
pub fn exe_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Programma `ters-industry-ca-tool` accanto al centralino, se c'è.
pub fn find_ca_tool(dir: &Path) -> Option<PathBuf> {
    for name in ["ters-industry-ca-tool.exe", "ters-industry-ca-tool"] {
        let p = dir.join(name);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn parse_relativo_e_commenti() {
        let base = Path::new("/tmp/ters-industry");
        let cfg = Config::parse(
            "# prova\nascolta = 127.0.0.1:4433\ncert-server = server.der\nradice = ca/radice.anchor\n",
            base,
        )
        .expect("cfg");
        assert_eq!(cfg.ascolta, "127.0.0.1:4433");
        assert_eq!(cfg.cert_server, base.join("server.der"));
        assert_eq!(cfg.radice, base.join("ca/radice.anchor"));
        assert_eq!(cfg.dati, base.join("dati"));
    }

    #[test]
    fn parse_rifiuta_chiave_sconosciuta() {
        let err = Config::parse("colore = rosso\n", Path::new(".")).expect_err("errore");
        assert!(err.contains("sconosciuta"), "{err}");
    }

    #[test]
    fn parse_rifiuta_chiave_ripetuta_e_vuota() {
        let err = Config::parse(
            "ascolta = 127.0.0.1:4433\nascolta = 127.0.0.1:4434\n",
            Path::new("."),
        )
        .expect_err("ripetuta");
        assert!(err.contains("ripetuta"), "{err}");
        let err = Config::parse("dati =\n", Path::new(".")).expect_err("vuota");
        assert!(err.contains("senza valore"), "{err}");
    }
}
