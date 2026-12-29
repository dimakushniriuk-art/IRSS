//! Log giornaliero TERS Industry: un file al giorno, catena di impronte.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};

use ters_industry_core_crypto::{hex, sha256};

const MESI: [&str; 12] = [
    "01-gennaio",
    "02-febbraio",
    "03-marzo",
    "04-aprile",
    "05-maggio",
    "06-giugno",
    "07-luglio",
    "08-agosto",
    "09-settembre",
    "10-ottobre",
    "11-novembre",
    "12-dicembre",
];

/// Radice del log giornaliero nella cartella dati.
pub fn radice(dati: &Path) -> PathBuf {
    dati.join("TERS Industry Log")
}

/// Scrive una riga nel file del giorno. Una settimana a cavallo sta in entrambi i mesi.
pub fn scrivi(dati: &Path, at: u64, what: &str) -> Result<(), String> {
    let testo = pulisci(what);
    if testo.is_empty() {
        return Ok(());
    }
    let (y, m, d, hh, mm, ss) = civile(at);
    let week = settimana_iso(y, m, d);
    let giorno = format!("{y:04}-{m:02}-{d:02}");
    let ora = format!("{giorno} {hh:02}:{mm:02}:{ss:02} UTC");
    let mese = MESI[(m - 1) as usize];
    let dir = radice(dati)
        .join(format!("{y:04}"))
        .join(mese)
        .join(format!("settimana-{week:02}"));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!("{giorno}.txt"));
    let prev = ultima_impronta(&path)?;
    let riga_base = format!("{ora} | {testo} | {prev}");
    let impronta = hex(&sha256(riga_base.as_bytes()));
    let mut f = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|e| e.to_string())?;
    writeln!(f, "{riga_base} | {impronta}").map_err(|e| e.to_string())?;
    Ok(())
}

/// Verifica tutti i file. Torna la prima riga alterata.
pub fn verifica(dati: &Path) -> Result<usize, String> {
    let root = radice(dati);
    if !root.is_dir() {
        return Ok(0);
    }
    let mut n = 0;
    verifica_dir(&root, &mut n)?;
    Ok(n)
}

fn verifica_dir(dir: &Path, n: &mut usize) -> Result<(), String> {
    for e in std::fs::read_dir(dir).map_err(|e| e.to_string())? {
        let e = e.map_err(|e| e.to_string())?;
        let p = e.path();
        if p.is_dir() {
            verifica_dir(&p, n)?;
        } else if p.extension().and_then(|s| s.to_str()) == Some("txt") {
            verifica_file(&p, n)?;
        }
    }
    Ok(())
}

fn verifica_file(path: &Path, n: &mut usize) -> Result<(), String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let mut prev = "0".repeat(64);
    for (i, line) in text.lines().enumerate() {
        let parts: Vec<&str> = line.split(" | ").collect();
        let [ora, what, p, h] = parts[..] else {
            return Err(format!(
                "TERS Industry: riga {} alterata in {}. / TERS Industry: line {} altered.",
                i + 1,
                path.display(),
                i + 1
            ));
        };
        if p != prev {
            return Err(format!(
                "TERS Industry: prima riga alterata: {} riga {}. / TERS Industry: first altered line: {} line {}.",
                path.display(),
                i + 1,
                path.display(),
                i + 1
            ));
        }
        let base = format!("{ora} | {what} | {p}");
        let atteso = hex(&sha256(base.as_bytes()));
        if atteso != h {
            return Err(format!(
                "TERS Industry: prima riga alterata: {} riga {}. / TERS Industry: first altered line: {} line {}.",
                path.display(),
                i + 1,
                path.display(),
                i + 1
            ));
        }
        prev = h.to_string();
        *n += 1;
    }
    Ok(())
}

fn ultima_impronta(path: &Path) -> Result<String, String> {
    if !path.is_file() {
        return Ok("0".repeat(64));
    }
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let Some(last) = text.lines().last() else {
        return Ok("0".repeat(64));
    };
    last.rsplit(" | ")
        .next()
        .map(str::to_string)
        .ok_or_else(|| "log giornaliero: riga senza impronta".into())
}

