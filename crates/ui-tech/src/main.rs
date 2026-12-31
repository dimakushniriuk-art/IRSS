//! TERS Industry - programma sul PC del tecnico.
//!
//! Senza argomenti apre la finestra completa (chiave valida, codice breve,
//! attesa del permesso del cliente, sessione). `collega` resta per le prove.
//! Fase 0: chiave del tecnico simulata al posto di FIDO2.
#![forbid(unsafe_code)]

use std::process::ExitCode;

#[cfg(feature = "sim-usb")]
mod app;
#[cfg(feature = "sim-usb")]
mod audio;
#[cfg(feature = "sim-usb")]
mod cellulare;
#[cfg_attr(not(feature = "sim-usb"), allow(dead_code))]
mod codice;
#[cfg(feature = "sim-usb")]
mod collega;
#[cfg_attr(not(feature = "sim-usb"), allow(dead_code))]
mod config;
#[cfg_attr(not(feature = "sim-usb"), allow(dead_code))]
mod cronologia;
#[cfg(feature = "sim-usb")]
mod qrimg;
#[cfg(feature = "sim-usb")]
mod rapporto;
#[cfg(feature = "sim-usb")]
mod rete;
#[cfg(all(test, feature = "sim-usb"))]
mod scritte;
#[cfg(feature = "sim-usb")]
mod stato;
#[cfg(all(feature = "sim-usb", debug_assertions))]
mod vetrina;
#[cfg(feature = "sim-usb")]
mod viewer;

#[cfg_attr(not(feature = "sim-usb"), allow(dead_code))]
const HELP: &str = "ters-industry-technician: technician program (phase 0)

Commands:
  (none) | finestra [--config FILE]
      full window: insert the key, enter the customer's short code, connect
      after the customer allows access. Without a valid key no window appears.
      Settings in ters-industry-tecnico.cfg next to the program (see docs/interfaccia-tecnico.md).
  collega --server IP:PORT --cert-server FILE --usb DIR --radice FILE --revoche FILE --codice CODE
      new connection with the customer's one-time code and simulated keys, no PIN.
      Looks up the code, sends the signed request, waits for consent and opens
      the encrypted channel.";

fn main() -> ExitCode {
    ters_industry_ui_common::segui_versione_attiva();
    ters_industry_ui_common::marca_in_esecuzione();
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(not(feature = "sim-usb"))]
fn run(_args: &[String]) -> Result<(), String> {
    Err(
        "TERS Industry: serve la chiave hardware del tecnico. Senza chiave vera il programma non parte. / TERS Industry: the technician hardware key is required. Without a real key the program does not start."
            .into(),
    )
}

#[cfg(feature = "sim-usb")]
fn run(args: &[String]) -> Result<(), String> {
    match args.first().map(String::as_str) {
        None | Some("finestra" | "--config") => gui(args),
        #[cfg(debug_assertions)]
        Some("vetrina") => vetrina::apri(args),
        Some("assisti") => Err("old code refused".into()),
        Some("collega") => {
            let rt = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
            rt.block_on(collega::cli(args))
        }
        _ => Err(HELP.into()),
    }
}

/// Finestra completa.
#[cfg(feature = "sim-usb")]
fn gui(args: &[String]) -> Result<(), String> {
    let path = args
        .iter()
        .position(|a| a == "--config")
        .and_then(|i| args.get(i + 1))
        .map(std::path::PathBuf::from)
        .unwrap_or_else(config::Config::default_path);
    let cfg = match config::Config::load(&path) {
        Ok(c) => match rete::Net::from_config(&c) {
            Ok(net) => {
                let roots = match &c.chiave {
                    Some(p) => vec![p.clone()],
                    None => rete::candidate_roots(),
                };
                let found = rete::find_tech_keys(&roots);
                if found.is_empty() {
                    return Err("Insert your TERS Industry key.".into());
                }
                // Una sola chiave si apre subito. Con più chiavi la finestra chiede quale usare.
                if found.len() == 1 {
                    collega::open_tech(&found[0], &net)?;
                }
                Ok(c)
            }
            Err(e) => Err(e),
        },
        Err(e) => Err(e),
    };
    let fonts =
        ters_industry_ui_common::system_fonts().ok_or("no system font found for the window")?;
    let rt = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
    let handle = rt.handle().clone();
    let busy = std::sync::Arc::new(());
    let app_busy = busy.clone();
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("TERS Industry Technician")
            .with_icon(ters_industry_ui_common::marchio::icona_finestra(
                ters_industry_ui_common::marchio::Programma::Azienda,
            ))
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([900.0, 560.0])
            .with_decorations(false),
        ..Default::default()
    };
    let result = eframe::run_native(
        "TERS Industry",
        options,
        Box::new(move |cc| {
            cc.egui_ctx.set_fonts(fonts);
            Ok(Box::new(app::TechApp::new(
                handle,
                cfg,
                cc.egui_ctx.clone(),
                app_busy,
            )))
        }),
    );
    // `shutdown_timeout` non aspetta le attività: si lascia finire chi ritira una
    // richiesta o salva un registro, altrimenti andrebbe perso.
    let start = std::time::Instant::now();
    while std::sync::Arc::strong_count(&busy) > 1 && start.elapsed().as_secs() < 15 {
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    rt.shutdown_timeout(std::time::Duration::from_secs(1));
    result.map_err(|e| format!("window: {e}"))
}
