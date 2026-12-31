//! Biglietto di ripresa dopo riavvio: firmato, legato, monouso, 10 minuti.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use ters_industry_core_crypto::{Domain, Signer, sha256};

/// Durata del biglietto, in secondi.
pub const RIPRESA_SECS: u64 = 600;

/// Contenuto firmato del biglietto.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Biglietto {
    /// Seriale della chiave macchina.
    pub macchina: String,
    /// Sessione del tecnico che ha riavviato.
    pub sessione: String,
    /// Seriale della chiave del tecnico.
    pub tecnico: String,
    /// Scadenza Unix.
    pub scadenza: u64,
    /// Numero usa-e-getta.
    pub nonce: [u8; 16],
}

/// Errori del biglietto. Ogni rifiuto chiede un nuovo consenso.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BigliettoErrore {
    /// File assente o illeggibile.
    Assente,
    /// Firma o formato non validi.
    Alterato,
    /// Scaduto.
    Scaduto,
    /// Già usato.
    Usato,
    /// Altro tecnico o altra macchina.
    Altro,
    /// Chiave macchina assente.
    Chiave,
}

fn ora() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn corpo(b: &Biglietto) -> Result<Vec<u8>, BigliettoErrore> {
    let mut out = Vec::new();
    ciborium::into_writer(b, &mut out).map_err(|_| BigliettoErrore::Alterato)?;
    Ok(out)
}

/// Crea e firma un biglietto. Senza chiave non si scrive.
pub fn crea(
    key: &dyn Signer,
    macchina: &str,
    sessione: &str,
    tecnico: &str,
    nonce: [u8; 16],
) -> Result<Vec<u8>, BigliettoErrore> {
    if macchina.is_empty() || sessione.is_empty() || tecnico.is_empty() {
        return Err(BigliettoErrore::Alterato);
    }
    let b = Biglietto {
        macchina: macchina.into(),
        sessione: sessione.into(),
        tecnico: tecnico.into(),
        scadenza: ora().saturating_add(RIPRESA_SECS),
        nonce,
    };
    let body = corpo(&b)?;
    let firma = key
        .sign(Domain::ResumeTicket, &body)
        .map_err(|_| BigliettoErrore::Chiave)?;
    let mut out = body;
    out.extend_from_slice(&firma);
    Ok(out)
}

fn apri(key: &dyn Signer, blob: &[u8]) -> Result<Biglietto, BigliettoErrore> {
    if blob.len() < 65 {
        return Err(BigliettoErrore::Alterato);
    }
    let (body, firma) = blob.split_at(blob.len() - 64);
    key.public_key()
        .verify(Domain::ResumeTicket, body, firma)
        .map_err(|_| BigliettoErrore::Alterato)?;
    ciborium::from_reader(body).map_err(|_| BigliettoErrore::Alterato)
}

/// Verifica senza consumare. Chiave assente, scaduto, altro tecnico: si nega.
pub fn verifica(
    key: Option<&dyn Signer>,
    blob: &[u8],
    macchina: &str,
    tecnico: &str,
    usato: bool,
) -> Result<Biglietto, BigliettoErrore> {
    let Some(key) = key else {
        return Err(BigliettoErrore::Chiave);
    };
    if usato {
        return Err(BigliettoErrore::Usato);
    }
    let b = apri(key, blob)?;
    if ora() > b.scadenza {
        return Err(BigliettoErrore::Scaduto);
    }
    if b.macchina != macchina || b.tecnico != tecnico {
        return Err(BigliettoErrore::Altro);
    }
    Ok(b)
}

/// Cifra il biglietto firmato per la chiave macchina.
pub fn cifra(
    key: &ters_industry_core_crypto::SoftKey,
    blob: &[u8],
) -> Result<Vec<u8>, BigliettoErrore> {
    ters_industry_core_crypto::seal_to(&key.public_key(), b"TERS-biglietto", blob)
        .map_err(|_| BigliettoErrore::Alterato)
}

