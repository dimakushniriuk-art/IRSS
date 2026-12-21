//! IRSS - programma sulla macchina del cliente.
//!
//! Fase 0: solo riga di comando. Genera il QR firmato dalla chiave del cliente.
//! Senza chiave il programma non fa nulla.
#![forbid(unsafe_code)]

use std::process::ExitCode;

#[cfg_attr(not(feature = "sim-usb"), allow(dead_code))]
const HELP: &str = "irss-ui-client: programma del cliente (fase 0)

Comandi:
  qr --usb DIR --pin P    genera il codice di assistenza (QR) firmato dalla chiave";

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
        "Inserire la chiave di assistenza. (Il supporto YubiKey non è ancora pronto; \
         in sviluppo compila con --features sim-usb.)"
            .into(),
    )
}

#[cfg(feature = "sim-usb")]
fn run(args: &[String]) -> Result<(), String> {
    use irss_hwkey_client::sim::SimUsbKey;
    use irss_hwkey_client::{HwKey, presence_check};
    use irss_proto::{Certificate, SignedQr};

    let opt = |n: &str| {
        args.iter()
            .position(|a| a == n)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    if args.first().map(String::as_str) != Some("qr") {
        return Err(HELP.into());
    }
    let usb = std::path::PathBuf::from(opt("--usb").ok_or(HELP)?);
    let pin = opt("--pin").ok_or(HELP)?;
    let key = SimUsbKey::open(&usb, &pin).map_err(|e| e.to_string())?;
    presence_check(&key).map_err(|e| e.to_string())?;
    let cert_bytes = std::fs::read(key.cert_path())
        .map_err(|_| "La chiave non è registrata: manca il certificato della macchina.")?;
    let cert = Certificate::from_bytes(&cert_bytes).map_err(|e| e.to_string())?;
    // Il contenuto è usato solo per leggere l'ID macchina: la verifica la fa il server.
    let machine = cert.peek().map_err(|e| e.to_string())?.subject;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_secs();
    let qr = SignedQr::create(&machine, now, 600, &key).map_err(|e| e.to_string())?;
    if key.is_simulated() {
        eprintln!("ATTENZIONE: chiave simulata, solo per sviluppo.");
    }
    println!("Macchina: {machine}");
    println!("Codice di assistenza (valido 10 minuti, usabile una sola volta):");
    println!("{}", qr.to_text().map_err(|e| e.to_string())?);
    println!("Contenuto del QR (base45):");
    println!("{}", qr.to_qr_string().map_err(|e| e.to_string())?);
    Ok(())
}
