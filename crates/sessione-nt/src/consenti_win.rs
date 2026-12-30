//! Finestra Consenti e avvio ad alta integrità. Ogni `unsafe` ha SAFETY.

use super::{NtError, Risposta, SOLO_VISTA};
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{
    CloseHandle, HANDLE, HLOCAL, HWND, LPARAM, LRESULT, LocalFree, WPARAM,
};
use windows::Win32::Security::Authorization::ConvertStringSidToSidW;
use windows::Win32::Security::{
    DuplicateTokenEx, GetTokenInformation, PSID, SID_AND_ATTRIBUTES, SecurityImpersonation,
    SetTokenInformation, TOKEN_ACCESS_MASK, TOKEN_ADJUST_DEFAULT, TOKEN_ADJUST_SESSIONID,
    TOKEN_ASSIGN_PRIMARY, TOKEN_DUPLICATE, TOKEN_MANDATORY_LABEL, TOKEN_QUERY, TokenIntegrityLevel,
    TokenSessionId,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::RemoteDesktop::{WTSGetActiveConsoleSessionId, WTSQueryUserToken};
use windows::Win32::System::Threading::{
    CREATE_UNICODE_ENVIRONMENT, CreateProcessAsUserW, GetCurrentProcess, OpenProcess,
    OpenProcessToken, PROCESS_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION, STARTUPINFOW,
};
use windows::Win32::UI::Input::{
    GetCurrentInputMessageSource, IMDT_PEN, IMDT_TOUCH, IMO_HARDWARE, INPUT_MESSAGE_SOURCE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, HMENU, IDC_ARROW,
    LoadCursorW, MSG, PM_REMOVE, PeekMessageW, PostQuitMessage, RegisterClassW, SW_SHOW,
    ShowWindow, TranslateMessage, WINDOW_EX_STYLE, WINDOW_STYLE, WM_COMMAND, WM_DESTROY, WM_QUIT,
    WNDCLASSW, WS_CAPTION, WS_CHILD, WS_EX_TOPMOST, WS_OVERLAPPED, WS_SYSMENU, WS_VISIBLE,
};
use windows::core::{PCWSTR, PWSTR};

fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

/// Esito del clic sulla finestra Consenti, letto da Windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EsitoClick {
    /// Pulsante premuto.
    pub risposta: Risposta,
    /// Clic marcato iniettato dal hook.
    pub iniettato: bool,
    /// Tocco o penna, dall'extra del messaggio.
    pub tocco: bool,
}

static INIETTATO: AtomicBool = AtomicBool::new(false);
static TOCCO: AtomicBool = AtomicBool::new(false);
static SCELTA: AtomicI32 = AtomicI32::new(0);
/// Quando è comparsa la finestra, in millisecondi dall'avvio di Windows.
static COMPARSA: AtomicU64 = AtomicU64::new(0);
/// Un clic arrivato appena la finestra compare era destinato a ciò che stava
/// sotto: non vale come Consenti.
const ATTESA_CLIC_MS: u64 = 700;

fn adesso_ms() -> u64 {
    // SAFETY: nessuna precondizione.
    unsafe { windows::Win32::System::SystemInformation::GetTickCount64() }
}

