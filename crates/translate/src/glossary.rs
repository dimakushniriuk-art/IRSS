//! Glossario: termini tecnici con traduzione fissa (o da non tradurre).
//!
//! Formato del file (UTF-8), una voce per riga, `#` per i commenti:
//!
//! ```text
//! quadro elettrico | en=electrical cabinet | de=Schaltschrank | fr=armoire électrique | es=cuadro eléctrico
//! Profinet
//! ```
//!
//! La prima forma è quella italiana (`it`). Una voce senza traduzioni resta
//! uguale in tutte le lingue. Il termine si riconosce in qualsiasi delle sue
//! forme, senza distinguere maiuscole e minuscole, solo a parola intera.

use std::collections::HashMap;

/// Glossario caricato.
#[derive(Debug, Clone, Default)]
pub struct Glossary {
    entries: Vec<HashMap<String, String>>,
}

/// Massimo numero di voci (difesa da file enormi).
const MAX_ENTRIES: usize = 5000;

impl Glossary {
    /// Legge il testo del glossario. Righe non valide vengono ignorate.
    pub fn parse(text: &str) -> Self {
        let mut entries = Vec::new();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut parts = line.split('|').map(str::trim);
            let Some(it) = parts.next().filter(|s| !s.is_empty()) else {
                continue;
            };
            let mut e = HashMap::new();
            e.insert("it".to_owned(), it.to_owned());
            for p in parts {
                if let Some((l, t)) = p.split_once('=')
                    && crate::is_supported(l.trim())
                    && !t.trim().is_empty()
                {
                    e.insert(l.trim().to_owned(), t.trim().to_owned());
                }
            }
            entries.push(e);
            if entries.len() >= MAX_ENTRIES {
                break;
            }
        }
        Glossary { entries }
    }

    /// Numero di voci.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Vero se vuoto.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Prima voce che compare in `text` (la più lunga a parità di inizio):
    /// posizione di inizio e fine e testo da usare nella lingua `to`.
    pub fn find(&self, text: &str, to: &str) -> Option<(usize, usize, String)> {
        let lower = text.to_lowercase();
        // `to_lowercase` può cambiare la lunghezza: si lavora solo se uguale.
        if lower.len() != text.len() {
            return None;
        }
        let mut best: Option<(usize, usize, String)> = None;
        for e in &self.entries {
            for form in e.values() {
                let f = form.to_lowercase();
                if f.is_empty() {
                    continue;
                }
                let mut from = 0;
                while let Some(pos) = lower[from..].find(&f) {
                    let s = from + pos;
                    let end = s + f.len();
                    if whole_word(&lower, s, end) {
                        let better = match &best {
                            None => true,
                            Some((bs, be, _)) => s < *bs || (s == *bs && end > *be),
                        };
                        if better {
                            let out = e
                                .get(to)
                                .cloned()
                                .unwrap_or_else(|| text[s..end].to_owned());
                            best = Some((s, end, out));
                        }
                        break;
                    }
                    from = s + f.chars().next().map_or(1, char::len_utf8);
                }
            }
        }
        best
    }
}

fn whole_word(t: &str, s: usize, e: usize) -> bool {
    let before = t[..s].chars().next_back();
    let after = t[e..].chars().next();
    !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric)
}
