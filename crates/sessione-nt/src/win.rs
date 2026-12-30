//! Chiamate Win32 per tubi e SID. Ogni `unsafe` ha SAFETY.

use super::NtError;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::{
    ConvertSecurityDescriptorToStringSecurityDescriptorW, ConvertSidToStringSidW,
    ConvertStringSecurityDescriptorToSecurityDescriptorW, GetNamedSecurityInfoW, GetSecurityInfo,
    SDDL_REVISION_1, SE_FILE_OBJECT, SE_KERNEL_OBJECT,
};
use windows::Win32::Security::{
    ACCESS_ALLOWED_ACE, ACE_HEADER, ACL, ACL_SIZE_INFORMATION, AclSizeInformation,
    DACL_SECURITY_INFORMATION, GetAce, GetAclInformation, GetSecurityDescriptorDacl,
    GetTokenInformation, LABEL_SECURITY_INFORMATION, LookupAccountNameW,
    OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID, SECURITY_ATTRIBUTES, SidTypeUnknown,
    TOKEN_QUERY, TOKEN_USER, TokenUser,
};
use windows::Win32::Security::{RevertToSelf, TOKEN_QUERY as TOKEN_QUERY_SEC, TokenSessionId};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAGS_AND_ATTRIBUTES, FILE_GENERIC_READ,
    FILE_GENERIC_WRITE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING, PIPE_ACCESS_DUPLEX,
    ReadFile, SECURITY_IDENTIFICATION, SECURITY_IMPERSONATION, SECURITY_SQOS_PRESENT, WriteFile,
};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, ImpersonateNamedPipeClient,
    PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT, PeekNamedPipe,
    WaitNamedPipeW,
};
use windows::Win32::System::RemoteDesktop::{ProcessIdToSessionId, WTSGetActiveConsoleSessionId};
use windows::Win32::System::Threading::{GetCurrentProcess, GetCurrentProcessId, OpenProcessToken};
use windows::Win32::System::Threading::{GetCurrentThread, OpenThreadToken};
use windows::core::{PCWSTR, PWSTR};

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
    sid_a_stringa(PSID(sid.as_mut_ptr().cast()))
}

fn sid_a_stringa(sid: PSID) -> Result<String, NtError> {
    let mut testo = PWSTR::null();
    // SAFETY: `sid` è un SID valido; ConvertSidToStringSidW alloca la stringa con LocalAlloc.
    unsafe {
        ConvertSidToStringSidW(sid, &mut testo).map_err(|e| NtError::Windows(e.to_string()))?;
    }
    if testo.is_null() {
        return Err(NtError::Windows("SID testo assente".into()));
    }
    // SAFETY: `testo` è NUL-terminato da ConvertSidToStringSidW.
    let s = unsafe {
        let mut n = 0usize;
        while *testo.0.add(n) != 0 {
            n += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(testo.0, n))
    };
    // SAFETY: `testo` proviene da ConvertSidToStringSidW (LocalAlloc).
    unsafe {
        let _ = LocalFree(Some(HLOCAL(testo.0.cast())));
    }
    Ok(s)
}

/// SDDL: solo SYSTEM e il SID vero di `NT SERVICE\ters-industry-rete`.
pub fn sddl_system_e_rete() -> Result<String, NtError> {
    let sid = sid_rete()?;
    if !sid.starts_with("S-1-5-80-") {
        return Err(NtError::Windows(format!("SID rete inatteso: {sid}")));
    }
    Ok(format!("D:(A;;GA;;;SY)(A;;GA;;;{sid})"))
}

/// SDDL dei tubi degli aiuti: come sopra, con l'etichetta di integrità alta.
/// Un programma normale non può crearne uno uguale.
pub fn sddl_aiuto() -> Result<String, NtError> {
    Ok(format!("{}S:(ML;;NW;;;HI)", sddl_system_e_rete()?))
}

