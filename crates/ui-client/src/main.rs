//! IRSS - programma sulla macchina del cliente.
//!
//! Fase 0: solo riga di comando. Senza chiave il programma non fa nulla e non
//! apre nessuna porta: si collega solo in uscita al relay.
#![forbid(unsafe_code)]

use std::process::ExitCode;

#[cfg_attr(not(feature = "sim-usb"), allow(dead_code))]
const HELP: &str = "irss-ui-client: programma del cliente (fase 0)

Comandi:
  qr --usb DIR --pin P
      genera il codice di assistenza (QR) firmato dalla chiave
  sessione --relay IP:PORTA --cert-relay FILE --usb DIR --pin P --radice FILE --revoche FILE --sessione ID --tecnico NOME
      apre la sessione cifrata con il tecnico accettato; togliere la chiave la chiude subito";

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
    Err(
        "Inserire la chiave di assistenza. (Il supporto YubiKey non è ancora pronto; \
         in sviluppo compila con --features sim-usb.)"
            .into(),
    )
}

#[cfg(feature = "sim-usb")]
async fn run(args: &[String]) -> Result<(), String> {
    use irss_hwkey_client::sim::SimUsbKey;
    use irss_hwkey_client::{HwKey, presence_check};
    use irss_proto::{Certificate, RevocationList, SignedQr, TrustAnchor};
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
    let now = || -> Result<u64, String> {
        Ok(std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_secs())
    };
    let cmd = args.first().map(String::as_str);
    if !matches!(cmd, Some("qr" | "sessione")) {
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

    if cmd == Some("qr") {
        let qr = SignedQr::create(&machine, now()?, 600, &key).map_err(|e| e.to_string())?;
        println!("Macchina: {machine}");
        println!("Codice di assistenza (valido 10 minuti, usabile una sola volta):");
        println!("{}", qr.to_text().map_err(|e| e.to_string())?);
        println!("Contenuto del QR (base45):");
        println!("{}", qr.to_qr_string().map_err(|e| e.to_string())?);
        return Ok(());
    }

    let anchor = TrustAnchor::from_bytes(&read("--radice")?).map_err(|e| e.to_string())?;
    let crl = RevocationList::from_bytes(&read("--revoche")?).map_err(|e| e.to_string())?;
    let sid =
        parse_session_id(&req("--sessione")?).ok_or("--sessione: servono 32 cifre esadecimali")?;
    let tech = req("--tecnico")?;
    let relay: std::net::SocketAddr = req("--relay")?
        .parse()
        .map_err(|_| "--relay: indirizzo non valido")?;
    let client = RelayClient::new(relay, &read("--cert-relay")?).map_err(|e| e.to_string())?;
    println!("Collegamento in uscita al relay {relay}...");
    let io = client
        .open(sid, Role::Machine.code())
        .await
        .map_err(|e| e.to_string())?;
    let me = PeerIdentity {
        anchor: &anchor,
        crl: &crl,
        my_cert: &cert,
        signer: &key,
        expect_subject: &tech,
    };
    let channel = establish(io, Role::Machine, sid, &me, now()?)
        .await
        .map_err(|e| e.to_string())?;
    println!("==============================================================");
    println!(
        " Sessione attiva con {} ({})",
        channel.peer.subject, channel.peer.organization
    );
    println!(" Scrivi un messaggio e premi Invio. /fine = Termina.");
    println!(" Togliendo la chiave la sessione si chiude subito.");
    println!("==============================================================");
    let presence: Box<dyn FnMut() -> bool + Send> = Box::new(move || presence_check(&key).is_ok());
    let reason = console_session(channel, Some(presence), &tech).await;
    println!("Sessione chiusa: {reason}");
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    Ok(())
}
