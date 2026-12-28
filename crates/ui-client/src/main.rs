//! IRSS - programma sulla macchina del cliente.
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
mod session;
#[cfg(feature = "sim-usb")]
mod window;

#[cfg_attr(not(feature = "sim-usb"), allow(dead_code))]
const HELP: &str = "irss-ui-client: customer program

Commands:
  (none) | finestra [--config FILE]
      full window: insert the key, give support the short code, allow full or
      partial access. Without a valid key no window appears.
      Settings in irss-cliente.cfg next to the program (or --config FILE).
  qr --usb DIR --pin P [--server IP:PORT --cert-server FILE]
      creates the support code signed by the key (with --server it uses the broker clock)
  attendi --server IP:PORT --cert-server FILE --usb DIR --pin P --radice FILE --revoche FILE [--schermo-finto] [--senza-perdita] [--cartella-file DIR] [--senza-finestra] [--lingua CODE] [--chiave-registri FILE]
      waits for requests, shows the «Accept» window and opens the encrypted session;
      sends the screen and receives mouse and keyboard (only if the customer grants control);
      removing the key closes everything at once. --schermo-finto: test image and input
      only printed (automatic outside Windows). Screen: VP8 video while moving, sharp
      as soon as it stops; --senza-perdita: always sharp (more bandwidth). Received files and file
      log in --cartella-file (default: IRSS-ricevuti in the user's folder).
      During the session a window opens with chat and «End»
      (--senza-finestra: everything in the terminal). --lingua: customer's chat language
      (default en): the technician translates their messages into it; safety texts arrive
      in it when approved, otherwise in English.
      --chiave-registri: public log key; the session log is signed, encrypted and
      delivered to the broker (without it: readable copy only on this PC)
  collega --server IP:PORT --cert-server FILE --usb DIR --radice FILE --revoche FILE [--consenti completo|parziale] [--mouse] [--tastiera] [--file] [--si]
      new connection with a one-time code and simulated keys, no PIN. Prints the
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
            None => irss_ui_common::removable_roots(),
        };
        let found = rete::find_machine_keys(&roots);
        let Some(root) = found.first() else {
            return Err("Insert the TERS key of this machine.".into());
        };
        collega::open_customer(root, &net)?;
    }
    let fonts = irss_ui_common::system_fonts().ok_or("no system font found for the window")?;
    let rt = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
    let handle = rt.handle().clone();
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("TERS - Remote support")
            .with_inner_size([1000.0, 720.0])
            .with_min_inner_size([480.0, 400.0]),
        ..Default::default()
    };
    let busy = std::sync::Arc::new(());
    let app_busy = busy.clone();
    let result = eframe::run_native(
        "IRSS-cliente",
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

#[cfg(feature = "sim-usb")]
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
    use irss_hwkey_client::sim::SimUsbKey;
    use irss_hwkey_client::{HwKey, presence_check};
    use irss_proto::{
        ApiRequest, ApiResponse, ApiState, Certificate, DecisionBody, FORMAT_VERSION, Profile,
        RevocationList, SignedDecision, SignedQr, TrustAnchor,
    };
    use irss_transport::client_api::{call, login, server_now};
    use irss_transport::{PeerIdentity, RelayClient, Role};
    use session::ScreenMode;
    use std::time::Duration;

    let opt = |n: &str| {
        args.iter()
            .position(|a| a == n)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let req = |n: &str| opt(n).ok_or_else(|| format!("missing {n}\n\n{HELP}"));
    let read = |n: &str| -> Result<Vec<u8>, String> {
        let p = req(n)?;
        std::fs::read(&p).map_err(|e| format!("{p}: {e}"))
    };
    let cmd = args.first().map(String::as_str);
    if cmd == Some("collega") {
        return collega::cli(args).await;
    }
    if !matches!(cmd, Some("qr" | "attendi")) {
        return Err(HELP.into());
    }
    let usb = std::path::PathBuf::from(req("--usb")?);
    let key = SimUsbKey::open(&usb, &req("--pin")?).map_err(|e| e.to_string())?;
    presence_check(&key).map_err(|e| e.to_string())?;
    let cert_bytes = std::fs::read(key.cert_path())
        .map_err(|_| "The key is not registered: the machine certificate is missing.")?;
    let cert = Certificate::from_bytes(&cert_bytes).map_err(|e| e.to_string())?;
    let machine = cert.peek().map_err(|e| e.to_string())?.subject;
    if key.is_simulated() {
        eprintln!("WARNING: simulated key, for development only.");
    }
    let connect = || -> Result<RelayClient, String> {
        let server = req("--server")?;
        if server.rsplit_once(':').is_none() {
            return Err("--server: serve host:porta".into());
        }
        RelayClient::connect_to(&server, &read("--cert-server")?, opt("--proxy").as_deref())
            .map_err(|e| e.to_string())
    };

    if cmd == Some("qr") {
        let (now, from) = if opt("--server").is_some() {
            let client = connect()?;
            let mut api = client.api().await.map_err(|e| e.to_string())?;
            let ApiResponse::Challenge { server_time, .. } =
                call(&mut api, &ApiRequest::Challenge).await?
            else {
                return Err("unexpected answer from the broker".into());
            };
            (server_time, "broker clock")
        } else {
            (server_now(0), "this PC's clock")
        };
        let qr = SignedQr::create(&machine, now, 600, &key).map_err(|e| e.to_string())?;
        println!("Machine: {machine} ({from})");
        println!("Support code (valid 10 minutes, single use):");
        println!("{}", qr.to_text().map_err(|e| e.to_string())?);
        println!("QR content (base45):");
        println!("{}", qr.to_qr_string().map_err(|e| e.to_string())?);
        return Ok(());
    }

    let lang = opt("--lingua").unwrap_or_else(|| "en".into());
    if !irss_chat::CHAT_LANGUAGES.contains(&lang.as_str()) {
        return Err(format!(
            "unsupported chat language: {lang} ({})",
            irss_chat::CHAT_LANGUAGES.join(", ")
        ));
    }
    let anchor = TrustAnchor::from_bytes(&read("--radice")?).map_err(|e| e.to_string())?;
    let crl = RevocationList::from_bytes(&read("--revoche")?).map_err(|e| e.to_string())?;
    let client = connect()?;
    let mut api = client.api().await.map_err(|e| e.to_string())?;
    let (token, _, offset) = login(&mut api, &cert, &key, server_now(0)).await?;
    println!("Machine {machine} connected to the broker (outgoing connection only).");
    let files_dir = opt("--cartella-file")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            let home = std::env::var_os("USERPROFILE")
                .or_else(|| std::env::var_os("HOME"))
                .unwrap_or_else(|| ".".into());
            irss_ui_common::session_files_dir(std::path::PathBuf::from(home).join("IRSS-ricevuti"))
        });
    let logs_dir = files_dir.join("registri-sessione");
    let audit = match opt("--chiave-registri") {
        Some(p) => Some(
            std::fs::read(&p)
                .map_err(|e| e.to_string())
                .and_then(|b| irss_core_crypto::PublicKey::from_sec1(&b).map_err(|e| e.to_string()))
                .map_err(|e| format!("--chiave-registri {p}: {e}"))?,
        ),
        None => None,
    };
    // Registri rimasti indietro dalle sessioni precedenti.
    for m in irss_transport::client_api::send_pending_logs(&mut api, token, &logs_dir).await {
        println!("{m}");
    }
    println!("Waiting for support requests. Remove the key to exit.");

    let view = loop {
        if presence_check(&key).is_err() {
            return Err("Key removed: the program is idle again.".into());
        }
        match call(&mut api, &ApiRequest::Pending { token }).await? {
            ApiResponse::Pending(Some(v)) => break v,
            ApiResponse::Pending(None) => tokio::time::sleep(Duration::from_secs(1)).await,
            _ => return Err("unexpected answer from the broker".into()),
        }
    };

    println!();
    println!("+--------------------------------------------------------------+");
    println!("|  REMOTE SUPPORT REQUEST");
    println!(
        "|  Technician: {}  (verified by the TERS certificate)",
        view.technician
    );
    println!("|  Role:       {}", view.technician_org);
    println!("|  Asks for:   {}", view.requested.describe());
    println!("|  Without an answer within 2 minutes the request is rejected.");
    println!("+--------------------------------------------------------------+");
    let mut choices = String::from("[a] Accept   [v] Accept view only   ");
    if view.requested.control && view.requested.files {
        choices.push_str("[c] Accept without files   ");
    }
    choices.push_str("[r] Reject");
    let left = view.answer_by.saturating_sub(server_now(offset));
    let answer = tokio::task::spawn_blocking(move || ask(&choices, Duration::from_secs(left)))
        .await
        .map_err(|e| e.to_string())?;
    let (accept, profile) = match answer.as_deref() {
        Some("a") => (true, view.requested),
        Some("v") => (true, Profile::VIEW_ONLY),
        Some("c") if view.requested.control => (
            true,
            Profile {
                view: true,
                control: true,
                files: false,
            },
        ),
        None => return Err("No answer: request rejected.".into()),
        _ => (false, Profile::VIEW_ONLY),
    };
    presence_check(&key).map_err(|e| e.to_string())?;
    let decision = SignedDecision::sign(
        &DecisionBody {
            v: FORMAT_VERSION,
            request_id: view.id,
            machine: machine.clone(),
            accept,
            profile,
            language: lang.clone(),
            at: server_now(offset),
        },
        &key,
    )
    .map_err(|e| e.to_string())?;
    let state = call(
        &mut api,
        &ApiRequest::Decide {
            token,
            decision: decision.to_bytes().map_err(|e| e.to_string())?,
        },
    )
    .await?;
    let ApiResponse::State(ApiState::Accepted { session_id, .. }) = state else {
        println!("Request rejected.");
        return Ok(());
    };
    // Il nome letto e accettato dal cliente.
    let technician = view.technician.clone();

    let io = client
        .open(session_id, Role::Machine.code(), token)
        .await
        .map_err(|e| e.to_string())?;
    let me = PeerIdentity {
        anchor: &anchor,
        crl: &crl,
        my_cert: &cert,
        signer: &key,
        expect_subject: &technician,
    };
    let channel =
        irss_transport::establish_on_relay(io, Role::Machine, session_id, &me, server_now(offset))
            .await
            .map_err(|e| e.to_string())?;
    let customer = cert.peek().map_err(|e| e.to_string())?.organization;
    rete::check_person(&channel.peer, &view.technician_org, &customer)?;
    println!("==============================================================");
    println!(
        " Session active with {} ({})",
        channel.peer.subject, channel.peer.organization
    );
    println!(" Permissions: {}", profile.describe());
    println!(" The technician sees this screen.");
    if profile.control {
        println!(" Technician's mouse and keyboard: BLOCKED until you enable them");
        println!(" (button in the window, or /comando si; /comando no to block them).");
    }
    if profile.files {
        println!(" The technician can send and receive files.");
    }
    println!("{}", session::COMMANDS);
    println!(" Removing the key closes the session immediately.");
    println!("==============================================================");
    if args.iter().any(|a| a == "--senza-perdita") {
        session::LOSSLESS.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    let mode = if cfg!(windows) && !args.iter().any(|a| a == "--schermo-finto") {
        ScreenMode::Real
    } else {
        ScreenMode::Synthetic
    };
    let key = std::sync::Arc::new(key);
    let presence: Box<dyn FnMut() -> bool + Send> = {
        let key = key.clone();
        Box::new(move || presence_check(&*key).is_ok())
    };
    let rec = irss_ui_common::Recorder::new(session_id, "cliente", &machine, &technician);
    rec.event(&format!("accepted {technician}: {}", profile.describe()));
    let rejoin = session::Rejoin {
        client: client.clone(),
        token,
        session_id,
        anchor: anchor.clone(),
        crl: crl.clone(),
        cert: cert.clone(),
        signer: key.clone() as std::sync::Arc<dyn irss_core_crypto::Signer + Send + Sync>,
        expect_subject: technician.clone(),
        offset,
    };
    let reason = if args.iter().any(|a| a == "--senza-finestra") {
        let mut front = session::console_front(&technician);
        front.show = rec.wrap(front.show);
        session::machine_session_rejoin(
            channel,
            presence,
            profile,
            mode,
            files_dir.clone(),
            lang,
            front,
            rejoin,
        )
        .await
    } else {
        let org = channel.peer.organization.clone();
        session_window(
            channel,
            presence,
            (technician.clone(), org, machine.clone()),
            profile,
            (mode, files_dir.clone(), lang),
            rec.clone(),
            rejoin,
        )
        .await?
    };
    println!("Session closed: {reason}");
    if let Some(log) = rec.finish(&reason.to_string()) {
        match irss_ui_common::save_log(&log, &*key, &cert, audit.as_ref(), &logs_dir) {
            Ok((p, msg)) => println!("{msg} ({})", p.display()),
            Err(e) => println!("Session log not saved: {e}"),
        }
        if audit.is_some() {
            // La sessione potrebbe aver chiuso il collegamento: nuovo login.
            let sent = async {
                let mut api = client.api().await.map_err(|e| e.to_string())?;
                let (token, _, _) = login(&mut api, &cert, &*key, server_now(0)).await?;
                Ok::<_, String>(
                    irss_transport::client_api::send_pending_logs(&mut api, token, &logs_dir).await,
                )
            }
            .await;
            match sent {
                Ok(msgs) => msgs.iter().for_each(|m| println!("{m}")),
                Err(e) => println!("Log not delivered now ({e}): retrying at next start."),
            }
        }
    }
    client.shutdown().await;
    Ok(())
}

