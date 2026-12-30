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
    let (y, m, d, hh, mm, ss, scarto) = locale(at);
    let week = settimana_iso(y, m, d);
    let giorno = format!("{y:04}-{m:02}-{d:02}");
    let ora = format!(
        "{giorno} {hh:02}:{mm:02}:{ss:02} {}",
        formato_scarto(scarto)
    );
    let path = percorso_giorno(dati, y, m, d, week);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let prev = if path.is_file() && std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0) > 0 {
        ultima_impronta(&path)?
    } else {
        impronta_giorno_prima(dati, y, m, d)?
    };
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

fn percorso_giorno(dati: &Path, y: i32, m: u32, d: u32, week: u32) -> PathBuf {
    let giorno = format!("{y:04}-{m:02}-{d:02}");
    radice(dati)
        .join(format!("{y:04}"))
        .join(MESI[(m - 1) as usize])
        .join(format!("settimana-{week:02}"))
        .join(format!("{giorno}.txt"))
}

fn impronta_giorno_prima(dati: &Path, y: i32, m: u32, d: u32) -> Result<String, String> {
    let mut days = a_giorni(y, m, d) - 1;
    for _ in 0..4000 {
        if days < 0 {
            break;
        }
        let (py, pm, pd) = da_giorni(days);
        let week = settimana_iso(py, pm, pd);
        let path = percorso_giorno(dati, py, pm, pd, week);
        if path.is_file() {
            return ultima_impronta(&path);
        }
        days -= 1;
    }
    Ok("0".repeat(64))
}

/// Data e ora locali per le finestre: `30/12/2026 14:05`.
pub fn data_ora(at: u64) -> String {
    let (y, m, d, h, min, _, _) = locale(at);
    format!("{d:02}/{m:02}/{y} {h:02}:{min:02}")
}

fn formato_scarto(secondi: i32) -> String {
    let segno = if secondi < 0 { '-' } else { '+' };
    let abs = secondi.unsigned_abs();
    format!("{segno}{:02}:{:02}", abs / 3600, (abs % 3600) / 60)
}

fn locale(at: u64) -> (i32, u32, u32, u32, u32, u32, i32) {
    let scarto = time::UtcOffset::current_local_offset()
        .map(|o| o.whole_seconds())
        .unwrap_or(0);
    let local = at as i64 + i64::from(scarto);
    let days = local.div_euclid(86_400);
    let rem = local.rem_euclid(86_400) as u32;
    let (y, m, d) = da_giorni(days);
    (y, m, d, rem / 3600, (rem % 3600) / 60, rem % 60, scarto)
}

/// Verifica tutti i file. Torna la prima riga alterata.
pub fn verifica(dati: &Path) -> Result<usize, String> {
    let root = radice(dati);
    if !root.is_dir() {
        return Ok(0);
    }
    let mut files = Vec::new();
    raccogli(&root, &mut files)?;
    files.sort();
    let mut n = 0;
    let mut prev = "0".repeat(64);
    for path in files {
        prev = verifica_file(&path, &mut n, &prev)?;
    }
    Ok(n)
}

fn raccogli(dir: &Path, files: &mut Vec<PathBuf>) -> Result<(), String> {
    for e in std::fs::read_dir(dir).map_err(|e| e.to_string())? {
        let e = e.map_err(|e| e.to_string())?;
        let p = e.path();
        if p.is_dir() {
            raccogli(&p, files)?;
        } else if p.extension().and_then(|s| s.to_str()) == Some("txt") {
            files.push(p);
        }
    }
    Ok(())
}

fn verifica_file(path: &Path, n: &mut usize, inizio: &str) -> Result<String, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let mut prev = inizio.to_string();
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
    Ok(prev)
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

/// Toglie solo il dato riservato: il codice di assistenza e i percorsi.
/// Le altre parole restano, perché dicono che cosa è successo e perché.
fn pulisci(what: &str) -> String {
    let grezzo = what.replace(['\n', '\r', '|'], " ");
    let mut parole: Vec<String> = Vec::new();
    let mut dopo_codice = false;
    for parola in grezzo.split_whitespace() {
        // Forme «codice=ABCD1234» e «codice:ABCD1234».
        if let Some((nome, valore)) = parola.split_once(['=', ':'])
            && nome.eq_ignore_ascii_case("codice")
            && sembra_codice(valore)
        {
            parole.push(format!("{nome} [riservato]"));
            dopo_codice = true;
        } else if dopo_codice && sembra_codice(parola) {
            // Il codice può essere scritto a gruppi: si toglie ogni gruppo.
            if parole.last().is_none_or(|p| !p.ends_with("[riservato]")) {
                parole.push("[riservato]".into());
            }
        } else if sembra_percorso(parola) {
            parole.push("[riservato]".into());
            dopo_codice = false;
        } else {
            dopo_codice = parola
                .trim_end_matches([':', '='])
                .eq_ignore_ascii_case("codice");
            parole.push(parola.to_string());
        }
    }
    let mut out = parole.join(" ");
    if out.is_empty() {
        out.push_str("evento");
    }
    tronca_caratteri(&mut out, 240);
    out
}