/// Integrità alta o di sistema, letta dal token del processo.
pub fn integrita_alta(pid: u32) -> Result<bool, NtError> {
    // SAFETY: OpenProcess sul PID indicato; l'handle si chiude sotto.
    let proc = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }
        .map_err(|e| NtError::Windows(e.to_string()))?;
    let mut token = HANDLE::default();
    // SAFETY: `proc` è aperto; `token` riceve l'handle.
    let aperto = unsafe { OpenProcessToken(proc, TOKEN_QUERY, &mut token) };
    // SAFETY: `proc` non serve più.
    unsafe {
        let _ = CloseHandle(proc);
    }
    aperto.map_err(|e| NtError::Windows(e.to_string()))?;
    let mut n = 0u32;
    // SAFETY: prima chiamata per la lunghezza.
    let _ = unsafe { GetTokenInformation(token, TokenIntegrityLevel, None, 0, &mut n) };
    if n == 0 {
        // SAFETY: token aperto sopra.
        unsafe {
            let _ = CloseHandle(token);
        }
        return Err(NtError::Windows("TokenIntegrityLevel assente".into()));
    }
    let parole = (n as usize).div_ceil(std::mem::size_of::<u64>()).max(1);
    let mut buf = vec![0u64; parole];
    // SAFETY: `buf` è allineato e ha almeno la lunghezza dichiarata.
    let letto = unsafe {
        GetTokenInformation(
            token,
            TokenIntegrityLevel,
            Some(buf.as_mut_ptr().cast()),
            n,
            &mut n,
        )
    };
    // SAFETY: token aperto sopra.
    unsafe {
        let _ = CloseHandle(token);
    }
    letto.map_err(|e| NtError::Windows(e.to_string()))?;
    // SAFETY: `buf` allineato contiene TOKEN_MANDATORY_LABEL scritto da GetTokenInformation.
    let label = unsafe { &*buf.as_ptr().cast::<TOKEN_MANDATORY_LABEL>() };
    let sid = label.Label.Sid;
    if sid.is_invalid() {
        return Ok(false);
    }
    // SAFETY: SID di integrità, l'ultimo RID è il livello.
    let livello = unsafe {
        let count = *windows::Win32::Security::GetSidSubAuthorityCount(sid);
        if count == 0 {
            0
        } else {
            *windows::Win32::Security::GetSidSubAuthority(sid, u32::from(count - 1))
        }
    };
    Ok(livello >= 0x3000)
}

/// Chiave macchina vista dal sistema. In sviluppo anche `key.cbor` simulato, senza feature.
pub fn usb_macchina_presente(usb: Option<&Path>) -> bool {
    #[cfg(debug_assertions)]
    {
        if let Some(p) = usb {
            let sim = p.join("TERS-INDUSTRY-SIM").join("key.cbor");
            if sim.is_file() || p.join("key.cbor").is_file() {
                return true;
            }
        }
        for lettera in b'A'..=b'Z' {
            let path = format!("{}:\\TERS-INDUSTRY-SIM\\key.cbor", lettera as char);
            if Path::new(&path).is_file() {
                return true;
            }
        }
    }
    #[cfg(not(debug_assertions))]
    {
        let _ = usb;
    }
    false
}

