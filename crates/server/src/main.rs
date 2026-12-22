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
  avvia --ascolta IP:PORTA --cert-server FILE --radice FILE --revoche FILE --dati DIR [--chiave-server FILE]
      avvia centralino + relay (QUIC). Scrive il certificato da dare a cliente e tecnico.
      Con --chiave-server riusa certificato e chiave se i file ci sono già, altrimenti li crea.
      In DIR: codici-usati.txt e registro.log (a catena di hash). L'elenco di revoca
      viene ricaricato quando il file cambia.
      Cellulare del cliente (facoltativo):
        --web IP:PORTA --web-cert FILE.pem --web-chiave FILE.pem   pagina HTTPS per il telefono
        --media IP:PORTA [--media-pubblico IP:PORTA]               porta UDP per video e audio
        --web-indirizzo https://dominio   indirizzo pubblico della pagina (per il QR)
      Senza --web-cert la pagina va in HTTP solo su un indirizzo locale (prove).
  verifica-registro --dati DIR
      controlla che il registro eventi non sia stato alterato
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
        Some("avvia") => start(args),
        Some("verifica-registro") => verify_log(args),
        #[cfg(feature = "sim-usb")]
        Some("prova-sessione") => demo::run(args),
        #[cfg(not(feature = "sim-usb"))]
        Some("prova-sessione") => {
            Err("questo comando richiede la feature di sviluppo sim-usb".into())
        }
        _ => Err(HELP.into()),
    }
}

struct Central {
    broker: std::sync::Mutex<irss_server::Broker>,
    crl_path: std::path::PathBuf,
    crl_mtime: std::sync::Mutex<Option<std::time::SystemTime>>,
}

impl Central {
    fn broker(&self) -> std::sync::MutexGuard<'_, irss_server::Broker> {
        let mut b = self.broker.lock().unwrap_or_else(|p| p.into_inner());
        // Ricarica l'elenco di revoca se il file è cambiato: una revoca vale subito.
        let mtime = std::fs::metadata(&self.crl_path)
            .and_then(|m| m.modified())
            .ok();
        let mut last = self.crl_mtime.lock().unwrap_or_else(|p| p.into_inner());
        if mtime != *last
            && let Ok(bytes) = std::fs::read(&self.crl_path)
            && let Ok(crl) = RevocationList::from_bytes(&bytes)
        {
            b.update_revocations(crl);
            *last = mtime;
        }
        b
    }
}

impl irss_transport::ServerHandler for Central {
    fn authorize_join(&self, session: [u8; 16], role: u8, token: [u8; 16]) -> Result<(), String> {
        let now = now()?;
        self.broker()
            .authorize_join(&session, role, &token, now)
            .map_err(|e| e.to_string())
    }

    fn authorize_phone(&self, session: [u8; 16], token: [u8; 16]) -> Result<(), String> {
        let now = now()?;
        self.broker()
            .authorize_phone(&session, &token, now)
            .map_err(|e| e.to_string())
    }

    fn api(&self, request: &[u8]) -> Vec<u8> {
        let resp = match (irss_proto::ApiRequest::from_bytes(request), now()) {
            (Ok(req), Ok(now)) => self.broker().handle_api(req, now),
            (Err(e), _) => irss_proto::ApiResponse::Error(e.to_string()),
            (_, Err(e)) => irss_proto::ApiResponse::Error(e),
        };
        resp.to_bytes().unwrap_or_default()
    }
}

