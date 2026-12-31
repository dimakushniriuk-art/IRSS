//! Blocco di mouse, touch e tastiera locali sul PC del cliente.
//!
//! Su Windows non si usa `BlockInput`: fermerebbe anche il clic su End e la
//! combinazione di stop. Si usano hook a basso livello, tramite la libreria
//! `inputs` (MIT OR Apache-2.0). L'input fisico si sopprime; quello iniettato
//! dal tecnico passa. Il mouse fisico può ancora raggiungere End. La
//! combinazione di stop resta visibile all'hook anche a tastiera bloccata.
//!
//! Touch e penna: `inputs` vede solo tasti, pulsanti, rotella e movimento del
//! mouse. Windows può promuovere un tocco a evento del mouse; spesso lo marca
//! iniettato, e la libreria non distingue quel caso da un clic del tecnico.
//! La prova su un PC con schermo touch sta nel collaudo manuale.
//!
//! Fuori da Windows non c'è un desktop da bloccare: la funzione registra solo
//! la richiesta.

use std::collections::HashSet;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

static BLOCKED: AtomicBool = AtomicBool::new(false);
static GUARD: Mutex<Option<Guard>> = Mutex::new(None);

/// Le prove che accendono o spengono gli hook condividono lo stato del processo:
/// si eseguono una alla volta.
#[cfg(test)]
pub(crate) static PROVE_HOOK: Mutex<()> = Mutex::new(());
static FILTER: Mutex<Option<HoldFilter>> = Mutex::new(None);

#[cfg(test)]
static FAIL_HOOK: AtomicBool = AtomicBool::new(false);

struct Guard {
    #[cfg(windows)]
    listener: inputs::Listener,
}

/// Quali pressioni sono state soppresse. Il rilascio si sopprime solo allora:
/// un tasto o un pulsante premuto prima del blocco deve potersi rilasciare.
#[derive(Debug, Default)]
pub struct HoldFilter {
    keys: HashSet<u64>,
    buttons: HashSet<u16>,
}

impl HoldFilter {
    /// Filtro vuoto.
    pub fn new() -> Self {
        Self {
            keys: HashSet::new(),
            buttons: HashSet::new(),
        }
    }

    /// `true` se l'evento va soppresso. Gli eventi iniettati passano sempre.
    pub fn key(&mut self, id: u64, down: bool, injected: bool, blocked: bool) -> bool {
        decide(&mut self.keys, id, down, injected, blocked)
    }

    /// Come [`HoldFilter::key`], per un pulsante del puntatore.
    pub fn button(&mut self, id: u16, down: bool, injected: bool, blocked: bool) -> bool {
        decide(&mut self.buttons, id, down, injected, blocked)
    }
}

fn decide<T: Eq + std::hash::Hash + Copy>(
    held: &mut HashSet<T>,
    id: T,
    down: bool,
    injected: bool,
    blocked: bool,
) -> bool {
    if injected {
        return false;
    }
    if down {
        if blocked {
            held.insert(id);
            true
        } else {
            false
        }
    } else {
        held.remove(&id)
    }
}

/// Ascolta l'origine di mouse e tastiera senza bloccare l'input locale.
/// Serve al consenso: un clic inviato dal tecnico non vale.
pub fn watch_local_pointer() {
    let _ = start_guard();
}

/// Avvia l'ascolto della combinazione e dell'origine dei clic.
/// Su Windows installa gli hook. Fuori da Windows non fa nulla.
pub fn start_guard() -> Result<(), crate::InputError> {
    #[cfg(test)]
    if FAIL_HOOK.load(Ordering::SeqCst) {
        return Err(crate::InputError::Hook("prova".into()));
    }
    let Ok(mut slot) = GUARD.lock() else {
        return Err(crate::InputError::Hook("lock".into()));
    };
    if slot.is_some() {
        return Ok(());
    }
    #[cfg(windows)]
    {
        match inputs::Listener::builder().start(on_event) {
            Ok(listener) => {
                *slot = Some(Guard { listener });
                Ok(())
            }
            Err(e) => Err(crate::InputError::Hook(e.to_string())),
        }
    }
    #[cfg(not(windows))]
    {
        *slot = Some(Guard {});
        Ok(())
    }
}

/// Vero se l'origine di clic e tasti si può leggere.
/// Su Windows serve l'hook; senza, Consenti e End si negano.
pub fn origine_verificabile() -> bool {
    #[cfg(not(windows))]
    {
        true
    }
    #[cfg(windows)]
    {
        GUARD.lock().ok().is_some_and(|g| g.is_some())
    }
}