fn pulisci(what: &str) -> String {
    let mut out = what.replace(['\n', '\r', '|'], " ");
    let lower = out.to_lowercase();
    if lower.contains("codice")
        || lower.contains(".cert")
        || lower.contains(".key")
        || lower.contains('/')
        || lower.contains('\\')
        || lower.contains("schermo")
        || lower.contains("chat")
    {
        return String::new();
    }
    if out.len() > 240 {
        out.truncate(240);
    }
    out
}

fn civile(at: u64) -> (i32, u32, u32, u32, u32, u32) {
    let days = (at / 86_400) as i64;
    let rem = (at % 86_400) as u32;
    let (y, m, d) = da_giorni(days);
    (y, m, d, rem / 3600, (rem % 3600) / 60, rem % 60)
}

fn da_giorni(days: i64) -> (i32, u32, u32) {
    // Algoritmo civile da giorni Unix.
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y as i32, m as u32, d as u32)
}

fn giorno_settimana(y: i32, m: u32, d: u32) -> u32 {
    // 0 lunedì … 6 domenica. 1970-01-01 = giovedì = 3.
    let days = a_giorni(y, m, d);
    ((days + 3).rem_euclid(7)) as u32
}

fn a_giorni(y: i32, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y } as i64;
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp as u64 + 2) / 5 + d as u64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe as i64 - 719_468
}

fn settimana_iso(y: i32, m: u32, d: u32) -> u32 {
    let days = a_giorni(y, m, d);
    let wd = giorno_settimana(y, m, d);
    let thursday = days - wd as i64 + 3;
    let (ty, _, _) = da_giorni(thursday);
    let jan4 = a_giorni(ty, 1, 4);
    let wd4 = giorno_settimana(ty, 1, 4);
    let week1_monday = jan4 - wd4 as i64;
    ((thursday - week1_monday) / 7 + 1) as u32
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn settimana_a_cavallo_sta_nel_mese_del_giorno() {
        let dir = std::env::temp_dir().join(format!("ters-industry-log-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // 2026-01-01 è giovedì, settimana 1, iniziata il 2025-12-29.
        let capodanno = 1_767_225_600; // 2026-01-01 00:00:00 UTC
        scrivi(&dir, capodanno, "centralino avviato").unwrap();
        let p = radice(&dir)
            .join("2026")
            .join("01-gennaio")
            .join("settimana-01")
            .join("2026-01-01.txt");
        assert!(p.is_file(), "{}", p.display());
        assert_eq!(verifica(&dir).unwrap(), 1);
        scrivi(&dir, 1_766_966_400, "centralino avviato").unwrap();
        let dicembre = radice(&dir)
            .join("2025")
            .join("12-dicembre")
            .join("settimana-01")
            .join("2025-12-29.txt");
        assert!(dicembre.is_file(), "{}", dicembre.display());
        assert!(p.is_file());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn riga_alterata_si_vede() {
        let dir =
            std::env::temp_dir().join(format!("ters-industry-log-alt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        scrivi(&dir, 1_767_225_600, "blocco: MAC-1 (IT)").unwrap();
        let p = radice(&dir)
            .join("2026")
            .join("01-gennaio")
            .join("settimana-01")
            .join("2026-01-01.txt");
        let mut t = std::fs::read_to_string(&p).unwrap();
        t = t.replace("MAC-1", "MAC-2");
        std::fs::write(&p, t).unwrap();
        let err = verifica(&dir).unwrap_err();
        assert!(err.contains("prima riga alterata"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn codice_e_percorso_non_si_scrivono() {
        let dir = std::env::temp_dir().join(format!("ters-industry-log-no-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        scrivi(&dir, 1_767_225_600, "codice ABCD1234").unwrap();
        scrivi(&dir, 1_767_225_600, "file /tmp/segreto").unwrap();
        assert_eq!(verifica(&dir).unwrap(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