/// Apre il biglietto cifrato. Chiave sbagliata: alterato.
pub fn decifra(
    key: &ters_industry_core_crypto::SoftKey,
    blob: &[u8],
) -> Result<Vec<u8>, BigliettoErrore> {
    ters_industry_core_crypto::open_sealed(key, b"TERS-biglietto", blob)
        .map_err(|_| BigliettoErrore::Alterato)
}

/// Percorso del biglietto nella cartella di sistema.
pub fn percorso(base: &Path) -> PathBuf {
    ters_industry_sessione_nt::dati_servizio(base).join("biglietto-ripresa.bin")
}

/// Marca d'uso: impronta del nonce già consumato.
pub fn marca_uso(base: &Path) -> PathBuf {
    ters_industry_sessione_nt::dati_servizio(base).join("biglietto-usato.bin")
}

/// Vero se questo nonce è già stato consumato. Una marca che c'è ma non si
/// legge vale come usata: nel dubbio la ripresa si nega.
pub fn gia_usato(base: &Path, nonce: &[u8; 16]) -> bool {
    match std::fs::read(marca_uso(base)) {
        Ok(b) => b == sha256(nonce),
        Err(e) => e.kind() != std::io::ErrorKind::NotFound,
    }
}

/// Lo stop di chi è alla macchina vale anche per la ripresa dopo il riavvio.
pub fn annulla(base: &Path) {
    let p = percorso(base);
    if std::fs::remove_file(&p).is_err() && p.exists() {
        // Non si cancella: si svuota, così non si apre più.
        let _ = std::fs::write(&p, b"");
    }
}

/// Vero se c'è un biglietto ancora in tempo. Quello vecchio si toglie: senza
/// questo la rete ripartirebbe da sola a ogni giro.
pub fn da_riprendere(base: &Path) -> bool {
    let p = percorso(base);
    let Ok(meta) = std::fs::metadata(&p) else {
        return false;
    };
    // Una data nel futuro vale come vecchia.
    let in_tempo = meta.len() > 0
        && meta
            .modified()
            .ok()
            .and_then(|m| SystemTime::now().duration_since(m).ok())
            .is_some_and(|d| d.as_secs() <= RIPRESA_SECS);
    if !in_tempo {
        annulla(base);
    }
    in_tempo
}