/// Origine del messaggio che ha premuto il pulsante, tastiera compresa.
fn origine_del_messaggio() -> (bool, bool) {
    let mut src = INPUT_MESSAGE_SOURCE::default();
    // SAFETY: chiamata valida durante la gestione del messaggio di input.
    let ok = unsafe { GetCurrentInputMessageSource(&mut src) };
    if ok.is_err() {
        return (true, false);
    }
    let hardware = src.originId == IMO_HARDWARE;
    let tocco = hardware && (src.deviceType == IMDT_TOUCH || src.deviceType == IMDT_PEN);
    (!hardware, tocco)
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_COMMAND => {
            let id = (wparam.0 & 0xFFFF) as i32;
            let presto =
                adesso_ms().saturating_sub(COMPARSA.load(Ordering::SeqCst)) < ATTESA_CLIC_MS;
            if id == 2 || ((id == 1 || id == 3) && !presto) {
                let (iniettato, tocco) = origine_del_messaggio();
                INIETTATO.store(iniettato, Ordering::SeqCst);
                TOCCO.store(tocco, Ordering::SeqCst);
                // Un sì non hardware si tratta come rifiuto.
                let scelta = if iniettato { 2 } else { id };
                SCELTA.store(scelta, Ordering::SeqCst);
                // SAFETY: hwnd della finestra Consenti.
                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            // SAFETY: chiude il ciclo messaggi di questo thread.
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        _ => {
            // SAFETY: messaggi non gestiti.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
    }
}

/// Mostra Consenti nella sessione corrente. Il nome è quello del certificato.
/// Con `solo_vista` il tecnico ha chiesto solo di vedere: il pulsante
/// dell'accesso completo non c'è.
pub fn mostra_consenti(nome: &str, solo_vista: bool) -> Result<EsitoClick, NtError> {
    if !integrita_corrente_alta()? {
        return Ok(EsitoClick {
            risposta: Risposta::No,
            iniettato: false,
            tocco: false,
        });
    }
    INIETTATO.store(false, Ordering::SeqCst);
    TOCCO.store(false, Ordering::SeqCst);
    SCELTA.store(0, Ordering::SeqCst);
    let class = wide("TERSConsenti");
    let title = wide("TERS Industry");
    // Un nome molto lungo non deve spingere i pulsanti fuori vista.
    let chi: String = nome.chars().filter(|c| !c.is_control()).take(120).collect();
    let testo = wide(&if solo_vista {
        format!(
            "Un tecnico chiede di vedere questo schermo.\r\nA technician asks to see this screen.\r\n\r\n{chi}"
        )
    } else {
        format!(
            "Un tecnico chiede di usare questo PC: schermo, mouse, tastiera e file.\r\nA technician asks to use this PC: screen, mouse, keyboard and files.\r\n\r\n{chi}"
        )
    });
    // Pulsanti da sinistra. Il numero è quello letto in `wndproc`.
    let mut pulsanti = vec![
        (3usize, wide("Solo vedere / View only")),
        (2, wide("Rifiuta / Deny")),
    ];
    if !solo_vista {
        pulsanti.insert(0, (1, wide("Consenti tutto / Allow all")));
    }
    // SAFETY: GetModuleHandleW(None) restituisce il modulo corrente.
    let inst = unsafe { GetModuleHandleW(None) }.map_err(|e| NtError::Windows(e.to_string()))?;
    let wc = WNDCLASSW {
        lpfnWndProc: Some(wndproc),
        hInstance: inst.into(),
        lpszClassName: PCWSTR(class.as_ptr()),
        // SAFETY: cursore di sistema.
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW) }.unwrap_or_default(),
        // SAFETY: risorsa 1 di questo programma, l'icona messa da build.rs. Se
        // manca resta quella di Windows.
        hIcon: unsafe {
            windows::Win32::UI::WindowsAndMessaging::LoadIconW(
                Some(inst.into()),
                PCWSTR(std::ptr::without_provenance(1)),
            )
        }
        .unwrap_or_default(),
        ..Default::default()
    };
    // SAFETY: classe di finestra di questo processo.
    unsafe {
        let _ = RegisterClassW(&wc);
    }
    // SAFETY: CreateWindowExW con stringhe NUL-terminate.
    let hwnd = unsafe {
        CreateWindowExW(
            // Sempre in primo piano: chi è alla macchina deve vederla anche se
            // un altro programma occupa lo schermo.
            WS_EX_TOPMOST,
            PCWSTR(class.as_ptr()),
            PCWSTR(title.as_ptr()),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
            200,
            200,
            592,
            260,
            None,
            None,
            Some(inst.into()),
            None,
        )
    }
    .map_err(|e| NtError::Windows(e.to_string()))?;
    // SAFETY: controlli figli della finestra appena creata.
    unsafe {
        let _ = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            PCWSTR(wide("STATIC").as_ptr()),
            PCWSTR(testo.as_ptr()),
            // SS_NOPREFIX: una «&» nel nome si vede com'è.
            WS_CHILD | WS_VISIBLE | WINDOW_STYLE(0x80),
            16,
            16,
            544,
            120,
            Some(hwnd),
            None,
            Some(inst.into()),
            None,
        );
        let largo = (544 - 16 * (pulsanti.len() as i32 - 1)) / pulsanti.len() as i32;
        for (n, (id, testo)) in pulsanti.iter().enumerate() {
            let _ = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                PCWSTR(wide("BUTTON").as_ptr()),
                PCWSTR(testo.as_ptr()),
                WS_CHILD | WS_VISIBLE,
                16 + n as i32 * (largo + 16),
                156,
                largo,
                48,
                Some(hwnd),
                Some(HMENU(std::ptr::without_provenance_mut(*id))),
                Some(inst.into()),
                None,
            );
        }
        let _ = ShowWindow(hwnd, SW_SHOW);
    }
    COMPARSA.store(adesso_ms(), Ordering::SeqCst);
    let secs = std::env::current_exe()
        .ok()
        .map(|e| super::consenti_secs_da_cfg(&e))
        .unwrap_or(super::CONSENTI_SECS_PREDEFINITO);
    let fine = Instant::now() + Duration::from_secs(secs);
    let mut msg = MSG::default();
    loop {
        if Instant::now() >= fine {
            // SAFETY: scadenza della richiesta, si chiude la finestra.
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
            break;
        }
        // SAFETY: PeekMessageW sulla coda di questo thread.
        let letto = unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) };
        if !letto.as_bool() {
            std::thread::sleep(Duration::from_millis(20));
            continue;
        }
        if msg.message == WM_QUIT {
            break;
        }
        // SAFETY: messaggio tolto dalla coda di questo thread.
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    let risposta = match SCELTA.load(Ordering::SeqCst) {
        _ if INIETTATO.load(Ordering::SeqCst) => Risposta::No,
        1 if !solo_vista => Risposta::Completo,
        3 => Risposta::SoloVista,
        _ => Risposta::No,
    };
    Ok(EsitoClick {
        risposta,
        iniettato: INIETTATO.load(Ordering::SeqCst),
        tocco: TOCCO.load(Ordering::SeqCst),
    })
}

