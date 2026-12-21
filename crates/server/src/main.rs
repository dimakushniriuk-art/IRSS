//! IRSS - server centralino.
//!
//! Fase 0: riga di comando, nessuna rete.
#![forbid(unsafe_code)]

use irss_proto::{Certificate, NonceStore, QrPolicy, RevocationList, SignedQr, TrustAnchor};
use std::process::ExitCode;

const HELP: &str = "irss-server: centralino (fase 0)

Comandi:
  verifica-qr --radice FILE --cert FILE --revoche FILE CODICE
      verifica un codice di assistenza (testo IRSS1-... o base45)
  relay --ascolta IP:PORTA --cert-relay FILE
      avvia il relay QUIC; scrive il certificato da dare a cliente e tecnico
  prova-sessione --ca DIR --usb-cliente DIR --pin-cliente P --usb-tecnico DIR --pin-tecnico P [--profilo vista|controllo|completo]
      simula in un solo processo login del tecnico, richiesta e finestra «Accetta» (feature sim-usb)";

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

fn opt(args: &[String], n: &str) -> Option<String> {
    args.iter()
        .position(|a| a == n)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

fn now() -> Result<u64, String> {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .map_err(|e| e.to_string())
}

fn run(args: &[String]) -> Result<(), String> {
    match args.first().map(String::as_str) {
        Some("verifica-qr") => verify_qr(args),
        Some("relay") => relay(args),
        #[cfg(feature = "sim-usb")]
        Some("prova-sessione") => demo::run(args),
        #[cfg(not(feature = "sim-usb"))]
        Some("prova-sessione") => {
            Err("questo comando richiede la feature di sviluppo sim-usb".into())
        }
        _ => Err(HELP.into()),
    }
}

fn relay(args: &[String]) -> Result<(), String> {
    let addr: std::net::SocketAddr = opt(args, "--ascolta")
        .ok_or_else(|| format!("manca --ascolta\n\n{HELP}"))?
        .parse()
        .map_err(|_| "--ascolta: indirizzo non valido")?;
    let out = opt(args, "--cert-relay").ok_or_else(|| format!("manca --cert-relay\n\n{HELP}"))?;
    let rt = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
    rt.block_on(async {
        let server = irss_transport::RelayServer::bind(addr).map_err(|e| e.to_string())?;
        std::fs::write(&out, server.certificate_der()).map_err(|e| format!("{out}: {e}"))?;
        println!(
            "Relay in ascolto su {} (UDP). Certificato da distribuire: {out}",
            server.local_addr().map_err(|e| e.to_string())?
        );
        println!("Il relay unisce i due capi e copia dati cifrati: non può leggerli.");
        server.serve().await;
        Ok::<(), String>(())
    })
}

fn verify_qr(args: &[String]) -> Result<(), String> {
    let read = |n: &str| -> Result<Vec<u8>, String> {
        let p = opt(args, n).ok_or_else(|| format!("manca {n}\n\n{HELP}"))?;
        std::fs::read(&p).map_err(|e| format!("{p}: {e}"))
    };
    let code = args
        .last()
        .filter(|_| args.len().is_multiple_of(2))
        .ok_or(HELP)?;
    let anchor = TrustAnchor::from_bytes(&read("--radice")?).map_err(|e| e.to_string())?;
    let cert = Certificate::from_bytes(&read("--cert")?).map_err(|e| e.to_string())?;
    let crl = RevocationList::from_bytes(&read("--revoche")?).map_err(|e| e.to_string())?;
    let qr = SignedQr::parse(code).map_err(|e| e.to_string())?;
    let now = now()?;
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

#[cfg(feature = "sim-usb")]
mod demo {
    use super::*;
    use irss_core_crypto::Domain;
    use irss_core_crypto::Signer;
    use irss_hwkey_client::sim::SimUsbKey;
    use irss_hwkey_client::{HwKey, presence_check};
    use irss_proto::{DecisionBody, FORMAT_VERSION, Profile, SignedDecision};
    use irss_server::{Broker, DECISION_TIMEOUT, RequestState};
    use std::path::PathBuf;
    use std::sync::mpsc;
    use std::time::Duration;

    fn req(args: &[String], n: &str) -> Result<String, String> {
        opt(args, n).ok_or_else(|| format!("manca {n}\n\n{HELP}"))
    }

    fn read(p: &std::path::Path) -> Result<Vec<u8>, String> {
        std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))
    }

    fn ask(prompt: &str, timeout: Duration) -> Option<String> {
        println!("{prompt}");
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let mut line = String::new();
            if std::io::stdin().read_line(&mut line).is_ok() {
                let _ = tx.send(line.trim().to_lowercase());
            }
        });
        rx.recv_timeout(timeout).ok()
    }

    pub fn run(args: &[String]) -> Result<(), String> {
        let ca = PathBuf::from(req(args, "--ca")?);
        let anchor = TrustAnchor::from_bytes(&read(&ca.join("radice.anchor"))?)
            .map_err(|e| e.to_string())?;
        let crl = RevocationList::from_bytes(&read(&ca.join("revoche.crl"))?)
            .map_err(|e| e.to_string())?;
        let requested = match opt(args, "--profilo").as_deref() {
            None | Some("completo") => Profile::FULL,
            Some("controllo") => Profile {
                view: true,
                control: true,
                files: false,
            },
            Some("vista") => Profile::VIEW_ONLY,
            Some(p) => return Err(format!("profilo sconosciuto: {p}")),
        };
        let mut broker = Broker::new(anchor, crl);

        println!("== Centralino: registrazione della macchina");
        let cliente = SimUsbKey::open(
            &PathBuf::from(req(args, "--usb-cliente")?),
            &req(args, "--pin-cliente")?,
        )
        .map_err(|e| format!("chiave cliente: {e}"))?;
        presence_check(&cliente).map_err(|e| e.to_string())?;
        let machine_cert =
            Certificate::from_bytes(&read(&cliente.cert_path())?).map_err(|e| e.to_string())?;
        let machine = broker
            .register_machine(machine_cert, now()?)
            .map_err(|e| e.to_string())?;
        println!("   macchina {machine} registrata");

        println!("== Tecnico: login con la sua chiave");
        let tecnico = SimUsbKey::open(
            &PathBuf::from(req(args, "--usb-tecnico")?),
            &req(args, "--pin-tecnico")?,
        )
        .map_err(|e| format!("chiave tecnico: {e}"))?;
        let tech_cert = Certificate::from_bytes(&read(&tecnico.tech_cert_path())?)
            .map_err(|e| e.to_string())?;
        let challenge = broker.login_challenge(now()?).map_err(|e| e.to_string())?;
        let sig = tecnico
            .sign(Domain::TechLogin, &challenge)
            .map_err(|e| e.to_string())?;
        let token = broker
            .login(&tech_cert, challenge, &sig, now()?)
            .map_err(|e| e.to_string())?;
        println!("   login riuscito");

        println!("== Cliente: genera il codice di assistenza");
        let qr = SignedQr::create(&machine, now()?, 600, &cliente).map_err(|e| e.to_string())?;
        let text = qr.to_text().map_err(|e| e.to_string())?;
        println!("   {text}");

        println!(
            "== Tecnico: presenta il codice e chiede: {}",
            requested.describe()
        );
        let code = SignedQr::parse(&text).map_err(|e| e.to_string())?;
        let id = broker
            .request_session(&token, &code, requested, now()?)
            .map_err(|e| e.to_string())?;

        let view = broker
            .pending_for(&machine, now()?)
            .ok_or("nessuna richiesta in attesa")?;
        println!();
        println!("+--------------------------------------------------------------+");
        println!("|  RICHIESTA DI ASSISTENZA REMOTA");
        println!("|  Tecnico:  {}", view.technician);
        println!("|  Ruolo:    {}", view.technician_org);
        println!("|  Chiede:   {}", view.requested.describe());
        println!(
            "|  Senza risposta entro {} minuti la richiesta viene rifiutata.",
            DECISION_TIMEOUT / 60
        );
        println!("+--------------------------------------------------------------+");
        let mut choices = String::from("[a] Accetta   [v] Accetta solo visualizzazione   ");
        if view.requested.control && view.requested.files {
            choices.push_str("[c] Accetta senza file   ");
        }
        choices.push_str("[r] Rifiuta");
        let answer = ask(&choices, Duration::from_secs(DECISION_TIMEOUT));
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
            None => {
                println!("Nessuna risposta: richiesta rifiutata.");
                (false, Profile::VIEW_ONLY)
            }
            _ => (false, Profile::VIEW_ONLY),
        };
        if answer.is_some() {
            // Se la chiave è stata tolta nel frattempo, la firma non riesce e nulla parte.
            presence_check(&cliente).map_err(|e| e.to_string())?;
            let decision = SignedDecision::sign(
                &DecisionBody {
                    v: FORMAT_VERSION,
                    request_id: id,
                    machine: machine.clone(),
                    accept,
                    profile,
                    language: "it".into(),
                    at: now()?,
                },
                &cliente,
            )
            .map_err(|e| e.to_string())?;
            broker
                .decide(&decision, now()?)
                .map_err(|e| e.to_string())?;
        }

        let state = broker
            .request_state(
                &token,
                &id,
                now()?
                    + if answer.is_none() {
                        DECISION_TIMEOUT + 1
                    } else {
                        0
                    },
            )
            .map_err(|e| e.to_string())?;
        println!();
        match state {
            RequestState::Accepted { profile, .. } => {
                println!("== Tecnico: sessione AUTORIZZATA ({})", profile.describe());
                println!(
                    "   ID sessione per il canale cifrato: {}",
                    irss_core_crypto::hex(&id)
                );
            }
            RequestState::Rejected => println!("== Tecnico: il cliente ha RIFIUTATO"),
            RequestState::TimedOut => println!("== Tecnico: nessuna risposta, richiesta SCADUTA"),
            RequestState::Pending => println!("== Tecnico: ancora in attesa"),
        }
        if cliente.is_simulated() || tecnico.is_simulated() {
            println!("ATTENZIONE: chiavi simulate, solo per sviluppo.");
        }
        println!();
        println!("== Registro del centralino");
        for e in broker.log() {
            println!("   {}  {}", e.at, e.what);
        }
        Ok(())
    }
}
