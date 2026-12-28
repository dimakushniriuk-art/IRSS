//! TERS Industry - traduzione locale della chat (passo 11).
//!
//! - Gira **solo sul PC del tecnico**: il PC del cliente non riceve modelli.
//! - Modelli OPUS-MT (Helsinki-NLP) eseguiti in Rust puro con `candle`,
//!   senza rete e senza servizi esterni.
//! - Codici, numeri, unità, sigle, percorsi e termini del glossario sono
//!   protetti: non passano dal modello e si verifica che tornino tutti.
//! - Se qualcosa non torna, la traduzione è segnalata come incerta o non
//!   disponibile; l'originale resta sempre visibile a chi legge.
#![forbid(unsafe_code)]

mod glossary;
mod marian;
mod protect;
mod spm;
mod store;

pub use glossary::Glossary;
pub use marian::MarianEngine;
pub use protect::{Protected, protect, restore};
pub use spm::Vocab;
pub use store::{ModelInfo, ModelStore, verify_manifest, verify_package};

use std::collections::HashMap;

/// Lingue della chat (scelta di Dima del 22/12: le più parlate in Europa,
/// Asia, America e Africa). Ogni lingua passa dall'inglese quando manca un
/// modello diretto, quindi servono i modelli `xx-en` ed `en-xx`. L'arabo
/// manca finché la finestra non mostra bene il testo misto da destra a
/// sinistra (oggi un codice come «M2» compare come «2M»).
pub const LANGS: [&str; 15] = [
    "en", "it", "de", "fr", "es", "pt", "pl", "ro", "nl", "ru", "uk", "tr", "zh", "hi", "sw",
];

/// Nome della lingua in inglese, per i messaggi.
pub fn lang_name(code: &str) -> &'static str {
    match code {
        "it" => "Italian",
        "en" => "English",
        "de" => "German",
        "fr" => "French",
        "es" => "Spanish",
        "pt" => "Portuguese",
        "pl" => "Polish",
        "ro" => "Romanian",
        "nl" => "Dutch",
        "ru" => "Russian",
        "uk" => "Ukrainian",
        "tr" => "Turkish",
        "ar" => "Arabic",
        "zh" => "Chinese",
        "hi" => "Hindi",
        "sw" => "Swahili",
        _ => "unknown language",
    }
}

/// Vero se la lingua è tra quelle supportate.
pub fn is_supported(code: &str) -> bool {
    LANGS.contains(&code)
}

/// Errori della traduzione.
#[derive(Debug, thiserror::Error)]
pub enum TranslateError {
    /// Nessun modello per la coppia di lingue.
    #[error("translation model {0}→{1} not installed")]
    Missing(String, String),
    /// File del modello mancante o alterato.
    #[error("model {0} not valid: {1}")]
    BadModel(String, String),
    /// Errore del motore.
    #[error("translation engine error: {0}")]
    Engine(String),
    /// Testo troppo lungo per il modello.
    #[error("sentence too long to translate")]
    TooLong,
}

/// Un modello per una coppia di lingue: traduce una frase.
pub trait Engine: Send {
    /// Traduce una frase (senza a capo).
    fn translate(&mut self, sentence: &str) -> Result<String, TranslateError>;
}

/// Carica il motore di una coppia, dato il percorso della sua cartella.
pub type Loader = Box<dyn Fn(&std::path::Path) -> Result<Box<dyn Engine>, TranslateError> + Send>;

/// Quanto è affidabile il risultato.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quality {
    /// Stessa lingua: nessuna traduzione.
    Same,
    /// Tradotto; tutti i termini protetti sono tornati.
    Ok,
    /// Tradotto a pezzi (il modello aveva perso un termine protetto):
    /// leggere anche l'originale.
    Uncertain,
}

/// Risultato.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Translation {
    /// Testo tradotto.
    pub text: String,
    /// Affidabilità.
    pub quality: Quality,
    /// Passato dall'inglese (nessun modello diretto).
    pub pivot: bool,
}

/// Traduttore: modelli installati + glossario + termini protetti.
pub struct Translator {
    store: ModelStore,
    glossary: Glossary,
    loader: Loader,
    engines: HashMap<(String, String), Box<dyn Engine>>,
}

impl std::fmt::Debug for Translator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Translator")
            .field("store", &self.store)
            .finish()
    }
}

impl Translator {
    /// Traduttore con i modelli OPUS-MT della cartella indicata.
    pub fn new(store: ModelStore, glossary: Glossary) -> Self {
        Self::with_loader(
            store,
            glossary,
            Box::new(|dir| Ok(Box::new(MarianEngine::load(dir)?) as Box<dyn Engine>)),
        )
    }

    /// Come [`Translator::new`] con un caricatore diverso (prove).
    pub fn with_loader(store: ModelStore, glossary: Glossary, loader: Loader) -> Self {
        Translator {
            store,
            glossary,
            loader,
            engines: HashMap::new(),
        }
    }

    /// Modelli installati.
    pub fn store(&self) -> &ModelStore {
        &self.store
    }