/// Toglie gli hook. Il blocco locale si spegne.
pub fn stop_guard() {
    BLOCKED.store(false, Ordering::SeqCst);
    if let Ok(mut filter) = FILTER.lock() {
        *filter = Some(HoldFilter::new());
    }
    let Ok(mut slot) = GUARD.lock() else {
        return;
    };
    if let Some(guard) = slot.take() {
        #[cfg(windows)]
        guard.listener.stop();
        #[cfg(not(windows))]
        let _ = guard;
    }
}

/// Blocca o sblocca mouse, touch e tastiera locali.
///
/// Il mouse fisico resta libero di muoversi fino a End. A fine sessione si
/// richiama con `false`. Se il processo termina, Windows toglie gli hook.
/// Se gli hook non partono, il blocco non si accende.
pub fn set_local_blocked(blocked: bool) -> Result<(), crate::InputError> {
    if blocked {
        start_guard()?;
        BLOCKED.store(true, Ordering::SeqCst);
    } else {
        BLOCKED.store(false, Ordering::SeqCst);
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
            crate::stop::note_key(event.injected);
            crate::stop::feed_physical_key(phys, down, event.injected);
            let id = key_id(key.physical);
            let suppress = FILTER
                .lock()
                .map(|mut f| {
                    f.get_or_insert_with(HoldFilter::new).key(
                        id,
                        down,
                        event.injected,
                        local_blocked(),
                    )
                })
                .unwrap_or(false);
            if suppress {
                return EventDisposition::Suppress;
            }
        }
        EventKind::Button(button) => {
            crate::stop::note_pointer(event.injected);
            let down = button.state == PressState::Pressed;
            let id = button_id(button.button);
            if !event.injected && local_blocked() && down && cursor_on_end() {
                return EventDisposition::Pass;
            }
            let suppress = FILTER
                .lock()
                .map(|mut f| {
                    f.get_or_insert_with(HoldFilter::new).button(
                        id,
                        down,
                        event.injected,
                        local_blocked(),
                    )
                })
                .unwrap_or(false);
            if suppress {
                return EventDisposition::Suppress;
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
fn key_id(physical: inputs::PhysicalKey) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    physical.hash(&mut hasher);
    hasher.finish()
}

#[cfg(windows)]
fn button_id(button: inputs::Button) -> u16 {
    match button {
        inputs::Button::Left => 1,
        inputs::Button::Right => 2,
        inputs::Button::Middle => 3,
        inputs::Button::Back => 4,
        inputs::Button::Forward => 5,
        inputs::Button::Other(n) => 16u16.saturating_add(n),
        _ => 32,
    }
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
        let _una = PROVE_HOOK.lock().unwrap_or_else(|e| e.into_inner());
        FAIL_HOOK.store(false, Ordering::SeqCst);
        set_local_blocked(true).unwrap();
        assert!(local_blocked());
        set_local_blocked(false).unwrap();
        assert!(!local_blocked());
        stop_guard();
    }

    #[test]
    fn se_gli_hook_non_partono_il_blocco_non_si_accende() {
        let _una = PROVE_HOOK.lock().unwrap_or_else(|e| e.into_inner());
        stop_guard();
        FAIL_HOOK.store(true, Ordering::SeqCst);
        let err = set_local_blocked(true).unwrap_err();
        assert!(matches!(err, crate::InputError::Hook(_)));
        assert!(!local_blocked());
        FAIL_HOOK.store(false, Ordering::SeqCst);
        set_local_blocked(true).unwrap();
        assert!(local_blocked());
        set_local_blocked(false).unwrap();
        stop_guard();
    }

    #[test]
    fn il_rilascio_passa_se_la_pressione_era_prima_del_blocco() {
        let mut f = HoldFilter::new();
        assert!(!f.key(7, true, false, false));
        assert!(!f.key(7, false, false, true));
        assert!(!f.button(1, true, false, false));
        assert!(!f.button(1, false, false, true));
    }

    #[test]
    fn si_sopprime_solo_il_rilascio_di_una_pressione_soppressa() {
        let mut f = HoldFilter::new();
        assert!(f.key(7, true, false, true));
        assert!(f.key(7, false, false, true));
        assert!(f.button(1, true, false, true));
        assert!(f.button(1, false, false, false));
        assert!(!f.key(8, true, true, true));
        assert!(!f.key(8, false, true, true));
    }
}
