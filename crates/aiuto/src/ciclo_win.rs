//! Ciclo comune ai due aiuti: un solo tubo, aperto solo alla rete.

use crate::cattura::{Ordine, Prodotto, cattura, ordine_da_tubo};
use crate::comando_da_tubo;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use ters_industry_input::{Injector, InputEvent, InputGate, WindowsInjector};
use ters_industry_proto::Profile;
use ters_industry_screen::WindowsSource;
use ters_industry_sessione_nt::{
    AssemblaTubo, Identita, MSG_COMANDO, MSG_LASCIA, crea_tubo_solo, sddl_aiuto,
};

/// Fa girare l'aiuto sul tubo `nome`. `ammesso` decide comando per comando.
/// Con `solo_vista` nessun comando passa, qualunque cosa chieda la rete.
pub fn ciclo(
    nome: &str,
    solo_vista: bool,
    mut ammesso: impl FnMut(&InputEvent) -> bool,
) -> Result<(), String> {
    let sddl = sddl_aiuto().map_err(|e| e.to_string())?;
    let tubo = crea_tubo_solo(&sddl, nome).map_err(|e| e.to_string())?;
    tubo.accetta().map_err(|e| e.to_string())?;
    let chi = tubo.identita_cliente().map_err(|e| e.to_string())?;
    if chi != Identita::Rete && chi != Identita::System {
        return Err("aiuto: identita rifiutata".into());
    }
    let (ordini, ordini_rx) = mpsc::channel::<Ordine>();
    let (tx, rx) = mpsc::channel::<Prodotto>();
    std::thread::spawn(move || {
        // La sorgente nasce qui: su Windows lo schermo è legato al thread.
        if let Ok(mut src) = WindowsSource::primary() {
            cattura(&mut src, &ordini_rx, &tx);
        }
    });
    let mut gate = InputGate::new(if solo_vista {
        Profile::VIEW_ONLY
    } else {
        Profile::FULL
    });
    let mut inj = WindowsInjector::new().map_err(|e| e.to_string())?;
    let mut asm = AssemblaTubo::aiuto();
    ters_industry_input::arm_operator_stop(ters_industry_input::DEFAULT_HOLD);
    let mut buf = vec![0u8; 8192];
    'vita: loop {
        ters_industry_input::poll_operator_stop();
        if ters_industry_input::operator_stop_requested() {
            let _ = ters_industry_sessione_nt::manda_ferma();
            break;
        }
        // Se la rete chiude il tubo si esce: prima di uscire si alzano i tasti.
        let Ok(n) = tubo.disponibili() else {
            break;
        };
        let mut fermo = true;
        if n > 0 {
            fermo = false;
            let letto = match tubo.leggi(&mut buf) {
                Ok(n) if n > 0 => n,
                _ => break,
            };
            asm.push(&buf[..letto]);
            loop {
                match asm.prossimo() {
                    Ok(Some((MSG_COMANDO, payload))) => {
                        let Ok(ev) = comando_da_tubo(MSG_COMANDO, &payload) else {
                            continue;
                        };
                        if ammesso(&ev)
                            && let Ok(ok) = gate.check(ev, Instant::now())
                        {
                            let _ = inj.inject(&ok);
                        }
                    }
                    Ok(Some((MSG_LASCIA, _))) => {
                        for ev in gate.release_all() {
                            let _ = inj.inject(&ev);
                        }
                    }
                    Ok(Some((tipo, dati))) => {
                        if let Some(o) = ordine_da_tubo(tipo, &dati)
                            && ordini.send(o).is_err()
                        {
                            break 'vita;
                        }
                    }
                    Ok(None) => break,
                    Err(_) => break 'vita,
                }
            }
        }
        loop {
            match rx.try_recv() {
                Ok(Prodotto::Byte(b)) => {
                    fermo = false;
                    if tubo.scrivi(&b).is_err() {
                        break 'vita;
                    }
                }
                Ok(Prodotto::Monitor(m)) => inj.set_monitor(m.x, m.y, m.width, m.height),
                Err(mpsc::TryRecvError::Empty) => break,
                // Senza schermo l'aiuto non serve: il servizio ne avvia un altro.
                Err(mpsc::TryRecvError::Disconnected) => break 'vita,
            }
        }
        if fermo {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    for ev in gate.release_all() {
        let _ = inj.inject(&ev);
    }
    ters_industry_input::disarm_operator_stop();
    Ok(())
}
