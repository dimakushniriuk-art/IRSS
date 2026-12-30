//! Cartelle dati dei servizi in ProgramData.
//!
//! - `servizio`: biglietti di ripresa e politica trovata. Solo SYSTEM e amministratori.
//! - `rete`: certificato della macchina. Anche l'account del processo di rete.
//!
//! La rete non tocca la cartella `servizio`: se venisse compromessa potrebbe
//! cancellare il segno «biglietto già usato» e riprovare la ripresa.

use std::path::{Path, PathBuf};

/// Cartella comune in ProgramData.
pub fn radice_dati(base: &Path) -> PathBuf {
    base.join("TERS Industry")
}

/// Cartella riservata al servizio SYSTEM.
pub fn dati_servizio(base: &Path) -> PathBuf {
    radice_dati(base).join("servizio")
}

/// Cartella del processo di rete.
pub fn dati_rete(base: &Path) -> PathBuf {
    radice_dati(base).join("rete")
}

/// ProgramData di questo PC.
pub fn base_programdata() -> PathBuf {
    std::env::var_os("ProgramData")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"))
}

#[cfg(windows)]
pub use win::{
    chiudi_agli_utenti, prepara_dati_rete, prepara_dati_servizio, togli_dati_rete,
    togli_dati_servizio,
};

#[cfg(windows)]
mod win {
    use super::*;
    use crate::{ACCOUNT_RETE, NtError};
    use std::os::windows::fs::MetadataExt;

    /// Attributo di giunzioni e collegamenti: una cartella dati non può esserlo.
    const REPARSE: u32 = 0x400;
    // Identificativi fissi: i nomi dei gruppi cambiano con la lingua di Windows.
    const SYSTEM: &str = "*S-1-5-18:(OI)(CI)F";
    const AMMINISTRATORI: &str = "*S-1-5-32-544:(OI)(CI)F";

    fn icacls(dir: &Path, args: &[&str]) -> Result<(), NtError> {
        let radice = std::env::var_os("SystemRoot")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
        let esito = std::process::Command::new(radice.join("System32").join("icacls.exe"))
            .arg(dir)
            .args(args)
            .output()
            .map_err(|e| NtError::Windows(e.to_string()))?;
        if esito.status.success() {
            Ok(())
        } else {
            Err(NtError::Windows(format!(
                "permessi di {}: {}",
                dir.display(),
                String::from_utf8_lossy(&esito.stderr).trim()
            )))
        }
    }

    /// Cartella solo per SYSTEM e amministratori, con tutto quello che contiene.
    pub fn chiudi_agli_utenti(dir: &Path) -> Result<(), NtError> {
        chiudi(dir, &[])
    }

    /// Crea la cartella e fissa proprietario e permessi, senza ereditarietà.
    /// Una cartella preparata prima da altri si riprende; un collegamento si rifiuta.
    fn chiudi(dir: &Path, altri: &[&str]) -> Result<(), NtError> {
        std::fs::create_dir_all(dir).map_err(|e| NtError::Windows(e.to_string()))?;
        let meta = std::fs::symlink_metadata(dir).map_err(|e| NtError::Windows(e.to_string()))?;
        if !meta.is_dir() || meta.file_attributes() & REPARSE != 0 {
            return Err(NtError::Windows(format!(
                "{} non è una cartella normale",
                dir.display()
            )));
        }
        icacls(dir, &["/setowner", "*S-1-5-32-544", "/L"])?;
        // `/reset` toglie le concessioni esplicite lasciate da altri.
        icacls(dir, &["/reset", "/L"])?;
        let mut args = vec!["/inheritance:r", "/grant:r", SYSTEM, AMMINISTRATORI];
        args.extend_from_slice(altri);
        icacls(dir, &args)
    }

    fn svuota(dir: &Path) -> Result<(), NtError> {
        match std::fs::symlink_metadata(dir) {
            Err(_) => Ok(()),
            Ok(m) if m.file_attributes() & REPARSE != 0 => std::fs::remove_dir(dir),
            Ok(_) => std::fs::remove_dir_all(dir),
        }
        .map_err(|e| NtError::Windows(format!("{}: {e}", dir.display())))
    }

    /// Cartella del servizio. Un'installazione nuova non eredita biglietti.
    pub fn prepara_dati_servizio() -> Result<(), NtError> {
        let base = base_programdata();
        chiudi(&radice_dati(&base), &[])?;
        let dir = dati_servizio(&base);
        svuota(&dir)?;
        // I file della versione precedente stavano nella cartella comune.
        for vecchio in ["biglietto-ripresa.bin", "biglietto-usato.bin"] {
            let _ = std::fs::remove_file(radice_dati(&base).join(vecchio));
        }
        chiudi(&dir, &[])
    }

    /// Cartella della rete: l'account esiste solo dopo la creazione del servizio.
    /// Il certificato si copia di nuovo dalla chiave.
    pub fn prepara_dati_rete() -> Result<(), NtError> {
        let base = base_programdata();
        chiudi(&radice_dati(&base), &[])?;
        let dir = dati_rete(&base);
        svuota(&dir)?;
        let _ = std::fs::remove_file(radice_dati(&base).join("ters-industry-macchina.cert"));
        chiudi(&dir, &[&format!("{ACCOUNT_RETE}:(OI)(CI)M")])
    }

    /// Toglie la cartella del servizio, e quella comune se resta vuota.
    pub fn togli_dati_servizio() -> Result<(), NtError> {
        let base = base_programdata();
        svuota(&dati_servizio(&base))?;
        let _ = std::fs::remove_dir(radice_dati(&base));
        Ok(())
    }

    /// Toglie la cartella della rete, e quella comune se resta vuota.
    pub fn togli_dati_rete() -> Result<(), NtError> {
        let base = base_programdata();
        svuota(&dati_rete(&base))?;
        let _ = std::fs::remove_dir(radice_dati(&base));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn servizio_e_rete_hanno_cartelle_distinte() {
        let base = Path::new("base");
        let s = dati_servizio(base);
        let r = dati_rete(base);
        assert_ne!(s, r);
        assert!(!s.starts_with(&r) && !r.starts_with(&s));
        assert_eq!(s.parent(), r.parent());
    }
}
