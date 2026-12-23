//! Termini protetti: codici, numeri con unità, sigle, percorsi, indirizzi,
//! testo tra virgolette e termini del glossario non passano dal modello.
//! Al loro posto il modello vede un segnaposto (`ZQ0`, `ZQ1`, ...); dopo la
//! traduzione si controlla che ogni segnaposto sia tornato una volta sola.

use crate::Glossary;
use regex::Regex;
use std::sync::OnceLock;

fn protected_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        let parts = [
            r"https?://\S+",
            r"[\w.+-]+@[\w-]+\.[\w.-]+",
            r"[A-Za-z]:\\\S*",
            r"/[\w.\-]+(?:/[\w.\-]+)+",
            r"\d{1,3}(?:\.\d{1,3}){3}(?::\d+)?",
            r#""[^"\n]*"|«[^»\n]*»|`[^`\n]*`"#,
            // Segno e confronto fanno parte del valore: «-5 °C» e «≥ 6 bar»
            // senza il segno sono un'altra istruzione.
            concat!(
                r"(?:[≥≤<>≈±]\s?[-−+]?|\B[-−+])?\d+(?:[.,]\d+)*",
                r"(?:\s?%|\s?°[CF]|\s?(?:m³/h|m3/h|kg/h|l/min|l/h|mm/s|m/s|kWh|kVA|kHz|MHz|",
                r"VDC|VAC|Vdc|Vac|mbar|MPa|kPa|Pa|bar|psi|rpm|mA|µA|μA|mV|kV|kW|MW|kΩ|MΩ|Ω|",
                r"Hz|Nm|kN|kg|mg|mm|cm|km|µm|μm|ms|min|ml|N|V|A|W|K|g|m|s|h|l)\b)?",
            ),
            r"\b[\p{L}\d]*\d[\p{L}\d]*(?:[-_/.:][\p{L}\d]+)*\b",
            r"\b\p{Lu}{2,}[\p{Lu}\d_-]*\b",
        ];
        #[allow(clippy::expect_used)]
        Regex::new(&parts.join("|")).expect("espressione dei termini protetti")
    })
}

fn placeholder_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    #[allow(clippy::expect_used)]
    RE.get_or_init(|| Regex::new(r"ZQ(\d+)").expect("segnaposto"))
}

/// Pezzo di una frase.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Segment {
    /// Testo libero, da tradurre.
    Text(String),
    /// Termine protetto: testo da mettere nella traduzione.
    Term(String),
}

/// Frase con i termini protetti sostituiti dai segnaposto.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Protected {
    /// Testo per il modello.
    pub masked: String,
    segments: Vec<Segment>,
}

impl Protected {
    /// I pezzi, in ordine.
    pub fn segments(&self) -> &[Segment] {
        &self.segments
    }

    fn terms(&self) -> Vec<&str> {
        self.segments
            .iter()
            .filter_map(|s| match s {
                Segment::Term(t) => Some(t.as_str()),
                Segment::Text(_) => None,
            })
            .collect()
    }

    /// Vero se non c'è testo libero da tradurre (solo termini e segni).
    pub fn only_terms(&self) -> bool {
        self.segments.iter().all(|s| match s {
            Segment::Text(t) => !t.chars().any(char::is_alphabetic),
            Segment::Term(_) => true,
        })
    }

    /// Rimette i termini nella traduzione solo se **ogni** segnaposto è
    /// tornato esattamente una volta e non ne compaiono di inventati.
    pub fn restore_checked(&self, translated: &str) -> Option<String> {
        let n = self.terms().len();
        let mut seen = vec![0u32; n];
        for c in placeholder_re().captures_iter(translated) {
            let i: usize = c.get(1)?.as_str().parse().ok()?;
            *seen.get_mut(i)? += 1;
        }
        if seen.iter().any(|x| *x != 1) {
            return None;
        }
        Some(restore(translated, self))
    }
}

/// Sostituisce i segnaposto con i termini (senza controlli).
pub fn restore(text: &str, p: &Protected) -> String {
    let terms = p.terms();
    placeholder_re()
        .replace_all(text, |c: &regex::Captures<'_>| {
            c.get(1)
                .and_then(|m| m.as_str().parse::<usize>().ok())
                .and_then(|i| terms.get(i))
                .map_or_else(|| c[0].to_owned(), |t| (*t).to_owned())
        })
        .into_owned()
}

/// Protegge i termini di una frase. `from` e `to` sono le lingue di partenza e
/// di arrivo (per il glossario).
pub fn protect(text: &str, glossary: &Glossary, from: &str, to: &str) -> Protected {
    // 1. Glossario.
    let mut first: Vec<Segment> = Vec::new();
    let mut rest = text;
    while let Some((start, end, out)) = glossary.find(rest, from, to) {
        if start > 0 {
            first.push(Segment::Text(rest[..start].to_owned()));
        }
        first.push(Segment::Term(out));
        rest = &rest[end..];
    }
    if !rest.is_empty() {
        first.push(Segment::Text(rest.to_owned()));
    }
    // 2. Codici, numeri, sigle, percorsi...
    let mut segments = Vec::new();
    for seg in first {
        match seg {
            Segment::Text(t) => {
                let mut last = 0;
                for m in protected_re().find_iter(&t) {
                    if m.start() > last {
                        segments.push(Segment::Text(t[last..m.start()].to_owned()));
                    }
                    segments.push(Segment::Term(m.as_str().to_owned()));
                    last = m.end();
                }
                if last < t.len() {
                    segments.push(Segment::Text(t[last..].to_owned()));
                }
            }
            term => segments.push(term),
        }
    }
    let mut masked = String::new();
    let mut n = 0;
    for s in &segments {
        match s {
            Segment::Text(t) => masked.push_str(t),
            Segment::Term(_) => {
                masked.push_str(&format!("ZQ{n}"));
                n += 1;
            }
        }
    }
    Protected { masked, segments }
}
