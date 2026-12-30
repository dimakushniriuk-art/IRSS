//! Cronologia delle sessioni sul PC del tecnico: solo da leggere (per
//! ricollegarsi serve sempre un codice nuovo del cliente). Una riga per
//! sessione o richiesta, campi separati da tabulazioni, nel file
//! `cronologia-sessioni-…txt` della cartella dei file ricevuti. Ogni persona ha
//! il suo file: con un'altra chiave non si vedono i clienti di un collega.

use std::io::Write;
use std::path::{Path, PathBuf};
use ters_industry_ui_common::lingua::{t, tm};

/// Esito, per il colore del pallino.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Sessione chiusa normalmente.
    Ok,
    /// Chiusa per un motivo da notare (chiave tolta, rete).
    Warning,
    /// Rifiutata, scaduta, errore.
    Failed,
}

impl Outcome {
    fn code(self) -> &'static str {
        match self {
            Outcome::Ok => "ok",
            Outcome::Warning => "attenzione",
            Outcome::Failed => "fallita",
        }
    }

    fn parse(s: &str) -> Option<Self> {
        match s {
            "ok" => Some(Outcome::Ok),
            "attenzione" => Some(Outcome::Warning),
            "fallita" => Some(Outcome::Failed),
            _ => None,
        }
    }
}

/// Una voce della cronologia.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Inizio (secondi Unix).
    pub when: u64,
    /// Cliente (vuoto se la sessione non è partita).
    pub customer: String,
    /// Macchina.
    pub machine: String,
    /// Durata in secondi (0 se non è partita).
    pub seconds: u64,
    /// Permessi concessi, in breve.
    pub perms: String,
    /// Come è finita.
    pub result: String,
    /// Esito.
    pub outcome: Outcome,
}

fn clean(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .trim()
        .to_string()
}

impl Entry {
    fn to_line(&self) -> String {
        format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            self.when,
            clean(&self.customer),
            clean(&self.machine),
            self.seconds,
            clean(&self.perms),
            self.outcome.code(),
            clean(&self.result)
        )
    }

    fn parse(line: &str) -> Option<Self> {
        let f: Vec<&str> = line.split('\t').collect();
        let [when, customer, machine, seconds, perms, outcome, result] = f.as_slice() else {
            return None;
        };
        Some(Entry {
            when: when.parse().ok()?,
            customer: (*customer).into(),
            machine: (*machine).into(),
            seconds: seconds.parse().ok()?,
            perms: (*perms).into(),
            outcome: Outcome::parse(outcome)?,
            result: (*result).into(),
        })
    }
}

/// Percorso del file di questa persona nella cartella indicata. `who` è
/// l'identificativo stabile del certificato, non il nome: due omonimi restano
/// divisi e un rinnovo tiene la cronologia.
pub fn path(dir: &Path, who: &str) -> PathBuf {
    let id = ters_industry_core_crypto::hex(&ters_industry_core_crypto::sha256(who.as_bytes()));
    dir.join(format!("cronologia-sessioni-{}.txt", &id[..16]))
}

/// Aggiunge una voce (errori ignorati: la cronologia è solo un aiuto).
pub fn append(dir: &Path, who: &str, e: &Entry) {
    let _ = std::fs::create_dir_all(dir);
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path(dir, who))
    {
        let _ = f.write_all(e.to_line().as_bytes());
    }
}

/// Ultime `n` voci, la più recente per prima; righe illeggibili saltate.
pub fn recent(dir: &Path, who: &str, n: usize) -> Vec<Entry> {
    let text = std::fs::read_to_string(path(dir, who)).unwrap_or_default();
    let mut v: Vec<Entry> = text.lines().filter_map(Entry::parse).collect();
    v.reverse();
    v.truncate(n);
    v
}

/// «just now», «12 min ago», «3 hours ago», «yesterday», «5 days ago».
pub fn ago(when: u64, now: u64) -> String {
    let s = now.saturating_sub(when);
    match s {
        0..=59 => t("just now").into(),
        60..=3599 => tm(&format!("{} min ago", s / 60)),
        3600..=86_399 => {
            let h = s / 3600;
            if h == 1 {
                t("1 hour ago").into()
            } else {
                tm(&format!("{h} hours ago"))
            }
        }
        86_400..=172_799 => "yesterday".into(),
        _ => tm(&format!("{} days ago", s / 86_400)),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn e(when: u64, customer: &str, outcome: Outcome) -> Entry {
        Entry {
            when,
            customer: customer.into(),
            machine: "MAC-0001".into(),
            seconds: 754,
            perms: "comando".into(),
            result: "chiusa\tcon\nritorni".into(),
            outcome,
        }
    }

    #[test]
    fn scrive_e_rilegge_le_ultime() {
        let d = tempfile::tempdir().unwrap();
        append(d.path(), "a", &e(1, "Uno", Outcome::Ok));
        append(d.path(), "a", &e(2, "Due", Outcome::Failed));
        std::fs::OpenOptions::new()
            .append(true)
            .open(path(d.path(), "a"))
            .unwrap()
            .write_all(b"riga rotta\n")
            .unwrap();
        append(d.path(), "a", &e(3, "Tre", Outcome::Warning));
        let r = recent(d.path(), "a", 2);
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].customer, "Tre");
        assert_eq!(r[0].result, "chiusa con ritorni");
        assert_eq!(r[1].outcome, Outcome::Failed);
        assert!(recent(Path::new("/non/esiste"), "a", 5).is_empty());
        let saved = std::fs::read_to_string(path(d.path(), "a")).unwrap();
        assert!(!saved.contains("K7M4"));
        assert_eq!(saved.lines().next().unwrap().split('\t').count(), 7);
    }

    #[test]
    fn ogni_chiave_vede_solo_la_sua_cronologia() {
        let d = tempfile::tempdir().unwrap();
        append(d.path(), "persona-1", &e(1, "Rossi", Outcome::Ok));
        assert_eq!(recent(d.path(), "persona-1", 5).len(), 1);
        assert!(recent(d.path(), "persona-2", 5).is_empty());
        let nome = path(d.path(), "persona-1");
        assert!(!nome.to_string_lossy().contains("persona"));
    }

    #[test]
    fn tempo_trascorso() {
        assert_eq!(ago(100, 130), "just now");
        assert_eq!(ago(0, 720), "12 min ago");
        assert_eq!(ago(0, 3600), "1 hour ago");
        assert_eq!(ago(0, 7300), "2 hours ago");
        assert_eq!(ago(0, 90_000), "yesterday");
        assert_eq!(ago(0, 432_000), "5 days ago");
    }
}
