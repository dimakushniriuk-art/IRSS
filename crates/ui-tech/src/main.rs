//! TERS Industry - programma sul PC del tecnico.
//!
//! Senza argomenti apre la finestra completa (chiave valida, codice breve,
//! attesa del permesso del cliente, sessione). `assisti` resta per le prove.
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
#[cfg(feature = "sim-usb")]
mod viewer;

#[cfg_attr(not(feature = "sim-usb"), allow(dead_code))]
const HELP: &str = "ters-industry-technician: technician program (phase 0)

Commands:
  (none) | finestra [--config FILE]
      full window: insert the key, enter the customer's short code, connect
      after the customer allows access. Without a valid key no window appears.
      Settings in ters-industry-tecnico.cfg next to the program (see docs/interfaccia-tecnico.md).
  assisti --server IP:PORT --cert-server FILE --usb DIR --pin P --radice FILE --revoche FILE --codice CODE [--profilo vista|controllo|completo] [--senza-finestra] [--cartella-file DIR] [--lingua CODE] [--modelli DIR] [--chiave-registri FILE]
      like the window, but all from the command line (automatic tests).
      --senza-finestra: chat and files only in the terminal. Received files and file
      log in --cartella-file (default: TERS-Industry-ricevuti in the user's folder).
      --lingua: technician's chat language (default it). --modelli: folder of the OPUS-MT
      translation models (default: modelli-traduzione next to the program).
      --chiave-registri: public log key; at the end of the session the log is signed,
      encrypted and delivered to the broker (without it: readable copy only on this PC)
  collega --server IP:PORT --cert-server FILE --usb DIR --radice FILE --revoche FILE --codice CODE
      new connection with the customer's one-time code and simulated keys, no PIN.
      Looks up the code, sends the signed request, waits for consent and opens
      the encrypted channel.";

fn main() -> ExitCode {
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
        "Technician FIDO2 key not supported yet; for development build with --features sim-usb."
            .into(),
    )
}

