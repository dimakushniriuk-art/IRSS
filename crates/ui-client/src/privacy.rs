//! Finestre fuori dalla cattura: lo schermo di privacy (il tecnico continua a
//! vedere il desktop vero) e, sempre, la cornice e i segni sul PC del cliente.

/// Esclude dalla cattura le finestre di questo processo: tutte con `tutte`,
/// altrimenti solo cornice e segni.
pub fn exclude_from_capture(tutte: bool) {
    #[cfg(windows)]
    windows_exclude(tutte);
    #[cfg(not(windows))]
    {
        let _ = tutte;
    }
}

#[cfg(windows)]
fn windows_exclude(tutte: bool) {
    use winsafe::{self as w, co};
    let pid = w::GetCurrentProcessId();
    let _ = w::EnumWindows(|hwnd| {
        let (_, window_pid) = hwnd.GetWindowThreadProcessId();
        if window_pid == pid {
            let sua = hwnd
                .GetWindowText()
                .is_ok_and(|t| crate::finestre::FUORI_CATTURA.contains(&t.as_str()));
            let _ = hwnd.SetWindowDisplayAffinity(if tutte || sua {
                co::WDA::EXCLUDEFROMCAPTURE
            } else {
                co::WDA::NONE
            });
        }
        true
    });
}
