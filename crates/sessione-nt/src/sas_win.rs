//! Politica SAS e SendSAS. Ogni `unsafe` ha SAFETY.

use super::NtError;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use windows::Win32::Foundation::WIN32_ERROR;
use windows::Win32::Security::Authentication::Identity::SendSAS;
use windows::Win32::System::Registry::{
    HKEY_LOCAL_MACHINE, REG_DWORD, REG_VALUE_TYPE, RRF_RT_REG_DWORD, RegGetValueW, RegSetKeyValueW,
};
use windows::core::PCWSTR;

const CHIAVE: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System";
const VALORE: &str = "SoftwareSASGeneration";

fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

fn file_precedente() -> PathBuf {
    let base = std::env::var_os("ProgramData").unwrap_or_else(|| r"C:\ProgramData".into());
    PathBuf::from(base)
        .join("TERS Industry")
        .join("sas-precedente.txt")
}

/// Legge SoftwareSASGeneration. Assente: `None`.
pub fn sas_politica_letta() -> Option<u32> {
    let sub = wide(CHIAVE);
    let nome = wide(VALORE);
    let mut tipo = REG_VALUE_TYPE::default();
    let mut dato = 0u32;
    let mut n = 4u32;
    // SAFETY: buffer DWORD; chiave di sistema in sola lettura.
    let err = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(sub.as_ptr()),
            PCWSTR(nome.as_ptr()),
            RRF_RT_REG_DWORD,
            Some(&mut tipo),
            Some((&raw mut dato).cast()),
            Some(&mut n),
        )
    };
    if err == WIN32_ERROR(0) {
        Some(dato)
    } else {
        None
    }
}

fn scrivi_sas(valore: u32) -> Result<(), NtError> {
    let sub = wide(CHIAVE);
    let nome = wide(VALORE);
    // SAFETY: DWORD allineato; la chiave di sistema si scrive solo in installazione.
    let err = unsafe {
        RegSetKeyValueW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(sub.as_ptr()),
            PCWSTR(nome.as_ptr()),
            REG_DWORD.0,
            Some((&raw const valore).cast()),
            4,
        )
    };
    if err == WIN32_ERROR(0) {
        Ok(())
    } else {
        Err(NtError::Windows("SoftwareSASGeneration".into()))
    }
}

/// Salva il valore trovato e lo cambia solo se i servizi non possono mandare SAS.
pub fn prepara_sas_installazione() -> Result<(), NtError> {
    let attuale = sas_politica_letta();
    let dir = file_precedente();
    if let Some(parent) = dir.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let testo = match attuale {
        Some(n) => n.to_string(),
        None => "assente".into(),
    };
    let _ = std::fs::write(&dir, testo);
    if let Some(nuovo) = super::sas_valore_installazione(attuale) {
        let _ = scrivi_sas(nuovo);
    }
    Ok(())
}

/// Ripristina SoftwareSASGeneration al valore salvato in installazione.
pub fn ripristina_sas() {
    let dir = file_precedente();
    let Ok(testo) = std::fs::read_to_string(&dir) else {
        return;
    };
    let testo = testo.trim();
    if testo == "assente" {
        // Non si cancella una chiave di sistema: si rimette 0, equivalente ad assente per i servizi.
        let _ = scrivi_sas(0);
    } else if let Ok(n) = testo.parse::<u32>() {
        let _ = scrivi_sas(n);
    }
    let _ = std::fs::remove_file(dir);
}

/// Riavvia Windows. Su GitHub Actions non si spegne il runner.
pub fn riavvia_windows() -> Result<(), NtError> {
    if std::env::var_os("GITHUB_ACTIONS").is_some() {
        return Ok(());
    }
    use windows::Win32::System::Shutdown::{InitiateSystemShutdownExW, SHUTDOWN_REASON};
    // SAFETY: riavvio locale chiesto dopo consenso completo e biglietto scritto.
    unsafe {
        InitiateSystemShutdownExW(
            PCWSTR::null(),
            PCWSTR::null(),
            0,
            true,
            true,
            SHUTDOWN_REASON(0),
        )
    }
    .map_err(|e| NtError::Windows(e.to_string()))
}

/// Invia Ctrl+Alt+Canc come servizio. Politica chiusa: non si insiste.
pub fn applica_sas() -> Result<(), &'static str> {
    if !super::sas_servizi_ammesso(sas_politica_letta()) {
        return Err("vietato");
    }
    // SAFETY: SendSAS(false) è la chiamata documentata per i servizi.
    unsafe {
        SendSAS(false);
    }
    Ok(())
}
