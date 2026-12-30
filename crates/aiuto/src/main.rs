//! Binario dell'aiuto elevato. Lo avvia il servizio dopo il Consenti completo.
#![forbid(unsafe_code)]

use std::process::ExitCode;
#[cfg(windows)]
use ters_industry_sessione_nt::SOLO_VISTA;

const HELP: &str = "ters-industry-aiuto: elevated helper (screen, mouse, keyboard)

Commands:
  (none)
      run in the user session after full consent. Started by the service.
      Accepts commands only from ters-industry-rete.
  --solo-vista
      same, but every mouse and keyboard command is refused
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
        match windows_run::ciclo(std::env::args().any(|a| a == SOLO_VISTA)) {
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
    use ters_industry_input::{Injector, WindowsInjector};
    use ters_industry_sessione_nt::TUBO_AIUTO;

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

    pub fn ciclo(solo_vista: bool) -> Result<(), String> {
        let mut tasti = ters_industry_aiuto::TastiTecnico::default();
        ters_industry_aiuto::ciclo(TUBO_AIUTO, solo_vista, move |ev| {
            !tasti.stop_dal_tecnico(ev)
        })
    }
}
