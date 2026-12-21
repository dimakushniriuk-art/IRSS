//! IRSS - programma sul PC del tecnico.
//!
//! Fase 0: riga di comando, chiave del tecnico simulata al posto di FIDO2.
#![forbid(unsafe_code)]

use std::process::ExitCode;

#[cfg(feature = "sim-usb")]
mod viewer;

#[cfg_attr(not(feature = "sim-usb"), allow(dead_code))]
const HELP: &str = "irss-ui-tech: programma del tecnico (fase 0)

Comandi:
  assisti --server IP:PORTA --cert-server FILE --usb DIR --pin P --radice FILE --revoche FILE --codice CODICE [--profilo vista|controllo|completo] [--senza-finestra] [--cartella-file DIR] [--lingua it|en|de|fr|es] [--modelli DIR] [--chiave-registri FILE]
      login al centralino, presenta il codice del cliente, attende «Accetta», apre il canale
      cifrato e mostra lo schermo del cliente in una finestra (mouse e tastiera se concessi).
      --senza-finestra: solo chat e file nel terminale (prove). File ricevuti e registro dei
      file in --cartella-file (predefinita: IRSS-ricevuti nella cartella dell'utente).
      --lingua: lingua del tecnico (predefinita it). --modelli: cartella dei modelli di
      traduzione OPUS-MT (predefinita: modelli-traduzione accanto al programma); i messaggi
      del cliente vengono tradotti su questo PC e il cliente riceve anche la traduzione.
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
    let rt = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
    let (channel, client, machine, granted, ctx) = rt.block_on(connect(args))?;
    let rec = irss_ui_common::Recorder::new(ctx.session_id, "tecnico", &ctx.me, &machine);
    rec.event(&format!(
        "sessione aperta con {machine}: {}",
        granted.describe()
    ));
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
    let link_cfg = link_config(args, &granted, files_dir.clone())?;
    let reason = if args.iter().any(|a| a == "--senza-finestra") {
        rt.block_on(headless(channel, &machine, link_cfg, &rec))
    } else {
        windowed(&rt, channel, title, granted, link_cfg, &rec)?
    };
    println!("Sessione chiusa: {reason}");
    rt.block_on(finish_log(
        args,
        &rec,
        &ctx,
        &client,
        &files_dir,
        &reason.to_string(),
    ));
    rt.block_on(client.shutdown());
    Ok(())
}