#[cfg(feature = "sim-usb")]
fn run(args: &[String]) -> Result<(), String> {
    match args.first().map(String::as_str) {
        None | Some("finestra" | "--config") => gui(args),
        Some("assisti") => assisti(args),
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
    let cfg = config::Config::load(&path);
    if let Ok(c) = &cfg {
        let net = rete::Net::from_config(c)?;
        let roots = match &c.chiave {
            Some(p) => vec![p.clone()],
            None => rete::candidate_roots(),
        };
        let found = rete::find_tech_keys(&roots);
        let Some(root) = found.first() else {
            return Err("Insert your TERS Industry key.".into());
        };
        collega::open_tech(root, &net)?;
    }
    let fonts =
        ters_industry_ui_common::system_fonts().ok_or("no system font found for the window")?;
    let rt = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
    let handle = rt.handle().clone();
    let busy = std::sync::Arc::new(());
    let app_busy = busy.clone();
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("TERS Industry Technician")
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([520.0, 420.0]),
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

/// Tutto da riga di comando.
#[cfg(feature = "sim-usb")]
fn assisti(args: &[String]) -> Result<(), String> {
    let opt = |k: &str| {
        args.iter()
            .position(|a| a == k)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let rt = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
    let (acc, requested, id, net) = rt.block_on(connect(args))?;
    let rete::Accepted {
        channel,
        client,
        machine,
        granted,
        complete: _,
        session_id,
        token,
        offset,
        me,
        language,
    } = acc;
    let client = std::sync::Arc::new(client);
    let rec = ters_industry_ui_common::Recorder::new(session_id, "tecnico", &me, &machine);
    rec.event(&format!(
        "session opened with {machine}: {}",
        granted.describe()
    ));
    let files_dir = opt("--cartella-file")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| ters_industry_ui_common::session_files_dir(config::default_files_dir()));
    let lang = opt("--lingua").unwrap_or_else(|| "it".into());
    if !ters_industry_translate::is_supported(&lang) {
        return Err(format!(
            "unsupported chat language: {lang} ({})",
            ters_industry_translate::LANGS.join(", ")
        ));
    }
    let link_cfg = rete::link_config(
        &lang,
        opt("--modelli").map(std::path::PathBuf::from),
        &granted,
        files_dir.clone(),
    );
    let rejoin = Some(rete::TechRejoin {
        client: (*client).clone(),
        token,
        session_id,
        net,
        id: id.clone(),
        machine: machine.clone(),
        offset,
    });
    let audit = opt("--chiave-registri").map(std::path::PathBuf::from);
    let copies = rt.spawn(rete::keep_log(
        rec.clone(),
        id.clone(),
        audit.clone(),
        files_dir.clone(),
    ));
    let reason = if args.iter().any(|a| a == "--senza-finestra") {
        rt.block_on(headless(
            channel,
            &machine,
            link_cfg,
            &rec,
            rejoin.clone(),
            Some(id.clone()),
        ))
    } else {
        let info = viewer::SessionInfo {
            machine: channel.peer.subject.clone(),
            customer: channel.peer.organization.clone(),
            granted,
            complete: granted.control && granted.files,
            requested,
            language,
        };
        let phone = cellulare::PhoneLink {
            rt: rt.handle().clone(),
            client: client.clone(),
            session: session_id,
            token,
        };
        windowed(
            &rt,
            channel,
            info,
            me,
            link_cfg,
            &rec,
            phone,
            rejoin,
            Some(id.clone()),
        )?
    };
    println!("Session closed: {reason}");
    copies.abort();
    for m in rt.block_on(rete::finish_log(
        audit.as_deref(),
        &rec,
        &id,
        &client,
        &files_dir,
        &reason.to_string(),
    )) {
        println!("{m}");
    }
    rt.block_on(client.shutdown());
    Ok(())
}

/// Solo terminale: chat, file e conteggio degli aggiornamenti dello schermo.
#[cfg(feature = "sim-usb")]
async fn headless(
    channel: rete::Channel,
    machine: &str,
    link_cfg: ters_industry_ui_common::LinkConfig,
    rec: &ters_industry_ui_common::Recorder,
    rejoin: Option<rete::TechRejoin>,
    presence: Option<std::sync::Arc<rete::TechIdentity>>,
) -> ters_industry_transport::CloseReason {
    use std::sync::Arc;
    use ters_industry_transport::console::console_lines;
    use ters_industry_transport::{Event, Outgoing, run_session, while_disconnected};
    use ters_industry_ui_common::{ChatLink, parse_console};
    use tokio::sync::mpsc;
    println!("Commands: text = chat · /lingua CODE · /invia PATH · /fine");
    let (out_tx, mut out_rx) = mpsc::channel(32);
    let (ev_tx, mut ev_rx) = mpsc::channel(64);
    let peer = machine.to_owned();
    let flow = link_cfg.flow.clone().unwrap_or_default();
    let link = ChatLink::start(
        link_cfg,
        out_tx.clone(),
        rec.wrap(Arc::new(move |l| println!("{}", l.console_text(&peer)))),
    );
    let (line_tx, mut line_rx) = mpsc::channel::<String>(16);
    console_lines(line_tx);
    let commands = {
        let link = link.clone();
        let out = out_tx.clone();
        tokio::spawn(async move {
            while let Some(line) = line_rx.recv().await {
                if line.trim() == "/fine" {
                    let _ = out.send(Outgoing::End).await;
                    break;
                }
                match parse_console(&line) {
                    Ok(Some(a)) => {
                        if let Some(o) = link.apply(a)
                            && out.send(o).await.is_err()
                        {
                            break;
                        }
                    }
                    Ok(None) => {}
                    Err(t) => println!("{t}"),
                }
            }
        })
    };
    let printer = {
        let link = link.clone();
        let out = out_tx.clone();
        tokio::spawn(async move {
            let mut dec = ters_industry_screen::Decoder::new();
            let mut updates = 0u64;
            while let Some(ev) = ev_rx.recv().await {
                match ev {
                    Event::Chat(b) => link.chat_in(&b),
                    Event::File(b) => link.file_in(b),
                    Event::Screen(b) => match dec.apply(&b) {
                        Ok(_) => {
                            updates += 1;
                            if (updates == 1 || updates.is_multiple_of(50))
                                && let Some(f) = dec.frame()
                            {
                                println!(
                                    "[screen] {}x{}, updates received: {updates}",
                                    f.width, f.height
                                );
                            }
                        }
                        Err(e) => {
                            println!("[screen] {e}");
                            dec.reset();
                            let _ = out.try_send(Outgoing::Ctrl(b"need-full".to_vec()));
                        }
                    },
                    Event::Ctrl(b) if b == b"need-full" => dec.reset(),
                    Event::Ctrl(b) => {
                        if let Some(code) = ters_industry_proto::invite_from_ctrl(&b) {
                            println!("Invite code: {code}");
                        }
                    }
                    Event::Input(_) => {}
                }
            }
        })
    };
    let mut channel = channel;
    let reason = loop {
        let watch = presence
            .clone()
            .map(|id| Box::new(move || id.present()) as Box<dyn FnMut() -> bool + Send>);
        let reason = run_session(channel, watch, &mut out_rx, ev_tx.clone(), flow.clone()).await;
        if !rete::reconnectable(&reason) {
            break reason;
        }
        let Some(r) = rejoin.as_ref() else {
            break reason;
        };
        link.lost();
        println!("Network lost: reconnecting to the same session…");
        let again = while_disconnected(&mut out_rx, &flow, rete::try_rejoin(r)).await;
        let (again, held) = match again {
            Ok(x) => x,
            Err(why) => break why,
        };
        match again {
            Ok(ch) => {
                println!("Reconnected.");
                channel = ch;
                let lost = link.resync();
                let out = out_tx.clone();
                tokio::spawn(async move {
                    for m in held.into_iter().chain(lost) {
                        let _ = out.send(m).await;
                    }
                });
            }
            Err(_) => break reason,
        }
    };
    drop(ev_tx);
    drop(out_tx);
    if let Some(r) = &rejoin {
        rete::close_on_broker(r).await;
    }
    flow.close();
    commands.abort();
    let _ = printer.await;
    let _ = tokio::task::spawn_blocking(move || link.finish()).await;
    reason
}

/// Finestra della sola sessione (comando `assisti`): la rete gira nel runtime,
/// la finestra nel thread principale (obbligatorio su macOS).
#[cfg(feature = "sim-usb")]
#[allow(clippy::too_many_arguments)]
fn windowed(
    rt: &tokio::runtime::Runtime,
    channel: rete::Channel,
    info: viewer::SessionInfo,
    me: String,
    link_cfg: ters_industry_ui_common::LinkConfig,
    rec: &ters_industry_ui_common::Recorder,
    phone: cellulare::PhoneLink,
    rejoin: Option<rete::TechRejoin>,
    presence: Option<std::sync::Arc<rete::TechIdentity>>,
) -> Result<ters_industry_transport::CloseReason, String> {
    use std::sync::{Arc, Mutex};
    use ters_industry_transport::Outgoing;
    use ters_industry_ui_common::system_fonts;
    use viewer::{EndChoice, Shared, Viewer};

    /// La sola vista della sessione come programma.
    struct Solo(Viewer);
    impl eframe::App for Solo {
        fn raw_input_hook(
            &mut self,
            _ctx: &eframe::egui::Context,
            raw: &mut eframe::egui::RawInput,
        ) {
            self.0.take_keys(raw);
        }

        fn ui(&mut self, ui: &mut eframe::egui::Ui, _frame: &mut eframe::Frame) {
            if self.0.draw(ui) == Some(EndChoice::Exit) {
                ui.ctx()
                    .send_viewport_cmd(eframe::egui::ViewportCommand::Close);
            }
        }
    }

    let fonts = system_fonts().ok_or("no system font found for the window")?;
    let mut first = Shared::default();
    first.me = me;
    let shared = Arc::new(Mutex::new(first));
    let save_dir = link_cfg.dest.clone();
    let running = rete::start_session(
        rt.handle(),
        channel,
        link_cfg,
        rec,
        shared.clone(),
        rejoin,
        presence,
    );
    let out_tx = running.out.clone();
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title(format!(
                "TERS Industry · {} · {}",
                info.customer, info.machine
            ))
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([520.0, 420.0]),
        ..Default::default()
    };
    let result = eframe::run_native(
        "TERS Industry",
        options,
        Box::new(move |cc| {
            cc.egui_ctx.set_fonts(fonts);
            ters_industry_ui_common::theme::set_cliente(false);
            ters_industry_ui_common::theme::apply(&cc.egui_ctx);
            if let Ok(mut s) = shared.lock() {
                s.ctx = Some(cc.egui_ctx.clone());
            }
            let mut v = Viewer::new(running.shared, running.out, info, running.link)
                .with_recorder(rec.clone())
                .with_save_dir(save_dir)
                .with_phone(phone);
            v.notes = Some(vec![
                "The session log is saved when the window closes.".into(),
            ]);
            Ok(Box::new(Solo(v)))
        }),
    );
    // Finestra chiusa: «Termina» (se la sessione è ancora aperta).
    let _ = out_tx.blocking_send(Outgoing::End);
    drop(out_tx);
    let reason = rt
        .block_on(running.task)
        .map_err(|e| format!("session: {e}"))?;
    result.map_err(|e| format!("window: {e}"))?;
    Ok(reason)
}

/// Login, codice, attesa dell'«Accetta» e canale, con i parametri da riga di comando.
#[cfg(feature = "sim-usb")]
async fn connect(
    args: &[String],
) -> Result<
    (
        rete::Accepted,
        ters_industry_proto::Profile,
        std::sync::Arc<rete::TechIdentity>,
        rete::Net,
    ),
    String,
> {
    use std::path::PathBuf;
    use ters_industry_proto::Profile;

    let opt = |n: &str| {
        args.iter()
            .position(|a| a == n)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let req = |n: &str| opt(n).ok_or_else(|| format!("missing {n}\n\n{HELP}"));
    let profile = match opt("--profilo").as_deref() {
        None | Some("completo") => Profile::FULL,
        Some("controllo") => Profile {
            view: true,
            control: true,
            files: false,
        },
        Some("vista") => Profile::VIEW_ONLY,
        Some(p) => return Err(format!("unknown profile: {p}")),
    };
    let net = match opt("--proxy") {
        Some(p) => rete::Net::load_proxy(
            &req("--server")?,
            &PathBuf::from(req("--cert-server")?),
            &PathBuf::from(req("--radice")?),
            &PathBuf::from(req("--revoche")?),
            Some(p),
        )?,
        None => rete::Net::load(
            &req("--server")?,
            &PathBuf::from(req("--cert-server")?),
            &PathBuf::from(req("--radice")?),
            &PathBuf::from(req("--revoche")?),
        )?,
    };
    let id = rete::open_key(&PathBuf::from(req("--usb")?), &req("--pin")?, &net)?;
    eprintln!("WARNING: simulated technician key, for development only.");
    let code = codice::normalize(&req("--codice")?);
    let step = |s: rete::Step| match s {
        rete::Step::LoggedIn(me) => println!("Signed in as {me}."),
        rete::Step::Sent(m) => println!(
            "Request sent to machine {m} ({}). Waiting for the customer's «Accept»...",
            profile.describe()
        ),
        rete::Step::Accepted(p) => println!("The customer accepted: {}.", p.describe()),
    };
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let acc = rete::request(&net, &id, &code, profile, &cancel, &step).await?;
    println!(
        "Encrypted channel verified with machine {} ({}).",
        acc.channel.peer.subject, acc.channel.peer.organization
    );
    Ok((acc, profile, std::sync::Arc::new(id), net))
}
