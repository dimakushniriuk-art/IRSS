//! IRSS - programma sul PC del tecnico.
//!
//! Fase 0: riga di comando, chiave del tecnico simulata al posto di FIDO2.
#![forbid(unsafe_code)]

use std::process::ExitCode;

#[cfg(feature = "sim-usb")]
mod tools;
#[cfg(feature = "sim-usb")]
mod viewer;

#[cfg_attr(not(feature = "sim-usb"), allow(dead_code))]
const HELP: &str = "irss-ui-tech: programma del tecnico (fase 0)

Comandi:
  assisti --server IP:PORTA --cert-server FILE --usb DIR --pin P --radice FILE --revoche FILE --codice CODICE [--profilo vista|controllo|completo] [--senza-finestra] [--cartella-file DIR]
      login al centralino, presenta il codice del cliente, attende «Accetta», apre il canale
      cifrato e mostra lo schermo del cliente in una finestra (mouse e tastiera se concessi).
      --senza-finestra: solo chat e file nel terminale (prove). File ricevuti e registro dei
      file in --cartella-file (predefinita: IRSS-ricevuti nella cartella dell'utente)";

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
    let rt = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
    let (channel, client, machine, granted) = rt.block_on(connect(args))?;
    let title = format!("{} ({})", channel.peer.subject, channel.peer.organization);
    let files_dir = args
        .iter()
        .position(|a| a == "--cartella-file")
        .and_then(|i| args.get(i + 1))
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            let home = std::env::var_os("USERPROFILE")
                .or_else(|| std::env::var_os("HOME"))
                .unwrap_or_else(|| ".".into());
            std::path::PathBuf::from(home).join("IRSS-ricevuti")
        });
    let reason = if args.iter().any(|a| a == "--senza-finestra") {
        rt.block_on(headless(channel, &machine, granted, files_dir))
    } else {
        windowed(&rt, channel, title, granted, files_dir)?
    };
    println!("Sessione chiusa: {reason}");
    rt.block_on(client.shutdown());
    Ok(())
}

#[cfg(feature = "sim-usb")]
type Channel = irss_transport::SecureChannel<irss_transport::RelayStream>;