/// Lingua del tecnico e traduttore (se la cartella dei modelli esiste).
#[cfg(feature = "sim-usb")]
fn link_config(
    args: &[String],
    granted: &irss_proto::Profile,
    dest: std::path::PathBuf,
) -> Result<irss_ui_common::LinkConfig, String> {
    let opt = |k: &str| {
        args.iter()
            .position(|a| a == k)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let lang = opt("--lingua").unwrap_or_else(|| "it".into());
    if !irss_translate::is_supported(&lang) {
        return Err(format!(
            "lingua non supportata: {lang} (it, en, de, fr, es)"
        ));
    }
    let models = opt("--modelli").map(std::path::PathBuf::from).or_else(|| {
        std::env::current_exe()
            .ok()
            .and_then(|e| e.parent().map(|d| d.join("modelli-traduzione")))
    });
    let translator = models.filter(|d| d.is_dir()).map(|d| {
        let glossary = std::fs::read_to_string(d.join("glossario.txt"))
            .map(|t| irss_translate::Glossary::parse(&t))
            .unwrap_or_default();
        let store = irss_translate::ModelStore::open(&d);
        println!(
            "Traduzione: {} modelli in {} ({} voci nel glossario).",
            store.models().len(),
            d.display(),
            glossary.len()
        );
        irss_translate::Translator::new(store, glossary)
    });
    Ok(irss_ui_common::LinkConfig {
        side: irss_chat::Side::Technician,
        lang,
        files_allowed: granted.files,
        dest,
        translator,
        flow: Some(irss_transport::Flow::new()),
    })
}

#[cfg(feature = "sim-usb")]
type Channel = irss_transport::SecureChannel<irss_transport::RelayStream>;

/// Solo terminale: chat, file e conteggio degli aggiornamenti dello schermo.
#[cfg(feature = "sim-usb")]
async fn headless(
    channel: Channel,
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

/// Finestra: la rete gira in un altro thread, la finestra nel thread principale
/// (obbligatorio su macOS).
#[cfg(feature = "sim-usb")]
fn windowed(
    rt: &tokio::runtime::Runtime,
    channel: Channel,
    title: String,
    granted: irss_proto::Profile,
    link_cfg: irss_ui_common::LinkConfig,
    rec: &irss_ui_common::Recorder,
) -> Result<irss_transport::CloseReason, String> {
    use irss_transport::{Event, Outgoing, run_session};
    use irss_ui_common::{ChatLink, system_fonts};
    use std::sync::{Arc, Mutex};
    use tokio::sync::mpsc;
    use viewer::{Shared, Viewer};

    let fonts = system_fonts().ok_or("nessun carattere di sistema trovato per la finestra")?;
    let shared = Arc::new(Mutex::new(Shared::default()));
    let (out_tx, out_rx) = mpsc::channel(256);
    let (ev_tx, mut ev_rx) = mpsc::channel(64);
    let peer = channel.peer.subject.clone();
    let flow = link_cfg.flow.clone().unwrap_or_default();
    let link = {
        let sh = shared.clone();
        ChatLink::start(
            link_cfg,
            out_tx.clone(),
            rec.wrap(Arc::new(move |l| {
                if let Ok(mut s) = sh.lock() {
                    s.log.push(l);
                    s.repaint();
                }
            })),
        )
    };
    let sh = shared.clone();
    let lk = link.clone();
    let session = rt.spawn(async move {
        let events = tokio::spawn({
            let sh = sh.clone();
            let lk = lk.clone();
            async move {
                while let Some(ev) = ev_rx.recv().await {
                    match ev {
                        Event::Chat(b) => lk.chat_in(&b),
                        Event::File(b) => lk.file_in(b),
                        Event::Screen(b) => {
                            let Ok(mut s) = sh.lock() else { break };
                            match s.decoder.apply(&b) {
                                Ok(true) => s.version += 1,
                                Ok(false) => {}
                                Err(e) => s.push_chat(format!("Schermo: {e}")),
                            }
                            s.repaint();
                        }
                        Event::Input(_) => {}
                    }
                }
            }
        });
        let reason = run_session(channel, None, out_rx, ev_tx, flow).await;
        let _ = events.await;
        if let Ok(mut s) = sh.lock() {
            s.closed = Some(reason.to_string());
            s.repaint();
        }
        let _ = tokio::task::spawn_blocking(move || lk.finish()).await;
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
                link,
                &peer,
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
        LogCtx,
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
    Ok((
        channel,
        client,
        machine,
        granted,
        LogCtx {
            key,
            cert,
            session_id,
            me,
        },
    ))
}

/// Cosa serve per firmare e consegnare il registro della sessione.
#[cfg(feature = "sim-usb")]
struct LogCtx {
    key: irss_hwkey_client::sim::SimUsbKey,
    cert: irss_proto::Certificate,
    session_id: [u8; 16],
    me: String,
}

/// Chiude il registro, lo salva e prova a consegnarlo (anche quelli rimasti
/// indietro dalle sessioni precedenti).
#[cfg(feature = "sim-usb")]
async fn finish_log(
    args: &[String],
    rec: &irss_ui_common::Recorder,
    ctx: &LogCtx,
    client: &irss_transport::RelayClient,
    files_dir: &std::path::Path,
    reason: &str,
) {
    use irss_transport::client_api::{login, send_pending_logs, server_now};
    let Some(log) = rec.finish(reason) else {
        return;
    };
    let audit = match args
        .iter()
        .position(|a| a == "--chiave-registri")
        .and_then(|i| args.get(i + 1))
    {
        Some(p) => match std::fs::read(p)
            .map_err(|e| e.to_string())
            .and_then(|b| irss_core_crypto::PublicKey::from_sec1(&b).map_err(|e| e.to_string()))
        {
            Ok(k) => Some(k),
            Err(e) => {
                println!("Chiave dei registri non valida ({p}: {e}).");
                None
            }
        },
        None => None,
    };
    let dir = files_dir.join("registri-sessione");
    match irss_ui_common::save_log(&log, &ctx.key, &ctx.cert, audit.as_ref(), &dir) {
        Ok((p, msg)) => println!("{msg} ({})", p.display()),
        Err(e) => println!("Registro di sessione non salvato: {e}"),
    }
    if audit.is_none() {
        return;
    }
    let sent = async {
        let mut api = client.api().await.map_err(|e| e.to_string())?;
        let (token, _, _) = login(&mut api, &ctx.cert, &ctx.key, server_now(0)).await?;
        Ok::<_, String>(send_pending_logs(&mut api, token, &dir).await)
    }
    .await;
    match sent {
        Ok(msgs) => msgs.iter().for_each(|m| println!("{m}")),
        Err(e) => println!("Registro non consegnato ora ({e}): riprovo alla prossima sessione."),
    }
}
