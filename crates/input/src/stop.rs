//! Stop dell'operatore: combinazione tenuta, indipendente dalla rete.
//!
//! Contano solo i tasti fisici. Un evento iniettato da un programma non
//! avvia e non tiene la combinazione. L'orologio si può simulare nelle prove.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// Tenuta predefinita: 2 secondi.
pub const DEFAULT_HOLD: Duration = Duration::from_secs(2);

/// Quali tasti formano la combinazione. Predefinito: Ctrl, Maiusc e F12.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StopCombo {
    /// Serve Ctrl.
    pub ctrl: bool,
    /// Serve Maiusc.
    pub shift: bool,
    /// Tasto finale, nome breve: `f12`.
    pub key: StopKey,
}

/// Tasto finale ammesso per lo stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopKey {
    /// F12.
    F12,
}

impl Default for StopCombo {
    fn default() -> Self {
        Self {
            ctrl: true,
            shift: true,
            key: StopKey::F12,
        }
    }
}

/// Tasto fisico visto dal rilevatore.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhysKey {
    /// Ctrl sinistro o destro.
    Ctrl,
    /// Maiusc sinistro o destro.
    Shift,
    /// Il tasto finale configurato.
    Trigger,
    /// Qualunque altro tasto.
    Other,
}

/// Stato della combinazione. Non è legato a Windows: le prove lo usano così.
#[derive(Debug, Clone)]
pub struct ComboWatch {
    combo: StopCombo,
    hold: Duration,
    ctrl: bool,
    shift: bool,
    trigger: bool,
    since: Option<Duration>,
    fired: bool,
}

impl ComboWatch {
    /// Nuovo rilevatore.
    pub fn new(combo: StopCombo, hold: Duration) -> Self {
        Self {
            combo,
            hold,
            ctrl: false,
            shift: false,
            trigger: false,
            since: None,
            fired: false,
        }
    }

    /// Un tasto fisico. `now` è il tempo dall'avvio, anche simulato.
    /// `true` quando la combinazione è stata tenuta abbastanza.
    pub fn key(&mut self, key: PhysKey, down: bool, injected: bool, now: Duration) -> bool {
        if injected {
            return false;
        }
        match key {
            PhysKey::Ctrl => self.ctrl = down,
            PhysKey::Shift => self.shift = down,
            PhysKey::Trigger => self.trigger = down,
            PhysKey::Other => {}
        }
        self.armed(now)
    }

    /// Controlla la tenuta senza un nuovo tasto. Serve al timer della sessione.
    pub fn poll(&mut self, now: Duration) -> bool {
        self.armed(now)
    }

    fn held(&self) -> bool {
        (!self.combo.ctrl || self.ctrl) && (!self.combo.shift || self.shift) && self.trigger
    }

    fn armed(&mut self, now: Duration) -> bool {
        if self.fired {
            return true;
        }
        if !self.held() {
            self.since = None;
            return false;
        }
        let start = *self.since.get_or_insert(now);
        if now.saturating_sub(start) >= self.hold {
            self.fired = true;
            true
        } else {
            false
        }
    }
}

static STOP: AtomicBool = AtomicBool::new(false);
static ARMED: AtomicBool = AtomicBool::new(false);
static HOLD_MS: AtomicU64 = AtomicU64::new(2_000);
static POINTER_INJECTED: AtomicBool = AtomicBool::new(false);
static KEY_INJECTED: AtomicBool = AtomicBool::new(false);
static END_ON: AtomicBool = AtomicBool::new(false);
static END_X0: AtomicI32 = AtomicI32::new(0);
static END_Y0: AtomicI32 = AtomicI32::new(0);
static END_X1: AtomicI32 = AtomicI32::new(0);
static END_Y1: AtomicI32 = AtomicI32::new(0);
static PHONE_ON: AtomicBool = AtomicBool::new(false);
static PHONE_X0: AtomicI32 = AtomicI32::new(0);
static PHONE_Y0: AtomicI32 = AtomicI32::new(0);
static PHONE_X1: AtomicI32 = AtomicI32::new(0);
static PHONE_Y1: AtomicI32 = AtomicI32::new(0);
static WATCH: Mutex<Option<ComboWatch>> = Mutex::new(None);
static EPOCH: Mutex<Option<Instant>> = Mutex::new(None);

fn now_since_arm() -> Duration {
    let Ok(guard) = EPOCH.lock() else {
        return Duration::ZERO;
    };
    guard.map(|t| t.elapsed()).unwrap_or(Duration::ZERO)
}

/// Imposta la tenuta prima di armare. I cfg la chiamano all'avvio.
pub fn configure_hold(hold: Duration) {
    let ms = hold.as_millis().clamp(500, 10_000) as u64;
    HOLD_MS.store(ms, Ordering::SeqCst);
}

