//! irss-updater: installa un aggiornamento firmato.
#![forbid(unsafe_code)]

use irss_core_crypto::PublicKey;
use irss_updater::{Install, Policy};
use std::path::Path;
use std::process::ExitCode;

const HELP: &str = "irss-updater: aggiornamenti firmati

Comandi:
  installa --chiave-pubblica FILE --componente tecnico|cliente|centralino [--canale dev|prod]
           --manifesto FILE --cartella FILE_DIR --installazione DIR
      verifica firma, scadenza, versione (niente downgrade) e SHA-256 di ogni file,
      copia in DIR/versioni/<versione>/ e rende attiva la nuova versione
  stato --installazione DIR
      mostra la versione attiva e la più alta mai installata";

fn opt(args: &[String], k: &str) -> Option<String> {
    args.iter()
        .position(|a| a == k)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

fn req(args: &[String], k: &str) -> Result<String, String> {
    opt(args, k).ok_or_else(|| format!("manca {k}\n\n{HELP}"))
}

fn run(args: &[String]) -> Result<(), String> {
    match args.first().map(String::as_str) {
        Some("installa") => {
            let key = PublicKey::from_sec1(
                &std::fs::read(req(args, "--chiave-pubblica")?).map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
            let policy = Policy {
                key,
                component: req(args, "--componente")?,
                channel: opt(args, "--canale").unwrap_or_else(|| "dev".into()),
            };
            let manifest = std::fs::read(req(args, "--manifesto")?).map_err(|e| e.to_string())?;
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_err(|e| e.to_string())?
                .as_secs();
            let inst = Install::new(Path::new(&req(args, "--installazione")?));
            let m = inst
                .apply(
                    &manifest,
                    Path::new(&req(args, "--cartella")?),
                    &policy,
                    now,
                )
                .map_err(|e| e.to_string())?;
            println!(
                "Installata la versione {} di IRSS {} ({} file verificati).",
                m.version,
                m.component,
                m.files.len()
            );
            if !m.notes.is_empty() {
                println!("Note: {}", m.notes);
            }
            Ok(())
        }
        Some("stato") => {
            let inst = Install::new(Path::new(&req(args, "--installazione")?));
            let show =
                |v: Option<irss_updater::Version>| v.map_or("nessuna".into(), |v| v.to_string());
            println!("Versione attiva: {}", show(inst.active()));
            println!(
                "Versione più alta installata: {}",
                show(inst.highest_seen())
            );
            Ok(())
        }
        _ => Err(HELP.into()),
    }
}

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