    /// Strada da `from` a `to`: diretta o passando dall'inglese.
    pub fn route(&self, from: &str, to: &str) -> Option<Vec<(String, String)>> {
        if self.store.has(from, to) {
            return Some(vec![(from.into(), to.into())]);
        }
        if from != "en" && to != "en" && self.store.has(from, "en") && self.store.has("en", to) {
            return Some(vec![(from.into(), "en".into()), ("en".into(), to.into())]);
        }
        None
    }

    /// Traduce un messaggio da `from` a `to`.
    pub fn translate(
        &mut self,
        text: &str,
        from: &str,
        to: &str,
    ) -> Result<Translation, TranslateError> {
        if from == to {
            return Ok(Translation {
                text: text.into(),
                quality: Quality::Same,
                pivot: false,
            });
        }
        let route = self
            .route(from, to)
            .ok_or_else(|| TranslateError::Missing(from.into(), to.into()))?;
        let pivot = route.len() > 1;
        let mut out = String::new();
        let mut uncertain = false;
        for (piece, is_text) in split_sentences(text) {
            if !is_text {
                out.push_str(&piece);
                continue;
            }
            let (t, ok) = self.sentence(&piece, &route, to)?;
            uncertain |= !ok;
            out.push_str(&t);
        }
        Ok(Translation {
            text: out,
            quality: if uncertain {
                Quality::Uncertain
            } else {
                Quality::Ok
            },
            pivot,
        })
    }

    /// Una frase: protegge i termini, traduce, rimette i termini. Se il
    /// modello ne perde uno, traduce solo i pezzi di testo libero.
    fn sentence(
        &mut self,
        s: &str,
        route: &[(String, String)],
        to: &str,
    ) -> Result<(String, bool), TranslateError> {
        let from = route.first().map_or("", |(a, _)| a.as_str());
        let p = protect(s, &self.glossary, from, to);
        if p.masked.trim().is_empty() || p.only_terms() {
            return Ok((restore(&p.masked, &p), true));
        }
        let raw = self.run(&p.masked, route)?;
        if let Some(r) = p.restore_checked(&raw) {
            return Ok((r, true));
        }
        // Ripiego: ogni pezzo di testo libero da solo, i termini restano fermi.
        let mut out = String::new();
        for seg in p.segments() {
            match seg {
                protect::Segment::Text(t) if !t.trim().is_empty() => {
                    let lead = &t[..t.len() - t.trim_start().len()];
                    let trail = &t[t.trim_end().len()..];
                    out.push_str(lead);
                    out.push_str(&self.run(t.trim(), route)?);
                    out.push_str(trail);
                }
                protect::Segment::Text(t) => out.push_str(t),
                protect::Segment::Term(t) => out.push_str(t),
            }
        }
        Ok((out, false))
    }

    fn run(&mut self, text: &str, route: &[(String, String)]) -> Result<String, TranslateError> {
        let mut cur = text.to_owned();
        for (a, b) in route {
            let key = (a.clone(), b.clone());
            if !self.engines.contains_key(&key) {
                let dir = self.store.verified_dir(a, b)?;
                let engine = (self.loader)(&dir)?;
                self.engines.insert(key.clone(), engine);
            }
            let engine = self
                .engines
                .get_mut(&key)
                .ok_or_else(|| TranslateError::Missing(a.clone(), b.clone()))?;
            cur = engine.translate(&cur)?;
        }
        Ok(cur)
    }
}

/// Divide in frasi (fine frase o a capo). Restituisce pezzi con `true` per
/// il testo da tradurre e `false` per spazi e a capo da tenere così.
pub fn split_sentences(text: &str) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\n' || c == '\r' {
            if !cur.is_empty() {
                out.push((std::mem::take(&mut cur), true));
            }
            out.push((c.to_string(), false));
            i += 1;
            continue;
        }
        cur.push(c);
        let end = matches!(c, '.' | '!' | '?' | ';')
            && chars.get(i + 1).is_some_and(|n| *n == ' ')
            // «3. passo» o «v. 2»: dopo il punto deve venire una maiuscola.
            && chars
                .get(i + 2)
                .is_some_and(|n| n.is_uppercase() || !c.eq(&'.'));
        if end {
            out.push((std::mem::take(&mut cur), true));
            let mut sp = String::new();
            while chars.get(i + 1).is_some_and(|n| *n == ' ') {
                sp.push(' ');
                i += 1;
            }
            out.push((sp, false));
        }
        i += 1;
    }
    if !cur.is_empty() {
        out.push((cur, true));
    }
    // Spazi iniziali/finali di una frase restano fuori dal modello.
    let mut fixed = Vec::new();
    for (s, t) in out {
        if !t {
            fixed.push((s, false));
            continue;
        }
        let lead = s.len() - s.trim_start().len();
        let trail = s.trim_end().len();
        if lead > 0 {
            fixed.push((s[..lead].to_owned(), false));
        }
        if trail > lead {
            fixed.push((s[lead..trail].to_owned(), true));
        }
        if trail < s.len() && trail >= lead {
            fixed.push((s[trail..].to_owned(), false));
        }
    }
    fixed
}

#[cfg(test)]
mod tests;
