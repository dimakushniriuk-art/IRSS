//! Binario dell'aiuto elevato. Lo avvia il servizio dopo il Consenti completo.
#![forbid(unsafe_code)]

use std::process::ExitCode;

const HELP: &str = "ters-industry-aiuto: elevated helper (screen, mouse, keyboard)

Commands:
  (none)
      run in the user session after full consent. Started by the service.
      Accepts commands only from ters-industry-rete.
  rilascia
      release modifier keys and mouse buttons after a stop, then exit
";

fn main() -> ExitCode {
    // Avviato dal servizio con permessi alti: non passa a un altro eseguibile.
    ters_industry_proto::marca_in_esecuzione();
    if std::env::args().any(|a| a == "--help" || a == "-h") {
        println!("{HELP}");
        return ExitCode::SUCCESS;
    }
    #[cfg(windows)]
    if std::env::args().nth(1).as_deref() == Some("rilascia") {
        windows_run::rilascia();
        return ExitCode::SUCCESS;
    }
    #[cfg(windows)]
    {
        match windows_run::ciclo() {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("{e}");
                ExitCode::from(1)
            }
        }
    }
    #[cfg(not(windows))]
    {
        eprintln!("ters-industry-aiuto gira solo su Windows");
        ExitCode::from(1)
    }
}

#[cfg(windows)]
mod windows_run {
    use std::sync::mpsc;
    use std::time::{Duration, Instant};
    use ters_industry_aiuto::comando_da_tubo;
    use ters_industry_input::{Injector, InputGate, WindowsInjector};
    use ters_industry_proto::Profile;
    use ters_industry_screen::{Encoder, FrameSource, WindowsSource};
    use ters_industry_sessione_nt::{
        AssemblaTubo, Identita, MSG_COMANDO, MSG_SCHERMO, TUBO_AIUTO, crea_tubo_solo,
        incornicia_aiuto, sddl_aiuto,
    };

    /// Lo stop chiude l'aiuto di colpo: Ctrl, Maiusc, Alt, Windows e i pulsanti
    /// del mouse premuti dal tecnico resterebbero giù.
    pub fn rilascia() {
        let Ok(mut inj) = WindowsInjector::new() else {
            return;
        };
        for ev in ters_industry_aiuto::rilasci_dopo_lo_stop() {
            let _ = inj.inject(&ev);
        }
    }

    pub fn ciclo() -> Result<(), String> {
        let sddl = sddl_aiuto().map_err(|e| e.to_string())?;
        let tubo = crea_tubo_solo(&sddl, TUBO_AIUTO).map_err(|e| e.to_string())?;
        tubo.accetta().map_err(|e| e.to_string())?;
        let chi = tubo.identita_cliente().map_err(|e| e.to_string())?;
        if chi != Identita::Rete && chi != Identita::System {
            return Err("aiuto: identita rifiutata".into());
        }
        let (tx, rx) = mpsc::channel::<Vec<u8>>();
        std::thread::spawn(move || cattura(tx));
        let mut gate = InputGate::new(Profile::FULL);
        let mut inj = WindowsInjector::new().map_err(|e| e.to_string())?;
        let mut tasti = ters_industry_aiuto::TastiTecnico::default();
        let mut asm = AssemblaTubo::aiuto();
        ters_industry_input::arm_operator_stop(ters_industry_input::DEFAULT_HOLD);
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
            if n > 0 {
                let mut buf = vec![0u8; 8192];
                let letto = match tubo.leggi(&mut buf) {
                    Ok(n) if n > 0 => n,
                    _ => break,
                };
                asm.push(&buf[..letto]);
                loop {
                    match asm.prossimo() {
                        Ok(Some((tipo, payload))) => {
                            if tipo != MSG_COMANDO {
                                continue;
                            }
                            let Ok(ev) = comando_da_tubo(tipo, &payload) else {
                                continue;
                            };
                            if tasti.stop_dal_tecnico(&ev) {
                                continue;
                            }
                            if let Ok(ok) = gate.check(ev, Instant::now()) {
                                let _ = inj.inject(&ok);
                            }
                        }
                        Ok(None) => break,
                        Err(_) => break 'vita,
                    }
                }
            }
            while let Ok(msg) = rx.try_recv() {
                if tubo.scrivi(&msg).is_err() {
                    break 'vita;
                }
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        for ev in gate.release_all() {
            let _ = inj.inject(&ev);
        }
        ters_industry_input::disarm_operator_stop();
        Ok(())
    }

    fn cattura(tx: mpsc::Sender<Vec<u8>>) {
        let Ok(mut src) = WindowsSource::primary() else {
            return;
        };
        let mut enc = Encoder::video(10, 1_500_000);
        loop {
            let Ok(frame) = src.capture() else {
                std::thread::sleep(Duration::from_millis(50));
                continue;
            };
            let Ok(msgs) = enc.encode(frame) else {
                continue;
            };
            for m in msgs {
                let Ok(pacchetto) = incornicia_aiuto(MSG_SCHERMO, &m) else {
                    continue;
                };
                if tx.send(pacchetto).is_err() {
                    return;
                }
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}
