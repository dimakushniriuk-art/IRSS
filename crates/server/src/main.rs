//! TERS Industry - server centralino.
//!
//! Senza argomenti apre la finestra: accende il centralino e mostra se è
//! acceso. `avvia` resta per la riga di comando.
#![forbid(unsafe_code)]

mod config;
mod window;

use std::process::ExitCode;
use ters_industry_core_crypto::Signer;
use ters_industry_proto::{
    Certificate, NonceStore, QrPolicy, RevocationList, SignedQr, TrustAnchor,
};

const HELP: &str = "ters-industry-server: centralino (fase 0)

Comandi:
  (nessuno) | finestra [--config FILE]
      apre la finestra del centralino e lo accende. Senza --config legge
      ters-industry-server.cfg accanto al programma; se manca, usa ca/, dati/ e
      server.der nella cartella del programma e ascolta su 127.0.0.1:4433.
      Se manca la CA e c'e' ters-industry-ca-tool, crea la CA di sviluppo.
      La finestra accende anche la pagina HTTPS del telefono (porta 8443)
      e il relay media (UDP 3478), con un certificato di prova.
  verifica-qr --radice FILE --cert FILE --revoche FILE CODICE
      verifica un codice di assistenza (testo IRSS1-... o base45)
  avvia --ascolta IP:PORTA --cert-server FILE --radice FILE --revoche FILE --dati DIR
      avvia centralino + relay (QUIC e TCP sulla stessa porta). Il certificato e la
      chiave restano gli stessi ai riavvii (chiave: FILE.key, oppure --chiave-server).
      --nome DOMINIO aggiunge il nome al certificato (solo alla prima creazione).
      In DIR: centralino.sqlite (archivio), registro.log (a catena di hash) e
      backup/. I file della fase 0 (codici-usati.txt, registri-sessione) si migrano
      al primo avvio. L'elenco di revoca viene ricaricato quando il file cambia.
      Cellulare del cliente (facoltativo):
        --web IP:PORTA --web-cert FILE.pem --web-chiave FILE.pem   pagina HTTPS per il telefono
        --media IP:PORTA [--media-pubblico IP:PORTA]               porta UDP per video e audio
        --web-indirizzo https://dominio   indirizzo pubblico della pagina (per il QR)
      Senza --web-cert la pagina va in HTTP solo su un indirizzo locale (prove).
      Console (facoltativa, solo HTTPS):
        --console IP:PORTA --console-cert FILE.pem --console-chiave FILE.pem
      Firma periodica del registro: --chiave-firme FILE (se manca, DIR/firme-registro.key).
  backup --dati DIR
      copia di sicurezza dell'archivio in DIR/backup
  ripristina --dati DIR [--da FILE]
      ripristina l'archivio dall'ultima copia o da FILE (centralino spento)
  blocca --dati DIR --radice FILE --revoche FILE --soggetto NOME [--motivo TESTO]
      blocca una macchina o un tecnico (centralino spento; se è acceso, dalla console)
  sblocca --dati DIR --radice FILE --revoche FILE --soggetto NOME
      toglie il blocco (centralino spento; se è acceso, dalla console)
  verifica-registro --dati DIR
      controlla catena di hash e firme periodiche
  esporta-registro --dati DIR --uscita FILE
      copia registro e firme per un controllo; il registro non si modifica
  firma-console --usb DIR --pin P --sfida HEX
      firma la sfida della console con la chiave dell'amministratore (feature sim-usb)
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
        None | Some("finestra") => window_cmd(args),
        Some("--help" | "-h") => {
            println!("{HELP}");
            Ok(())
        }
        Some("verifica-qr") => verify_qr(args),
        Some("avvia") => start(args),
        Some("verifica-registro") => verify_log(args),
        Some("esporta-registro") => export_log(args),
        #[cfg(feature = "sim-usb")]
        Some("firma-console") => sign_console(args),
        #[cfg(not(feature = "sim-usb"))]
        Some("firma-console") => {
            Err("questo comando richiede la feature di sviluppo sim-usb".into())
        }
        Some("backup") => backup_cmd(args),
        Some("ripristina") => restore_cmd(args),
        Some("blocca") => block_cmd(args, true),
        Some("sblocca") => block_cmd(args, false),
        #[cfg(feature = "sim-usb")]
        Some("prova-sessione") => demo::run(args),
        #[cfg(not(feature = "sim-usb"))]
        Some("prova-sessione") => {
            Err("questo comando richiede la feature di sviluppo sim-usb".into())
        }
        _ => Err(HELP.into()),
    }
}

