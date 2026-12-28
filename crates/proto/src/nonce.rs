//! Registro dei numeri casuali già usati (anti-riuso dei QR).
//!
//! In memoria per i test; su disco per il centralino: ogni numero viene scritto
//! e forzato su disco **prima** di accettare il QR, così un riavvio non permette
//! di riusare un codice. Se la scrittura fallisce, il QR viene rifiutato.

use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

/// Ricorda ogni numero casuale fino alla scadenza del suo QR.
#[derive(Debug, Default)]
pub struct NonceStore {
    seen: HashMap<[u8; 16], u64>,
    journal: Option<(PathBuf, File)>,
}

fn parse_line(line: &str) -> Option<([u8; 16], u64)> {
    let (hex, exp) = line.split_once(' ')?;
    if hex.len() != 32 {
        return None;
    }
    let mut n = [0u8; 16];
    for (i, b) in n.iter_mut().enumerate() {
        *b = u8::from_str_radix(hex.get(2 * i..2 * i + 2)?, 16).ok()?;
    }
    Some((n, exp.trim().parse().ok()?))
}

impl NonceStore {
    /// Registro in memoria.
    pub fn new() -> Self {
        Self::default()
    }

    /// Registro su disco: carica i numeri non ancora scaduti e riscrive il file compatto.
    pub fn persistent(path: &Path, now: u64) -> std::io::Result<Self> {
        let mut seen = HashMap::new();
        if path.exists() {
            for line in BufReader::new(File::open(path)?).lines() {
                if let Some((n, exp)) = parse_line(&line?)
                    && exp >= now
                {
                    seen.insert(n, exp);
                }
            }
        }
        // Compattazione: si scrive un file nuovo e lo si sostituisce in un colpo.
        let tmp = path.with_extension("tmp");
        {
            let mut f = File::create(&tmp)?;
            for (n, exp) in &seen {
                writeln!(f, "{} {exp}", ters_industry_core_crypto::hex(n))?;
            }
            f.sync_all()?;
        }
        std::fs::rename(&tmp, path)?;
        let file = OpenOptions::new().append(true).open(path)?;
        Ok(NonceStore {
            seen,
            journal: Some((path.to_path_buf(), file)),
        })
    }

    /// Registra il numero. `Ok(false)` se era già stato usato; errore se non si
    /// riesce a salvarlo (in quel caso il QR va rifiutato).
    pub fn insert(&mut self, nonce: [u8; 16], expires_at: u64, now: u64) -> std::io::Result<bool> {
        self.seen.retain(|_, exp| *exp >= now);
        if self.seen.contains_key(&nonce) {
            return Ok(false);
        }
        if let Some((_, f)) = self.journal.as_mut() {
            writeln!(f, "{} {expires_at}", ters_industry_core_crypto::hex(&nonce))?;
            f.sync_data()?;
        }
        self.seen.insert(nonce, expires_at);
        Ok(true)
    }

    /// Copia dei numeri ancora ricordati (per l'archivio del centralino).
    pub fn entries(&self) -> Vec<([u8; 16], u64)> {
        self.seen.iter().map(|(n, e)| (*n, *e)).collect()
    }

    /// Registro in memoria già riempito (caricato dall'archivio).
    pub fn from_entries(entries: impl IntoIterator<Item = ([u8; 16], u64)>) -> Self {
        NonceStore {
            seen: entries.into_iter().collect(),
            journal: None,
        }
    }

    /// Numeri ancora ricordati.
    pub fn len(&self) -> usize {
        self.seen.len()
    }

    /// Vero se il registro è vuoto.
    pub fn is_empty(&self) -> bool {
        self.seen.is_empty()
    }

    /// Percorso del file, se il registro è su disco.
    pub fn path(&self) -> Option<&Path> {
        self.journal.as_ref().map(|(p, _)| p.as_path())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn sopravvive_al_riavvio() {
        let dir = std::env::temp_dir().join(format!(
            "ters-industry-nonce-{}",
            ters_industry_core_crypto::hex(&ters_industry_core_crypto::random_nonce().unwrap())
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("nonces.txt");
        let mut s = NonceStore::persistent(&p, 100).unwrap();
        assert!(s.insert([1; 16], 1000, 100).unwrap());
        assert!(s.insert([2; 16], 150, 100).unwrap());
        drop(s);
        let mut s = NonceStore::persistent(&p, 200).unwrap();
        assert!(
            !s.insert([1; 16], 1000, 200).unwrap(),
            "riuso dopo il riavvio"
        );
        assert_eq!(s.len(), 1, "il numero scaduto va dimenticato");
        assert!(s.insert([3; 16], 1000, 200).unwrap());
    }
}
