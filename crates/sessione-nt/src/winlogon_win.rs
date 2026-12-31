//! Desktop di input, tastiera a schermo e campi password. Ogni `unsafe` ha SAFETY.

use super::{DesktopInput, NtError, desktop_da_nome};
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, RECT};
use windows::Win32::System::StationsAndDesktops::{
    CloseDesktop, CloseWindowStation, DESKTOP_CONTROL_FLAGS, DESKTOP_READOBJECTS,
    GetProcessWindowStation, GetUserObjectInformationW, HDESK, HWINSTA, OpenInputDesktop,
    OpenWindowStationW, SetProcessWindowStation, UOI_NAME,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, EnumWindows, FindWindowW, GWL_STYLE, GetSystemMetrics, GetWindowLongW,
    GetWindowRect, IsWindowVisible, SM_CXSCREEN, SM_CYSCREEN, WINSTA_ENUMDESKTOPS,
    WINSTA_READATTRIBUTES,
};
use windows::core::{BOOL, PCWSTR};

fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

/// Rettangolo in pixel dello schermo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rettangolo {
    /// Sinistra.
    pub left: i32,
    /// Alto.
    pub top: i32,
    /// Destra.
    pub right: i32,
    /// Basso.
    pub bottom: i32,
}

/// Stato letto sul desktop Winlogon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatoWinlogon {
    /// Tastiera a schermo visibile, con rettangolo.
    pub osk: Option<Rettangolo>,
    /// Tastiera a schermo vista, ma senza rettangolo.
    pub osk_incerta: bool,
    /// Campo password visibile.
    pub password: bool,
    /// Enumerazione delle finestre riuscita.
    pub letto: bool,
    /// Larghezza dello schermo principale.
    pub schermo_w: u32,
    /// Altezza dello schermo principale.
    pub schermo_h: u32,
}

/// Desktop di input della console. Se non si legge: sconosciuto.
pub fn desktop_input() -> DesktopInput {
    match nome_desktop_input() {
        Ok(n) => desktop_da_nome(&n),
        Err(_) => DesktopInput::Sconosciuto,
    }
}

fn nome_desktop_input() -> Result<String, NtError> {
    let winsta_nome = wide("winsta0");
    let accesso_ws = (WINSTA_READATTRIBUTES | WINSTA_ENUMDESKTOPS) as u32;
    // SAFETY: nome NUL-terminato della stazione interattiva.
    let winsta = unsafe { OpenWindowStationW(PCWSTR(winsta_nome.as_ptr()), false, accesso_ws) }
        .map_err(|e| NtError::Windows(e.to_string()))?;
    // SAFETY: stazione corrente di questo processo.
    let precedente = unsafe { GetProcessWindowStation() }.unwrap_or(HWINSTA::default());
    // SAFETY: `winsta` appena aperta.
    let impostata = unsafe { SetProcessWindowStation(winsta) };
    if impostata.is_err() {
        // SAFETY: handle aperto sopra.
        unsafe {
            let _ = CloseWindowStation(winsta);
        }
        return Err(NtError::Windows("stazione input".into()));
    }
    // SAFETY: desktop di input della stazione appena impostata.
    let desk = unsafe { OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_READOBJECTS) };
    let nome = match desk {
        Ok(d) => {
            let n = nome_oggetto(d);
            // SAFETY: desktop aperto sopra.
            unsafe {
                let _ = CloseDesktop(d);
            }
            n
        }
        Err(e) => Err(NtError::Windows(e.to_string())),
    };
    if !precedente.is_invalid() {
        // SAFETY: ripristino della stazione precedente.
        unsafe {
            let _ = SetProcessWindowStation(precedente);
        }
    }
    // SAFETY: stazione aperta in questa funzione.
    unsafe {
        let _ = CloseWindowStation(winsta);
    }
    nome
}