/// Prepara lo stop per la sessione. Non blocca l'input da solo.
pub fn arm_operator_stop(hold: Duration) {
    STOP.store(false, Ordering::SeqCst);
    HOLD_MS.store(hold.as_millis() as u64, Ordering::SeqCst);
    POINTER_INJECTED.store(false, Ordering::SeqCst);
    KEY_INJECTED.store(false, Ordering::SeqCst);
    END_ON.store(false, Ordering::SeqCst);
    if let Ok(mut w) = WATCH.lock() {
        *w = Some(ComboWatch::new(StopCombo::default(), hold));
    }
    if let Ok(mut e) = EPOCH.lock() {
        *e = Some(Instant::now());
    }
    ARMED.store(true, Ordering::SeqCst);
    let _ = crate::local::start_guard();
}

/// Toglie hook e rettangolo di End. Lo stop già chiesto resta leggibile
/// finché la sessione non lo consuma.
pub fn disarm_operator_stop() {
    ARMED.store(false, Ordering::SeqCst);
    END_ON.store(false, Ordering::SeqCst);
    PHONE_ON.store(false, Ordering::SeqCst);
    crate::local::stop_guard();
    let _ = crate::set_local_blocked(false);
}

/// Chiede lo stop. Sblocca subito mouse e tastiera locali.
pub fn request_operator_stop() {
    STOP.store(true, Ordering::SeqCst);
    END_ON.store(false, Ordering::SeqCst);
    let _ = crate::set_local_blocked(false);
}

/// Vero se l'operatore ha chiesto lo stop e la sessione non l'ha ancora chiuso.
pub fn operator_stop_requested() -> bool {
    STOP.load(Ordering::SeqCst)
}

/// La sessione ha preso in carico lo stop.
pub fn clear_operator_stop() {
    STOP.store(false, Ordering::SeqCst);
}

/// Registra l'origine dell'ultimo movimento o clic.
pub fn note_pointer(injected: bool) {
    POINTER_INJECTED.store(injected, Ordering::SeqCst);
}

/// Vero se l'ultimo evento del puntatore era iniettato da un programma.
pub fn last_pointer_injected() -> bool {
    POINTER_INJECTED.load(Ordering::SeqCst)
}

/// Registra l'origine dell'ultimo tasto.
pub fn note_key(injected: bool) {
    KEY_INJECTED.store(injected, Ordering::SeqCst);
}

/// Vero se l'ultimo tasto era iniettato da un programma.
pub fn last_key_injected() -> bool {
    KEY_INJECTED.load(Ordering::SeqCst)
}

/// Consenso, rifiuto o End: il clic vale solo se fisico, il tasto solo se fisico.
/// Se l'origine non si può verificare, si nega.
pub fn local_activation(activated: bool, from_pointer: bool) -> bool {
    if !activated {
        return false;
    }
    if !crate::local::origine_verificabile() {
        return false;
    }
    if from_pointer {
        !last_pointer_injected()
    } else {
        !last_key_injected()
    }
}

/// Rettangolo di End in pixel dello schermo. Fuori da questo rettangolo,
/// con input locali bloccati, il clic fisico non passa.
pub fn set_end_rect(x0: i32, y0: i32, x1: i32, y1: i32) {
    END_X0.store(x0, Ordering::SeqCst);
    END_Y0.store(y0, Ordering::SeqCst);
    END_X1.store(x1, Ordering::SeqCst);
    END_Y1.store(y1, Ordering::SeqCst);
    END_ON.store(x1 > x0 && y1 > y0, Ordering::SeqCst);
}

/// Vero se il punto cade sul pulsante End pubblicato dalla finestra.
pub fn end_contains(x: i32, y: i32) -> bool {
    END_ON.load(Ordering::SeqCst)
        && x >= END_X0.load(Ordering::SeqCst)
        && x < END_X1.load(Ordering::SeqCst)
        && y >= END_Y0.load(Ordering::SeqCst)
        && y < END_Y1.load(Ordering::SeqCst)
}

/// Rettangolo del pulsante che stacca il telefono. Con input locali bloccati
/// il clic fisico passa solo su End e su questo pulsante.
pub fn set_phone_rect(x0: i32, y0: i32, x1: i32, y1: i32) {
    PHONE_X0.store(x0, Ordering::SeqCst);
    PHONE_Y0.store(y0, Ordering::SeqCst);
    PHONE_X1.store(x1, Ordering::SeqCst);
    PHONE_Y1.store(y1, Ordering::SeqCst);
    PHONE_ON.store(x1 > x0 && y1 > y0, Ordering::SeqCst);
}

