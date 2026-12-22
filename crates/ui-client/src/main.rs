//! IRSS - programma sulla macchina del cliente.
//!
//! Senza argomenti apre la finestra completa: chiave IRSS e PIN, codice di
//! assistenza con immagine QR, «Accetta / Rifiuta» della richiesta del
//! tecnico, sessione con mouse e tastiera del tecnico abilitati solo dal
//! cliente. Senza chiave il programma non fa nulla e non apre nessuna porta:
//! si collega solo in uscita al centralino.
#![forbid(unsafe_code)]

use std::process::ExitCode;

#[cfg(feature = "sim-usb")]
mod app;
#[cfg(feature = "sim-usb")]
mod config;
#[cfg(all(test, feature = "sim-usb"))]
mod prove;
#[cfg(feature = "sim-usb")]
mod qr;
#[cfg(feature = "sim-usb")]
mod rete;
#[cfg(feature = "sim-usb")]
mod session;
#[cfg(feature = "sim-usb")]
mod window;

#[cfg_attr(not(feature = "sim-usb"), allow(dead_code))]
const HELP: &str = "irss-ui-client: programma del cliente

Comandi:
  (nessuno) | finestra [--config FILE]
      finestra completa: inserisci la chiave e il PIN, dai al tecnico il codice (QR o testo),
      accetta o rifiuta la sua richiesta, abilita mouse e tastiera solo quando serve.
      Impostazioni nel file irss-cliente.cfg accanto al programma (o --config FILE).
  qr --usb DIR --pin P [--server IP:PORTA --cert-server FILE]
      genera il codice di assistenza firmato dalla chiave (con --server usa l'ora del centralino)
  attendi --server IP:PORTA --cert-server FILE --usb DIR --pin P --radice FILE --revoche FILE [--schermo-finto] [--senza-perdita] [--cartella-file DIR] [--senza-finestra] [--lingua it|en|de|fr|es] [--chiave-registri FILE]
      resta in attesa di richieste, mostra la finestra «Accetta» e apre la sessione cifrata;
      invia lo schermo e riceve mouse e tastiera (solo se il cliente concede il controllo);
      togliere la chiave chiude tutto subito. --schermo-finto: immagine di prova e input
      solo stampato (automatico fuori da Windows). Schermo: video VP8 in movimento, nitido
      appena è fermo; --senza-perdita: sempre nitido (più banda). File ricevuti e registro dei file in
      --cartella-file (predefinita: IRSS-ricevuti nella cartella dell'utente).
      Durante la sessione si apre una finestra con chat e «Termina»
      (--senza-finestra: tutto nel terminale). --lingua: lingua del cliente (predefinita it):
      i testi di sicurezza arrivano in questa lingua e il tecnico traduce i suoi messaggi.
      --chiave-registri: chiave pubblica dei registri; il registro della sessione viene
      firmato, cifrato e consegnato al centralino (senza: copia leggibile solo su questo PC)";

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

/// Finestra completa: chiave e PIN, codice QR, «Accetta», sessione.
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
            .with_title("IRSS - Assistenza remota")
            .with_inner_size([1000.0, 720.0])
            .with_min_inner_size([720.0, 560.0]),
        ..Default::default()
    };
    let result = eframe::run_native(
        "IRSS-cliente",
        options,
        Box::new(move |cc| {
            cc.egui_ctx.set_fonts(fonts);
            Ok(Box::new(app::ClientApp::new(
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
    use irss_transport::{PeerIdentity, RelayClient, Role, establish};
    use session::{ScreenMode, machine_session};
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
    let cmd = args.first().map(String::as_str);
    if !matches!(cmd, Some("qr" | "attendi")) {
        return Err(HELP.into());
    }
    let usb = std::path::PathBuf::from(req("--usb")?);
    let key = SimUsbKey::open(&usb, &req("--pin")?).map_err(|e| e.to_string())?;
    presence_check(&key).map_err(|e| e.to_string())?;
    let cert_bytes = std::fs::read(key.cert_path())
        .map_err(|_| "La chiave non è registrata: manca il certificato della macchina.")?;
    let cert = Certificate::from_bytes(&cert_bytes).map_err(|e| e.to_string())?;
    let machine = cert.peek().map_err(|e| e.to_string())?.subject;
    if key.is_simulated() {
        eprintln!("ATTENZIONE: chiave simulata, solo per sviluppo.");
    }
    let connect = || -> Result<RelayClient, String> {
        let server: std::net::SocketAddr = req("--server")?
            .parse()
            .map_err(|_| "--server: indirizzo non valido")?;
        RelayClient::new(server, &read("--cert-server")?).map_err(|e| e.to_string())
    };

    if cmd == Some("qr") {
        let (now, from) = if opt("--server").is_some() {
            let client = connect()?;
            let mut api = client.api().await.map_err(|e| e.to_string())?;
            let ApiResponse::Challenge { server_time, .. } =
                call(&mut api, &ApiRequest::Challenge).await?
            else {
                return Err("risposta inattesa del centralino".into());
            };
            (server_time, "ora del centralino")
        } else {
            (server_now(0), "ora di questo PC")
        };
        let qr = SignedQr::create(&machine, now, 600, &key).map_err(|e| e.to_string())?;
        println!("Macchina: {machine} ({from})");
        println!("Codice di assistenza (valido 10 minuti, usabile una sola volta):");
        println!("{}", qr.to_text().map_err(|e| e.to_string())?);
        println!("Contenuto del QR (base45):");
        println!("{}", qr.to_qr_string().map_err(|e| e.to_string())?);
        return Ok(());
    }

    let lang = opt("--lingua").unwrap_or_else(|| "it".into());
    if !irss_chat::LANGUAGES.contains(&lang.as_str()) {
        return Err(format!(
            "lingua non supportata: {lang} (it, en, de, fr, es)"
        ));
    }
    let anchor = TrustAnchor::from_bytes(&read("--radice")?).map_err(|e| e.to_string())?;
    let crl = RevocationList::from_bytes(&read("--revoche")?).map_err(|e| e.to_string())?;
    let client = connect()?;
    let mut api = client.api().await.map_err(|e| e.to_string())?;
    let (token, _, offset) = login(&mut api, &cert, &key, server_now(0)).await?;
    println!("Macchina {machine} collegata al centralino (solo connessione in uscita).");
    let files_dir = opt("--cartella-file")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            let home = std::env::var_os("USERPROFILE")
                .or_else(|| std::env::var_os("HOME"))
                .unwrap_or_else(|| ".".into());
            std::path::PathBuf::from(home).join("IRSS-ricevuti")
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
    println!("In attesa di richieste di assistenza. Togliere la chiave per uscire.");

    let view = loop {
        if presence_check(&key).is_err() {
            return Err("Chiave rimossa: il programma torna inerte.".into());
        }
        match call(&mut api, &ApiRequest::Pending { token }).await? {
            ApiResponse::Pending(Some(v)) => break v,
            ApiResponse::Pending(None) => tokio::time::sleep(Duration::from_secs(1)).await,
            _ => return Err("risposta inattesa del centralino".into()),
        }
    };

    println!();
    println!("+--------------------------------------------------------------+");
    println!("|  RICHIESTA DI ASSISTENZA REMOTA");
    println!(
        "|  Tecnico:  {}  (verificato dal certificato IRSS)",
        view.technician
    );
    println!("|  Ruolo:    {}", view.technician_org);
    println!("|  Chiede:   {}", view.requested.describe());
    println!("|  Senza risposta entro 2 minuti la richiesta viene rifiutata.");
    println!("+--------------------------------------------------------------+");
    let mut choices = String::from("[a] Accetta   [v] Accetta solo visualizzazione   ");
    if view.requested.control && view.requested.files {
        choices.push_str("[c] Accetta senza file   ");
    }
    choices.push_str("[r] Rifiuta");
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
        None => return Err("Nessuna risposta: richiesta rifiutata.".into()),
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
    let ApiResponse::State(ApiState::Accepted {
        session_id,
        technician,
        ..
    }) = state
    else {
        println!("Richiesta rifiutata.");
        return Ok(());
    };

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
    let channel = establish(io, Role::Machine, session_id, &me, server_now(offset))
        .await
        .map_err(|e| e.to_string())?;
    println!("==============================================================");
    println!(
        " Sessione attiva con {} ({})",
        channel.peer.subject, channel.peer.organization
    );
    println!(" Permessi: {}", profile.describe());
    println!(" Il tecnico vede questo schermo.");
    if profile.control {
        println!(" Mouse e tastiera del tecnico: BLOCCATI finché non li abiliti");
        println!(" (pulsante nella finestra, oppure /comando si; /comando no per bloccarli).");
    }
    if profile.files {
        println!(" Il tecnico può inviare e ricevere file.");
    }
    println!("{}", session::COMMANDS);
    println!(" Togliendo la chiave la sessione si chiude subito.");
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
    rec.event(&format!("accettato {technician}: {}", profile.describe()));
    let reason = if args.iter().any(|a| a == "--senza-finestra") {
        let mut front = session::console_front(&technician);
        front.show = rec.wrap(front.show);
        machine_session(
            channel,
            presence,
            profile,
            mode,
            files_dir.clone(),
            lang,
            front,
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
        )
        .await?
    };
    println!("Sessione chiusa: {reason}");
    if let Some(log) = rec.finish(&reason.to_string()) {
        match irss_ui_common::save_log(&log, &*key, &cert, audit.as_ref(), &logs_dir) {
            Ok((p, msg)) => println!("{msg} ({})", p.display()),
            Err(e) => println!("Registro di sessione non salvato: {e}"),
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
                Err(e) => println!("Registro non consegnato ora ({e}): riprovo al prossimo avvio."),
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
) -> Result<irss_transport::CloseReason, String> {
    use session::{Front, UserCmd, machine_session};
    use std::sync::{Arc, Mutex};
    use window::{ClientShared, SessionApp, SessionView};

    let fonts = irss_ui_common::system_fonts()
        .ok_or("nessun carattere di sistema trovato per la finestra")?;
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
    let lang_ui = lang.clone();
    let tl = irss_ui_common::testi::testi(&lang);
    let session = tokio::spawn(async move {
        let reason = machine_session(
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
            },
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
            .with_title("IRSS - Sessione di assistenza")
            .with_inner_size([1000.0, 720.0]),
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
    let reason = session.await.map_err(|e| format!("sessione: {e}"))?;
    result.map_err(|e| format!("finestra: {e}"))?;
    Ok(reason)
}
