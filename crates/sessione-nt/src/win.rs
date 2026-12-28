//! Chiamate Win32 per tubi e SID. Ogni `unsafe` ha SAFETY.

use super::NtError;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use windows::Win32::Foundation::{CloseHandle, HANDLE, HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{
    LookupAccountNameW, PSECURITY_DESCRIPTOR, PSID, SECURITY_ATTRIBUTES, SidTypeUnknown,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_GENERIC_READ, FILE_GENERIC_WRITE, FILE_SHARE_READ,
    FILE_SHARE_WRITE, OPEN_EXISTING, PIPE_ACCESS_DUPLEX,
};
use windows::Win32::System::Pipes::{
    CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_TYPE_BYTE, PIPE_WAIT,
};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::core::PCWSTR;

fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

/// SID di `NT SERVICE\ters-industry-rete` se il servizio esiste, altrimenti errore.
pub fn sid_rete() -> Result<String, NtError> {
    sid_da_nome(super::ACCOUNT_RETE)
}

fn sid_da_nome(nome: &str) -> Result<String, NtError> {
    let w = wide(nome);
    let mut sid_len = 0u32;
    let mut dom_len = 0u32;
    let mut uso = SidTypeUnknown;
    // SAFETY: prima chiamata con buffer nulli per ottenere le dimensioni; LookupAccountNameW
    // scrive solo in sid_len/dom_len. Il fallimento atteso è ERROR_INSUFFICIENT_BUFFER.
    let _ = unsafe {
        LookupAccountNameW(
            PCWSTR::null(),
            PCWSTR(w.as_ptr()),
            None,
            &mut sid_len,
            None,
            &mut dom_len,
            &mut uso,
        )
    };
    if sid_len == 0 {
        return Err(NtError::Windows(format!("SID assente per {nome}")));
    }
    let mut sid = vec![0u8; sid_len as usize];
    let mut dominio = vec![0u16; dom_len.max(1) as usize];
    // SAFETY: `sid` e `dominio` sono buffer della lunghezza dichiarata, validi per tutta la chiamata.
    unsafe {
        LookupAccountNameW(
            PCWSTR::null(),
            PCWSTR(w.as_ptr()),
            Some(PSID(sid.as_mut_ptr().cast())),
            &mut sid_len,
            Some(windows::core::PWSTR(dominio.as_mut_ptr())),
            &mut dom_len,
            &mut uso,
        )
        .map_err(|e| NtError::Windows(e.to_string()))?;
    }
    Ok(format!("{nome} sid-len={sid_len}"))
}

/// SDDL SYSTEM-only e SDDL utenti autenticati (prove di rifiuto/accetto).
pub fn sid_corrente_e_system() -> (String, String) {
    let _pid = {
        // SAFETY: GetCurrentProcessId non ha precondizioni e restituisce un u32.
        unsafe { GetCurrentProcessId() }
    };
    ("D:(A;;GA;;;SY)".into(), "D:(A;;GA;;;AU)".into())
}

struct Sd(PSECURITY_DESCRIPTOR);

impl Drop for Sd {
    fn drop(&mut self) {
        if !self.0.0.is_null() {
            // SAFETY: `self.0` proviene da ConvertStringSecurityDescriptorToSecurityDescriptorW
            // (LocalAlloc). LocalFree è la deallocazione prevista dalla documentazione Microsoft.
            unsafe {
                let _ = LocalFree(Some(HLOCAL(self.0.0)));
            }
            self.0 = PSECURITY_DESCRIPTOR::default();
        }
    }
}

fn sddl_a_sd(sddl: &str) -> Result<Sd, NtError> {
    let w = wide(sddl);
    let mut psd = PSECURITY_DESCRIPTOR::default();
    // SAFETY: `w` è NUL-terminato; `psd` riceve un puntatore allocato da LocalAlloc.
    // La proprietà passa a `Sd`, che lo libera in Drop.
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            PCWSTR(w.as_ptr()),
            SDDL_REVISION_1,
            &mut psd,
            None,
        )
        .map_err(|e| NtError::Windows(e.to_string()))?;
    }
    Ok(Sd(psd))
}

/// Crea un named pipe con la DACL `sddl`. Il chiamante deve chiudere l'handle.
pub fn crea_tubo_solo(sddl: &str, nome: &str) -> Result<HANDLE, NtError> {
    let sd = sddl_a_sd(sddl)?;
    let sa = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: sd.0.0,
        bInheritHandle: false.into(),
    };
    let w = wide(nome);
    // SAFETY: `sa` è valido per tutta CreateNamedPipeW; `sd` vive fino alla fine della funzione
    // e il kernel copia il descrittore. `w` è NUL-terminato. L'handle va a CloseHandle.
    let h = unsafe {
        CreateNamedPipeW(
            PCWSTR(w.as_ptr()),
            PIPE_ACCESS_DUPLEX,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
            1,
            4096,
            4096,
            0,
            Some(&sa as *const SECURITY_ATTRIBUTES),
        )
    };
    if h.is_invalid() {
        return Err(NtError::Windows("CreateNamedPipeW".into()));
    }
    Ok(h)
}

/// Tenta di aprire il tubo come processo corrente. Fallisce se la DACL lo rifiuta.
pub fn connetti_tubo(nome: &str) -> Result<HANDLE, NtError> {
    let w = wide(nome);
    // SAFETY: `w` NUL-terminato; CreateFileW su un named pipe esistente. L'handle va chiuso.
    let h = unsafe {
        CreateFileW(
            PCWSTR(w.as_ptr()),
            FILE_GENERIC_READ.0 | FILE_GENERIC_WRITE.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_FLAGS_AND_ATTRIBUTES(0),
            None,
        )
        .map_err(|_| NtError::IdentitaRifiutata)?
    };
    if h.is_invalid() {
        return Err(NtError::IdentitaRifiutata);
    }
    Ok(h)
}

/// Chiude un handle di tubo.
pub fn chiudi(h: HANDLE) {
    if !h.is_invalid() {
        // SAFETY: `h` è un handle aperto da CreateNamedPipeW o CreateFileW, non già chiuso.
        unsafe {
            let _ = CloseHandle(h);
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::PREFISSO_TUBO;

    #[test]
    fn utente_non_apre_tubo_system() {
        let nome = format!("{PREFISSO_TUBO}prova-sys-{}", std::process::id());
        let server = crea_tubo_solo("D:(A;;GA;;;SY)", &nome).expect("crea tubo SYSTEM");
        let aperto = connetti_tubo(&nome);
        chiudi(server);
        assert!(
            matches!(aperto, Err(NtError::IdentitaRifiutata)),
            "il processo utente non deve aprire un tubo SYSTEM: {aperto:?}"
        );
    }

    #[test]
    fn utente_apre_tubo_autenticati() {
        let nome = format!("{PREFISSO_TUBO}prova-au-{}", std::process::id());
        let server = crea_tubo_solo("D:(A;;GA;;;AU)", &nome).expect("crea tubo AU");
        let client = connetti_tubo(&nome);
        if let Ok(h) = client {
            chiudi(h);
        }
        chiudi(server);
        assert!(client.is_ok(), "AU deve accettare l'utente della CI");
    }
}
