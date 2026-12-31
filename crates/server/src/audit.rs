//! Registro eventi a catena di hash.
//!
//! Ogni riga contiene l'hash della riga precedente: cancellare o modificare una
//! riga rompe la catena e la verifica lo segnala. Formato (una riga per evento):
//! `momento<TAB>evento<TAB>hash precedente<TAB>hash`.
//!
//! Una firma periodica (`registro.firme`) copre numero di eventi e ultimo hash:
//! se qualcuno taglia la coda, l'ultima firma non torna più.

use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::Path;
use ters_industry_core_crypto::{Domain, PublicKey, Signer, SoftKey, hex, sha256};

/// Intervallo predefinito tra due firme della catena (secondi).
pub const SEAL_EVERY: u64 = 15 * 60;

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
    /// Byte già scritti per intero.
    len: u64,
    last: [u8; 32],
}

/// Fin dove è scritto il registro: byte e impronta dell'ultima riga.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Punto {
    len: u64,
    last: [u8; 32],
}

impl AuditLog {
    /// Fin dove è scritto adesso.
    pub fn punto(&self) -> Punto {
        Punto {
            len: self.len,
            last: self.last,
        }
    }

    /// Registro solo in memoria.
    pub fn memory() -> Self {
        AuditLog {
            file: None,
            len: 0,
            last: GENESIS,
        }
    }

    /// Apre il registro su disco dopo averne verificato l'intera catena. Una
    /// coda senza fine riga è una scrittura interrotta (corrente mancata, disco
    /// pieno): viene tolta e restituita, perché chi apre la registri.
    pub fn open(path: &Path) -> Result<(Self, Option<String>), String> {
        let err = |e: std::io::Error| format!("{}: {e}", path.display());
        let mut file = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(path)
            .map_err(err)?;
        let torn = drop_torn_tail(&mut file).map_err(err)?;
        let last = verify(path)?.1;
        let len = file.seek(SeekFrom::End(0)).map_err(err)?;
        Ok((
            AuditLog {
                file: Some(file),
                len,
                last,
            },
            torn,
        ))
    }

    /// Aggiunge un evento e lo forza su disco. Se non riesce, toglie quel che
    /// è stato scritto a metà: la catena resta leggibile.
    pub fn append(&mut self, at: u64, what: &str) -> std::io::Result<()> {
        let what = clean(what);
        let h = link(&self.last, at, &what);
        if let Some(f) = self.file.as_mut() {
            let line = format!("{at}\t{what}\t{}\t{}\n", hex(&self.last), hex(&h));
            f.seek(SeekFrom::Start(self.len))?;
            if let Err(e) = f.write_all(line.as_bytes()).and_then(|()| f.sync_data()) {
                let _ = f.set_len(self.len);
                return Err(e);
            }
            self.len += line.len() as u64;
        }
        self.last = h;
        Ok(())
    }

    /// Ultimo hash della catena.
    pub fn last_hash(&self) -> [u8; 32] {
        self.last
    }
}

/// Toglie dal file la coda dopo l'ultima riga completa e la restituisce.
fn drop_torn_tail(f: &mut File) -> std::io::Result<Option<String>> {
    let mut bytes = Vec::new();
    f.seek(SeekFrom::Start(0))?;
    f.read_to_end(&mut bytes)?;
    let good = bytes.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1);
    if good == bytes.len() {
        return Ok(None);
    }
    f.set_len(good as u64)?;
    f.sync_data()?;
    let tail = String::from_utf8_lossy(&bytes[good..]);
    Ok(Some(clean(&tail).chars().take(300).collect()))
}

/// Una riga del registro, già verificata nella catena.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditEntry {
    /// Momento (secondi Unix).
    pub at: u64,
    /// Testo dell'evento.
    pub what: String,
    /// Hash di questa riga.
    pub hash: [u8; 32],
}

/// Firma periodica della catena.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditSeal {
    /// Momento della firma.
    pub at: u64,
    /// Numero di eventi coperti.
    pub count: usize,
    /// Ultimo hash coperto.
    pub last: [u8; 32],
}

fn seal_message(count: usize, last: &[u8; 32], at: u64) -> Vec<u8> {
    let mut m = Vec::with_capacity(8 + 8 + 32);
    m.extend_from_slice(&(count as u64).to_be_bytes());
    m.extend_from_slice(&at.to_be_bytes());
    m.extend_from_slice(last);
    m
}

/// Legge tutte le righe dopo aver verificato la catena.
pub fn entries(path: &Path) -> Result<Vec<AuditEntry>, String> {
    entries_fino(path, u64::MAX)
}