/// SDDL del tubo «ferma»: SYSTEM, rete e utenti autenticati. L'identità si legge dal token.
pub fn sddl_ferma() -> Result<String, NtError> {
    match sid_rete() {
        Ok(sid) if sid.starts_with("S-1-5-80-") => {
            Ok(format!("D:(A;;GA;;;SY)(A;;GA;;;{sid})(A;;GA;;;AU)"))
        }
        _ => Ok("D:(A;;GA;;;SY)(A;;GA;;;AU)".into()),
    }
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

/// Handle di tubo. Si chiude da solo: niente `chiudi(HANDLE)` pubblico.
#[derive(Debug)]
pub struct Tubo {
    handle: HANDLE,
}

// SAFETY: un HANDLE vale per tutto il processo, non per un filo solo. `Tubo` ne è
// l'unico proprietario, non si copia e lo chiude una volta: passarlo a un altro
// filo non crea due usi insieme.
unsafe impl Send for Tubo {}

impl Drop for Tubo {
    fn drop(&mut self) {
        if !self.handle.is_invalid() {
            // SAFETY: `handle` è aperto da CreateNamedPipeW o CreateFileW e non è già chiuso.
            unsafe {
                let _ = CloseHandle(self.handle);
            }
            self.handle = HANDLE::default();
        }
    }
}

impl Tubo {
    /// Attende il client. `ERROR_PIPE_CONNECTED` vale come già collegato.
    pub fn accetta(&self) -> Result<(), NtError> {
        // SAFETY: `handle` è un named pipe server creato da CreateNamedPipeW.
        match unsafe { ConnectNamedPipe(self.handle, None) } {
            Ok(()) => Ok(()),
            Err(e) if e.code().0 as u32 == 0x8007_0217 || e.code().0 as u32 == 535 => Ok(()),
            Err(e) => Err(NtError::Windows(e.to_string())),
        }
    }

    /// Identità del client dal token impersonato sul tubo. Mai dal PID né dal messaggio.
    pub fn identita_cliente(&self) -> Result<super::Identita, NtError> {
        // SAFETY: tubo server già connesso; l'impersonazione si chiude con RevertToSelf.
        unsafe { ImpersonateNamedPipeClient(self.handle) }
            .map_err(|e| NtError::Windows(e.to_string()))?;
        let esito = identita_da_token_impersonato();
        // SAFETY: ripristina il token del thread dopo l'impersonazione.
        let _ = unsafe { RevertToSelf() };
        esito
    }

    /// Byte già nel tubo, senza leggere. Serve a non bloccare in lettura.
    pub fn disponibili(&self) -> Result<u32, NtError> {
        let mut n = 0u32;
        // SAFETY: `handle` è un tubo aperto; PeekNamedPipe non consuma i byte.
        unsafe {
            PeekNamedPipe(self.handle, None, 0, None, Some(&mut n), None)
                .map_err(|e| NtError::Windows(e.to_string()))?;
        }
        Ok(n)
    }

    /// Attende dati al massimo un secondo. Un client muto non tiene il tubo.
    pub fn leggi_entro(&self, buf: &mut [u8], attesa: Duration) -> Result<usize, NtError> {
        let fine = Instant::now() + attesa;
        loop {
            if self.disponibili()? > 0 {
                return self.leggi(buf);
            }
            if Instant::now() >= fine {
                return Err(NtError::Windows("lettura tubo scaduta".into()));
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Legge un frame. Zero byte = capo chiuso.
    pub fn leggi(&self, buf: &mut [u8]) -> Result<usize, NtError> {
        let mut n = 0u32;
        // SAFETY: `handle` è un tubo aperto; `buf` è scrivibile per tutta la chiamata.
        unsafe {
            ReadFile(self.handle, Some(buf), Some(&mut n), None)
                .map_err(|e| NtError::Windows(e.to_string()))?;
        }
        Ok(n as usize)
    }

    /// Scrive un frame.
    pub fn scrivi(&self, buf: &[u8]) -> Result<(), NtError> {
        let mut n = 0u32;
        // SAFETY: `handle` è un tubo aperto; `buf` resta valido per tutta la chiamata.
        unsafe {
            WriteFile(self.handle, Some(buf), Some(&mut n), None)
                .map_err(|e| NtError::Windows(e.to_string()))?;
        }
        if n as usize != buf.len() {
            return Err(NtError::Windows("scrittura tubo incompleta".into()));
        }
        Ok(())
    }

    /// Attende che il client chiuda, al massimo `attesa`. Un client muto non
    /// tiene il tubo oltre quel tempo. Non usa FlushFileBuffers: resterebbe
    /// fermo finché il client non legge.
    pub fn attendi_chiusura(&self, attesa: Duration) {
        let fine = Instant::now() + attesa;
        loop {
            if self.disponibili().is_err() {
                return;
            }
            if Instant::now() >= fine {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Scollega il client, il tubo resta del server.
    pub fn disconnetti(&self) {
        // SAFETY: handle di named pipe server.
        unsafe {
            let _ = DisconnectNamedPipe(self.handle);
        }
    }
}

/// Istanze contemporanee di ogni tubo. Un client muto ne occupa una sola.
const ISTANZE_TUBO: u32 = 8;
/// Buffer per verso. Più grande dei byte in viaggio ammessi sul tubo della
/// sessione (96 KiB): chi scrive non resta fermo ad aspettare chi legge.
const BUFFER_TUBO: u32 = 256 * 1024;

/// Crea un'istanza locale con la DACL `sddl`. La prima è esclusiva sul nome.
pub fn crea_tubo_solo(sddl: &str, nome: &str) -> Result<Tubo, NtError> {
    match crea_istanza(sddl, nome, true) {
        Ok(t) => Ok(t),
        // Il nome esiste già: va bene solo se è nostro. Altrimenti qualcuno lo
        // ha occupato prima e parlerebbe al posto nostro.
        Err(_) => {
            let t = crea_istanza(sddl, nome, false)?;
            t.solo_fidato()?;
            Ok(t)
        }
    }
}

/// Crea la prima istanza e rifiuta se il nome esiste già, di chiunque sia.
pub fn crea_tubo_primo(sddl: &str, nome: &str) -> Result<Tubo, NtError> {
    crea_istanza(sddl, nome, true)
}

/// Crea un'altra istanza di un tubo già nostro.
pub fn crea_tubo(sddl: &str, nome: &str) -> Result<Tubo, NtError> {
    crea_istanza(sddl, nome, false)
}

fn crea_istanza(sddl: &str, nome: &str, prima: bool) -> Result<Tubo, NtError> {
    let sd = sddl_a_sd(sddl)?;
    let sa = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: sd.0.0,
        bInheritHandle: false.into(),
    };
    let w = wide(nome);
    let accesso = if prima {
        FILE_FLAGS_AND_ATTRIBUTES(PIPE_ACCESS_DUPLEX.0 | FILE_FLAG_FIRST_PIPE_INSTANCE.0)
    } else {
        PIPE_ACCESS_DUPLEX
    };
    let modo = PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS;
    // SAFETY: `sa` è valido per tutta CreateNamedPipeW; `sd` vive fino alla fine della funzione
    // e il kernel copia il descrittore. `w` è NUL-terminato. L'handle passa a `Tubo`.
    let h = unsafe {
        CreateNamedPipeW(
            PCWSTR(w.as_ptr()),
            accesso,
            modo,
            ISTANZE_TUBO,
            BUFFER_TUBO,
            BUFFER_TUBO,
            0,
            Some(&sa as *const SECURITY_ATTRIBUTES),
        )
    };
    if h.is_invalid() {
        return Err(NtError::Windows("CreateNamedPipeW".into()));
    }
    Ok(Tubo { handle: h })
}

/// Vero se il tubo esiste e ha un'istanza libera, senza collegarsi.
pub fn tubo_presente(nome: &str) -> bool {
    let w = wide(nome);
    // SAFETY: `w` è NUL-terminato. WaitNamedPipeW non apre né consuma l'istanza.
    unsafe { WaitNamedPipeW(PCWSTR(w.as_ptr()), 200).as_bool() }
}

/// Apre il tubo. Il servizio legge l'identità del cliente dal token.
pub fn connetti_tubo(nome: &str) -> Result<Tubo, NtError> {
    connetti(nome, SECURITY_IMPERSONATION.0)
}

/// Apre il tubo senza permettere all'altro capo di agire a nome nostro.
pub fn connetti_tubo_senza_delega(nome: &str) -> Result<Tubo, NtError> {
    connetti(nome, SECURITY_IDENTIFICATION.0)
}

fn connetti(nome: &str, livello: u32) -> Result<Tubo, NtError> {
    let w = wide(nome);
    let flags = FILE_FLAGS_AND_ATTRIBUTES(SECURITY_SQOS_PRESENT.0 | livello);
    // SAFETY: `w` NUL-terminato; CreateFileW su un named pipe esistente. L'handle passa a `Tubo`.
    let h = unsafe {
        CreateFileW(
            PCWSTR(w.as_ptr()),
            FILE_GENERIC_READ.0 | FILE_GENERIC_WRITE.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            flags,
            None,
        )
        .map_err(|_| NtError::IdentitaRifiutata)?
    };
    if h.is_invalid() {
        return Err(NtError::IdentitaRifiutata);
    }
    let t = Tubo { handle: h };
    t.solo_fidato()?;
    Ok(t)
}

/// Account che possono possedere un tubo di TERS Industry: SYSTEM, gli
/// amministratori e il servizio di rete. Un utente normale non può assegnare
/// un proprietario diverso da sé.
fn proprietario_fidato(sid: &str) -> bool {
    matches!(sid, "S-1-5-18" | "S-1-5-32-544")
        || sid_rete().is_ok_and(|r| r == sid)
        // In sviluppo i programmi girano tutti con l'utente di chi prova.
        || (cfg!(debug_assertions) && sid_mio().is_ok_and(|m| m == sid))
}

fn sid_mio() -> Result<String, NtError> {
    let mut token = HANDLE::default();
    // SAFETY: GetCurrentProcess è uno pseudo-handle; `token` riceve l'handle del token.
    unsafe {
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)
            .map_err(|e| NtError::Windows(e.to_string()))?;
    }
    let sid = sid_da_token(token);
    // SAFETY: `token` è stato aperto da OpenProcessToken e non è più usato.
    unsafe {
        let _ = CloseHandle(token);
    }
    sid
}

impl Tubo {
    /// Rifiuta un tubo creato da un utente qualunque con il nostro nome.
    fn solo_fidato(&self) -> Result<(), NtError> {
        if proprietario_fidato(&self.proprietario()?) || self.etichetta_alta() {
            Ok(())
        } else {
            Err(NtError::IdentitaRifiutata)
        }
    }

    /// Vero se il tubo porta l'etichetta di integrità alta. L'aiuto gira con
    /// l'utente della macchina, quindi il proprietario non basta: l'etichetta alta
    /// la può mettere solo un processo a integrità alta, non un programma normale.
    fn etichetta_alta(&self) -> bool {
        let mut sd = PSECURITY_DESCRIPTOR::default();
        // SAFETY: l'handle è aperto e vivo; `sd` si libera qui sotto.
        let esito = unsafe {
            GetSecurityInfo(
                self.handle,
                SE_KERNEL_OBJECT,
                LABEL_SECURITY_INFORMATION,
                None,
                None,
                None,
                None,
                Some(&mut sd),
            )
        };
        if esito.is_err() || sd.0.is_null() {
            return false;
        }
        let sd = Sd(sd);
        let mut testo = PWSTR::null();
        // SAFETY: `sd` è vivo; la stringa è allocata con LocalAlloc.
        let scritto = unsafe {
            ConvertSecurityDescriptorToStringSecurityDescriptorW(
                sd.0,
                SDDL_REVISION_1,
                LABEL_SECURITY_INFORMATION,
                &mut testo,
                None,
            )
        };
        if scritto.is_err() || testo.is_null() {
            return false;
        }
        // SAFETY: `testo` è NUL-terminato dalla funzione di conversione.
        let s = unsafe { testo.to_string() }.unwrap_or_default();
        // SAFETY: `testo` proviene da LocalAlloc e non è più usato.
        unsafe {
            let _ = LocalFree(Some(HLOCAL(testo.0.cast())));
        }
        s.contains("(ML;") && (s.contains(";;;HI)") || s.contains(";;;SI)"))
    }

    /// Vero se il client sta nella sessione della console, davanti al PC.
    pub fn cliente_alla_console(&self) -> bool {
        // SAFETY: tubo server già connesso; si torna subito al proprio token.
        if unsafe { ImpersonateNamedPipeClient(self.handle) }.is_err() {
            return false;
        }
        let mut token = HANDLE::default();
        // SAFETY: GetCurrentThread è uno pseudo-handle; il thread è impersonato.
        let aperto =
            unsafe { OpenThreadToken(GetCurrentThread(), TOKEN_QUERY_SEC, true, &mut token) };
        // SAFETY: ripristina il token del thread dopo l'impersonazione.
        let _ = unsafe { RevertToSelf() };
        if aperto.is_err() {
            return false;
        }
        let sessione = sessione_da_token(token);
        // SAFETY: token aperto da OpenThreadToken.
        unsafe {
            let _ = CloseHandle(token);
        }
        // SAFETY: nessuna precondizione.
        let console = unsafe { WTSGetActiveConsoleSessionId() };
        sessione.is_ok_and(|s| s == console)
    }

    /// SID di chi ha creato il tubo.
    fn proprietario(&self) -> Result<String, NtError> {
        let mut sid = PSID::default();
        let mut sd = PSECURITY_DESCRIPTOR::default();
        // SAFETY: l'handle è aperto e vivo; `sid` punta dentro `sd`, che resta
        // allocato fino a LocalFree qui sotto.
        let esito = unsafe {
            GetSecurityInfo(
                self.handle,
                SE_KERNEL_OBJECT,
                OWNER_SECURITY_INFORMATION,
                Some(&mut sid),
                None,
                None,
                None,
                Some(&mut sd),
            )
        };
        if esito.is_err() {
            return Err(NtError::Windows("proprietario del tubo".into()));
        }
        let testo = if sid.0.is_null() {
            Err(NtError::Windows("tubo senza proprietario".into()))
        } else {
            sid_a_stringa(sid)
        };
        // SAFETY: `sd` proviene da GetSecurityInfo (LocalAlloc) e non è più usato.
        unsafe {
            let _ = LocalFree(Some(HLOCAL(sd.0)));
        }
        testo
    }
}

fn buffer_token(n: u32) -> Vec<u64> {
    let parole = (n as usize).div_ceil(std::mem::size_of::<u64>()).max(1);
    vec![0u64; parole]
}

fn sid_da_token(token: HANDLE) -> Result<String, NtError> {
    let mut n = 0u32;
    // SAFETY: prima chiamata per la lunghezza di TokenUser.
    let _ = unsafe { GetTokenInformation(token, TokenUser, None, 0, &mut n) };
    if n == 0 {
        return Err(NtError::Windows("TokenUser assente".into()));
    }
    let mut buf = buffer_token(n);
    // SAFETY: `buf` è allineato e ha almeno la lunghezza dichiarata da GetTokenInformation.
    unsafe {
        GetTokenInformation(token, TokenUser, Some(buf.as_mut_ptr().cast()), n, &mut n)
            .map_err(|e| NtError::Windows(e.to_string()))?;
    }
    // SAFETY: `buf` allineato contiene TOKEN_USER scritto dal kernel.
    let user = unsafe { &*buf.as_ptr().cast::<TOKEN_USER>() };
    sid_a_stringa(user.User.Sid)
}

fn sessione_da_token(token: HANDLE) -> Result<u32, NtError> {
    let mut sessione = 0u32;
    let mut n = 0u32;
    // SAFETY: TokenSessionId è un u32; il buffer è allineato.
    unsafe {
        GetTokenInformation(
            token,
            TokenSessionId,
            Some((&mut sessione as *mut u32).cast()),
            std::mem::size_of::<u32>() as u32,
            &mut n,
        )
        .map_err(|e| NtError::Windows(e.to_string()))?;
    }
    Ok(sessione)
}

fn identita_da_token_impersonato() -> Result<super::Identita, NtError> {
    let mut token = HANDLE::default();
    // SAFETY: GetCurrentThread è uno pseudo-handle; il thread è impersonato.
    let aperto = unsafe { OpenThreadToken(GetCurrentThread(), TOKEN_QUERY_SEC, true, &mut token) };
    aperto.map_err(|e| NtError::Windows(e.to_string()))?;
    let sid = sid_da_token(token);
    let sessione = sessione_da_token(token);
    // SAFETY: token aperto da OpenThreadToken.
    unsafe {
        let _ = CloseHandle(token);
    }
    let sid = sid?;
    if sid == "S-1-5-18" {
        return Ok(super::Identita::System);
    }
    if sid_rete().ok().as_deref() == Some(sid.as_str()) {
        return Ok(super::Identita::Rete);
    }
    if sessione? != 0 {
        Ok(super::Identita::Cliente)
    } else {
        Ok(super::Identita::Sconosciuto)
    }
}

/// Identità del processo corrente, dal token.
pub fn identita_corrente() -> Result<super::Identita, NtError> {
    // SAFETY: GetCurrentProcess restituisce un handle pseudo, non va chiuso.
    let proc = unsafe { GetCurrentProcess() };
    let mut token = HANDLE::default();
    // SAFETY: `proc` è il processo corrente; `token` riceve l'handle del token.
    unsafe {
        OpenProcessToken(proc, TOKEN_QUERY, &mut token)
            .map_err(|e| NtError::Windows(e.to_string()))?;
    }
    let sid = sid_da_token(token);
    // SAFETY: `token` è stato aperto da OpenProcessToken e non è più usato.
    unsafe {
        let _ = CloseHandle(token);
    }
    let sid = sid?;
    if sid == "S-1-5-18" {
        return Ok(super::Identita::System);
    }
    if sid_rete().ok().as_deref() == Some(sid.as_str()) {
        return Ok(super::Identita::Rete);
    }
    // SAFETY: GetCurrentProcessId non ha precondizioni.
    let pid = unsafe { GetCurrentProcessId() };
    let mut sessione = 0u32;
    // SAFETY: ProcessIdToSessionId sul PID corrente.
    unsafe {
        ProcessIdToSessionId(pid, &mut sessione).map_err(|e| NtError::Windows(e.to_string()))?;
    }
    if sessione != 0 {
        Ok(super::Identita::Cliente)
    } else {
        Ok(super::Identita::Sconosciuto)
    }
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
const ACCESS_DENIED_ACE_TYPE: u8 = 1;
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

fn sid_di_sistema(sid: &str) -> bool {
    matches!(
        sid,
        "S-1-5-18"
            | "S-1-5-32-544"
            | "S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464"
    )
}

/// Vero se qualcuno oltre SYSTEM, Administrators e TrustedInstaller può scrivere.
/// Conta anche il proprietario, che può sempre cambiare i permessi.
pub fn scrivibile_da_utenti(path: &Path) -> Result<bool, NtError> {
    let w = wide(&path.to_string_lossy());
    let mut psd = PSECURITY_DESCRIPTOR::default();
    let mut proprietario = PSID::default();
    // SAFETY: `w` è NUL-terminato; il descrittore va liberato con LocalFree.
    let err = unsafe {
        GetNamedSecurityInfoW(
            PCWSTR(w.as_ptr()),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION | OWNER_SECURITY_INFORMATION,
            Some(&mut proprietario),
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
    if proprietario.0.is_null() || !sid_di_sistema(&sid_a_stringa(proprietario)?) {
        return Ok(true);
    }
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
        if header.AceFlags & INHERIT_ONLY_ACE != 0 || header.AceType == ACCESS_DENIED_ACE_TYPE {
            continue;
        }
        // Un permesso di tipo che non si sa leggere vale come scrivibile.
        if header.AceType != ACCESS_ALLOWED_ACE_TYPE {
            return Ok(true);
        }
        // SAFETY: ACE di tipo ACCESS_ALLOWED; SidStart è dentro l'ACE.
        let allowed = unsafe { &*(ace as *const ACCESS_ALLOWED_ACE) };
        if allowed.Mask & MASCHERA_SCRITTURA == 0 {
            continue;
        }
        let sid = PSID(std::ptr::addr_of!(allowed.SidStart) as *mut _);
        if !sid_di_sistema(&sid_a_stringa(sid)?) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Vero se `ters-industry-servizio` è nel gestore servizi.
pub fn servizio_installato() -> bool {
    use windows::Win32::System::Services::{
        CloseServiceHandle, OpenSCManagerW, OpenServiceW, SC_MANAGER_CONNECT, SERVICE_QUERY_STATUS,
    };
    let nome = wide(super::super_nome_servizio());
    // SAFETY: OpenSCManagerW senza nome apre il gestore locale in sola connessione.
    let scm = match unsafe { OpenSCManagerW(None, None, SC_MANAGER_CONNECT) } {
        Ok(h) => h,
        Err(_) => return false,
    };
    // SAFETY: `scm` aperto sopra; `nome` NUL-terminato.
    let svc = unsafe { OpenServiceW(scm, PCWSTR(nome.as_ptr()), SERVICE_QUERY_STATUS) };
    // SAFETY: handle del gestore.
    unsafe {
        let _ = CloseServiceHandle(scm);
    }
    match svc {
        Ok(h) => {
            // SAFETY: handle del servizio.
            unsafe {
                let _ = CloseServiceHandle(h);
            }
            true
        }
        Err(_) => false,
    }
}

/// Servizio installato e tubo «ferma» raggiungibile, senza consumare l'istanza.
pub fn servizio_verificato() -> bool {
    servizio_installato() && tubo_presente(super::TUBO_FERMA)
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

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::PREFISSO_TUBO;

    #[test]
    fn utente_non_apre_tubo_system() {
        let nome = format!("{PREFISSO_TUBO}prova-sys-{}", std::process::id());
        let _server = crea_tubo_solo("D:(A;;GA;;;SY)", &nome).expect("crea tubo SYSTEM");
        let aperto = connetti_tubo(&nome);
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
        assert!(client.is_ok(), "AU deve accettare l'utente della CI");
        server.accetta().expect("accetta");
        let chi = server.identita_cliente().expect("token");
        assert_eq!(chi, crate::Identita::Cliente);
        assert_eq!(
            identita_corrente().expect("corrente"),
            crate::Identita::Cliente
        );
    }

    #[test]
    fn il_tubo_di_un_utente_qualunque_non_e_fidato() {
        let nome = format!("{PREFISSO_TUBO}prova-chi-{}", std::process::id());
        let t = crea_tubo_primo("D:(A;;GA;;;AU)", &nome).expect("crea");
        assert!(
            t.proprietario()
                .expect("proprietario")
                .starts_with("S-1-5-")
        );
        assert!(proprietario_fidato("S-1-5-18"));
        for estraneo in ["S-1-5-21-1-2-3-1001", "S-1-5-32-545", "S-1-1-0", ""] {
            assert!(!proprietario_fidato(estraneo), "{estraneo}");
        }
    }

    #[test]
    fn solo_un_processo_alto_mette_l_etichetta_alta() {
        let nome = format!("{PREFISSO_TUBO}prova-alta-{}", std::process::id());
        let normale = crea_tubo_primo("D:(A;;GA;;;AU)", &nome).expect("crea");
        assert!(!normale.etichetta_alta(), "senza etichetta non è alto");
        let nome = format!("{nome}-hi");
        let alto = crea_tubo_primo("D:(A;;GA;;;AU)S:(ML;;NW;;;HI)", &nome);
        if crate::integrita_corrente_alta().expect("integrità") {
            let alto = alto.expect("crea con etichetta alta");
            assert!(alto.etichetta_alta());
            let client = connetti_tubo(&nome).expect("collega");
            assert!(client.etichetta_alta(), "la vede anche chi si collega");
            alto.accetta().expect("accetta");
            let _ = alto.cliente_alla_console();
        } else {
            assert!(
                alto.is_err(),
                "un processo normale non può mettere l'etichetta"
            );
        }
    }

    #[test]
    fn piu_istanze_e_presenza_senza_collegarsi() {
        let nome = format!("{PREFISSO_TUBO}prova-first-{}", std::process::id());
        let _a = crea_tubo_solo("D:(A;;GA;;;AU)", &nome).expect("prima");
        let _b = crea_tubo_solo("D:(A;;GA;;;AU)", &nome).expect("seconda istanza");
        assert!(
            tubo_presente(&nome),
            "la presenza si vede senza aprire il tubo"
        );
    }

    #[test]
    fn client_muto_non_blocca_la_lettura() {
        let nome = format!("{PREFISSO_TUBO}prova-muto-{}", std::process::id());
        let server = crea_tubo_solo("D:(A;;GA;;;AU)", &nome).expect("crea");
        let _client = connetti_tubo(&nome).expect("client");
        server.accetta().expect("accetta");
        let mut buf = [0u8; 8];
        let esito = server.leggi_entro(&mut buf, Duration::from_millis(200));
        assert!(esito.is_err(), "il muto deve scadere: {esito:?}");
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
