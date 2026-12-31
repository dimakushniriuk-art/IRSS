//! TERS Industry - programma sulla macchina del cliente.
//!
//! Senza argomenti apre la finestra completa: chiave valida, codice breve,
//! consenso completo o parziale, sessione. Senza chiave valida non parte
//! nessuna assistenza. Il programma si collega solo in uscita al centralino.
#![forbid(unsafe_code)]

use std::process::ExitCode;

#[cfg(feature = "sim-usb")]
mod app;
#[cfg(feature = "sim-usb")]
mod collega;
#[cfg(feature = "sim-usb")]
mod config;
#[cfg(feature = "sim-usb")]
mod finestre;
#[cfg(feature = "sim-usb")]
mod privacy;
#[cfg(all(test, feature = "sim-usb"))]
mod prove;
#[cfg(all(test, feature = "sim-usb"))]
mod prove_collega;
#[cfg(all(test, feature = "sim-usb"))]
mod prove_servizio;
#[cfg(feature = "sim-usb")]
mod qr;
#[cfg(feature = "sim-usb")]
mod rete;
#[cfg(feature = "sim-usb")]
mod servizio;
#[cfg(feature = "sim-usb")]
mod session;
#[cfg(all(debug_assertions, feature = "sim-usb"))]
mod vetrina;
#[cfg(feature = "sim-usb")]
mod window;

#[cfg_attr(not(feature = "sim-usb"), allow(dead_code))]
const HELP: &str = "ters-industry-client: customer program

Commands:
  (none) | finestra [--config FILE]
      full window: insert the key, give support the short code, allow full or
      partial access. Without a valid key no window appears.
      Settings in ters-industry-cliente.cfg next to the program (or --config FILE).
  dopo-riavvio
      started at logon by the installed service: opens the window only if a
      session resumes after a restart, otherwise it exits.
  collega --server IP:PORT --cert-server FILE --usb DIR --radice FILE --revoche FILE [--consenti completo|parziale] [--mouse] [--tastiera] [--file] [--si]
      connection with a one-time code and simulated keys, no PIN. Prints the
      first part, waits for the technician, verifies the certificate alone, then
      opens the encrypted channel.";

fn main() -> ExitCode {
    ters_industry_ui_common::segui_versione_attiva();
    ters_industry_ui_common::marca_in_esecuzione();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let r = match args.first().map(String::as_str) {
        #[cfg(feature = "sim-usb")]
        None | Some("finestra" | "--config") => gui(&args),
        #[cfg(all(debug_assertions, feature = "sim-usb"))]
        Some("vetrina") => vetrina::apri(&args),
        // Avviato all'accesso: la finestra si apre solo se c'è un'assistenza da
        // riprendere dopo un riavvio.
        #[cfg(feature = "sim-usb")]
        Some("dopo-riavvio") => {
            if servizio::riprende_dopo_riavvio() {
                gui(&[])
            } else {
                Ok(())
            }
        }
        _ => tokio::runtime::Runtime::new()
            .map_err(|e| e.to_string())
            .and_then(|rt| rt.block_on(run(&args))),
    };
    match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

/// Finestra completa: chiave valida, codice breve, consenso, sessione.
#[cfg(feature = "sim-usb")]
fn gui(args: &[String]) -> Result<(), String> {
    if std::env::var("TERS_INDUSTRY_PROVA_INPUT").ok().as_deref() == Some("1") {
        crate::session::set_input_fail_for_proof(true);
    }
    let path = args
        .iter()
        .position(|a| a == "--config")
        .and_then(|i| args.get(i + 1))
        .map(std::path::PathBuf::from)
        .unwrap_or_else(config::Config::default_path);
    let cfg = config::Config::load(&path);
    let fonts =
        ters_industry_ui_common::system_fonts().ok_or("no system font found for the window")?;
    let rt = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
    let handle = rt.handle().clone();
    let busy = std::sync::Arc::new(());
    let result = apri_finestra(&fonts, |ctx| {
        app::ClientApp::new(handle.clone(), cfg.clone(), path.clone(), ctx, busy.clone())
    });
    // Chiudere il runtime interrompe i compiti in corso: prima si aspetta che la
    // sessione finisca e il registro sia salvato.
    let start = std::time::Instant::now();
    while std::sync::Arc::strong_count(&busy) > 1 && start.elapsed().as_secs() < 15 {
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    rt.shutdown_timeout(std::time::Duration::from_secs(2));
    result.map_err(|e| format!("window: {e}"))
}

/// Apre la finestra senza bordi e con lo sfondo trasparente. Se il PC non lo
/// permette riparte con lo sfondo pieno: il programma deve sempre partire.
#[cfg(feature = "sim-usb")]
fn apri_finestra<A: eframe::App + 'static>(
    fonts: &eframe::egui::FontDefinitions,
    crea: impl Fn(eframe::egui::Context) -> A,
) -> Result<(), eframe::Error> {
    let mut esito = Ok(());
    for trasparente in [cfg!(windows), false] {
        let partita = std::cell::Cell::new(false);
        finestre::metti_trasparente(trasparente);
        let options = eframe::NativeOptions {
            viewport: eframe::egui::ViewportBuilder::default()
                .with_title("TERS Industry Client")
                .with_icon(ters_industry_ui_common::marchio::icona_finestra(
                    ters_industry_ui_common::marchio::Programma::Cliente,
                ))
                .with_decorations(false)
                .with_transparent(trasparente)
                .with_resizable(false)
                .with_inner_size([504.0, 520.0]),
            centered: true,
            persist_window: false,
            ..Default::default()
        };
        esito = eframe::run_native(
            "TERS-Industry-cliente",
            options,
            Box::new(|cc| {
                partita.set(true);
                cc.egui_ctx.set_fonts(fonts.clone());
                Ok(Box::new(crea(cc.egui_ctx.clone())))
            }),
        );
        if esito.is_ok() || partita.get() {
            break;
        }
    }
    esito
}

#[cfg(not(feature = "sim-usb"))]
async fn run(_args: &[String]) -> Result<(), String> {
    let _ = ters_industry_hwkey_client::piv::PivKey::open();
    Err(ters_industry_hwkey_client::piv::SENZA_CHIAVE.into())
}

#[cfg(all(feature = "sim-usb", any()))]
fn ask(prompt: &str, timeout: std::time::Duration) -> Option<String> {
    println!("{prompt}");
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut line = String::new();
        if std::io::stdin().read_line(&mut line).is_ok() {
            let _ = tx.send(line.trim().to_lowercase());
        }
    });
    rx.recv_timeout(timeout).ok()
}

#[cfg(feature = "sim-usb")]
async fn run(args: &[String]) -> Result<(), String> {
    let cmd = args.first().map(String::as_str);
    if cmd == Some("collega") {
        return collega::cli(args).await;
    }
    if matches!(cmd, Some("qr" | "attendi")) {
        return Err("old code refused".into());
    }
    Err(HELP.into())
}