fn window_cmd(args: &[String]) -> Result<(), String> {
    let path = opt(args, "--config")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(config::Config::default_path);
    window::run(path)
}

/// Avvio dalla finestra: stessi file di `avvia`, con la pagina del telefono.
pub(crate) fn start_with_config(cfg: &config::Config, live: &window::Live) -> Result<(), String> {
    let addr: std::net::SocketAddr = cfg
        .ascolta
        .parse()
        .map_err(|_| "ascolta: indirizzo non valido")?;
    let anchor = TrustAnchor::from_bytes(&std::fs::read(&cfg.radice).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let crl = RevocationList::from_bytes(&std::fs::read(&cfg.revoche).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let mut broker = ters_industry_server::Broker::with_storage(anchor, crl, &cfg.dati, now()?)?;
    broker.set_abandon_secs(cfg.abbandono_secs)?;
    let crl_mtime = std::fs::metadata(&cfg.revoche)
        .and_then(|m| m.modified())
        .ok();
    let broker = std::sync::Arc::new(std::sync::Mutex::new(broker));
    let central = std::sync::Arc::new(Central {
        broker: broker.clone(),
        crl_path: cfg.revoche.clone(),
        crl_mtime: std::sync::Mutex::new(crl_mtime),
    });
    let rt = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
    rt.block_on(async {
        let mut key_path = cfg.cert_server.clone();
        key_path.set_extension("key");
        if key_path == cfg.cert_server {
            key_path = std::path::PathBuf::from(format!("{}.key", cfg.cert_server.display()));
        }
        let names = vec![ters_industry_transport::relay::RELAY_NAME.to_string()];
        let identity = ters_industry_transport::RelayIdentity::load_or_create(
            &cfg.cert_server,
            &key_path,
            &names,
        )
        .map_err(|e| e.to_string())?;
        let server = ters_industry_transport::RelayServer::bind_identity(addr, &identity)
            .map_err(|e| e.to_string())?;
        let listen = server.local_addr().map_err(|e| e.to_string())?.to_string();
        live.listening(listen, cfg.dati.display().to_string(), broker);
        let server = accendi_telefono(&cfg.dati, addr, server).await?;
        let (seal_key_path, _) = ters_industry_server::audit::ensure_dev_seal_key(&cfg.dati)?;
        if let Ok(t) = now() {
            let key = ters_industry_server::audit::load_seal_key(&seal_key_path)?;
            central.broker().seal_audit(&key, t)?;
        }
        let backup_central = central.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(std::time::Duration::from_secs(3600));
            tick.tick().await;
            loop {
                tick.tick().await;
                if let Ok(t) = now()
                    && let Err(e) = backup_central.broker().backup(t)
                {
                    eprintln!("backup archivio: {e}");
                }
            }
        });
        let seal_central = central.clone();
        let seal_path = seal_key_path.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(std::time::Duration::from_secs(
                ters_industry_server::audit::SEAL_EVERY,
            ));
            tick.tick().await;
            loop {
                tick.tick().await;
                if let Ok(t) = now()
                    && let Ok(key) = ters_industry_server::audit::load_seal_key(&seal_path)
                    && let Err(e) = seal_central.broker().seal_audit(&key, t)
                {
                    eprintln!("firma registro: {e}");
                }
            }
        });
        server.serve(central).await;
        Ok::<(), String>(())
    })
}

