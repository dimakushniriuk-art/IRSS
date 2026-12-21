//! IRSS - server centralino.
//!
//! Fase 0: solo la verifica di un codice di assistenza da riga di comando.
#![forbid(unsafe_code)]

use irss_proto::{Certificate, NonceStore, QrPolicy, RevocationList, SignedQr, TrustAnchor};
use std::process::ExitCode;

const HELP: &str = "irss-server: centralino (fase 0)

Comandi:
  verifica-qr --radice FILE --cert FILE --revoche FILE CODICE
      verifica un codice di assistenza (testo IRSS1-... o base45)";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("RIFIUTATO: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &[String]) -> Result<(), String> {
    let opt = |n: &str| {
        args.iter()
            .position(|a| a == n)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let read = |n: &str| -> Result<Vec<u8>, String> {
        let p = opt(n).ok_or_else(|| format!("manca {n}\n\n{HELP}"))?;
        std::fs::read(&p).map_err(|e| format!("{p}: {e}"))
    };
    if args.first().map(String::as_str) != Some("verifica-qr") {
        return Err(HELP.into());
    }
    let code = args
        .last()
        .filter(|_| args.len().is_multiple_of(2))
        .ok_or(HELP)?;
    let anchor = TrustAnchor::from_bytes(&read("--radice")?).map_err(|e| e.to_string())?;
    let cert = Certificate::from_bytes(&read("--cert")?).map_err(|e| e.to_string())?;
    let crl = RevocationList::from_bytes(&read("--revoche")?).map_err(|e| e.to_string())?;
    let qr = SignedQr::parse(code).map_err(|e| e.to_string())?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_secs();
    let mut nonces = NonceStore::new();
    let ok = qr
        .verify(&cert, &anchor, &crl, now, QrPolicy::default(), &mut nonces)
        .map_err(|e| e.to_string())?;
    println!(
        "VALIDO: macchina {} del cliente {} (chiave {}), scade tra {} s",
        ok.machine.subject,
        ok.machine.organization,
        ok.machine.key_serial,
        ok.payload.expires_at().saturating_sub(now)
    );
    Ok(())
}