fn token_sessione_utente() -> Result<HANDLE, NtError> {
    let sessione = {
        // SAFETY: nessuna precondizione.
        unsafe { WTSGetActiveConsoleSessionId() }
    };
    let mut user = HANDLE::default();
    // SAFETY: token dell'utente della console; serve SYSTEM.
    unsafe { WTSQueryUserToken(sessione, &mut user) }
        .map_err(|e| NtError::Windows(e.to_string()))?;
    let mut primario = HANDLE::default();
    let accesso = TOKEN_ACCESS_MASK(
        TOKEN_ASSIGN_PRIMARY.0
            | TOKEN_DUPLICATE.0
            | TOKEN_QUERY.0
            | TOKEN_ADJUST_DEFAULT.0
            | TOKEN_ADJUST_SESSIONID.0,
    );
    // SAFETY: DuplicateTokenEx sul token dell'utente, senza token collegato di amministratore.
    let dup = unsafe {
        DuplicateTokenEx(
            user,
            accesso,
            None,
            SecurityImpersonation,
            windows::Win32::Security::TokenPrimary,
            &mut primario,
        )
    };
    // SAFETY: handle aperto sopra.
    unsafe {
        let _ = CloseHandle(user);
    }
    dup.map_err(|e| NtError::Windows(e.to_string()))?;
    // Se l'integrità non sale, il processo resta medio e Consenti nega.
    let _ = imposta_integrita_alta(primario);
    Ok(primario)
}

/// Alza l'integrità a High senza aggiungere privilegi di amministratore.
fn imposta_integrita_alta(token: HANDLE) -> Result<(), NtError> {
    let w = wide("S-1-16-12288");
    let mut sid = PSID::default();
    // SAFETY: `w` è NUL-terminato; il SID allocato si libera con LocalFree.
    unsafe { ConvertStringSidToSidW(PCWSTR(w.as_ptr()), &mut sid) }
        .map_err(|e| NtError::Windows(e.to_string()))?;
    let label = TOKEN_MANDATORY_LABEL {
        Label: SID_AND_ATTRIBUTES {
            Sid: sid,
            Attributes: 0x20,
        },
    };
    // SAFETY: `label` resta valido per tutta SetTokenInformation; il SID è quello appena allocato.
    let esito = unsafe {
        SetTokenInformation(
            token,
            TokenIntegrityLevel,
            (&raw const label).cast(),
            std::mem::size_of::<TOKEN_MANDATORY_LABEL>() as u32,
        )
    };
    // SAFETY: SID allocato da ConvertStringSidToSidW.
    unsafe {
        let _ = LocalFree(Some(HLOCAL(sid.0)));
    }
    esito.map_err(|e| NtError::Windows(e.to_string()))
}

/// Processo Consenti. L'handle resta nel crate: le funzioni pubbliche non espongono HANDLE.
#[derive(Debug)]
pub struct Processo {
    handle: HANDLE,
}

impl Processo {
    /// Vero se il processo è già finito.
    pub fn finito(&self) -> bool {
        use windows::Win32::Foundation::WAIT_OBJECT_0;
        use windows::Win32::System::Threading::WaitForSingleObject;
        // SAFETY: handle di processo valido finché `self` esiste; attesa nulla.
        unsafe { WaitForSingleObject(self.handle, 0) == WAIT_OBJECT_0 }
    }
}