/// Pagina HTTPS e media del telefono, accesi insieme alla finestra del server.
async fn accendi_telefono(
    dati: &std::path::Path,
    ascolta: std::net::SocketAddr,
    server: ters_industry_transport::RelayServer,
) -> Result<ters_industry_transport::RelayServer, String> {
    let lan = indirizzo_lan();
    let host = if ascolta.ip().is_loopback() {
        "127.0.0.1".to_string()
    } else {
        lan.clone().unwrap_or_else(|| "127.0.0.1".into())
    };
    let mut nomi = vec!["localhost".into(), "127.0.0.1".into()];
    if let Some(ip) = &lan
        && !nomi.contains(ip)
    {
        nomi.push(ip.clone());
    }
    if !nomi.contains(&host) {
        nomi.push(host.clone());
    }
    let (cert, key) = ters_industry_server::web::certificato_prova(dati, &nomi)?;
    let bind_ip = if ascolta.ip().is_unspecified() {
        "0.0.0.0"
    } else if ascolta.ip().is_loopback() {
        "127.0.0.1"
    } else {
        "0.0.0.0"
    };
    let web: std::net::SocketAddr = format!("{bind_ip}:8443")
        .parse()
        .map_err(|_| "web: indirizzo non valido")?;
    let media: std::net::SocketAddr = format!("{bind_ip}:3478")
        .parse()
        .map_err(|_| "media: indirizzo non valido")?;
    let tls =
        ters_industry_server::web::tls_da_file(&cert.to_string_lossy(), &key.to_string_lossy())?;
    let hub = ters_industry_transport::PhoneHub::bind(media, None)
        .await
        .map_err(|e| e.to_string())?;
    let listener = tokio::net::TcpListener::bind(&web)
        .await
        .map_err(|e| format!("pagina telefono {web}: {e}"))?;
    let pagina = format!("https://{host}:8443");
    hub.imposta_pagina(&pagina);
    println!(
        "Cellulare: pagina su {pagina}/t , media UDP {}",
        hub.indirizzo_media()
    );
    let h = hub.clone();
    tokio::spawn(async move {
        if let Err(e) = ters_industry_server::web::serve(listener, Some(tls), h).await {
            eprintln!("pagina del cellulare: {e}");
        }
    });
    Ok(server.with_phone(hub))
}

/// IPv4 della scheda usata per uscire in rete, se c'è.
fn indirizzo_lan() -> Option<String> {
    let sock = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("1.1.1.1:80").ok()?;
    match sock.local_addr().ok()?.ip() {
        std::net::IpAddr::V4(ip) if !ip.is_loopback() && !ip.is_unspecified() => {
            Some(ip.to_string())
        }
        _ => None,
    }
}

struct Central {
    broker: std::sync::Arc<std::sync::Mutex<ters_industry_server::Broker>>,
    crl_path: std::path::PathBuf,
    crl_mtime: std::sync::Mutex<Option<std::time::SystemTime>>,
}

impl Central {
    fn broker_arc(&self) -> std::sync::Arc<std::sync::Mutex<ters_industry_server::Broker>> {
        self.broker.clone()
    }

    fn broker(&self) -> std::sync::MutexGuard<'_, ters_industry_server::Broker> {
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
            b.update_revocations(crl, now().unwrap_or(0));
            *last = mtime;
        }
        b
    }
}