fn entries_fino(path: &Path, len: u64) -> Result<Vec<AuditEntry>, String> {
    if !path.exists() {
        return Ok(Vec::new());
    }
    let f = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut prev = GENESIS;
    let mut out = Vec::new();
    for (i, line) in BufReader::new(f.take(len)).lines().enumerate() {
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
        out.push(AuditEntry {
            at,
            what: what.to_owned(),
            hash: expected,
        });
    }
    Ok(out)
}

/// Firma lo stato attuale della catena e lo aggiunge a `registro.firme`.
///
/// `punto` dice fin dove leggere: il server può continuare a scrivere mentre si
/// firma. L'ultima riga letta deve essere quella che il server ricorda.
pub fn seal(dir: &Path, punto: &Punto, key: &dyn Signer, at: u64) -> Result<AuditSeal, String> {
    let seals_path = &dir.join("registro.firme");
    let rows = entries_fino(&dir.join("registro.log"), punto.len)?;
    if rows.last().map_or(GENESIS, |e| e.hash) != punto.last {
        return Err("il registro su disco non è quello scritto dal server".into());
    }
    let last = rows.last().map(|e| e.hash).unwrap_or(GENESIS);
    let seal = AuditSeal {
        at,
        count: rows.len(),
        last,
    };
    let sig = key
        .sign(
            Domain::AuditSeal,
            &seal_message(seal.count, &seal.last, seal.at),
        )
        .map_err(|e| e.to_string())?;
    let mut f = OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(seals_path)
        .map_err(|e| format!("{}: {e}", seals_path.display()))?;
    let line = format!(
        "{}\t{}\t{}\t{}\n",
        seal.at,
        seal.count,
        hex(&seal.last),
        hex(&sig)
    );
    drop_torn_tail(&mut f)
        .and_then(|_| f.seek(SeekFrom::End(0)))
        .and_then(|_| f.write_all(line.as_bytes()))
        .and_then(|()| f.sync_data())
        .map_err(|e| e.to_string())?;
    Ok(seal)
}

fn parse_seals(path: &Path) -> Result<Vec<(AuditSeal, Vec<u8>)>, String> {
    if !path.exists() {
        return Ok(Vec::new());
    }
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    // Una coda senza fine riga è una firma interrotta a metà: non vale.
    let text = &text[..text.rfind('\n').map_or(0, |i| i + 1)];
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let parts: Vec<&str> = line.split('\t').collect();
        let [at, count, last, sig] = parts[..] else {
            return Err(format!("firma {}: formato non valido", i + 1));
        };
        let at: u64 = at
            .parse()
            .map_err(|_| format!("firma {}: momento non valido", i + 1))?;
        let count: usize = count
            .parse()
            .map_err(|_| format!("firma {}: conteggio non valido", i + 1))?;
        let last = parse_hash(last).map_err(|e| format!("firma {}: {e}", i + 1))?;
        let sig = parse_hex(sig).map_err(|e| format!("firma {}: {e}", i + 1))?;
        out.push((AuditSeal { at, count, last }, sig));
    }
    Ok(out)
}

fn parse_hex(s: &str) -> Result<Vec<u8>, String> {
    if !s.len().is_multiple_of(2) {
        return Err("esadecimale dispari".into());
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(s.get(i..i + 2).unwrap_or("zz"), 16).map_err(|e| e.to_string()))
        .collect()
}

fn parse_hash(s: &str) -> Result<[u8; 32], String> {
    parse_hex(s)?
        .try_into()
        .map_err(|_| "hash di lunghezza errata".into())
}

/// Verifica catena e firme. Se manca la chiave pubblica, controlla solo la catena.
pub fn verify_with_seals(
    log_path: &Path,
    seals_path: &Path,
    public: Option<&PublicKey>,
) -> Result<(usize, [u8; 32], usize), String> {
    let rows = entries(log_path)?;
    let last = rows.last().map(|e| e.hash).unwrap_or(GENESIS);
    let seals = parse_seals(seals_path)?;
    if let Some(pk) = public {
        for (i, (s, sig)) in seals.iter().enumerate() {
            pk.verify(
                Domain::AuditSeal,
                &seal_message(s.count, &s.last, s.at),
                sig,
            )
            .map_err(|_| format!("firma {}: non valida", i + 1))?;
            if s.count > rows.len() {
                return Err(format!(
                    "firma {}: copre {} eventi, il registro ne ha {}: coda tagliata",
                    i + 1,
                    s.count,
                    rows.len()
                ));
            }
            let expected = if s.count == 0 {
                GENESIS
            } else {
                rows[s.count - 1].hash
            };
            if expected != s.last {
                return Err(format!(
                    "firma {}: l'hash non corrisponde al registro (coda tagliata o riscritta)",
                    i + 1
                ));
            }
        }
    } else if !seals.is_empty() {
        return Err("firme presenti ma manca la chiave pubblica".into());
    }
    Ok((rows.len(), last, seals.len()))
}