impl Drop for Processo {
    fn drop(&mut self) {
        if !self.handle.is_invalid() {
            // SAFETY: handle di processo aperto da CreateProcessAsUserW e non ancora chiuso.
            unsafe {
                let _ = CloseHandle(self.handle);
            }
            self.handle = HANDLE::default();
        }
    }
}

fn coda(solo_vista: bool) -> String {
    if solo_vista {
        format!(" {SOLO_VISTA}")
    } else {
        String::new()
    }
}

/// Avvia `exe consenti --nome` nella sessione utente, a integrità alta se il sistema lo consente.
pub fn lancia_consenti_alto(
    exe: &Path,
    nome: &str,
    solo_vista: bool,
) -> Result<(u32, Processo), NtError> {
    let cmd = format!(
        "\"{}\" consenti{} --nome \"{}\"",
        exe.display(),
        coda(solo_vista),
        nome.replace(|c: char| c == '"' || c == '\\' || c.is_control(), "")
    );
    lancia_nella_sessione(&cmd)
}

/// Avvia l'aiuto elevato nella sessione utente, desktop Default.
pub fn lancia_aiuto_alto(exe: &Path, solo_vista: bool) -> Result<(u32, Processo), NtError> {
    let cmd = format!("\"{}\"{}", exe.display(), coda(solo_vista));
    lancia_nella_sessione(&cmd)
}

/// Dopo uno stop: un processo breve che alza i tasti rimasti premuti dal tecnico.
pub fn lancia_rilascio(exe: &Path) -> Result<(), NtError> {
    lancia_nella_sessione(&format!("\"{}\" rilascia", exe.display())).map(|_| ())
}

/// Avvia l'aiuto SYSTEM sul desktop Winlogon della sessione console.
pub fn lancia_aiuto_winlogon(exe: &Path, solo_vista: bool) -> Result<(u32, Processo), NtError> {
    let cmd = format!("\"{}\"{}", exe.display(), coda(solo_vista));
    let token = token_system_sessione()?;
    let esito = lancia_con_token(token, &cmd, "winsta0\\Winlogon");
    // SAFETY: token duplicato in token_system_sessione.
    unsafe {
        let _ = CloseHandle(token);
    }
    esito
}

fn token_system_sessione() -> Result<HANDLE, NtError> {
    let sessione = {
        // SAFETY: nessuna precondizione.
        unsafe { WTSGetActiveConsoleSessionId() }
    };
    let mut proc_tok = HANDLE::default();
    let accesso = TOKEN_ACCESS_MASK(
        TOKEN_ASSIGN_PRIMARY.0
            | TOKEN_DUPLICATE.0
            | TOKEN_QUERY.0
            | TOKEN_ADJUST_DEFAULT.0
            | TOKEN_ADJUST_SESSIONID.0,
    );
    // SAFETY: token del servizio SYSTEM.
    unsafe { OpenProcessToken(GetCurrentProcess(), accesso, &mut proc_tok) }
        .map_err(|e| NtError::Windows(e.to_string()))?;
    let mut primario = HANDLE::default();
    // SAFETY: duplicato primario del token SYSTEM.
    let dup = unsafe {
        DuplicateTokenEx(
            proc_tok,
            accesso,
            None,
            SecurityImpersonation,
            windows::Win32::Security::TokenPrimary,
            &mut primario,
        )
    };
    // SAFETY: handle aperto sopra.
    unsafe {
        let _ = CloseHandle(proc_tok);
    }
    dup.map_err(|e| NtError::Windows(e.to_string()))?;
    // SAFETY: `sessione` è l'id della console; SYSTEM ha SeTcbPrivilege.
    let messo = unsafe {
        SetTokenInformation(
            primario,
            TokenSessionId,
            (&raw const sessione).cast(),
            std::mem::size_of::<u32>() as u32,
        )
    };
    if messo.is_err() {
        // SAFETY: token duplicato sopra.
        unsafe {
            let _ = CloseHandle(primario);
        }
        return Err(NtError::Windows("sessione token SYSTEM".into()));
    }
    Ok(primario)
}

fn lancia_nella_sessione(comando: &str) -> Result<(u32, Processo), NtError> {
    let token = token_sessione_utente()?;
    let esito = lancia_con_token(token, comando, "winsta0\\default");
    // SAFETY: token duplicato in token_sessione_utente.
    unsafe {
        let _ = CloseHandle(token);
    }
    esito
}

