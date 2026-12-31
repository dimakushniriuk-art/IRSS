//! Aiuto Winlogon: cattura accesso, blocco e UAC. Solo mouse, nessun tasto.
#![forbid(unsafe_code)]

use std::process::ExitCode;
#[cfg(windows)]
use ters_industry_sessione_nt::SOLO_VISTA;

const HELP: &str = "ters-industry-aiuto-winlogon: Winlogon helper (screen and mouse only)

Commands:
  (none)
      run as SYSTEM on the Winlogon desktop after full consent.
      Accepts commands only from ters-industry-rete. No technician keys.
";

fn main() -> ExitCode {
    // Avviato dal servizio con permessi alti: non passa a un altro eseguibile.
    ters_industry_proto::marca_in_esecuzione();
    if std::env::args().any(|a| a == "--help" || a == "-h") {
        println!("{HELP}");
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
        eprintln!("ters-industry-aiuto-winlogon gira solo su Windows");
        ExitCode::from(1)
    }
}

#[cfg(windows)]
mod windows_run {
    use ters_industry_aiuto::{VistaWinlogon, comando_winlogon_ammesso};
    use ters_industry_input::InputEvent;
    use ters_industry_sessione_nt::{TUBO_AIUTO_WINLOGON, stato_winlogon};

    pub fn ciclo(solo_vista: bool) -> Result<(), String> {
        let (mut ultimo_x, mut ultimo_y) = (0u16, 0u16);
        ters_industry_aiuto::ciclo(TUBO_AIUTO_WINLOGON, solo_vista, move |ev| {
            if let InputEvent::MouseMove { x, y } = ev {
                ultimo_x = *x;
                ultimo_y = *y;
            }
            let st = stato_winlogon();
            let vista = VistaWinlogon {
                osk: st.osk.map(|r| (r.left, r.top, r.right, r.bottom)),
                osk_incerta: st.osk_incerta,
                password: st.password,
                letto: st.letto,
            };
            comando_winlogon_ammesso(ev, vista, ultimo_x, ultimo_y, st.schermo_w, st.schermo_h)
        })
    }
}
