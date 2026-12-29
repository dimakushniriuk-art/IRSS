//! Associazioni e autorizzazioni lette da un file locale del server.
//!
//! Solo chi è seduto a quella macchina può modificarlo. Una riga incompleta
//! o uno stato diverso da `approvata` non autorizza il collegamento.

use std::collections::HashMap;
use std::path::Path;
use ters_industry_core_crypto::PublicKey;

/// Nome del file nella cartella dati.
pub const FILE_NAME: &str = "associazioni.txt";

/// Voce approvata: chiave hardware + installazione.
#[derive(Debug, Clone)]
pub struct Association {
    /// `macchina` oppure `tecnico`.
    pub role: String,
    /// Nome dal certificato.
    pub subject: String,
    /// Seriale della chiave hardware.
    pub key_serial: String,
    /// Identificativo dell'installazione.
    pub install_id: String,
    /// Chiave pubblica dell'installazione.
    pub install_key: PublicKey,
}

/// Elenco in memoria, ricaricato dal file.
#[derive(Debug, Default, Clone)]
pub struct AssocBook {
    entries: Vec<Association>,
    /// Tecnico → clienti autorizzati.
    grants: HashMap<String, Vec<String>>,
}

impl AssocBook {
    /// Legge il file. Se manca, l'elenco resta vuoto: il nuovo flusso rifiuta.
    pub fn load(path: &Path) -> Result<Self, String> {
        if !path.is_file() {
            return Ok(Self::default());
        }
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::parse(&text).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// Interpreta il testo.
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut book = Self::default();
        for (n, raw) in text.lines().enumerate() {
            let line = raw.trim().trim_start_matches('\u{feff}');
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let parts: Vec<&str> = line.split('|').map(str::trim).collect();
            match parts.as_slice() {
                ["autorizza", tech, customer] if !tech.is_empty() && !customer.is_empty() => {
                    book.grants
                        .entry((*tech).to_string())
                        .or_default()
                        .push((*customer).to_string());
                }
                [role, subject, key_serial, install_id, pubkey, status]
                    if (*role == "macchina" || *role == "tecnico" || *role == "master")
                        && !subject.is_empty()
                        && !key_serial.is_empty()
                        && !install_id.is_empty() =>
                {
                    if *status != "approvata" {
                        continue;
                    }
                    let bytes = decode_hex(pubkey).ok_or_else(|| {
                        format!("riga {}: chiave installazione non valida", n + 1)
                    })?;
                    let install_key = PublicKey::from_sec1(&bytes)
                        .map_err(|_| format!("riga {}: chiave installazione non valida", n + 1))?;
                    book.entries.push(Association {
                        role: (*role).to_string(),
                        subject: (*subject).to_string(),
                        key_serial: (*key_serial).to_string(),
                        install_id: (*install_id).to_string(),
                        install_key,
                    });
                }
                _ => return Err(format!("riga {}: formato non valido", n + 1)),
            }
        }
        Ok(book)
    }

    /// Associazione approvata per questo soggetto, se c'è.
    pub fn find(
        &self,
        role: &str,
        subject: &str,
        key_serial: &str,
        install_id: &str,
    ) -> Option<&Association> {
        self.entries.iter().find(|a| {
            a.role == role
                && a.subject == subject
                && a.key_serial == key_serial
                && a.install_id == install_id
        })
    }

    /// Vero se il tecnico è autorizzato per quel cliente.
    pub fn allowed(&self, technician: &str, customer: &str) -> bool {
        self.grants
            .get(technician)
            .is_some_and(|list| list.iter().any(|c| c == customer))
    }
}

fn decode_hex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok())
        .collect()
}