impl ters_industry_transport::ServerHandler for Central {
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
        let resp = match (ters_industry_proto::ApiRequest::from_bytes(request), now()) {
            (Ok(req), Ok(now)) => self.broker().handle_api(req, now),
            (Err(e), _) => ters_industry_proto::ApiResponse::Error(e.to_string()),
            (_, Err(e)) => ters_industry_proto::ApiResponse::Error(e),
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
    let broker = ters_industry_server::Broker::with_storage(anchor, crl, &dati, now()?)?;
    println!("Codici già usati ricordati: {}", broker.used_codes());
    let crl_mtime = std::fs::metadata(&crl_path).and_then(|m| m.modified()).ok();
    let central = std::sync::Arc::new(Central {
        broker: std::sync::Arc::new(std::sync::Mutex::new(broker)),
        crl_path,
        crl_mtime: std::sync::Mutex::new(crl_mtime),
    });
    let rt = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
    rt.block_on(async {
        let cert_path = std::path::PathBuf::from(&out);
        let key_path = match opt(args, "--chiave-server") {
            Some(p) => std::path::PathBuf::from(p),
            None => {
                let mut p = cert_path.clone();
                p.set_extension("key");
                if p == cert_path {
                    std::path::PathBuf::from(format!("{out}.key"))
                } else {
                    p
                }
            }
        };
        let mut names = vec![ters_industry_transport::relay::RELAY_NAME.to_string()];
        if let Some(n) = opt(args, "--nome") {
            names.push(n);
        }
        let identity =
            ters_industry_transport::RelayIdentity::load_or_create(&cert_path, &key_path, &names)
                .map_err(|e| e.to_string())?;
        let server = ters_industry_transport::RelayServer::bind_identity(addr, &identity)
            .map_err(|e| e.to_string())?;
        println!(
            "Centralino e relay in ascolto su {} (UDP e TCP). Certificato: {out}",
            server.local_addr().map_err(|e| e.to_string())?
        );
        println!("Dati: {}", dati.display());
        let (seal_key_path, _) = match opt(args, "--chiave-firme") {
            Some(p) => {
                let key = std::path::PathBuf::from(&p);
                let pub_path = dati.join("firme-registro.pub");
                if !pub_path.exists() {
                    let k = ters_industry_server::audit::load_seal_key(&key)?;
                    std::fs::write(&pub_path, k.public_key().to_sec1())
                        .map_err(|e| e.to_string())?;
                }
                (key, pub_path)
            }
            None => ters_industry_server::audit::ensure_dev_seal_key(&dati)?,
        };
        if let Ok(t) = now() {
            let key = ters_industry_server::audit::load_seal_key(&seal_key_path)?;
            central.broker().seal_audit(&key, t)?;
        }
        let backup_central = central.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(std::time::Duration::from_secs(3600));
            tick.tick().await;
            loop {
                tick.tick().await;
                if let Ok(t) = now()
                    && let Err(e) = backup_central.broker().backup(t)
                {
                    eprintln!("backup archivio: {e}");
                }
            }
        });
        let seal_central = central.clone();
        let seal_path = seal_key_path.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(std::time::Duration::from_secs(
                ters_industry_server::audit::SEAL_EVERY,
            ));
            tick.tick().await;
            loop {
                tick.tick().await;
                if let Ok(t) = now()
                    && let Ok(key) = ters_industry_server::audit::load_seal_key(&seal_path)
                    && let Err(e) = seal_central.broker().seal_audit(&key, t)
                {
                    eprintln!("firma registro: {e}");
                }
            }
        });
        if let Some(console) = opt(args, "--console") {
            let cert = opt(args, "--console-cert")
                .ok_or("con --console servono --console-cert e --console-chiave (solo HTTPS)")?;
            let key = opt(args, "--console-chiave")
                .ok_or("con --console servono --console-cert e --console-chiave (solo HTTPS)")?;
            let tls = ters_industry_server::web::tls_da_file(&cert, &key)?;
            let listener = tokio::net::TcpListener::bind(&console)
                .await
                .map_err(|e| format!("--console {console}: {e}"))?;
            println!(
                "Console HTTPS su https://{}/console",
                listener.local_addr().map_err(|e| e.to_string())?
            );
            let stato = std::sync::Arc::new(ters_industry_server::console::Console::new(
                central.broker_arc(),
                dati.clone(),
                central.crl_path.clone(),
                server.health(),
                server.limits(),
            ));
            tokio::spawn(async move {
                if let Err(e) = ters_industry_server::console::serve(listener, tls, stato).await {
                    eprintln!("console: {e}");
                }
            });
        }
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
                    (Some(c), Some(k)) => Some(ters_industry_server::web::tls_da_file(&c, &k)?),
                    (None, None) => None,
                    _ => return Err("--web-cert e --web-chiave vanno insieme".into()),
                };
                let hub = ters_industry_transport::PhoneHub::bind(media, pubblico)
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
                let web_task = ters_industry_server::web::serve(listener, tls, h);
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

fn dati_dir(args: &[String]) -> Result<std::path::PathBuf, String> {
    Ok(std::path::PathBuf::from(
        opt(args, "--dati").ok_or_else(|| format!("manca --dati\n\n{HELP}"))?,
    ))
}

