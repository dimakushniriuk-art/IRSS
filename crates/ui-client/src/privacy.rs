//! Schermo di privacy: la finestra del cliente diventa nera e non entra
//! nella cattura, così il tecnico continua a vedere il desktop vero.

/// Esclude o riammette nella cattura le finestre di questo processo.
pub fn exclude_from_capture(exclude: bool) {
    #[cfg(windows)]
    windows_exclude(exclude);
    #[cfg(not(windows))]
    {
        let _ = exclude;
    }
}

#[cfg(windows)]
fn windows_exclude(exclude: bool) {
    use winsafe::{self as w, co, prelude::*};
    let pid = w::GetCurrentProcessId();
    let affinity = if exclude {
        co::WDA::EXCLUDEFROMCAPTURE
    } else {
        co::WDA::NONE
    };
    let _ = w::EnumWindows(|hwnd| {
        let (_, window_pid) = hwnd.GetWindowThreadProcessId();
        if window_pid == pid {
            let _ = hwnd.SetWindowDisplayAffinity(affinity);
        }
        true
    });
}
