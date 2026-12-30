//! Stato vivo del servizio: stop, finestra Consenti, ritorno a inerte.

use crate::stato::Fase;
use crate::stop::{MotivoStop, applica_stop};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard};

static STOP: AtomicBool = AtomicBool::new(false);
static AVVIA: AtomicBool = AtomicBool::new(false);
static CONSENTI_PID: AtomicU32 = AtomicU32::new(0);
static AIUTO_PID: AtomicU32 = AtomicU32::new(0);
static WINLOGON_PID: AtomicU32 = AtomicU32::new(0);
static FASE: AtomicU32 = AtomicU32::new(0);
static CONSENTI_APERTA: AtomicBool = AtomicBool::new(false);
/// Cresce a ogni stop. Un sì nato prima di uno stop non vale dopo.
static GIRO: Mutex<u32> = Mutex::new(0);

fn blocca_giro() -> MutexGuard<'static, u32> {
    GIRO.lock().unwrap_or_else(|e| e.into_inner())
}

/// Numero del giro in corso, da leggere prima di chiedere il consenso.
pub fn giro() -> u32 {
    *blocca_giro()
}

/// Passa al consenso dato dal cliente solo se da `visto` non c'è stato nessuno stop e
/// si sta ancora verificando il tecnico. Controllo e passaggio sono un'azione sola.
pub fn concedi(visto: u32, risposta: ters_industry_sessione_nt::Risposta) -> bool {
    let nuova = match risposta {
        ters_industry_sessione_nt::Risposta::Completo => Fase::ConsensoCompleto,
        ters_industry_sessione_nt::Risposta::SoloVista => Fase::SoloVista,
        ters_industry_sessione_nt::Risposta::No => return false,
    };
    let g = blocca_giro();
    if *g != visto || stop_chiesto() || !crate::stato::consenti_ammesso(fase()) {
        return false;
    }
    set_fase(nuova);
    true
}

/// Una sola finestra Consenti per volta. Falso se ce n'è già una.
pub fn prendi_consenti() -> bool {
    !CONSENTI_APERTA.swap(true, Ordering::SeqCst)
}

/// La finestra Consenti è chiusa: il suo PID non si usa più.
pub fn lascia_consenti() {
    CONSENTI_PID.store(0, Ordering::SeqCst);
    CONSENTI_APERTA.store(false, Ordering::SeqCst);
}

fn fase_a_u(f: Fase) -> u32 {
    match f {
        Fase::Inerte => 0,
        Fase::VerificaTecnico => 1,
        Fase::ConsensoCompleto => 2,
        Fase::SoloVista => 3,
    }
}

fn u_a_fase(v: u32) -> Fase {
    match v {
        1 => Fase::VerificaTecnico,
        2 => Fase::ConsensoCompleto,
        3 => Fase::SoloVista,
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
    let mut g = blocca_giro();
    *g = g.wrapping_add(1);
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
            if let Some(exe) = std::env::current_exe()
                .ok()
                .and_then(|e| e.parent().map(|d| d.join("ters-industry-aiuto.exe")))
                .filter(|e| e.is_file())
            {
                let _ = ters_industry_sessione_nt::lancia_rilascio(&exe);
            }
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

#[cfg(test)]
mod tests {
    use super::*;
    use ters_industry_sessione_nt::Risposta;

    #[test]
    fn un_si_nato_prima_dello_stop_non_vale() {
        riarmo();
        // Senza verifica del tecnico non si concede nulla.
        assert!(!concedi(giro(), Risposta::Completo));
        set_fase(Fase::VerificaTecnico);
        let prima = giro();
        applica_stop_vivo(MotivoStop::Cliente);
        // Il servizio è già pronto per l'assistenza dopo: il vecchio sì non entra.
        riarmo();
        set_fase(Fase::VerificaTecnico);
        assert!(!concedi(prima, Risposta::Completo));
        assert_eq!(fase(), Fase::VerificaTecnico);
        assert!(concedi(giro(), Risposta::Completo));
        assert_eq!(fase(), Fase::ConsensoCompleto);
        assert!(!concedi(giro(), Risposta::Completo));
        riarmo();
        set_fase(Fase::VerificaTecnico);
        assert!(!concedi(giro(), Risposta::No));
        assert!(concedi(giro(), Risposta::SoloVista));
        assert_eq!(fase(), Fase::SoloVista);
        assert!(prendi_consenti());
        assert!(!prendi_consenti());
        lascia_consenti();
        assert!(prendi_consenti());
        lascia_consenti();
        riarmo();
    }
}