fn open_stored(args: &[String]) -> Result<ters_industry_server::Broker, String> {
    let dati = dati_dir(args)?;
    let anchor = TrustAnchor::from_bytes(
        &std::fs::read(opt(args, "--radice").ok_or("manca --radice")?)
            .map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let crl = RevocationList::from_bytes(
        &std::fs::read(opt(args, "--revoche").ok_or("manca --revoche")?)
            .map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    ters_industry_server::Broker::with_storage(anchor, crl, &dati, now()?)
}

fn backup_cmd(args: &[String]) -> Result<(), String> {
    let dati = dati_dir(args)?;
    let store = ters_industry_server::store::Store::open(&dati.join("centralino.sqlite"))?;
    let path = store.backup(now()?)?;
    println!("Copia di sicurezza: {}", path.display());
    Ok(())
}

fn restore_cmd(args: &[String]) -> Result<(), String> {
    let dati = dati_dir(args)?;
    let from = opt(args, "--da").map(std::path::PathBuf::from);
    let src = ters_industry_server::Broker::restore_storage(&dati, from.as_deref())?;
    println!("Archivio ripristinato da {}", src.display());
    Ok(())
}

fn block_cmd(args: &[String], block: bool) -> Result<(), String> {
    let subject = opt(args, "--soggetto").ok_or_else(|| format!("manca --soggetto\n\n{HELP}"))?;
    let mut broker = open_stored(args)?;
    let t = now()?;
    if block {
        let reason = opt(args, "--motivo").unwrap_or_else(|| "amministratore".into());
        broker.block(&subject, &reason, t)?;
        println!("Bloccato: {subject}");
    } else {
        broker.unblock(&subject, t)?;
        println!("Sbloccato: {subject}");
    }
    Ok(())
}

fn verify_log(args: &[String]) -> Result<(), String> {
    let dati = std::path::PathBuf::from(
        opt(args, "--dati").ok_or_else(|| format!("manca --dati\n\n{HELP}"))?,
    );
    let public =
        ters_industry_server::audit::load_seal_public(&dati.join("firme-registro.pub")).ok();
    let (n, _, f) = ters_industry_server::audit::verify_with_seals(
        &dati.join("registro.log"),
        &dati.join("registro.firme"),
        public.as_ref(),
    )?;
    println!("Registro integro: {n} eventi, catena di hash valida, {f} firme.");
    Ok(())
}

fn export_log(args: &[String]) -> Result<(), String> {
    let dati = dati_dir(args)?;
    let out = opt(args, "--uscita").ok_or_else(|| format!("manca --uscita\n\n{HELP}"))?;
    ters_industry_server::audit::export(
        &dati.join("registro.log"),
        &dati.join("registro.firme"),
        std::path::Path::new(&out),
    )?;
    println!("Registro esportato in {out}");
    Ok(())
}

#[cfg(feature = "sim-usb")]
fn sign_console(args: &[String]) -> Result<(), String> {
    use ters_industry_core_crypto::{Domain, Signer};
    use ters_industry_hwkey_client::sim::SimUsbKey;
    let usb = opt(args, "--usb").ok_or("manca --usb")?;
    let pin = opt(args, "--pin").ok_or("manca --pin")?;
    let sfida = opt(args, "--sfida").ok_or("manca --sfida")?;
    let challenge = parse_hex16(&sfida)?;
    let key = SimUsbKey::open(std::path::Path::new(&usb), &pin).map_err(|e| e.to_string())?;
    let sig = key
        .sign(Domain::AdminLogin, &challenge)
        .map_err(|e| e.to_string())?;
    let cert = std::fs::read(key.admin_cert_path()).map_err(|e| e.to_string())?;
    println!("certificato {}", ters_industry_core_crypto::hex(&cert));
    println!("firma {}", ters_industry_core_crypto::hex(&sig));
    Ok(())
}

#[cfg(feature = "sim-usb")]
fn parse_hex16(s: &str) -> Result<[u8; 16], String> {
    if s.len() != 32 {
        return Err("la sfida deve essere di 32 cifre esadecimali".into());
    }
    let mut out = [0u8; 16];
    for (i, slot) in out.iter_mut().enumerate() {
        *slot = u8::from_str_radix(s.get(i * 2..i * 2 + 2).unwrap_or("zz"), 16)
            .map_err(|_| "sfida non esadecimale")?;
    }
    Ok(out)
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
    use std::path::PathBuf;
    use std::sync::mpsc;
    use std::time::Duration;
    use ters_industry_core_crypto::Domain;
    use ters_industry_core_crypto::Signer;
    use ters_industry_hwkey_client::sim::SimUsbKey;
    use ters_industry_hwkey_client::{HwKey, presence_check};
    use ters_industry_proto::{DecisionBody, FORMAT_VERSION, Profile, SignedDecision};
    use ters_industry_server::{Broker, DECISION_TIMEOUT, RequestState};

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
                    ters_industry_core_crypto::hex(&id)
                );
            }
            RequestState::Rejected => println!("== Tecnico: il cliente ha RIFIUTATO"),
            RequestState::TimedOut => println!("== Tecnico: nessuna risposta, richiesta SCADUTA"),
            RequestState::Pending => println!("== Tecnico: ancora in attesa"),
            RequestState::Cancelled => println!("== Tecnico: richiesta ANNULLATA"),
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