/// Vero se il punto cade sul pulsante che stacca il telefono.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn phone_contains(x: i32, y: i32) -> bool {
    PHONE_ON.load(Ordering::SeqCst)
        && x >= PHONE_X0.load(Ordering::SeqCst)
        && x < PHONE_X1.load(Ordering::SeqCst)
        && y >= PHONE_Y0.load(Ordering::SeqCst)
        && y < PHONE_Y1.load(Ordering::SeqCst)
}

/// Clic fisico ammesso mentre mouse e tastiera locali sono bloccati.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn stop_or_phone_contains(x: i32, y: i32) -> bool {
    end_contains(x, y) || phone_contains(x, y)
}

/// Passa un tasto fisico al rilevatore della sessione.
pub fn feed_physical_key(key: PhysKey, down: bool, injected: bool) {
    if !ARMED.load(Ordering::SeqCst) {
        return;
    }
    let now = now_since_arm();
    let fired = WATCH
        .lock()
        .ok()
        .and_then(|mut w| w.as_mut().map(|c| c.key(key, down, injected, now)))
        .unwrap_or(false);
    if fired {
        request_operator_stop();
    }
}

/// Controlla la tenuta della combinazione. La finestra lo chiama spesso.
pub fn poll_operator_stop() {
    if !ARMED.load(Ordering::SeqCst) || STOP.load(Ordering::SeqCst) {
        return;
    }
    let now = now_since_arm();
    let fired = WATCH
        .lock()
        .ok()
        .and_then(|mut w| w.as_mut().map(|c| c.poll(now)))
        .unwrap_or(false);
    if fired {
        request_operator_stop();
    }
}

/// Tenuta configurata, in millisecondi.
pub fn hold_ms() -> u64 {
    HOLD_MS.load(Ordering::SeqCst)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn watch() -> ComboWatch {
        ComboWatch::new(StopCombo::default(), Duration::from_secs(2))
    }

    fn hold_all(w: &mut ComboWatch, t0: Duration) {
        assert!(!w.key(PhysKey::Ctrl, true, false, t0));
        assert!(!w.key(PhysKey::Shift, true, false, t0));
        assert!(!w.key(PhysKey::Trigger, true, false, t0));
    }

    #[test]
    fn combinazione_tenuta_due_secondi_ferma() {
        let mut w = watch();
        let t0 = Duration::from_secs(10);
        hold_all(&mut w, t0);
        assert!(!w.poll(t0 + Duration::from_millis(1999)));
        assert!(w.poll(t0 + Duration::from_secs(2)));
    }

    #[test]
    fn rilascio_prima_dei_due_secondi_non_ferma() {
        let mut w = watch();
        let t0 = Duration::ZERO;
        hold_all(&mut w, t0);
        assert!(!w.key(PhysKey::Trigger, false, false, t0 + Duration::from_secs(1)));
        assert!(!w.poll(t0 + Duration::from_secs(3)));
    }

    #[test]
    fn combinazione_iniettata_non_ferma() {
        let mut w = watch();
        let t0 = Duration::ZERO;
        assert!(!w.key(PhysKey::Ctrl, true, true, t0));
        assert!(!w.key(PhysKey::Shift, true, true, t0));
        assert!(!w.key(PhysKey::Trigger, true, true, t0));
        assert!(!w.poll(t0 + Duration::from_secs(3)));
    }

    #[test]
    fn senza_maiusc_non_ferma() {
        let mut w = watch();
        let t0 = Duration::ZERO;
        assert!(!w.key(PhysKey::Ctrl, true, false, t0));
        assert!(!w.key(PhysKey::Trigger, true, false, t0));
        assert!(!w.poll(t0 + Duration::from_secs(3)));
    }

    #[test]
    fn rettangolo_end_e_origine_del_puntatore() {
        let _una = crate::local::PROVE_HOOK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        crate::local::stop_guard();
        set_end_rect(10, 20, 40, 50);
        assert!(end_contains(10, 20));
        assert!(!end_contains(40, 50));
        assert!(!end_contains(9, 20));
        note_pointer(true);
        assert!(last_pointer_injected());
        note_pointer(false);
        assert!(!last_pointer_injected());
        note_key(true);
        assert!(last_key_injected());
        assert!(!local_activation(true, false));
        note_key(false);
        #[cfg(windows)]
        {
            assert!(!crate::local::origine_verificabile());
            assert!(!local_activation(true, false));
            crate::local::start_guard().unwrap();
        }
        assert!(local_activation(true, false));
        note_pointer(true);
        assert!(!local_activation(true, true));
        assert!(!local_activation(false, true));
        note_pointer(false);
        assert!(local_activation(true, true));
        set_end_rect(0, 0, 0, 0);
        set_phone_rect(50, 60, 90, 80);
        assert!(phone_contains(50, 60));
        assert!(stop_or_phone_contains(70, 70));
        assert!(!phone_contains(10, 10));
        set_phone_rect(0, 0, 0, 0);
        assert!(!end_contains(0, 0));
    }
}