/// Consuma il biglietto: ricorda il nonce e cancella il file.
/// Se il disco non scrive la marca, la ripresa si nega e il file resta.
pub fn consuma(base: &Path, nonce: &[u8; 16]) -> Result<(), BigliettoErrore> {
    std::fs::create_dir_all(ters_industry_sessione_nt::dati_servizio(base))
        .map_err(|_| BigliettoErrore::Assente)?;
    std::fs::write(marca_uso(base), sha256(nonce)).map_err(|_| BigliettoErrore::Assente)?;
    if !gia_usato(base, nonce) {
        return Err(BigliettoErrore::Assente);
    }
    let _ = std::fs::remove_file(percorso(base));
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use ters_industry_core_crypto::SoftKey;

    fn chiave() -> SoftKey {
        SoftKey::generate().unwrap()
    }

    #[test]
    fn biglietto_valido_passa() {
        let k = chiave();
        let blob = crea(&k, "M1", "S1", "T1", [7; 16]).unwrap();
        let b = verifica(Some(&k), &blob, "M1", "T1", false).unwrap();
        assert_eq!(b.sessione, "S1");
        let chiuso = cifra(&k, &blob).unwrap();
        assert_ne!(chiuso, blob);
        assert_eq!(decifra(&k, &chiuso).unwrap(), blob);
        let altra = chiave();
        assert!(decifra(&altra, &chiuso).is_err());
    }

    #[test]
    fn stop_e_tempo_tolgono_il_biglietto() {
        let base = std::env::temp_dir().join(format!("ters-biglietto-stop-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let p = percorso(&base);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        assert!(!da_riprendere(&base));
        std::fs::write(&p, b"chiuso").unwrap();
        assert!(da_riprendere(&base));
        annulla(&base);
        assert!(!p.exists());
        std::fs::write(&p, b"chiuso").unwrap();
        let vecchio = SystemTime::now() - std::time::Duration::from_secs(RIPRESA_SECS + 5);
        std::fs::File::options()
            .write(true)
            .open(&p)
            .unwrap()
            .set_modified(vecchio)
            .unwrap();
        assert!(!da_riprendere(&base));
        assert!(!p.exists());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn rifiuti_del_biglietto() {
        let k = chiave();
        let altra = chiave();
        let blob = crea(&k, "M1", "S1", "T1", [7; 16]).unwrap();
        assert_eq!(
            verifica(Some(&k), &blob, "M1", "T2", false),
            Err(BigliettoErrore::Altro)
        );
        assert_eq!(
            verifica(Some(&k), &blob, "M1", "T1", true),
            Err(BigliettoErrore::Usato)
        );
        assert_eq!(
            verifica(None, &blob, "M1", "T1", false),
            Err(BigliettoErrore::Chiave)
        );
        assert_eq!(
            verifica(Some(&altra), &blob, "M1", "T1", false),
            Err(BigliettoErrore::Alterato)
        );
        let mut copia = blob.clone();
        copia[0] ^= 1;
        assert_eq!(
            verifica(Some(&k), &copia, "M1", "T1", false),
            Err(BigliettoErrore::Alterato)
        );
        let mut scaduto = Biglietto {
            macchina: "M1".into(),
            sessione: "S1".into(),
            tecnico: "T1".into(),
            scadenza: 1,
            nonce: [1; 16],
        };
        let body = corpo(&scaduto).unwrap();
        let firma = k.sign(Domain::ResumeTicket, &body).unwrap();
        let mut blob_scaduto = body;
        blob_scaduto.extend_from_slice(&firma);
        assert_eq!(
            verifica(Some(&k), &blob_scaduto, "M1", "T1", false),
            Err(BigliettoErrore::Scaduto)
        );
        let _ = &mut scaduto;
        let dir = std::env::temp_dir().join(format!("ters-biglietto-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        consuma(&dir, &[7; 16]).unwrap();
        assert!(gia_usato(&dir, &[7; 16]));
        assert!(!gia_usato(&dir, &[8; 16]));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn consuma_su_disco_non_scrivibile_fallisce() {
        let dir = std::env::temp_dir().join(format!("ters-biglietto-ro-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let blocco = dir.join("TERS Industry");
        std::fs::write(&blocco, b"non una cartella").unwrap();
        assert!(consuma(&dir, &[7; 16]).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn marca_illeggibile_vale_come_usata() {
        let dir = std::env::temp_dir().join(format!("ters-biglietto-ill-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(!gia_usato(&dir, &[7; 16]), "nessuna marca: mai usato");
        // Una cartella al posto del file: c'è, ma non si legge.
        std::fs::create_dir_all(marca_uso(&dir)).unwrap();
        assert!(gia_usato(&dir, &[7; 16]));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn altro_tecnico_non_riprende() {
        let k = chiave();
        let blob = crea(&k, "M1", "S1", "T1", [7; 16]).unwrap();
        assert_eq!(
            verifica(Some(&k), &blob, "M1", "T2", false),
            Err(BigliettoErrore::Altro)
        );
    }

    #[test]
    fn seconda_ripresa_e_gia_usata() {
        let k = chiave();
        let blob = crea(&k, "M1", "S1", "T1", [9; 16]).unwrap();
        let b = verifica(Some(&k), &blob, "M1", "T1", false).unwrap();
        let dir = std::env::temp_dir().join(format!("ters-biglietto-2-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        consuma(&dir, &b.nonce).unwrap();
        assert_eq!(
            verifica(Some(&k), &blob, "M1", "T1", gia_usato(&dir, &b.nonce)),
            Err(BigliettoErrore::Usato)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
