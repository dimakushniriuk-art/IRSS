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
    /// `laboratorio` oppure `produzione`.
    pub profilo: String,
    /// Connessioni insieme dallo stesso indirizzo pubblico.
    pub per_sede: usize,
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
            profilo: "laboratorio".into(),
            per_sede: ters_industry_transport::RelayLimits::default().per_ip,
        }
    }

    /// Legge il file. Se manca, in laboratorio si usano i valori di prova;
    /// in produzione ci si ferma e si dice che manca la configurazione.
    pub fn load_or_lab(path: &Path) -> Result<Self, String> {
        let base = path.parent().unwrap_or(Path::new("."));
        if path.is_file() {
            let text =
                std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
            Self::parse(&text, base).map_err(|e| format!("{}: {e}", path.display()))
        } else if ters_industry_proto::laboratorio_ammesso().is_ok() {
            Ok(Self::lab_defaults(base))
        } else {
            Err(
                "TERS Industry: manca la configurazione del server. In produzione non si usano i valori di laboratorio. / TERS Industry: server configuration is missing. Production does not use laboratory defaults."
                    .into(),
            )
        }
    }

    /// Interpreta il testo; `base` è la cartella per i percorsi relativi.
    pub fn parse(text: &str, base: &Path) -> Result<Self, String> {
        const KEYS: [&str; 8] = [
            "ascolta",
            "cert-server",
            "radice",
            "revoche",
            "dati",
            "abbandono-secs",
            "profilo",
            "connessioni-per-sede",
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
        if let Some(v) = get.get("connessioni-per-sede") {
            cfg.per_sede = v
                .parse()
                .ok()
                .filter(|n| (8..=5_000).contains(n))
                .ok_or("connessioni-per-sede: serve un numero da 8 a 5000")?;
        }
        if let Some(v) = get.get("profilo") {
            let p = v.to_lowercase();
            if p != "laboratorio" && p != "produzione" {
                return Err("profilo: usare laboratorio oppure produzione".into());
            }
            cfg.profilo = p;
        } else if ters_industry_proto::laboratorio_ammesso().is_err() {
            return Err(
                "TERS Industry: manca profilo = produzione. / TERS Industry: profilo = produzione is required."
                    .into(),
            );
        }
        if cfg.profilo == "produzione" && ters_industry_proto::laboratorio_ammesso().is_ok() {
            // Un programma di laboratorio non diventa produzione solo per il nome del profilo.
        }
        if cfg.profilo == "laboratorio" {
            ters_industry_proto::laboratorio_ammesso()?;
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
        assert_eq!(cfg.profilo, "laboratorio");
    }

    #[test]
    fn produzione_senza_profilo_si_ferma_in_rilascio() {
        if ters_industry_proto::laboratorio_ammesso().is_ok() {
            return;
        }
        let err = Config::parse("ascolta = 127.0.0.1:4433\n", Path::new(".")).expect_err("profilo");
        assert!(err.contains("TERS Industry"), "{err}");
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

    #[test]
    fn file_assente_in_laboratorio_resta_laboratorio() {
        if ters_industry_proto::laboratorio_ammesso().is_err() {
            return;
        }
        let cfg =
            Config::load_or_lab(Path::new("/tmp/ters-industry-manca-server.cfg")).expect("lab");
        assert_eq!(cfg.profilo, "laboratorio");
    }
}
