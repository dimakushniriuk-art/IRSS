//! Vocabolario SentencePiece (modello «unigram») per i modelli Marian.
//!
//! Il file `vocab.ters-industry.json` è preparato da `scripts/prepara-modelli-traduzione.py`
//! a partire da `source.spm` e `vocab.json` del modello:
//! `{"source": [[pezzo, punteggio], ...], "vocab": {pezzo: id}}`.
//! La divisione in pezzi usa l'algoritmo di Viterbi (pezzi più probabili).

use crate::TranslateError;
use std::collections::HashMap;
use unicode_normalization::UnicodeNormalization;

const SPACE: char = '\u{2581}'; // «▁»
const MAX_VOCAB: usize = 200_000;

#[derive(serde::Deserialize)]
struct VocabFile {
    source: Vec<(String, f32)>,
    vocab: HashMap<String, u32>,
    /// Simbolo della lingua di arrivo da mettere in testa alla frase
    /// (modelli con più lingue di arrivo, per esempio `>>pol<<`).
    #[serde(default)]
    prefix: Option<String>,
}

/// Vocabolario di un modello.
#[derive(Debug, Clone)]
pub struct Vocab {
    pieces: HashMap<String, f32>,
    max_piece: usize,
    min_score: f32,
    ids: HashMap<String, u32>,
    names: HashMap<u32, String>,
    /// Id di `<unk>`.
    pub unk: u32,
    /// Id di `</s>`.
    pub eos: u32,
    /// Id di `<pad>`.
    pub pad: u32,
    /// Simbolo della lingua di arrivo, se il modello lo richiede.
    pub prefix: Option<u32>,
}

impl Vocab {
    /// Legge `vocab.ters-industry.json`.
    pub fn from_json(bytes: &[u8]) -> Result<Self, TranslateError> {
        let bad = |m: &str| TranslateError::BadModel("vocabolario".into(), m.into());
        let f: VocabFile = serde_json::from_slice(bytes).map_err(|e| bad(&e.to_string()))?;
        if f.source.len() > MAX_VOCAB || f.vocab.len() > MAX_VOCAB {
            return Err(bad("troppo grande"));
        }
        let get = |k: &str| f.vocab.get(k).copied().ok_or_else(|| bad(k));
        let (unk, eos, pad) = (get("<unk>")?, get("</s>")?, get("<pad>")?);
        let prefix = match &f.prefix {
            Some(p) if p.starts_with(">>") && p.ends_with("<<") => Some(get(p)?),
            Some(p) => return Err(bad(&format!("simbolo di lingua non valido: {p}"))),
            None => None,
        };
        let mut pieces = HashMap::new();
        let mut max_piece = 1;
        let mut min_score = 0f32;
        for (p, s) in f.source {
            if p.starts_with('<') && p.ends_with('>') {
                continue; // simboli speciali: mai nel testo
            }
            max_piece = max_piece.max(p.chars().count());
            if s.is_finite() {
                min_score = min_score.min(s);
                pieces.insert(p, s);
            }
        }
        let names = f.vocab.iter().map(|(k, v)| (*v, k.clone())).collect();
        Ok(Vocab {
            pieces,
            max_piece,
            min_score,
            ids: f.vocab,
            names,
            unk,
            eos,
            pad,
            prefix,
        })
    }

    /// Testo → id (senza `</s>`).
    pub fn encode(&self, text: &str) -> Vec<u32> {
        self.pieces_of(text)
            .iter()
            .map(|p| self.ids.get(p).copied().unwrap_or(self.unk))
            .collect()
    }

    /// Divide in pezzi (Viterbi). Un carattere sconosciuto diventa un pezzo
    /// da solo (poi `<unk>`).
    pub fn pieces_of(&self, text: &str) -> Vec<String> {
        let norm: String = text.nfkc().collect();
        let words: Vec<&str> = norm.split_whitespace().collect();
        if words.is_empty() {
            return Vec::new();
        }
        let mut s = String::new();
        for w in words {
            s.push(SPACE);
            s.push_str(w);
        }
        let chars: Vec<char> = s.chars().collect();
        let n = chars.len();
        let unk_score = self.min_score - 10.0;
        // best[i] = (punteggio, inizio del pezzo che finisce in i)
        let mut best: Vec<(f32, usize)> = vec![(f32::NEG_INFINITY, 0); n + 1];
        best[0] = (0.0, 0);
        for end in 1..=n {
            for len in 1..=self.max_piece.min(end) {
                let start = end - len;
                if best[start].0 == f32::NEG_INFINITY {
                    continue;
                }
                let piece: String = chars[start..end].iter().collect();
                let score = match self.pieces.get(&piece) {
                    Some(s) => *s,
                    None if len == 1 => unk_score,
                    None => continue,
                };
                let total = best[start].0 + score;
                if total > best[end].0 {
                    best[end] = (total, start);
                }
            }
        }
        let mut out = Vec::new();
        let mut end = n;
        while end > 0 {
            let start = best[end].1;
            out.push(chars[start..end].iter().collect());
            end = start;
        }
        out.reverse();
        out
    }

    /// Id → testo (salta i simboli speciali).
    pub fn decode(&self, ids: &[u32]) -> String {
        let mut s = String::new();
        for id in ids {
            if *id == self.eos || *id == self.pad || *id == self.unk {
                continue;
            }
            if let Some(p) = self.names.get(id) {
                if (p.starts_with('<') && p.ends_with('>')) || p.starts_with(">>") {
                    continue;
                }
                s.push_str(p);
            }
        }
        s.replace(SPACE, " ").trim().to_owned()
    }
}