/// Sessione con la finestra grafica del cliente. La finestra gira nel thread
/// principale (obbligatorio su macOS), la sessione nei thread di tokio.
#[cfg(feature = "sim-usb")]
async fn session_window(
    channel: irss_transport::SecureChannel<irss_transport::RelayStream>,
    presence: Box<dyn FnMut() -> bool + Send>,
    (technician, technician_org, machine): (String, String, String),
    profile: irss_proto::Profile,
    (mode, files_dir, lang): (session::ScreenMode, std::path::PathBuf, String),
    rec: irss_ui_common::Recorder,
    rejoin: session::Rejoin,
) -> Result<irss_transport::CloseReason, String> {
    use session::{Front, UserCmd, machine_session_rejoin};
    use std::sync::{Arc, Mutex};
    use window::{ClientShared, SessionApp, SessionView};

    let fonts = irss_ui_common::system_fonts().ok_or("no system font found for the window")?;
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
    let tl = &irss_ui_common::testi::EN;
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
                        as Arc<dyn Fn(irss_screen::SessionWant) + Send + Sync>)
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
            .with_title("TERS - Support session")
            .with_inner_size([1000.0, 720.0])
            .with_min_inner_size([480.0, 400.0]),
        ..Default::default()
    };
    let sh = shared.clone();
    let tx = cmd_tx.clone();
    let result = tokio::task::block_in_place(|| {
        eframe::run_native(
            "IRSS",
            options,
            Box::new(move |cc| {
                cc.egui_ctx.set_fonts(fonts);
                if let Ok(mut s) = sh.lock() {
                    s.ctx = Some(cc.egui_ctx.clone());
                }
                irss_ui_common::theme::apply(&cc.egui_ctx);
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
