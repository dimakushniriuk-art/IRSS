//! Fili dei tubi di Windows: programma del cliente e aiuto.

use crate::ponte::{Filo, Ponte};
use crate::schermo::Schermo;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use ters_industry_sessione_nt::{
    Identita, TUBO_AIUTO, TUBO_AIUTO_WINLOGON, TUBO_CHAT, Tubo, connetti_tubo, crea_tubo_solo,
    sddl_ferma,
};

struct TuboNt(Tubo);

impl crate::schermo::Tubo for TuboNt {
    fn leggi(&mut self, buf: &mut [u8]) -> Result<usize, String> {
        leggi_pronti(&self.0, buf)
    }

    fn scrivi(&mut self, b: &[u8]) -> Result<(), String> {
        self.0.scrivi(b).map_err(|e| e.to_string())
    }
}

/// Byte già arrivati, senza aspettare. Zero: niente per ora.
fn leggi_pronti(tubo: &Tubo, buf: &mut [u8]) -> Result<usize, String> {
    if tubo.disponibili().map_err(|e| e.to_string())? == 0 {
        return Ok(0);
    }
    match tubo.leggi(buf) {
        Ok(0) => Err("tubo chiuso".into()),
        Ok(n) => Ok(n),
        Err(e) => Err(e.to_string()),
    }
}

/// Fili accesi per un'assistenza.
pub struct Fili {
    ponte: Ponte,
    fine: Arc<AtomicBool>,
    cliente: std::thread::JoinHandle<()>,
}

impl Fili {
    /// Lascia al programma del cliente il tempo di leggere l'ultimo avviso.
    pub fn finisci(self) {
        // Se non si è ancora collegato gli si dà qualche secondo.
        for _ in 0..30 {
            if !self.ponte.da_dire() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        std::thread::sleep(Duration::from_millis(500));
        self.fine.store(true, Ordering::SeqCst);
        // Il filo può essere fermo ad aspettare un programma: lo si sveglia.
        let _ = connetti_tubo(TUBO_CHAT);
        let _ = self.cliente.join();
    }
}

/// Accende i due fili.
pub fn avvia_fili(ponte: Ponte, schermo: Schermo) -> Fili {
    let fine = Arc::new(AtomicBool::new(false));
    let f = fine.clone();
    let p = ponte.clone();
    let cliente = std::thread::spawn(move || filo_cliente(&ponte, &f));
    std::thread::spawn(move || {
        while !schermo.finito() {
            // Sul desktop di Windows (accesso, UAC) risponde l'aiuto Winlogon.
            match connetti_tubo(TUBO_AIUTO_WINLOGON).or_else(|_| connetti_tubo(TUBO_AIUTO)) {
                Ok(t) => {
                    let _ = schermo.ciclo(&mut TuboNt(t));
                }
                Err(_) => std::thread::sleep(Duration::from_millis(200)),
            }
        }
    });
    Fili {
        ponte: p,
        fine,
        cliente,
    }
}

fn filo_cliente(ponte: &Ponte, fine: &AtomicBool) {
    while !fine.load(Ordering::SeqCst) {
        let Ok(tubo) = sddl_ferma().and_then(|sddl| crea_tubo_solo(&sddl, TUBO_CHAT)) else {
            std::thread::sleep(Duration::from_millis(200));
            continue;
        };
        if tubo.accetta().is_err() || fine.load(Ordering::SeqCst) {
            continue;
        }
        // Codice, chat e file solo a chi è davanti al PC, non a un altro utente collegato.
        if tubo.identita_cliente().ok() == Some(Identita::Cliente) && tubo.cliente_alla_console() {
            let mut filo = ponte.attacca();
            let _ = serve(&tubo, &mut filo, fine);
        }
        tubo.disconnetti();
    }
}

fn serve(tubo: &Tubo, filo: &mut Filo, fine: &AtomicBool) -> Result<(), String> {
    let mut buf = vec![0u8; 64 * 1024];
    while !fine.load(Ordering::SeqCst) {
        let mut fermo = true;
        while let Some(b) = filo.da_scrivere()? {
            tubo.scrivi(&b).map_err(|e| e.to_string())?;
            fermo = false;
        }
        let n = leggi_pronti(tubo, &mut buf)?;
        if n > 0 {
            filo.letti(&buf[..n])?;
            fermo = false;
        }
        if fermo {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    Ok(())
}
