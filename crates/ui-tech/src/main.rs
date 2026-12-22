//! IRSS - programma sul PC del tecnico.
//!
//! Senza argomenti apre la finestra completa (chiave e PIN, codice del cliente,
//! attesa dell'«Accetta», sessione). `assisti` resta per le prove da terminale.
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
#[cfg_attr(not(feature = "sim-usb"), allow(dead_code))]
mod config;
#[cfg_attr(not(feature = "sim-usb"), allow(dead_code))]
mod cronologia;
#[cfg(feature = "sim-usb")]
mod rapporto;
#[cfg(feature = "sim-usb")]
mod rete;
#[cfg(feature = "sim-usb")]
mod viewer;

#[cfg_attr(not(feature = "sim-usb"), allow(dead_code))]
const HELP: &str = "irss-ui-tech: programma del tecnico (fase 0)

Comandi:
  (nessuno) | finestra [--config FILE]
      finestra completa: inserisci la chiave e il PIN, incolla il codice del cliente,
      scegli i permessi, attendi «Accetta» e lavora sullo schermo del cliente.
      Impostazioni in irss-tecnico.cfg accanto al programma (vedi docs/interfaccia-tecnico.md).
  assisti --server IP:PORTA --cert-server FILE --usb DIR --pin P --radice FILE --revoche FILE --codice CODICE [--profilo vista|controllo|completo] [--senza-finestra] [--cartella-file DIR] [--lingua CODICE] [--modelli DIR] [--chiave-registri FILE]
      come la finestra, ma tutto da riga di comando (prove automatiche).
      --senza-finestra: solo chat e file nel terminale. File ricevuti e registro dei
      file in --cartella-file (predefinita: IRSS-ricevuti nella cartella dell'utente).
      --lingua: lingua del tecnico (predefinita it). --modelli: cartella dei modelli di
      traduzione OPUS-MT (predefinita: modelli-traduzione accanto al programma).
      --chiave-registri: chiave pubblica dei registri; a fine sessione il registro viene
      firmato, cifrato e consegnato al centralino (senza: copia leggibile solo su questo PC)";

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
    Err("Chiave FIDO2 del tecnico non ancora supportata; in sviluppo compila con --features sim-usb.".into())
}

#[cfg(feature = "sim-usb")]
fn run(args: &[String]) -> Result<(), String> {
    match args.first().map(String::as_str) {
        None | Some("finestra") => gui(args),
        Some("assisti") => assisti(args),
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
    let fonts = irss_ui_common::system_fonts()
        .ok_or("nessun carattere di sistema trovato per la finestra")?;
    let rt = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
    let handle = rt.handle().clone();
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("IRSS - Tecnico")
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([640.0, 480.0]),
        ..Default::default()
    };
    let result = eframe::run_native(
        "IRSS",
        options,
        Box::new(move |cc| {
            cc.egui_ctx.set_fonts(fonts);
            Ok(Box::new(app::TechApp::new(
                handle,
                cfg,
                cc.egui_ctx.clone(),
            )))
        }),
    );
    // Lascia finire il salvataggio del registro, se ancora in corso.
    rt.shutdown_timeout(std::time::Duration::from_secs(10));
    result.map_err(|e| format!("finestra: {e}"))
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
    let (acc, requested, id) = rt.block_on(connect(args))?;
    let rete::Accepted {
        channel,
        client,
        machine,
        granted,
        session_id,
        token,
        me,
        language,
    } = acc;
    let client = std::sync::Arc::new(client);
    let rec = irss_ui_common::Recorder::new(session_id, "tecnico", &me, &machine);
    rec.event(&format!(
        "sessione aperta con {machine}: {}",
        granted.describe()
    ));
    let files_dir = opt("--cartella-file")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(config::default_files_dir);
    let lang = opt("--lingua").unwrap_or_else(|| "it".into());
    if !irss_translate::is_supported(&lang) {
        return Err(format!(
            "lingua non supportata: {lang} ({})",
            irss_translate::LANGS.join(", ")
        ));
    }
    let link_cfg = rete::link_config(
        &lang,
        opt("--modelli").map(std::path::PathBuf::from),
        &granted,
        files_dir.clone(),
    );
    let reason = if args.iter().any(|a| a == "--senza-finestra") {
        rt.block_on(headless(channel, &machine, link_cfg, &rec))
    } else {
        let info = viewer::SessionInfo {
            machine: channel.peer.subject.clone(),
            customer: channel.peer.organization.clone(),
            granted,
            requested,
            language,
        };
        let phone = cellulare::PhoneLink {
            rt: rt.handle().clone(),
            client: client.clone(),
            session: session_id,
            token,
        };
        windowed(&rt, channel, info, link_cfg, &rec, phone)?
    };
    println!("Sessione chiusa: {reason}");
    let audit = opt("--chiave-registri").map(std::path::PathBuf::from);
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
    link_cfg: irss_ui_common::LinkConfig,
    rec: &irss_ui_common::Recorder,
) -> irss_transport::CloseReason {
    use irss_transport::console::console_lines;
    use irss_transport::{Event, Outgoing, run_session};
    use irss_ui_common::{ChatLink, parse_console};
    use std::sync::Arc;
    use tokio::sync::mpsc;
    println!(
        "Comandi: testo = chat · /critico TESTO · /sicurezza CODICE · /codici · /invia PERCORSO · /fine"
    );
    let (out_tx, out_rx) = mpsc::channel(32);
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
    drop(out_tx);
    let printer = {
        let link = link.clone();
        tokio::spawn(async move {
            let mut dec = irss_screen::Decoder::new();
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
                                    "[schermo] {}x{}, aggiornamenti ricevuti: {updates}",
                                    f.width, f.height
                                );
                            }
                        }
                        Err(e) => println!("[schermo] {e}"),
                    },
                    Event::Input(_) => {}
                }
            }
        })
    };
    let reason = run_session(channel, None, out_rx, ev_tx, flow).await;
    commands.abort();
    let _ = printer.await;
    let _ = tokio::task::spawn_blocking(move || link.finish()).await;
    reason
}