/// Solo terminale: chat, file e conteggio degli aggiornamenti dello schermo.
#[cfg(feature = "sim-usb")]
async fn headless(
    channel: Channel,
    machine: &str,
    granted: irss_proto::Profile,
    files_dir: std::path::PathBuf,
) -> irss_transport::CloseReason {
    use irss_transport::console::console_lines;
    use irss_transport::{Event, Outgoing, run_session};
    use tokio::sync::mpsc;
    use tools::{Action, Tools, chat_text, command};
    println!("{}", tools::COMMANDS);
    let (out_tx, out_rx) = mpsc::channel(32);
    let (ev_tx, mut ev_rx) = mpsc::channel(64);
    let tools = std::sync::Arc::new(Tools::start(
        out_tx.clone(),
        granted.files,
        files_dir,
        Box::new(|t| println!("{t}")),
    ));
    let (line_tx, mut line_rx) = mpsc::channel::<String>(16);
    console_lines(line_tx);
    let commands = {
        let tools = tools.clone();
        let out = out_tx.clone();
        tokio::spawn(async move {
            while let Some(line) = line_rx.recv().await {
                if line == "/fine" {
                    let _ = out.send(Outgoing::End).await;
                    break;
                }
                match command(&line, false, &tools) {
                    Action::Send { echo, out: o } => {
                        println!("{echo}");
                        if out.send(o).await.is_err() {
                            break;
                        }
                    }
                    Action::Info(t) => println!("{t}"),
                    Action::None => {}
                }
            }
        })
    };
    drop(out_tx);
    let label = machine.to_owned();
    let printer = {
        let tools = tools.clone();
        tokio::spawn(async move {
            let mut dec = irss_screen::Decoder::new();
            let mut updates = 0u64;
            while let Some(ev) = ev_rx.recv().await {
                match ev {
                    Event::Chat(b) => {
                        let t = chat_text(&b, &tools.chat, &label);
                        if !t.is_empty() {
                            println!("{t}");
                        }
                    }
                    Event::File(b) => tools.files.incoming(b),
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
    let reason = run_session(channel, None, out_rx, ev_tx).await;
    commands.abort();
    let _ = printer.await;
    if let Ok(t) = std::sync::Arc::try_unwrap(tools) {
        let _ = tokio::task::spawn_blocking(move || t.finish()).await;
    }
    reason
}

/// Finestra: la rete gira in un altro thread, la finestra nel thread principale
/// (obbligatorio su macOS).
#[cfg(feature = "sim-usb")]
fn windowed(
    rt: &tokio::runtime::Runtime,
    channel: Channel,
    title: String,
    granted: irss_proto::Profile,
    files_dir: std::path::PathBuf,
) -> Result<irss_transport::CloseReason, String> {
    use irss_transport::{Event, Outgoing, run_session};
    use std::sync::{Arc, Mutex};
    use tokio::sync::mpsc;
    use viewer::{Shared, Viewer, system_fonts};

    let fonts = system_fonts().ok_or("nessun carattere di sistema trovato per la finestra")?;
    let shared = Arc::new(Mutex::new(Shared::default()));
    let (out_tx, out_rx) = mpsc::channel(256);
    let (ev_tx, mut ev_rx) = mpsc::channel(64);
    let tools = {
        let sh = shared.clone();
        Arc::new(tools::Tools::start(
            out_tx.clone(),
            granted.files,
            files_dir,
            Box::new(move |t| {
                if let Ok(mut s) = sh.lock() {
                    s.push_chat(t);
                    s.repaint();
                }
            }),
        ))
    };
    let sh = shared.clone();
    let label = channel.peer.subject.clone();
    let tl = tools.clone();
    let session = rt.spawn(async move {
        let events = tokio::spawn({
            let sh = sh.clone();
            async move {
                while let Some(ev) = ev_rx.recv().await {
                    if let Event::File(b) = ev {
                        tl.files.incoming(b);
                        continue;
                    }
                    let chat_line = match &ev {
                        Event::Chat(b) => Some(tools::chat_text(b, &tl.chat, &label)),
                        _ => None,
                    };
                    let Ok(mut s) = sh.lock() else { break };
                    match ev {
                        Event::Screen(b) => match s.decoder.apply(&b) {
                            Ok(true) => s.version += 1,
                            Ok(false) => {}
                            Err(e) => s.push_chat(format!("[schermo] {e}")),
                        },
                        Event::Chat(_) => {
                            if let Some(t) = chat_line.filter(|t| !t.is_empty()) {
                                s.push_chat(t);
                            }
                        }
                        Event::File(_) | Event::Input(_) => {}
                    }
                    s.repaint();
                }
            }
        });
        let reason = run_session(channel, None, out_rx, ev_tx).await;
        let _ = events.await;
        if let Ok(mut s) = sh.lock() {
            s.closed = Some(reason.to_string());
            s.repaint();
        }
        reason
    });

    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title(format!("IRSS - {title}"))
            .with_inner_size([1280.0, 800.0]),
        ..Default::default()
    };
    let permissions = format!("Permessi: {}", granted.describe());
    let out = out_tx.clone();
    let sh = shared.clone();
    let result = eframe::run_native(
        "IRSS",
        options,
        Box::new(move |cc| {
            cc.egui_ctx.set_fonts(fonts);
            if let Ok(mut s) = sh.lock() {
                s.ctx = Some(cc.egui_ctx.clone());
            }
            Ok(Box::new(Viewer::new(
                sh,
                out,
                title,
                permissions,
                granted.control,
                tools,
            )))
        }),
    );
    // Finestra chiusa: «Termina» (se la sessione è ancora aperta).
    let _ = out_tx.try_send(Outgoing::End);
    drop(out_tx);
    let reason = rt.block_on(session).map_err(|e| format!("sessione: {e}"))?;
    result.map_err(|e| format!("finestra: {e}"))?;
    Ok(reason)
}

#[cfg(feature = "sim-usb")]
async fn connect(
    args: &[String],
) -> Result<
    (
        Channel,
        irss_transport::RelayClient,
        String,
        irss_proto::Profile,
    ),
    String,
> {
    use irss_hwkey_client::sim::SimUsbKey;
    use irss_proto::{
        ApiRequest, ApiResponse, ApiState, Certificate, Profile, RevocationList, TrustAnchor,
    };
    use irss_transport::client_api::{call, login, server_now};
    use irss_transport::{PeerIdentity, RelayClient, Role, establish};
    use std::time::Duration;

    let opt = |n: &str| {
        args.iter()
            .position(|a| a == n)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let req = |n: &str| opt(n).ok_or_else(|| format!("manca {n}\n\n{HELP}"));
    let read = |n: &str| -> Result<Vec<u8>, String> {
        let p = req(n)?;
        std::fs::read(&p).map_err(|e| format!("{p}: {e}"))
    };
    if args.first().map(String::as_str) != Some("assisti") {
        return Err(HELP.into());
    }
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
    let key = SimUsbKey::open(&std::path::PathBuf::from(req("--usb")?), &req("--pin")?)
        .map_err(|e| e.to_string())?;
    let cert = Certificate::from_bytes(
        &std::fs::read(key.tech_cert_path())
            .map_err(|_| "manca il certificato del tecnico sulla chiave")?,
    )
    .map_err(|e| e.to_string())?;
    let anchor = TrustAnchor::from_bytes(&read("--radice")?).map_err(|e| e.to_string())?;
    let crl = RevocationList::from_bytes(&read("--revoche")?).map_err(|e| e.to_string())?;
    let server: std::net::SocketAddr = req("--server")?
        .parse()
        .map_err(|_| "--server: indirizzo non valido")?;
    let client = RelayClient::new(server, &read("--cert-server")?).map_err(|e| e.to_string())?;
    eprintln!("ATTENZIONE: chiave del tecnico simulata, solo per sviluppo.");

    let mut api = client.api().await.map_err(|e| e.to_string())?;
    let (token, me, offset) = login(&mut api, &cert, &key, server_now(0)).await?;
    println!("Login riuscito come {me}.");
    let ApiResponse::RequestCreated { id, machine } = call(
        &mut api,
        &ApiRequest::RequestSession {
            token,
            code: req("--codice")?,
            profile,
        },
    )
    .await?
    else {
        return Err("risposta inattesa del centralino".into());
    };
    println!(
        "Richiesta inviata alla macchina {machine} ({}). In attesa dell'«Accetta» del cliente...",
        profile.describe()
    );
    let (session_id, granted) = loop {
        tokio::time::sleep(Duration::from_secs(1)).await;
        match call(&mut api, &ApiRequest::RequestState { token, id }).await? {
            ApiResponse::State(ApiState::Pending) => continue,
            ApiResponse::State(ApiState::Accepted {
                session_id,
                profile,
                ..
            }) => break (session_id, profile),
            ApiResponse::State(ApiState::Rejected) => return Err("Il cliente ha rifiutato.".into()),
            ApiResponse::State(ApiState::TimedOut) => {
                return Err("Nessuna risposta dal cliente: richiesta scaduta.".into());
            }
            _ => return Err("risposta inattesa del centralino".into()),
        }
    };
    println!("Il cliente ha accettato: {}.", granted.describe());

    let io = client
        .open(session_id, Role::Technician.code(), token)
        .await
        .map_err(|e| e.to_string())?;
    let me_id = PeerIdentity {
        anchor: &anchor,
        crl: &crl,
        my_cert: &cert,
        signer: &key,
        expect_subject: &machine,
    };
    let channel = establish(io, Role::Technician, session_id, &me_id, server_now(offset))
        .await
        .map_err(|e| e.to_string())?;
    println!(
        "Canale cifrato verificato con la macchina {} ({}).",
        channel.peer.subject, channel.peer.organization
    );
    Ok((channel, client, machine, granted))
}