fn nome_oggetto(desk: HDESK) -> Result<String, NtError> {
    let mut buf = [0u16; 64];
    let mut n = 0u32;
    // SAFETY: buffer UTF-16; UOI_NAME scrive il nome del desktop.
    unsafe {
        GetUserObjectInformationW(
            HANDLE(desk.0),
            UOI_NAME,
            Some(buf.as_mut_ptr().cast()),
            (buf.len() * 2) as u32,
            Some(&mut n),
        )
    }
    .map_err(|e| NtError::Windows(e.to_string()))?;
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Ok(String::from_utf16_lossy(&buf[..len]))
}

fn hwnd_classe(classe: &str) -> Option<HWND> {
    let c = wide(classe);
    let titolo = wide("");
    // SAFETY: classe e titolo NUL-terminati.
    let hwnd = unsafe { FindWindowW(PCWSTR(c.as_ptr()), PCWSTR(titolo.as_ptr())) }.ok()?;
    if hwnd.0.is_null() {
        return None;
    }
    // SAFETY: hwnd trovato da FindWindowW.
    if !unsafe { IsWindowVisible(hwnd) }.as_bool() {
        return None;
    }
    Some(hwnd)
}

fn rettangolo_classe(classe: &str) -> Option<Rettangolo> {
    let hwnd = hwnd_classe(classe)?;
    let mut r = RECT::default();
    // SAFETY: hwnd valido; `r` riceve il rettangolo.
    unsafe { GetWindowRect(hwnd, &mut r) }.ok()?;
    Some(Rettangolo {
        left: r.left,
        top: r.top,
        right: r.right,
        bottom: r.bottom,
    })
}

struct CercaPassword {
    trovata: bool,
}

unsafe extern "system" fn figlio_password(hwnd: HWND, lp: LPARAM) -> BOOL {
    // SAFETY: `lp` è il puntatore passato da EnumChildWindows.
    let stato = unsafe { &mut *(lp.0 as *mut CercaPassword) };
    // SAFETY: hwnd enumerato.
    let stile = unsafe { GetWindowLongW(hwnd, GWL_STYLE) } as u32;
    const ES_PASSWORD: u32 = 0x0020;
    if stile & ES_PASSWORD != 0 {
        // SAFETY: hwnd enumerato.
        if unsafe { IsWindowVisible(hwnd) }.as_bool() {
            stato.trovata = true;
            return BOOL(0);
        }
    }
    BOOL(1)
}

unsafe extern "system" fn cima_password(hwnd: HWND, lp: LPARAM) -> BOOL {
    // SAFETY: stesso stato di EnumWindows.
    unsafe {
        let _ = EnumChildWindows(Some(hwnd), Some(figlio_password), lp);
        let stato = &*(lp.0 as *const CercaPassword);
        if stato.trovata {
            return BOOL(0);
        }
    }
    BOOL(1)
}

/// Legge tastiera a schermo e campo password sul desktop di questo processo.
pub fn stato_winlogon() -> StatoWinlogon {
    let osk = rettangolo_classe("OSKMainClass").or_else(|| rettangolo_classe("IPTip_Main_Window"));
    let vista = hwnd_classe("OSKMainClass").is_some() || hwnd_classe("IPTip_Main_Window").is_some();
    let mut cerca = CercaPassword { trovata: false };
    // SAFETY: `cerca` resta vivo per tutta EnumWindows.
    let enumerato = unsafe { EnumWindows(Some(cima_password), LPARAM((&raw mut cerca) as isize)) };
    // SAFETY: metriche dello schermo principale.
    let w = unsafe { GetSystemMetrics(SM_CXSCREEN) };
    // SAFETY: come sopra.
    let h = unsafe { GetSystemMetrics(SM_CYSCREEN) };
    StatoWinlogon {
        osk,
        osk_incerta: vista && osk.is_none(),
        password: cerca.trovata,
        letto: enumerato.is_ok() && w > 0 && h > 0,
        schermo_w: w.max(0) as u32,
        schermo_h: h.max(0) as u32,
    }
}
