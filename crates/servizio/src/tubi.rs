//! Tubi del servizio: comandi solo SYSTEM/rete, «ferma» dal cliente.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;
use ters_industry_sessione_nt::{
    TUBO_COMANDI, TUBO_FERMA, connetti_tubo, crea_tubo_solo, sddl_ferma, sddl_system_e_rete,
};

/// Apre i tubi e legge l'identità dal token. Si ferma quando `stop` è vero.
pub fn ciclo(stop: Arc<AtomicBool>) {
    let stop_c = Arc::clone(&stop);
    let comandi = thread::spawn(move || ascolta(TUBO_COMANDI, sddl_comandi, &stop_c));
    let stop_f = Arc::clone(&stop);
    let ferma = thread::spawn(move || ascolta(TUBO_FERMA, sddl_stop, &stop_f));
    while !stop.load(Ordering::SeqCst) {
        thread::sleep(Duration::from_millis(100));
    }
    let _ = connetti_tubo(TUBO_COMANDI);
    let _ = connetti_tubo(TUBO_FERMA);
    let _ = comandi.join();
    let _ = ferma.join();
}

fn sddl_comandi() -> String {
    sddl_system_e_rete().unwrap_or_else(|_| "D:(A;;GA;;;SY)".into())
}

fn sddl_stop() -> String {
    sddl_ferma().unwrap_or_else(|_| "D:(A;;GA;;;SY)(A;;GA;;;AU)".into())
}

fn ascolta(nome: &str, sddl: fn() -> String, stop: &AtomicBool) {
    while !stop.load(Ordering::SeqCst) {
        let Ok(tubo) = crea_tubo_solo(&sddl(), nome) else {
            thread::sleep(Duration::from_millis(200));
            continue;
        };
        if tubo.accetta().is_err() {
            continue;
        }
        if stop.load(Ordering::SeqCst) {
            break;
        }
        let _chi = tubo.identita_cliente();
        let mut buf = [0u8; 64];
        let _ = tubo.leggi(&mut buf);
        tubo.disconnetti();
    }
}
