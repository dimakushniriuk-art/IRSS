//! Chiamate Win32 per tubi e SID. Ogni `unsafe` ha SAFETY.

use super::NtError;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, GetNamedSecurityInfoW, SDDL_REVISION_1,
    SE_FILE_OBJECT,
};
use windows::Win32::Security::{
    ACCESS_ALLOWED_ACE, ACE_HEADER, ACL, ACL_SIZE_INFORMATION, AclSizeInformation,
    CreateWellKnownSid, DACL_SECURITY_INFORMATION, EqualSid, GetAce, GetAclInformation,
    GetSecurityDescriptorDacl, LookupAccountNameW, PSECURITY_DESCRIPTOR, PSID, SECURITY_ATTRIBUTES,
    SidTypeUnknown, WELL_KNOWN_SID_TYPE, WinAuthenticatedUserSid, WinBuiltinUsersSid, WinWorldSid,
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

/// Scrittura, cancellazione o cambio di ACL: un utente normale non deve averli.
const MASCHERA_SCRITTURA: u32 = 0x0000_0002
    | 0x0000_0004
    | 0x0000_0010
    | 0x0000_0040
    | 0x0000_0100
    | 0x0001_0000
    | 0x0004_0000
    | 0x0008_0000
    | 0x1000_0000
    | 0x4000_0000;
const ACCESS_ALLOWED_ACE_TYPE: u8 = 0;
const INHERIT_ONLY_ACE: u8 = 0x08;

fn sotto_cartella(path: &Path, base: &Path) -> bool {
    let p = path.to_string_lossy().to_lowercase();
    let b = base.to_string_lossy().to_lowercase();
    let b = b.trim_end_matches(['\\', '/']);
    p == b || p.starts_with(&format!("{b}\\")) || p.starts_with(&format!("{b}/"))
}

/// Vero se il percorso sta sotto Program Files (anche x86 / W6432).
pub fn in_program_files(path: &Path) -> bool {
    let Ok(canon) = path.canonicalize() else {
        return false;
    };
    for chiave in ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"] {
        let Ok(val) = std::env::var(chiave) else {
            continue;
        };
        let base = PathBuf::from(val);
        let Ok(base) = base.canonicalize() else {
            continue;
        };
        if sotto_cartella(&canon, &base) {
            return true;
        }
    }
    false
}

fn sid_noto(tipo: WELL_KNOWN_SID_TYPE) -> Result<Vec<u8>, NtError> {
    let mut n = 0u32;
    // SAFETY: prima chiamata con SID nullo per ottenere la lunghezza.
    let _ = unsafe { CreateWellKnownSid(tipo, None, None, &mut n) };
    if n == 0 {
        return Err(NtError::Windows("SID noto assente".into()));
    }
    let mut buf = vec![0u8; n as usize];
    // SAFETY: `buf` ha la lunghezza dichiarata da CreateWellKnownSid.
    unsafe {
        CreateWellKnownSid(tipo, None, Some(PSID(buf.as_mut_ptr().cast())), &mut n)
            .map_err(|e| NtError::Windows(e.to_string()))?;
    }
    Ok(buf)
}

fn sid_uguale(a: PSID, noto: &[u8]) -> bool {
    // SAFETY: `a` viene da un ACE valido; `noto` è un SID creato da CreateWellKnownSid.
    unsafe { EqualSid(a, PSID(noto.as_ptr() as *mut _)).is_ok() }
}