/// Finestra della sola sessione (comando `assisti`): la rete gira nel runtime,
/// la finestra nel thread principale (obbligatorio su macOS).
#[cfg(feature = "sim-usb")]
fn windowed(
    rt: &tokio::runtime::Runtime,
    channel: rete::Channel,
    info: viewer::SessionInfo,
    link_cfg: irss_ui_common::LinkConfig,
    rec: &irss_ui_common::Recorder,
    phone: cellulare::PhoneLink,
) -> Result<irss_transport::CloseReason, String> {
    use irss_transport::Outgoing;
    use irss_ui_common::system_fonts;
    use std::sync::{Arc, Mutex};
    use viewer::{EndChoice, Shared, Viewer};

    /// La sola vista della sessione come programma.
    struct Solo(Viewer);
    impl eframe::App for Solo {
        fn ui(&mut self, ui: &mut eframe::egui::Ui, _frame: &mut eframe::Frame) {
            if self.0.draw(ui) == Some(EndChoice::Exit) {
                ui.ctx()
                    .send_viewport_cmd(eframe::egui::ViewportCommand::Close);
            }
        }
    }

    let fonts = system_fonts().ok_or("nessun carattere di sistema trovato per la finestra")?;
    let shared = Arc::new(Mutex::new(Shared::default()));
    let running = rete::start_session(rt.handle(), channel, link_cfg, rec, shared.clone());
    let out_tx = running.out.clone();
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title(format!("IRSS - {} · {}", info.customer, info.machine))
            .with_inner_size([1280.0, 800.0]),
        ..Default::default()
    };
    let result = eframe::run_native(
        "IRSS",
        options,
        Box::new(move |cc| {
            cc.egui_ctx.set_fonts(fonts);
            if let Ok(mut s) = shared.lock() {
                s.ctx = Some(cc.egui_ctx.clone());
            }
            let mut v =
                Viewer::new(running.shared, running.out, info, running.link).with_phone(phone);
            v.notes = Some(vec![
                "Il registro di sessione viene salvato alla chiusura della finestra.".into(),
            ]);
            Ok(Box::new(Solo(v)))
        }),
    );
    // Finestra chiusa: «Termina» (se la sessione è ancora aperta).
    let _ = out_tx.try_send(Outgoing::End);
    drop(out_tx);
    let reason = rt
        .block_on(running.task)
        .map_err(|e| format!("sessione: {e}"))?;
    result.map_err(|e| format!("finestra: {e}"))?;
    Ok(reason)
}

/// Login, codice, attesa dell'«Accetta» e canale, con i parametri da riga di comando.
#[cfg(feature = "sim-usb")]
async fn connect(
    args: &[String],
) -> Result<(rete::Accepted, irss_proto::Profile, rete::TechIdentity), String> {
    use irss_proto::Profile;
    use std::path::PathBuf;

    let opt = |n: &str| {
        args.iter()
            .position(|a| a == n)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let req = |n: &str| opt(n).ok_or_else(|| format!("manca {n}\n\n{HELP}"));
    let profile = match opt("--profilo").as_deref() {
        None | Some("completo") => Profile::FULL,
        Some("controllo") => Profile {
            view: true,
            control: true,
            files: false,
        },
        Some("vista") => Profile::VIEW_ONLY,
        Some(p) => return Err(format!("profilo sconosciuto: {p}")),
    };
    let net = rete::Net::load(
        &req("--server")?,
        &PathBuf::from(req("--cert-server")?),
        &PathBuf::from(req("--radice")?),
        &PathBuf::from(req("--revoche")?),
    )?;
    let id = rete::open_key(&PathBuf::from(req("--usb")?), &req("--pin")?, &net)?;
    eprintln!("ATTENZIONE: chiave del tecnico simulata, solo per sviluppo.");
    let code = codice::normalize(&req("--codice")?);
    let step = |s: rete::Step| match s {
        rete::Step::LoggedIn(me) => println!("Login riuscito come {me}."),
        rete::Step::Sent(m) => println!(
            "Richiesta inviata alla macchina {m} ({}). In attesa dell'«Accetta» del cliente...",
            profile.describe()
        ),
        rete::Step::Accepted(p) => println!("Il cliente ha accettato: {}.", p.describe()),
    };
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let acc = rete::request(&net, &id, &code, profile, &cancel, &step).await?;
    println!(
        "Canale cifrato verificato con la macchina {} ({}).",
        acc.channel.peer.subject, acc.channel.peer.organization
    );
    Ok((acc, profile, id))
}