/// Un gruppo di codice: solo maiuscole e cifre, almeno quattro.
fn sembra_codice(parola: &str) -> bool {
    let p = parola.trim_matches([',', '.', ';', '(', ')', '«', '»']);
    p.len() >= 4
        && p.chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '-')
}

fn sembra_percorso(parola: &str) -> bool {
    let low = parola.to_lowercase();
    low.contains('\\')
        || low.starts_with('/')
        || low.matches('/').count() > 1
        || low.contains(".cert")
        || low.contains(".key")
}

fn tronca_caratteri(s: &mut String, max: usize) {
    if s.len() <= max {
        return;
    }
    let mut end = max;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    s.truncate(end);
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
        let capodanno = 1_767_268_800; // 2026-01-01 12:00:00 UTC
        scrivi(&dir, capodanno, "centralino avviato").unwrap();
        let p = radice(&dir)
            .join("2026")
            .join("01-gennaio")
            .join("settimana-01")
            .join("2026-01-01.txt");
        assert!(p.is_file(), "{}", p.display());
        assert_eq!(verifica(&dir).unwrap(), 1);
        scrivi(&dir, 1_767_009_600, "centralino avviato").unwrap();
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
        scrivi(&dir, 1_767_268_800, "blocco: MAC-1 (IT)").unwrap();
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
        scrivi(&dir, 1_767_268_800, "codice ABCD1234").unwrap();
        scrivi(&dir, 1_767_268_800, "file /tmp/segreto").unwrap();
        assert_eq!(verifica(&dir).unwrap(), 2);
        let testo = leggi_giorno(&dir, "2026-01-01");
        assert!(testo.contains("codice [riservato]"), "{testo}");
        assert!(!testo.contains("ABCD1234"), "{testo}");
        assert!(testo.contains("[riservato]"), "{testo}");
        assert!(!testo.contains("/tmp/segreto"), "{testo}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn il_motivo_resta_e_il_codice_no() {
        assert_eq!(
            pulisci("RIFIUTO registrazione codice: codice non valido"),
            "RIFIUTO registrazione codice: codice non valido"
        );
        assert_eq!(
            pulisci("codice registrato: MAC-0001"),
            "codice registrato: MAC-0001"
        );
        assert_eq!(
            pulisci("lettura codice K7P4 M2QX"),
            "lettura codice [riservato]"
        );
        assert_eq!(
            pulisci("codice: K7P4M2QX scaduto"),
            "codice: [riservato] scaduto"
        );
        assert_eq!(pulisci("codice=K7P4 M2QX"), "codice [riservato]");
        assert_eq!(
            pulisci("blocco: Rossi S/N (IT)"),
            "blocco: Rossi S/N (IT)",
            "una barra in un nome non è un percorso"
        );
        assert_eq!(pulisci(r"copia C:\\Dati\\copia.db"), "copia [riservato]");
    }

    fn leggi_giorno(dir: &Path, giorno: &str) -> String {
        let mut visto = String::new();
        fn walk(p: &Path, giorno: &str, out: &mut String) {
            let Ok(rd) = std::fs::read_dir(p) else {
                return;
            };
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(&p, giorno, out);
                } else if p.file_name().and_then(|s| s.to_str()) == Some(&format!("{giorno}.txt")) {
                    out.push_str(&std::fs::read_to_string(&p).unwrap_or_default());
                }
            }
        }
        walk(&radice(dir), giorno, &mut visto);
        visto
    }

    #[test]
    fn tronca_non_spezza_un_carattere() {
        let mut s = "à".repeat(200);
        tronca_caratteri(&mut s, 240);
        assert!(s.is_char_boundary(s.len()));
        assert!(s.len() <= 240);
        assert!(s.chars().all(|c| c == 'à'));
    }

    #[test]
    fn giorno_nuovo_si_collega_al_precedente() {
        let dir =
            std::env::temp_dir().join(format!("ters-industry-log-cat-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        scrivi(&dir, 1_767_009_600, "primo giorno").unwrap();
        scrivi(&dir, 1_767_268_800, "secondo giorno").unwrap();
        assert_eq!(verifica(&dir).unwrap(), 2);
        let secondo = leggi_giorno(&dir, "2026-01-01");
        let primo = leggi_giorno(&dir, "2025-12-29");
        let impronta_prima = primo.lines().last().unwrap().rsplit(" | ").next().unwrap();
        assert!(secondo.contains(impronta_prima), "{secondo}");
        assert!(secondo.contains('+') || secondo.contains('-'), "{secondo}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