/// Esporta registro e firme in un unico file di sola lettura per un controllo.
pub fn export(log_path: &Path, seals_path: &Path, out: &Path) -> Result<(), String> {
    let log = if log_path.exists() {
        std::fs::read(log_path).map_err(|e| format!("{}: {e}", log_path.display()))?
    } else {
        Vec::new()
    };
    let seals = if seals_path.exists() {
        std::fs::read(seals_path).map_err(|e| format!("{}: {e}", seals_path.display()))?
    } else {
        Vec::new()
    };
    let mut body = Vec::new();
    body.extend_from_slice(b"TERS-INDUSTRY-REGISTRO-EXPORT\n");
    body.extend_from_slice(
        format!("eventi {}\n", log.iter().filter(|b| **b == b'\n').count()).as_bytes(),
    );
    body.extend_from_slice(b"--- registro.log ---\n");
    body.extend_from_slice(&log);
    if !log.ends_with(b"\n") && !log.is_empty() {
        body.push(b'\n');
    }
    body.extend_from_slice(b"--- registro.firme ---\n");
    body.extend_from_slice(&seals);
    std::fs::write(out, body).map_err(|e| format!("{}: {e}", out.display()))
}

/// Carica la chiave privata delle firme (file di sviluppo).
pub fn load_seal_key(path: &Path) -> Result<SoftKey, String> {
    ters_industry_core_crypto::restrict_secret_file(path)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let secret = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    SoftKey::from_secret(&secret).map_err(|e| e.to_string())
}

/// Carica la chiave pubblica delle firme.
pub fn load_seal_public(path: &Path) -> Result<PublicKey, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    PublicKey::from_sec1(&bytes).map_err(|e| e.to_string())
}

/// Crea la coppia di sviluppo se manca. Restituisce i percorsi (privata, pubblica).
pub fn ensure_dev_seal_key(dir: &Path) -> Result<(std::path::PathBuf, std::path::PathBuf), String> {
    let key_path = dir.join("firme-registro.key");
    let pub_path = dir.join("firme-registro.pub");
    if !key_path.exists() {
        let key = SoftKey::generate().map_err(|e| e.to_string())?;
        ters_industry_core_crypto::write_secret_file(&key_path, &key.secret())
            .map_err(|e| e.to_string())?;
        std::fs::write(&pub_path, key.public_key().to_sec1()).map_err(|e| e.to_string())?;
    } else if !pub_path.exists() {
        let key = load_seal_key(&key_path)?;
        std::fs::write(&pub_path, key.public_key().to_sec1()).map_err(|e| e.to_string())?;
    }
    Ok((key_path, pub_path))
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
            "ters-industry-audit-{}",
            hex(&ters_industry_core_crypto::random_nonce().unwrap())
        ));
        std::fs::create_dir_all(&d).unwrap();
        d.join("registro.log")
    }

    #[test]
    fn catena_valida_e_ripresa() {
        let p = tmp();
        let mut a = AuditLog::open(&p).unwrap().0;
        a.append(1, "primo").unwrap();
        a.append(2, "secondo\tcon tab").unwrap();
        drop(a);
        let mut a = AuditLog::open(&p).unwrap().0;
        a.append(3, "terzo").unwrap();
        assert_eq!(verify(&p).unwrap().0, 3);
    }

    #[test]
    fn modifica_scoperta() {
        let p = tmp();
        let mut a = AuditLog::open(&p).unwrap().0;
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
        let mut a = AuditLog::open(&p).unwrap().0;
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

    #[test]
    fn firma_scopre_coda_tagliata() {
        let p = tmp();
        let dir = p.parent().unwrap();
        let seals = dir.join("registro.firme");
        let mut a = AuditLog::open(&p).unwrap().0;
        a.append(1, "uno").unwrap();
        a.append(2, "due").unwrap();
        a.append(3, "tre").unwrap();
        let punto = a.punto();
        drop(a);
        let key = SoftKey::generate().unwrap();
        seal(dir, &punto, &key, 10).unwrap();
        verify_with_seals(&p, &seals, Some(&key.public_key())).unwrap();
        let text = std::fs::read_to_string(&p).unwrap();
        let kept: Vec<&str> = text.lines().take(2).collect();
        std::fs::write(&p, kept.join("\n") + "\n").unwrap();
        let err = verify_with_seals(&p, &seals, Some(&key.public_key())).unwrap_err();
        assert!(err.contains("coda tagliata"), "{err}");
    }
}
