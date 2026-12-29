//! TERS Industry - programma sulla macchina del cliente.
//!
//! Senza argomenti apre la finestra completa: chiave valida, codice breve,
//! consenso completo o parziale, sessione. Senza chiave valida non appare
//! nessuna schermata. Il programma si collega solo in uscita al centralino.
#![forbid(unsafe_code)]

use std::process::ExitCode;

#[cfg(feature = "sim-usb")]
mod app;
#[cfg(feature = "sim-usb")]
mod collega;
#[cfg(feature = "sim-usb")]
mod config;
#[cfg(feature = "sim-usb")]
mod privacy;
#[cfg(all(test, feature = "sim-usb"))]
mod prove;
#[cfg(all(test, feature = "sim-usb"))]
mod prove_collega;
#[cfg(feature = "sim-usb")]
mod qr;
#[cfg(feature = "sim-usb")]
mod rete;
#[cfg(feature = "sim-usb")]
mod servizio;
#[cfg(feature = "sim-usb")]
mod session;
#[cfg(feature = "sim-usb")]
mod window;

#[cfg_attr(not(feature = "sim-usb"), allow(dead_code))]
const HELP: &str = "ters-industry-client: customer program

Commands:
  (none) | finestra [--config FILE]
      full window: insert the key, give support the short code, allow full or
      partial access. Without a valid key no window appears.
      Settings in ters-industry-cliente.cfg next to the program (or --config FILE).
  collega --server IP:PORT --cert-server FILE --usb DIR --radice FILE --revoche FILE [--consenti completo|parziale] [--mouse] [--tastiera] [--file] [--si]
      connection with a one-time code and simulated keys, no PIN. Prints the
      first part, waits for the technician, verifies the certificate alone, then
      opens the encrypted channel.";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let r = match args.first().map(String::as_str) {
        #[cfg(feature = "sim-usb")]
        None | Some("finestra" | "--config") => gui(&args),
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
    let path = args
        .iter()
        .position(|a| a == "--config")
        .and_then(|i| args.get(i + 1))
        .map(std::path::PathBuf::from)
        .unwrap_or_else(config::Config::default_path);
    let cfg = config::Config::load(&path);
    if let Ok(c) = &cfg {
        let net = rete::Net::from_config(c)?;
        let roots = match &c.chiave {
            Some(p) => vec![p.clone()],
            None => ters_industry_ui_common::removable_roots(),
        };
        let found = rete::find_machine_keys(&roots);
        let Some(root) = found.first() else {
            return Err("Insert the TERS Industry key of this machine.".into());
        };
        collega::open_customer(root, &net)?;
    }
    let fonts =
        ters_industry_ui_common::system_fonts().ok_or("no system font found for the window")?;
    let rt = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
    let handle = rt.handle().clone();
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("TERS Industry Client")
            .with_inner_size([1000.0, 720.0])
            .with_min_inner_size([480.0, 400.0]),
        ..Default::default()
    };
    let busy = std::sync::Arc::new(());
    let app_busy = busy.clone();
    let result = eframe::run_native(
        "TERS-Industry-cliente",
        options,
        Box::new(move |cc| {
            cc.egui_ctx.set_fonts(fonts);
            Ok(Box::new(app::ClientApp::new(
                handle,
                cfg,
                cc.egui_ctx.clone(),
                app_busy,
            )))
        }),
    );
    // Chiudere il runtime interrompe i compiti in corso: prima si aspetta che la
    // sessione finisca e il registro sia salvato.
    let start = std::time::Instant::now();
    while std::sync::Arc::strong_count(&busy) > 1 && start.elapsed().as_secs() < 15 {
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    rt.shutdown_timeout(std::time::Duration::from_secs(2));
    result.map_err(|e| format!("window: {e}"))
}

#[cfg(not(feature = "sim-usb"))]
async fn run(_args: &[String]) -> Result<(), String> {
    Err(
        "Inserire la chiave di assistenza. (Il supporto YubiKey non è ancora pronto; \
         in sviluppo compila con --features sim-usb.)"
            .into(),
    )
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

/// Sessione con la finestra grafica del cliente. La finestra gira nel thread
/// principale (obbligatorio su macOS), la sessione nei thread di tokio.
#[cfg(all(feature = "sim-usb", any()))]
async fn session_window(
    channel: ters_industry_transport::SecureChannel<ters_industry_transport::RelayStream>,
    presence: Box<dyn FnMut() -> bool + Send>,
    (technician, technician_org, machine): (String, String, String),
    profile: ters_industry_proto::Profile,
    (mode, files_dir, lang): (session::ScreenMode, std::path::PathBuf, String),
    rec: ters_industry_ui_common::Recorder,
    rejoin: session::Rejoin,
) -> Result<ters_industry_transport::CloseReason, String> {
    use session::{Front, UserCmd, machine_session_rejoin};
    use std::sync::{Arc, Mutex};
    use window::{ClientShared, SessionApp, SessionView};

    let fonts =
        ters_industry_ui_common::system_fonts().ok_or("no system font found for the window")?;
    let shared = Arc::new(Mutex::new(ClientShared::default()));
    let (cmd_tx, cmds) = tokio::sync::mpsc::channel::<UserCmd>(64);
    let show = {
        let sh = shared.clone();
        rec.wrap(Arc::new(move |l| {
            if let Ok(mut s) = sh.lock() {
                s.log.push(l);
                s.repaint();
            }
        }))
    };
    let sh = shared.clone();
    let files_ui = shared.lock().ok().map(|s| s.files.clone());
    let lang_ui = lang.clone();
    let tl = &ters_industry_ui_common::testi::EN;
    let session = tokio::spawn(async move {
        let reason = machine_session_rejoin(
            channel,
            presence,
            profile,
            mode,
            files_dir,
            lang,
            Front {
                cmds,
                show,
                report: None,
                files_ui,
                hub: None,
                session_ui: {
                    let sh = sh.clone();
                    Some(Arc::new(move |st| {
                        if let Ok(mut s) = sh.lock() {
                            s.session = st;
                            s.repaint();
                        }
                    })
                        as Arc<
                            dyn Fn(ters_industry_screen::SessionWant) + Send + Sync,
                        >)
                },
                grant: None,
            },
            rejoin,
        )
        .await;
        if let Ok(mut s) = sh.lock() {
            s.closed = Some(app::close_text(tl, &reason));
            s.repaint();
        }
        reason
    });

    let info = window::SessionInfo {
        technician,
        technician_org,
        machine,
        profile,
    };
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("TERS Industry Client")
            .with_inner_size([1000.0, 720.0])
            .with_min_inner_size([480.0, 400.0]),
        ..Default::default()
    };
    let sh = shared.clone();
    let tx = cmd_tx.clone();
    let result = tokio::task::block_in_place(|| {
        eframe::run_native(
            "TERS Industry",
            options,
            Box::new(move |cc| {
                cc.egui_ctx.set_fonts(fonts);
                if let Ok(mut s) = sh.lock() {
                    s.ctx = Some(cc.egui_ctx.clone());
                }
                ters_industry_ui_common::theme::set_cliente(true);
                ters_industry_ui_common::theme::apply(&cc.egui_ctx);
                Ok(Box::new(SessionApp::new(SessionView::new(
                    sh, tx, info, &lang_ui,
                ))))
            }),
        )
    });
    // Finestra chiusa: «Termina» se la sessione è ancora aperta.
    let _ = cmd_tx.try_send(UserCmd::End);
    drop(cmd_tx);
    let reason = session.await.map_err(|e| format!("session: {e}"))?;
    result.map_err(|e| format!("window: {e}"))?;
    Ok(reason)
}