fn start(args: &[String]) -> Result<(), String> {
    let need = |n: &str| opt(args, n).ok_or_else(|| format!("manca {n}\n\n{HELP}"));
    let addr: std::net::SocketAddr = need("--ascolta")?
        .parse()
        .map_err(|_| "--ascolta: indirizzo non valido")?;
    let out = need("--cert-server")?;
    let anchor =
        TrustAnchor::from_bytes(&std::fs::read(need("--radice")?).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    let crl_path = std::path::PathBuf::from(need("--revoche")?);
    let crl = RevocationList::from_bytes(&std::fs::read(&crl_path).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let dati = std::path::PathBuf::from(need("--dati")?);
    let broker = irss_server::Broker::with_storage(anchor, crl, &dati, now()?)?;
    println!("Codici già usati ricordati: {}", broker.used_codes());
    let crl_mtime = std::fs::metadata(&crl_path).and_then(|m| m.modified()).ok();
    let central = std::sync::Arc::new(Central {
        broker: std::sync::Mutex::new(broker),
        crl_path,
        crl_mtime: std::sync::Mutex::new(crl_mtime),
    });
    let rt = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
    rt.block_on(async {
        let saved = match opt(args, "--chiave-server") {
            Some(key_path)
                if std::path::Path::new(&out).is_file()
                    && std::path::Path::new(&key_path).is_file() =>
            {
                let cert = std::fs::read(&out).map_err(|e| format!("{out}: {e}"))?;
                let key = std::fs::read(&key_path).map_err(|e| format!("{key_path}: {e}"))?;
                Some((cert, key))
            }
            Some(_) => {
                Some(irss_transport::RelayServer::new_identity().map_err(|e| e.to_string())?)
            }
            None => None,
        };
        let server = irss_transport::RelayServer::bind_with_identity(addr, saved.clone())
            .map_err(|e| e.to_string())?;
        std::fs::write(&out, server.certificate_der()).map_err(|e| format!("{out}: {e}"))?;
        if let (Some(key_path), Some((_, key))) = (opt(args, "--chiave-server"), saved) {
            std::fs::write(&key_path, key).map_err(|e| format!("{key_path}: {e}"))?;
        }
        println!(
            "Centralino e relay in ascolto su {} (UDP). Certificato da distribuire: {out}",
            server.local_addr().map_err(|e| e.to_string())?
        );
        println!("Dati: {}", dati.display());
        let server = match opt(args, "--web") {
            None => server,
            Some(web) => {
                let media: std::net::SocketAddr = opt(args, "--media")
                    .ok_or("con --web serve anche --media")?
                    .parse()
                    .map_err(|_| "--media: indirizzo non valido")?;
                let pubblico = match opt(args, "--media-pubblico") {
                    Some(p) => Some(
                        p.parse()
                            .map_err(|_| "--media-pubblico: indirizzo non valido")?,
                    ),
                    None => None,
                };
                let tls = match (opt(args, "--web-cert"), opt(args, "--web-chiave")) {
                    (Some(c), Some(k)) => Some(irss_server::web::tls_da_file(&c, &k)?),
                    (None, None) => None,
                    _ => return Err("--web-cert e --web-chiave vanno insieme".into()),
                };
                let hub = irss_transport::PhoneHub::bind(media, pubblico)
                    .await
                    .map_err(|e| e.to_string())?;
                let listener = tokio::net::TcpListener::bind(&web)
                    .await
                    .map_err(|e| format!("--web {web}: {e}"))?;
                println!(
                    "Cellulare: pagina su {}://{} , media UDP {}",
                    if tls.is_some() { "https" } else { "http" },
                    listener.local_addr().map_err(|e| e.to_string())?,
                    hub.indirizzo_media()
                );
                let pagina = match opt(args, "--web-indirizzo") {
                    Some(p) => p,
                    None => format!(
                        "{}://{}",
                        if tls.is_some() { "https" } else { "http" },
                        listener.local_addr().map_err(|e| e.to_string())?
                    ),
                };
                if !pagina.starts_with("https://") && tls.is_some() {
                    return Err("--web-indirizzo: serve https://".into());
                }
                hub.imposta_pagina(&pagina);
                println!("Indirizzo della pagina nel QR: {pagina}/t");
                let h = hub.clone();
                let web_task = irss_server::web::serve(listener, tls, h);
                tokio::spawn(async move {
                    if let Err(e) = web_task.await {
                        eprintln!("pagina del cellulare: {e}");
                    }
                });
                server.with_phone(hub)
            }
        };
        server.serve(central).await;
        Ok::<(), String>(())
    })
}

fn verify_log(args: &[String]) -> Result<(), String> {
    let dati = std::path::PathBuf::from(
        opt(args, "--dati").ok_or_else(|| format!("manca --dati\n\n{HELP}"))?,
    );
    let (n, _) = irss_server::audit::verify(&dati.join("registro.log"))?;
    println!("Registro integro: {n} eventi, catena di hash valida.");
    Ok(())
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
