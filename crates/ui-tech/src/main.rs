//! IRSS - programma sul PC del tecnico.
//!
//! Fase 0: riga di comando, chiave del tecnico simulata al posto di FIDO2.
#![forbid(unsafe_code)]

use std::process::ExitCode;

#[cfg_attr(not(feature = "sim-usb"), allow(dead_code))]
const HELP: &str = "irss-ui-tech: programma del tecnico (fase 0)

Comandi:
  assisti --server IP:PORTA --cert-server FILE --usb DIR --pin P --radice FILE --revoche FILE --codice CODICE [--profilo vista|controllo|completo]
      login al centralino, presenta il codice del cliente, attende «Accetta» e apre il canale cifrato";

#[tokio::main]
async fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(not(feature = "sim-usb"))]
async fn run(_args: &[String]) -> Result<(), String> {
    Err("Chiave FIDO2 del tecnico non ancora supportata; in sviluppo compila con --features sim-usb.".into())
}

#[cfg(feature = "sim-usb")]
async fn run(args: &[String]) -> Result<(), String> {
    use irss_hwkey_client::sim::SimUsbKey;
    use irss_proto::{
        ApiRequest, ApiResponse, ApiState, Certificate, Profile, RevocationList, TrustAnchor,
    };
    use irss_transport::client_api::{call, login, server_now};
    use irss_transport::console::console_session;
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
    println!("Scrivi un messaggio e premi Invio. /fine = Termina.");
    let reason = console_session(channel, None, &machine).await;
    println!("Sessione chiusa: {reason}");
    client.shutdown().await;
    Ok(())
}
