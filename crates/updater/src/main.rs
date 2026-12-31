//! ters-industry-updater: installa un aggiornamento firmato.
#![forbid(unsafe_code)]

use std::path::Path;
use std::process::ExitCode;
use ters_industry_core_crypto::PublicKey;
use ters_industry_proto::{ApiRequest, ApiResponse};
use ters_industry_transport::RelayClient;
use ters_industry_transport::client_api::call;
use ters_industry_updater::{Install, Manifest, Policy};

const HELP: &str = "ters-industry-updater: aggiornamenti firmati

Comandi:
  installa --chiave-pubblica FILE --componente tecnico|cliente|centralino [--canale dev|prod]
           --manifesto FILE --cartella FILE_DIR --installazione DIR
      verifica firma, scadenza, versione (niente downgrade) e SHA-256 di ogni file,
      copia in DIR/versioni/<versione>/ e rende attiva la nuova versione
  stato --installazione DIR
      mostra la versione attiva e la più alta mai installata
  scarica --server HOST:PORTA --cert-server FILE --chiave-pubblica FILE
          --componente tecnico|cliente|centralino [--canale dev|prod] --cartella DIR
      scarica manifesto e file dal centralino, verifica la firma e li salva in DIR";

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
                "Installata la versione {} di TERS Industry {} ({} file verificati).",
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
            let show = |v: Option<ters_industry_updater::Version>| {
                v.map_or("nessuna".into(), |v| v.to_string())
            };
            println!("Versione attiva: {}", show(inst.active()));
            println!(
                "Versione più alta installata: {}",
                show(inst.highest_seen())
            );
            Ok(())
        }
        Some("scarica") => scarica(args),
        _ => Err(HELP.into()),
    }
}

fn scarica(args: &[String]) -> Result<(), String> {
    let key = PublicKey::from_sec1(
        &std::fs::read(req(args, "--chiave-pubblica")?).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let policy = Policy {
        key,
        component: req(args, "--componente")?,
        channel: opt(args, "--canale").unwrap_or_else(|| "dev".into()),
    };
    let server = req(args, "--server")?;
    let cert = std::fs::read(req(args, "--cert-server")?).map_err(|e| e.to_string())?;
    let dest = req(args, "--cartella")?;
    let rt = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
    rt.block_on(async move {
        let client = RelayClient::connect_to(&server, &cert, None).map_err(|e| e.to_string())?;
        let mut api = client.api().await.map_err(|e| e.to_string())?;
        let manifest = match call(
            &mut api,
            &ApiRequest::FetchUpdate {
                component: policy.component.clone(),
            },
        )
        .await?
        {
            ApiResponse::UpdateManifest(Some(b)) => b,
            ApiResponse::UpdateManifest(None) => {
                return Err("nessun aggiornamento sul centralino".into());
            }
            other => return Err(format!("risposta inattesa: {other:?}")),
        };
        let opened = Manifest::open(&manifest, &policy.key).map_err(|e| e.to_string())?;
        let mut files = Vec::new();
        for f in &opened.files {
            let data =
                ters_industry_updater::fetch::download(&mut api, &policy.component, f).await?;
            files.push((f.name.clone(), data));
        }
        ters_industry_updater::fetch::save_verified(&manifest, &files, Path::new(&dest), &policy)
            .map_err(|e| e.to_string())?;
        println!(
            "Scaricato TERS Industry {} {} ({} file verificati) in {dest}.",
            opened.component,
            opened.version,
            opened.files.len()
        );
        Ok(())
    })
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
