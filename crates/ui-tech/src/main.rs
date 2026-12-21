//! IRSS - programma sul PC del tecnico.
//!
//! Fase 0: riga di comando, chiave del tecnico simulata al posto di FIDO2.
#![forbid(unsafe_code)]

use std::process::ExitCode;

#[cfg_attr(not(feature = "sim-usb"), allow(dead_code))]
const HELP: &str = "irss-ui-tech: programma del tecnico (fase 0)

Comandi:
  sessione --relay IP:PORTA --cert-relay FILE --usb DIR --pin P --radice FILE --revoche FILE --sessione ID --macchina ID
      apre la sessione cifrata con la macchina che ha accettato";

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
    use irss_proto::{Certificate, RevocationList, TrustAnchor};
    use irss_transport::console::{console_session, parse_session_id};
    use irss_transport::{PeerIdentity, RelayClient, Role, establish};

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
    if args.first().map(String::as_str) != Some("sessione") {
        return Err(HELP.into());
    }
    let key = SimUsbKey::open(&std::path::PathBuf::from(req("--usb")?), &req("--pin")?)
        .map_err(|e| e.to_string())?;
    let cert = Certificate::from_bytes(
        &std::fs::read(key.tech_cert_path())
            .map_err(|_| "manca il certificato del tecnico sulla chiave")?,
    )
    .map_err(|e| e.to_string())?;
    let anchor = TrustAnchor::from_bytes(&read("--radice")?).map_err(|e| e.to_string())?;
    let crl = RevocationList::from_bytes(&read("--revoche")?).map_err(|e| e.to_string())?;
    let sid =
        parse_session_id(&req("--sessione")?).ok_or("--sessione: servono 32 cifre esadecimali")?;
    let machine = req("--macchina")?;
    let relay: std::net::SocketAddr = req("--relay")?
        .parse()
        .map_err(|_| "--relay: indirizzo non valido")?;
    let client = RelayClient::new(relay, &read("--cert-relay")?).map_err(|e| e.to_string())?;
    eprintln!("ATTENZIONE: chiave del tecnico simulata, solo per sviluppo.");
    println!("Collegamento al relay {relay}...");
    let io = client
        .open(sid, Role::Technician.code())
        .await
        .map_err(|e| e.to_string())?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_secs();
    let me = PeerIdentity {
        anchor: &anchor,
        crl: &crl,
        my_cert: &cert,
        signer: &key,
        expect_subject: &machine,
    };
    let channel = establish(io, Role::Technician, sid, &me, now)
        .await
        .map_err(|e| e.to_string())?;
    println!(
        "Canale cifrato verificato con la macchina {} ({}).",
        channel.peer.subject, channel.peer.organization
    );
    println!("Scrivi un messaggio e premi Invio. /fine = Termina.");
    let reason = console_session(channel, None, &machine).await;
    println!("Sessione chiusa: {reason}");
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    Ok(())
}
