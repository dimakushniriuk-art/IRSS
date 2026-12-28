//! Blocco di mouse, touch e tastiera locali sul PC del cliente.
//!
//! Su Windows non si usa `BlockInput`: fermerebbe anche il clic su End e la
//! combinazione di stop. Si usano hook a basso livello, tramite la libreria
//! `inputs` (MIT OR Apache-2.0). L'input fisico si sopprime; quello iniettato
//! dal tecnico passa. Il mouse fisico può ancora raggiungere End. La
//! combinazione di stop resta visibile all'hook anche a tastiera bloccata.
//!
//! Fuori da Windows non c'è un desktop da bloccare: la funzione registra solo
//! la richiesta.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

static BLOCKED: AtomicBool = AtomicBool::new(false);
static GUARD: Mutex<Option<Guard>> = Mutex::new(None);

struct Guard {
    #[cfg(windows)]
    listener: Option<inputs::Listener>,
}

/// Ascolta l'origine di mouse e tastiera senza bloccare l'input locale.
/// Serve al consenso: un clic inviato dal tecnico non vale.
pub fn watch_local_pointer() {
    start_guard();
}

/// Avvia l'ascolto della combinazione e dell'origine dei clic.
/// Su Windows installa gli hook. Fuori da Windows non fa nulla.
pub fn start_guard() {
    let Ok(mut slot) = GUARD.lock() else {
        return;
    };
    if slot.is_some() {
        return;
    }
    #[cfg(windows)]
    {
        match inputs::Listener::builder().start(on_event) {
            Ok(listener) => {
                *slot = Some(Guard {
                    listener: Some(listener),
                });
            }
            Err(e) => {
                eprintln!("Stop guard not available: {e}");
                *slot = Some(Guard { listener: None });
            }
        }
    }
    #[cfg(not(windows))]
    {
        *slot = Some(Guard {});
    }
}

/// Toglie gli hook. Il blocco locale si spegne.
pub fn stop_guard() {
    BLOCKED.store(false, Ordering::SeqCst);
    let Ok(mut slot) = GUARD.lock() else {
        return;
    };
    if let Some(guard) = slot.take() {
        #[cfg(windows)]
        if let Some(listener) = guard.listener {
            listener.stop();
        }
        #[cfg(not(windows))]
        let _ = guard;
    }
}

/// Blocca o sblocca mouse, touch e tastiera locali.
///
/// Il mouse fisico resta libero di muoversi fino a End. A fine sessione si
/// richiama con `false`. Se il processo termina, Windows toglie gli hook.
pub fn set_local_blocked(blocked: bool) -> Result<(), crate::InputError> {
    BLOCKED.store(blocked, Ordering::SeqCst);
    if blocked {
        start_guard();
    }
    Ok(())
}

/// Vero se il blocco locale è acceso.
pub fn local_blocked() -> bool {
    BLOCKED.load(Ordering::SeqCst)
}

#[cfg(windows)]
fn on_event(event: &inputs::Event) -> inputs::EventDisposition {
    use inputs::{EventDisposition, EventKind, PressState};

    match &event.kind {
        EventKind::Key(key) => {
            let phys = phys_key(key.physical);
            let down = key.state == PressState::Pressed;
            crate::stop::feed_physical_key(phys, down, event.injected);
            if !event.injected && local_blocked() {
                return EventDisposition::Suppress;
            }
        }
        EventKind::Button(button) => {
            crate::stop::note_pointer(event.injected);
            if !event.injected && local_blocked() && button.state == PressState::Pressed {
                if cursor_on_end() {
                    return EventDisposition::Pass;
                }
                return EventDisposition::Suppress;
            }
            if !event.injected && local_blocked() {
                // Il rilascio fuori da End non deve restare premuto altrove:
                // se il clic era stato soppresso, sopprimi anche il rilascio.
                if !cursor_on_end() {
                    return EventDisposition::Suppress;
                }
            }
        }
        EventKind::Scroll(_) => {
            if !event.injected && local_blocked() {
                return EventDisposition::Suppress;
            }
        }
        EventKind::Motion(_) => {
            crate::stop::note_pointer(event.injected);
        }
        EventKind::CaptureInterrupted => {}
        _ => {}
    }
    EventDisposition::Pass
}

#[cfg(windows)]
fn phys_key(physical: inputs::PhysicalKey) -> crate::stop::PhysKey {
    use inputs::{KeyCode, PhysicalKey};
    match physical {
        PhysicalKey::Code(KeyCode::ControlLeft | KeyCode::ControlRight) => {
            crate::stop::PhysKey::Ctrl
        }
        PhysicalKey::Code(KeyCode::ShiftLeft | KeyCode::ShiftRight) => crate::stop::PhysKey::Shift,
        PhysicalKey::Code(KeyCode::F12) => crate::stop::PhysKey::Trigger,
        _ => crate::stop::PhysKey::Other,
    }
}

#[cfg(windows)]
fn cursor_on_end() -> bool {
    winsafe::GetCursorPos()
        .ok()
        .is_some_and(|p| crate::stop::stop_or_phone_contains(p.x, p.y))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn fuori_da_windows_il_blocco_locale_riesce() {
        set_local_blocked(true).unwrap();
        assert!(local_blocked());
        set_local_blocked(false).unwrap();
        assert!(!local_blocked());
    }
}
