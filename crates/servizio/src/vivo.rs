//! Stato vivo del servizio: stop, finestra Consenti, ritorno a inerte.

use crate::stato::Fase;
use crate::stop::{MotivoStop, applica_stop};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

static STOP: AtomicBool = AtomicBool::new(false);
static AVVIA: AtomicBool = AtomicBool::new(false);
static CONSENTI_PID: AtomicU32 = AtomicU32::new(0);
static AIUTO_PID: AtomicU32 = AtomicU32::new(0);
static WINLOGON_PID: AtomicU32 = AtomicU32::new(0);
static FASE: AtomicU32 = AtomicU32::new(0);

fn fase_a_u(f: Fase) -> u32 {
    match f {
        Fase::Inerte => 0,
        Fase::VerificaTecnico => 1,
        Fase::ConsensoCompleto => 2,
    }
}

fn u_a_fase(v: u32) -> Fase {
    match v {
        1 => Fase::VerificaTecnico,
        2 => Fase::ConsensoCompleto,
        _ => Fase::Inerte,
    }
}

/// Fase corrente.
pub fn fase() -> Fase {
    u_a_fase(FASE.load(Ordering::SeqCst))
}

/// Imposta la fase.
pub fn set_fase(f: Fase) {
    FASE.store(fase_a_u(f), Ordering::SeqCst);
}

/// Ricorda il PID della finestra Consenti.
pub fn set_consenti_pid(pid: u32) {
    CONSENTI_PID.store(pid, Ordering::SeqCst);
}

/// PID della finestra Consenti, 0 se spenta.
pub fn consenti_pid() -> u32 {
    CONSENTI_PID.load(Ordering::SeqCst)
}

/// Ricorda il PID dell'aiuto elevato.
pub fn set_aiuto_pid(pid: u32) {
    AIUTO_PID.store(pid, Ordering::SeqCst);
}

/// PID dell'aiuto, 0 se spento.
pub fn aiuto_pid() -> u32 {
    AIUTO_PID.load(Ordering::SeqCst)
}

/// Ricorda il PID dell'aiuto Winlogon.
pub fn set_winlogon_pid(pid: u32) {
    WINLOGON_PID.store(pid, Ordering::SeqCst);
}

/// PID dell'aiuto Winlogon, 0 se spento.
pub fn winlogon_pid() -> u32 {
    WINLOGON_PID.load(Ordering::SeqCst)
}

/// Ferma un solo aiuto, senza chiudere la sessione.
pub fn ferma_aiuto_pid(quale: u32) {
    #[cfg(windows)]
    {
        if quale != 0 {
            let _ = ters_industry_sessione_nt::ferma_processo(quale);
        }
    }
    #[cfg(not(windows))]
    {
        let _ = quale;
    }
}

/// Stop chiesto: chiave, combinazione, End o cliente.
pub fn chiedi_stop(_motivo: MotivoStop) {
    STOP.store(true, Ordering::SeqCst);
}

/// Vero se uno stop è in corso o già applicato.
pub fn stop_chiesto() -> bool {
    STOP.load(Ordering::SeqCst)
}

/// Chiude la finestra Consenti e torna inerte.
pub fn applica_stop_vivo(motivo: MotivoStop) -> Fase {
    chiedi_stop(motivo);
    let pid = CONSENTI_PID.swap(0, Ordering::SeqCst);
    let aiuto = AIUTO_PID.swap(0, Ordering::SeqCst);
    let winlogon = WINLOGON_PID.swap(0, Ordering::SeqCst);
    #[cfg(windows)]
    {
        if pid != 0 {
            let _ = ters_industry_sessione_nt::ferma_processo(pid);
        }
        if aiuto != 0 {
            let _ = ters_industry_sessione_nt::ferma_processo(aiuto);
        }
        if winlogon != 0 {
            let _ = ters_industry_sessione_nt::ferma_processo(winlogon);
        }
    }
    #[cfg(not(windows))]
    {
        let _ = pid;
        let _ = aiuto;
        let _ = winlogon;
    }
    let nuova = applica_stop(motivo, fase());
    set_fase(nuova);
    nuova
}

/// Il cliente ha chiesto di avviare la rete.
pub fn chiedi_avvio() {
    AVVIA.store(true, Ordering::SeqCst);
}

/// Vero se c'è una richiesta di avvio ancora da servire.
pub fn avvio_chiesto() -> bool {
    AVVIA.load(Ordering::SeqCst)
}

/// La richiesta di avvio è stata presa in carico.
pub fn avvio_preso() {
    AVVIA.store(false, Ordering::SeqCst);
}

/// Azzera lo stop dopo essere tornati inerti, pronti a un nuovo giro.
pub fn riarmo() {
    STOP.store(false, Ordering::SeqCst);
    AVVIA.store(false, Ordering::SeqCst);
    set_fase(Fase::Inerte);
}
