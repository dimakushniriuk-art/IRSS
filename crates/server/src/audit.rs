//! Registro eventi a catena di hash.
//!
//! Ogni riga contiene l'hash della riga precedente: cancellare o modificare una
//! riga rompe la catena e la verifica lo segnala. Formato (una riga per evento):
//! `momento<TAB>evento<TAB>hash precedente<TAB>hash`.

use irss_core_crypto::{hex, sha256};
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;

/// Hash iniziale della catena.
const GENESIS: [u8; 32] = [0; 32];

fn link(prev: &[u8; 32], at: u64, what: &str) -> [u8; 32] {
    let mut data = Vec::with_capacity(32 + 8 + what.len());
    data.extend_from_slice(prev);
    data.extend_from_slice(&at.to_be_bytes());
    data.extend_from_slice(what.as_bytes());
    sha256(&data)
}

fn clean(what: &str) -> String {
    what.replace(['\t', '\n', '\r'], " ")
}

/// Registro su disco (o solo in memoria se senza file).
#[derive(Debug)]
pub struct AuditLog {
    file: Option<File>,
    last: [u8; 32],
}

impl AuditLog {
    /// Registro solo in memoria.
    pub fn memory() -> Self {
        AuditLog {
            file: None,
            last: GENESIS,
        }
    }

    /// Apre il registro su disco dopo averne verificato l'intera catena.
    pub fn open(path: &Path) -> Result<Self, String> {
        let last = if path.exists() {
            verify(path)?.1
        } else {
            GENESIS
        };
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(AuditLog {
            file: Some(file),
            last,
        })
    }

    /// Aggiunge un evento e lo forza su disco.
    pub fn append(&mut self, at: u64, what: &str) -> std::io::Result<()> {
        let what = clean(what);
        let h = link(&self.last, at, &what);
        if let Some(f) = self.file.as_mut() {
            writeln!(f, "{at}\t{what}\t{}\t{}", hex(&self.last), hex(&h))?;
            f.sync_data()?;
        }
        self.last = h;
        Ok(())
    }
}

/// Verifica la catena. Restituisce il numero di eventi e l'ultimo hash.
pub fn verify(path: &Path) -> Result<(usize, [u8; 32]), String> {
    let f = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut prev = GENESIS;
    let mut n = 0;
    for (i, line) in BufReader::new(f).lines().enumerate() {
        let line = line.map_err(|e| e.to_string())?;
        let parts: Vec<&str> = line.split('\t').collect();
        let [at, what, p, h] = parts[..] else {
            return Err(format!("riga {}: formato non valido", i + 1));
        };
        let at: u64 = at
            .parse()
            .map_err(|_| format!("riga {}: momento non valido", i + 1))?;
        if p != hex(&prev) {
            return Err(format!(
                "riga {}: catena interrotta (riga mancante o spostata)",
                i + 1
            ));
        }
        let expected = link(&prev, at, what);
        if h != hex(&expected) {
            return Err(format!("riga {}: contenuto modificato", i + 1));
        }
        prev = expected;
        n += 1;
    }
    Ok((n, prev))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn tmp() -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!(
            "irss-audit-{}",
            hex(&irss_core_crypto::random_nonce().unwrap())
        ));
        std::fs::create_dir_all(&d).unwrap();
        d.join("registro.log")
    }

    #[test]
    fn catena_valida_e_ripresa() {
        let p = tmp();
        let mut a = AuditLog::open(&p).unwrap();
        a.append(1, "primo").unwrap();
        a.append(2, "secondo\tcon tab").unwrap();
        drop(a);
        let mut a = AuditLog::open(&p).unwrap();
        a.append(3, "terzo").unwrap();
        assert_eq!(verify(&p).unwrap().0, 3);
    }

    #[test]
    fn modifica_scoperta() {
        let p = tmp();
        let mut a = AuditLog::open(&p).unwrap();
        a.append(1, "Mario Rossi ha ACCETTATO").unwrap();
        a.append(2, "fine").unwrap();
        let text = std::fs::read_to_string(&p)
            .unwrap()
            .replace("ACCETTATO", "RIFIUTATO");
        std::fs::write(&p, text).unwrap();
        assert!(verify(&p).unwrap_err().contains("modificato"));
        assert!(
            AuditLog::open(&p).is_err(),
            "il server non deve partire su un registro alterato"
        );
    }

    #[test]
    fn riga_cancellata_scoperta() {
        let p = tmp();
        let mut a = AuditLog::open(&p).unwrap();
        for i in 0..3 {
            a.append(i, &format!("evento {i}")).unwrap();
        }
        let text = std::fs::read_to_string(&p).unwrap();
        let kept: Vec<&str> = text
            .lines()
            .enumerate()
            .filter(|(i, _)| *i != 1)
            .map(|(_, l)| l)
            .collect();
        std::fs::write(&p, kept.join("\n") + "\n").unwrap();
        assert!(verify(&p).unwrap_err().contains("interrotta"));
    }
}