fn lancia_con_token(
    token: HANDLE,
    comando: &str,
    desktop_nome: &str,
) -> Result<(u32, Processo), NtError> {
    let mut cmd = wide(comando);
    let desktop = wide(desktop_nome);
    let mut si = STARTUPINFOW {
        cb: std::mem::size_of::<STARTUPINFOW>() as u32,
        lpDesktop: PWSTR(desktop.as_ptr() as *mut u16),
        ..Default::default()
    };
    let mut pi = PROCESS_INFORMATION::default();
    // SAFETY: token primario; `cmd` è mutabile e NUL-terminato; `desktop` resta vivo.
    let creato = unsafe {
        CreateProcessAsUserW(
            Some(token),
            None,
            Some(PWSTR(cmd.as_mut_ptr())),
            None,
            None,
            false,
            CREATE_UNICODE_ENVIRONMENT,
            None,
            None,
            &si,
            &mut pi,
        )
    };
    let _ = &mut si;
    creato.map_err(|e| NtError::Windows(e.to_string()))?;
    // SAFETY: thread handle del processo figlio, non serve al chiamante.
    unsafe {
        let _ = CloseHandle(pi.hThread);
    }
    Ok((
        pi.dwProcessId,
        Processo {
            handle: pi.hProcess,
        },
    ))
}

/// Il processo di rete chiede Consenti al servizio sul tubo comandi.
pub fn chiedi_consenti(nome: &str, solo_vista: bool) -> Result<Risposta, NtError> {
    let tubo = super::connetti_tubo(super::TUBO_COMANDI)?;
    let ordine = if solo_vista { "VISTA" } else { "CONSENTI" };
    let msg = format!("{ordine} {nome}");
    tubo.scrivi(msg.as_bytes())?;
    let mut buf = [0u8; 16];
    let n = tubo.leggi(&mut buf)?;
    Ok(Risposta::da_testo(&buf[..n]))
}

fn chiedi_comando(msg: &str) -> Result<&'static str, NtError> {
    let tubo = super::connetti_tubo(super::TUBO_COMANDI)?;
    tubo.scrivi(msg.as_bytes())?;
    let mut buf = [0u8; 16];
    let n = tubo.leggi(&mut buf)?;
    if buf[..n].starts_with(b"SI") {
        Ok("ok")
    } else if buf[..n].starts_with(b"VIETATO") {
        Ok("vietato")
    } else {
        Ok("negato")
    }
}

/// Il processo di rete chiede il riavvio e il biglietto.
pub fn chiedi_riavvio(
    sessione: &str,
    tecnico: &str,
    macchina: &str,
) -> Result<&'static str, NtError> {
    chiedi_comando(&format!("RIAVVIO {sessione} {tecnico} {macchina}"))
}

/// Il processo di rete chiede se il biglietto vale per questo tecnico.
pub fn chiedi_ripresa(tecnico: &str, macchina: &str) -> Result<&'static str, NtError> {
    chiedi_comando(&format!("RIPRESA {tecnico} {macchina}"))
}

/// Il processo di rete chiede Ctrl+Alt+Canc al servizio.
pub fn chiedi_sas() -> Result<&'static str, NtError> {
    let tubo = super::connetti_tubo(super::TUBO_COMANDI)?;
    tubo.scrivi(b"SAS")?;
    let mut buf = [0u8; 16];
    let n = tubo.leggi(&mut buf)?;
    if buf[..n].starts_with(b"SI") {
        Ok("ok")
    } else if buf[..n].starts_with(b"VIETATO") {
        Ok("vietato")
    } else {
        Ok("negato")
    }
}

/// Termina il processo Consenti, se è ancora aperto.
pub fn ferma_processo(pid: u32) -> Result<(), NtError> {
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess};
    if pid == 0 {
        return Ok(());
    }
    // SAFETY: OpenProcess sul PID della finestra Consenti avviata dal servizio.
    let proc = unsafe { OpenProcess(PROCESS_TERMINATE, false, pid) }
        .map_err(|e| NtError::Windows(e.to_string()))?;
    // SAFETY: handle aperto sopra; 1 = uscita forzata per stop.
    let esito = unsafe { TerminateProcess(proc, 1) };
    // SAFETY: handle aperto sopra.
    unsafe {
        let _ = CloseHandle(proc);
    }
    esito.map_err(|e| NtError::Windows(e.to_string()))
}