/// Vero se Everyone, Users o Authenticated Users possono scrivere il percorso.
pub fn scrivibile_da_utenti(path: &Path) -> Result<bool, NtError> {
    let w = wide(&path.to_string_lossy());
    let mut psd = PSECURITY_DESCRIPTOR::default();
    // SAFETY: `w` è NUL-terminato; il descrittore va liberato con LocalFree.
    let err = unsafe {
        GetNamedSecurityInfoW(
            PCWSTR(w.as_ptr()),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            None,
            None,
            None,
            None,
            &mut psd,
        )
    };
    if err.0 != 0 {
        return Err(NtError::Windows(format!("GetNamedSecurityInfoW {}", err.0)));
    }
    let _guard = Sd(psd);
    let mut presente = windows::core::BOOL(0);
    let mut dacl: *mut ACL = std::ptr::null_mut();
    let mut defaulted = windows::core::BOOL(0);
    // SAFETY: `psd` è il descrittore appena ottenuto; i puntatori di uscita sono validi.
    unsafe {
        GetSecurityDescriptorDacl(psd, &mut presente, &mut dacl, &mut defaulted)
            .map_err(|e| NtError::Windows(e.to_string()))?;
    }
    if !presente.as_bool() || dacl.is_null() {
        return Ok(true);
    }
    let mut info = ACL_SIZE_INFORMATION::default();
    // SAFETY: `dacl` punta alla DACL del descrittore ancora vivo.
    unsafe {
        GetAclInformation(
            dacl,
            (&mut info as *mut ACL_SIZE_INFORMATION).cast(),
            std::mem::size_of::<ACL_SIZE_INFORMATION>() as u32,
            AclSizeInformation,
        )
        .map_err(|e| NtError::Windows(e.to_string()))?;
    }
    let everyone = sid_noto(WinWorldSid)?;
    let users = sid_noto(WinBuiltinUsersSid)?;
    let auth = sid_noto(WinAuthenticatedUserSid)?;
    for i in 0..info.AceCount {
        let mut ace: *mut core::ffi::c_void = std::ptr::null_mut();
        // SAFETY: indice nell'intervallo AceCount della DACL viva.
        unsafe {
            GetAce(dacl, i, &mut ace).map_err(|e| NtError::Windows(e.to_string()))?;
        }
        if ace.is_null() {
            continue;
        }
        // SAFETY: GetAce restituisce un ACE il cui inizio è ACE_HEADER.
        let header = unsafe { &*(ace as *const ACE_HEADER) };
        if header.AceType != ACCESS_ALLOWED_ACE_TYPE {
            continue;
        }
        if header.AceFlags & INHERIT_ONLY_ACE != 0 {
            continue;
        }
        // SAFETY: ACE di tipo ACCESS_ALLOWED; SidStart è dentro l'ACE.
        let allowed = unsafe { &*(ace as *const ACCESS_ALLOWED_ACE) };
        if allowed.Mask & MASCHERA_SCRITTURA == 0 {
            continue;
        }
        let sid = PSID(std::ptr::addr_of!(allowed.SidStart) as *mut _);
        if sid_uguale(sid, &everyone) || sid_uguale(sid, &users) || sid_uguale(sid, &auth) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// `install` accetta solo un eseguibile in Program Files, file e cartella non scrivibili da utenti.
pub fn installazione_ammessa(exe: &Path) -> Result<(), NtError> {
    if !exe.is_file() {
        return Err(NtError::Windows("eseguibile assente".into()));
    }
    if !in_program_files(exe) {
        return Err(NtError::Windows(
            "install rifiuta: l'eseguibile non è in Program Files".into(),
        ));
    }
    if scrivibile_da_utenti(exe)? {
        return Err(NtError::Windows(
            "install rifiuta: il file è scrivibile da utenti normali".into(),
        ));
    }
    let Some(cartella) = exe.parent() else {
        return Err(NtError::Windows("cartella assente".into()));
    };
    if scrivibile_da_utenti(cartella)? {
        return Err(NtError::Windows(
            "install rifiuta: la cartella è scrivibile da utenti normali".into(),
        ));
    }
    Ok(())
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

    #[test]
    fn exe_di_prova_non_e_in_program_files() {
        let exe = std::env::current_exe().expect("current_exe");
        assert!(!in_program_files(&exe));
        assert!(installazione_ammessa(&exe).is_err());
    }

    #[test]
    fn file_con_scrittura_users_e_scrivibile() {
        let dir = std::env::temp_dir();
        let path = dir.join(format!("ters-acl-{}.txt", std::process::id()));
        std::fs::write(&path, b"x").expect("temp");
        let stato = std::process::Command::new("icacls")
            .arg(&path)
            .args(["/grant", "*S-1-5-32-545:(W)"])
            .status()
            .expect("icacls");
        assert!(stato.success(), "icacls deve concedere scrittura a Users");
        let scrivibile = scrivibile_da_utenti(&path).expect("acl");
        let _ = std::fs::remove_file(&path);
        assert!(
            scrivibile,
            "un file con scrittura per Users deve risultare scrivibile"
        );
    }

    #[test]
    fn program_files_non_scrivibile_da_utenti() {
        let pf = std::env::var("ProgramFiles").expect("ProgramFiles");
        let scrivibile = scrivibile_da_utenti(Path::new(&pf)).expect("acl Program Files");
        assert!(
            !scrivibile,
            "Program Files non deve essere scrivibile da utenti normali"
        );
    }
}