/// Il programma del cliente chiede «ferma» sul tubo dedicato e aspetta OK.
pub fn manda_ferma() -> Result<(), NtError> {
    manda_sul_ferma(b"FERMA", "ferma senza OK")
}

/// Il programma del cliente chiede di avviare la rete, con chiave presente.
pub fn manda_avvia() -> Result<(), NtError> {
    manda_sul_ferma(b"AVVIA", "avvia senza OK")
}

fn manda_sul_ferma(msg: &[u8], senza_ok: &str) -> Result<(), NtError> {
    let mut ultimo = NtError::Windows("tubo ferma assente".into());
    for _ in 0..5 {
        match super::connetti_tubo(super::TUBO_FERMA) {
            Ok(tubo) => {
                if let Err(e) = tubo.scrivi(msg) {
                    ultimo = e;
                } else {
                    let mut buf = [0u8; 8];
                    match tubo.leggi_entro(&mut buf, std::time::Duration::from_secs(1)) {
                        Ok(n) if buf[..n].starts_with(b"OK") => return Ok(()),
                        Ok(_) => {
                            ultimo = NtError::Windows(senza_ok.into());
                        }
                        Err(e) => ultimo = e,
                    }
                }
            }
            Err(e) => ultimo = e,
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    Err(ultimo)
}

/// Attende la fine del processo Consenti.
pub fn attendi_processo(processo: Processo) -> Result<u32, NtError> {
    attendi_processo_finche(processo, || false)
}

/// Attende Consenti, ma esce se `stop` diventa vero. Lo stop del servizio non resta bloccato.
pub fn attendi_processo_finche(
    processo: Processo,
    stop: impl Fn() -> bool,
) -> Result<u32, NtError> {
    use windows::Win32::Foundation::WAIT_OBJECT_0;
    use windows::Win32::System::Threading::WaitForSingleObject;
    let h = processo.handle;
    loop {
        if stop() {
            // SAFETY: handle di processo restituito da CreateProcessAsUserW.
            unsafe {
                let _ = windows::Win32::System::Threading::TerminateProcess(h, 1);
            }
            return Ok(1);
        }
        // SAFETY: handle di processo restituito da CreateProcessAsUserW.
        let attesa = unsafe { WaitForSingleObject(h, 200) };
        if attesa == WAIT_OBJECT_0 {
            break;
        }
    }
    let mut code = 1u32;
    // SAFETY: processo già terminato.
    unsafe {
        windows::Win32::System::Threading::GetExitCodeProcess(h, &mut code)
            .map_err(|e| NtError::Windows(e.to_string()))?;
    }
    Ok(code)
}

/// Integrità del processo corrente.
pub fn integrita_corrente_alta() -> Result<bool, NtError> {
    // SAFETY: GetCurrentProcess è uno pseudo-handle.
    let pid = unsafe { windows::Win32::System::Threading::GetCurrentProcessId() };
    let _ = GetCurrentProcess;
    integrita_alta(pid)
}

/// Percorso USB da file di configurazione accanto all'eseguibile.
pub fn usb_da_cfg(exe: &Path) -> Option<PathBuf> {
    let cfg = exe.parent()?.join("ters-industry-servizio.cfg");
    let testo = std::fs::read_to_string(cfg).ok()?;
    for line in testo.lines() {
        let line = line.trim();
        if let Some(v) = line.strip_prefix("usb") {
            let v = v.trim().trim_start_matches('=').trim();
            if v == "auto" {
                return super::trova_chiavetta_macchina();
            }
            if !v.is_empty() {
                return Some(PathBuf::from(v));
            }
        }
    }
    None
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn key_cbor_simulato_vale_in_sviluppo() {
        let dir = std::env::temp_dir().join(format!("ters-sim-{}", std::process::id()));
        let sim = dir.join("TERS-INDUSTRY-SIM");
        std::fs::create_dir_all(&sim).expect("cartella");
        std::fs::write(sim.join("key.cbor"), b"k").expect("chiave");
        let vista = usb_macchina_presente(Some(&dir));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(vista, "in sviluppo key.cbor deve valere senza sim-usb");
    }
}
