//! TERS Industry - server centralino.
//!
//! Senza argomenti apre la finestra: accende il centralino e mostra se è
//! acceso. `avvia` resta per la riga di comando.
#![forbid(unsafe_code)]

mod config;
mod cura;
mod servizio;
#[cfg(windows)]
mod tubo;
mod window;

use std::process::ExitCode;
use ters_industry_core_crypto::Signer;
use ters_industry_proto::{RevocationList, radice_da_bytes};

const HELP: &str = "ters-industry-server: centralino (fase 0)

Comandi:
  (nessuno) | finestra [--config FILE]
      apre la finestra del centralino e lo accende. Senza --config legge
      ters-industry-server.cfg accanto al programma; se manca, usa ca/, dati/ e
      server.der nella cartella del programma e ascolta su 127.0.0.1:4433.
      Il server non crea la CA: servono radice e revoche già firmate.
      La finestra accende anche la pagina HTTPS del telefono (porta 8443)
      e il relay media (UDP 3478), con un certificato di prova.
  avvia --ascolta IP:PORTA --cert-server FILE --radice FILE --revoche FILE --dati DIR [--profilo laboratorio|produzione]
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
      Firma periodica del registro: --chiave-firme FILE (se manca, DIR/firme-registro.key).
      Nessuna console web: il server si gestisce solo davanti al PC.
  manutenzione --dati DIR [--fine]
      ferma le nuove assistenze. --fine le riapre. Le sessioni aperte restano
  it stato | elenco [TESTO] | assistenze | registro
  it blocca ID [--motivo TESTO] | sblocca ID | rimuovi ID
  it aggiungi | sostituisci --cert FILE --madre DIR
  it pc | approva-pc CODICE --madre DIR | togli-pc CODICE
      gestisce il server che gira come servizio, senza fermarlo. Da amministratore
  servizio
      parte come servizio Windows. Aperta da amministratore, la finestra lo gestisce
  query-servizio
      dice se il servizio del server è installato
  install-servizio
      installa il servizio ad avvio automatico, solo da Program Files. Programma,
      chiave TLS e dati restano leggibili ai soli amministratori
  remove-servizio
      toglie il servizio. Non cancella archivio, registro né certificati
  backup --dati DIR
      copia di sicurezza dell'archivio in DIR/backup
  ripristina --dati DIR [--da FILE]
      ripristina l'archivio dall'ultima copia o da FILE (centralino spento)
  blocca --dati DIR --radice FILE --revoche FILE --soggetto NOME [--motivo TESTO]
      blocca una macchina o un tecnico (centralino spento)
  sblocca --dati DIR --radice FILE --revoche FILE --soggetto NOME
      toglie il blocco (centralino spento)
  verifica-registro --dati DIR
      controlla catena di hash e firme periodiche
  verifica-log-giornaliero --dati DIR
      controlla il log giornaliero e dice la prima riga alterata
  esporta-registro --dati DIR --uscita FILE
      copia registro e firme per un controllo; il registro non si modifica
  prova-sessione
      rifiutato: il vecchio codice di assistenza non si usa più";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // Il servizio punta già alla versione installata: Windows vedrebbe chiudersi
    // il processo avviato e un file di testo sceglierebbe che cosa eseguire.
    if args.first().map(String::as_str) != Some("servizio") {
        ters_industry_proto::segui_versione_attiva();
    }
    ters_industry_proto::marca_in_esecuzione();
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
        Some("verifica-qr") => Err("old code refused".into()),
        Some("avvia") => start(args),
        Some("verifica-registro") => verify_log(args),
        Some("verifica-log-giornaliero") => verify_giorno(args),
        Some("esporta-registro") => export_log(args),
        Some("manutenzione") => manutenzione_cmd(args),
        Some("it") => it_cmd(args),
        Some("servizio") => servizio::avvia(),
        Some("query-servizio") => servizio::query().map(|s| println!("{s}")),
        Some("install-servizio") => servizio::installa(),
        Some("remove-servizio") => servizio::rimuovi(),
        Some("backup") => backup_cmd(args),
        Some("ripristina") => restore_cmd(args),
        Some("blocca") => block_cmd(args, true),
        Some("sblocca") => block_cmd(args, false),
        #[cfg(feature = "sim-usb")]
        Some("prova-sessione") => Err("old code refused".into()),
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
    rifiuta_chiave_madre(&[cfg.dati.as_path(), &config::exe_dir()])?;
    controlli_materiale(
        &cfg.profilo,
        &cfg.radice,
        &cfg.revoche,
        &cfg.cert_server,
        &cfg.dati,
    )?;
    let anchor = radice_da_bytes(&std::fs::read(&cfg.radice).map_err(|e| e.to_string())?)?;
    let crl = RevocationList::from_bytes(&std::fs::read(&cfg.revoche).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let mut broker = ters_industry_server::Broker::with_storage(anchor, crl, &cfg.dati, now()?)?;
    let next_path = cfg
        .radice
        .parent()
        .unwrap_or(std::path::Path::new("."))
        .join("radice-prossima.anchor");
    if next_path.is_file() {
        let next = radice_da_bytes(&std::fs::read(&next_path).map_err(|e| e.to_string())?)?;
        broker.set_next_anchor(Some(next));
    }
    broker.set_abandon_secs(cfg.abbandono_secs)?;
    let crl_mtime = std::fs::metadata(&cfg.revoche)
        .and_then(|m| m.modified())
        .ok();
    let broker = std::sync::Arc::new(std::sync::Mutex::new(broker));
    let central = std::sync::Arc::new(Central {
        broker: broker.clone(),
        crl_path: cfg.revoche.clone(),
        crl_mtime: std::sync::Mutex::new(crl_mtime),
        dati: cfg.dati.clone(),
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
        let limiti = ters_industry_transport::RelayLimits {
            per_ip: cfg.per_sede,
            new_per_ip_10s: cfg.per_sede,
            ..Default::default()
        };
        let server = ters_industry_transport::RelayServer::bind_identity(addr, &identity)
            .map_err(|e| e.to_string())?
            .with_limits(limiti);
        let listen = server.local_addr().map_err(|e| e.to_string())?.to_string();
        live.listening(listen.clone(), cfg.dati.display().to_string(), broker);
        let server = accendi_telefono(&central, &cfg.dati, addr, server).await;
        let seal_key_path = if cfg.profilo == "produzione" {
            cfg.dati.join("firme-registro.key")
        } else {
            ters_industry_server::audit::ensure_dev_seal_key(&cfg.dati)?.0
        };
        if let Ok(t) = now() {
            let key = ters_industry_server::audit::load_seal_key(&seal_key_path)?;
            central.broker().seal_audit(&key, t)?;
        }
        live.ready(listen, cfg.dati.display().to_string());
        cura::avvia(central.clone(), seal_key_path.clone(), server.health())?;
        server.serve(central).await;
        Ok::<(), String>(())
    })
}

/// Pagina HTTPS e media del telefono, accesi insieme alla finestra del server.
async fn accendi_telefono(
    central: &Central,
    dati: &std::path::Path,
    ascolta: std::net::SocketAddr,
    server: ters_industry_transport::RelayServer,
) -> ters_industry_transport::RelayServer {
    let esito = prova_telefono(dati, ascolta).await;
    central.broker().esito(
        ters_industry_server::stato::TELEFONO,
        now().unwrap_or(0),
        esito.as_ref().map(|_| ()).map_err(Clone::clone),
    );
    match esito {
        Ok(hub) => server.with_phone(hub),
        Err(e) => {
            eprintln!("pagina del cellulare: {e}");
            server
        }
    }
}

async fn prova_telefono(
    dati: &std::path::Path,
    ascolta: std::net::SocketAddr,
) -> Result<std::sync::Arc<ters_industry_transport::PhoneHub>, String> {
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
    Ok(hub)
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
    dati: std::path::PathBuf,
}

impl Central {
    fn broker(&self) -> std::sync::MutexGuard<'_, ters_industry_server::Broker> {
        let mut b = self.broker.lock().unwrap_or_else(|p| p.into_inner());
        // Ricarica l'elenco di revoca se il file è cambiato: una revoca vale subito.
        let mtime = std::fs::metadata(&self.crl_path)
            .and_then(|m| m.modified())
            .ok();
        let mut last = self.crl_mtime.lock().unwrap_or_else(|p| p.into_inner());
        if mtime != *last {
            let t = now().unwrap_or(0);
            let letto = std::fs::read(&self.crl_path)
                .map_err(|_| "il file dell'elenco non si legge, resta in uso quello di prima")
                .and_then(|b| {
                    RevocationList::from_bytes(&b).map_err(
                        |_| "il file dell'elenco non è valido, resta in uso quello di prima",
                    )
                });
            let esito = match letto {
                Ok(crl) => {
                    *last = mtime;
                    b.carica_revoche(crl, t)
                }
                Err(e) => Err(e.into()),
            };
            b.esito(ters_industry_server::stato::REVOCHE, t, esito);
        }
        b.set_manutenzione(self.dati.join("manutenzione").is_file());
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

/// Profilo della riga di comando. In laboratorio, se manca, resta laboratorio.
fn profilo_cli(args: &[String]) -> Result<String, String> {
    match opt(args, "--profilo") {
        Some(p) => {
            let p = p.to_lowercase();
            if p != "laboratorio" && p != "produzione" {
                return Err("profilo: usare laboratorio oppure produzione".into());
            }
            if p == "laboratorio" {
                ters_industry_proto::laboratorio_ammesso()?;
            }
            Ok(p)
        }
        None if ters_industry_proto::laboratorio_ammesso().is_ok() => Ok("laboratorio".into()),
        None => Err(
            "TERS Industry: manca --profilo produzione. / TERS Industry: --profilo produzione is required."
                .into(),
        ),
    }
}

/// Materiale obbligatorio prima dell'ascolto. In produzione non si crea nulla.
fn controlli_materiale(
    profilo: &str,
    radice: &std::path::Path,
    revoche: &std::path::Path,
    cert: &std::path::Path,
    dati: &std::path::Path,
) -> Result<(), String> {
    if !radice.is_file() {
        return Err(
            "TERS Industry: manca la radice firmata. / TERS Industry: the signed root is missing."
                .into(),
        );
    }
    if !revoche.is_file() {
        return Err(
            "TERS Industry: manca l'elenco di revoca firmato. / TERS Industry: the signed revocation list is missing."
                .into(),
        );
    }
    if profilo == "produzione" {
        if !cert.is_file() {
            return Err(
                "TERS Industry: manca il certificato del server. In produzione non si crea. / TERS Industry: the server certificate is missing. Production does not create it."
                    .into(),
            );
        }
        if !dati.join("firme-registro.key").is_file() {
            return Err(
                "TERS Industry: manca la chiave di firma del registro. In produzione non si crea. / TERS Industry: the log signing key is missing. Production does not create it."
                    .into(),
            );
        }
    }
    Ok(())
}

/// Il centralino non crea e non tiene la chiave madre.
fn rifiuta_chiave_madre(dirs: &[&std::path::Path]) -> Result<(), String> {
    for dir in dirs {
        for name in ["madre.key", "ca-dev.key"] {
            let path = dir.join(name);
            if path.is_file() {
                return Err(
                    "TERS Industry: il server non può creare né tenere la chiave madre. / TERS Industry: the server cannot create or keep the mother key."
                        .into(),
                );
            }
        }
    }
    Ok(())
}

fn start(args: &[String]) -> Result<(), String> {
    if args
        .iter()
        .any(|a| a == "--console" || a == "--console-cert" || a == "--console-chiave")
    {
        return Err(
            "TERS Industry: la console web non c'è più. Il server si gestisce solo davanti al PC. / TERS Industry: the web console is gone. Manage the server only at the PC."
                .into(),
        );
    }
    let need = |n: &str| opt(args, n).ok_or_else(|| format!("manca {n}\n\n{HELP}"));
    let addr: std::net::SocketAddr = need("--ascolta")?
        .parse()
        .map_err(|_| "--ascolta: indirizzo non valido")?;
    let out = need("--cert-server")?;
    let radice = std::path::PathBuf::from(need("--radice")?);
    let anchor = radice_da_bytes(&std::fs::read(&radice).map_err(|e| e.to_string())?)?;
    let crl_path = std::path::PathBuf::from(need("--revoche")?);
    let crl = RevocationList::from_bytes(&std::fs::read(&crl_path).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let dati = std::path::PathBuf::from(need("--dati")?);
    let profilo = profilo_cli(args)?;
    controlli_materiale(
        &profilo,
        &radice,
        &crl_path,
        std::path::Path::new(&out),
        &dati,
    )?;
    rifiuta_chiave_madre(&[dati.as_path(), std::path::Path::new(".")])?;
    let mut broker = ters_industry_server::Broker::with_storage(anchor, crl, &dati, now()?)?;
    carica_radice_prossima(&mut broker, &radice)?;
    println!("Codici già usati ricordati: {}", broker.used_codes());
    let crl_mtime = std::fs::metadata(&crl_path).and_then(|m| m.modified()).ok();
    let central = std::sync::Arc::new(Central {
        broker: std::sync::Arc::new(std::sync::Mutex::new(broker)),
        crl_path,
        crl_mtime: std::sync::Mutex::new(crl_mtime),
        dati: dati.clone(),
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
            None if profilo == "produzione" => {
                let key = dati.join("firme-registro.key");
                let pub_path = dati.join("firme-registro.pub");
                if !key.is_file() {
                    return Err(
                        "TERS Industry: manca la chiave di firma del registro. In produzione non si crea. / TERS Industry: the log signing key is missing. Production does not create it."
                            .into(),
                    );
                }
                (key, pub_path)
            }
            None => ters_industry_server::audit::ensure_dev_seal_key(&dati)?,
        };
        if let Ok(t) = now() {
            let key = ters_industry_server::audit::load_seal_key(&seal_key_path)?;
            central.broker().seal_audit(&key, t)?;
        }
        println!("Pronto");
        cura::avvia(central.clone(), seal_key_path.clone(), server.health())?;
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
    let anchor = radice_da_bytes(
        &std::fs::read(opt(args, "--radice").ok_or("manca --radice")?)
            .map_err(|e| e.to_string())?,
    )?;
    let crl = RevocationList::from_bytes(
        &std::fs::read(opt(args, "--revoche").ok_or("manca --revoche")?)
            .map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let mut broker = ters_industry_server::Broker::with_storage(anchor, crl, &dati, now()?)?;
    let radice = std::path::PathBuf::from(opt(args, "--radice").ok_or("manca --radice")?);
    carica_radice_prossima(&mut broker, &radice)?;
    Ok(broker)
}

fn carica_radice_prossima(
    broker: &mut ters_industry_server::Broker,
    radice: &std::path::Path,
) -> Result<(), String> {
    let next_path = radice
        .parent()
        .unwrap_or(std::path::Path::new("."))
        .join("radice-prossima.anchor");
    if next_path.is_file() {
        let next = radice_da_bytes(&std::fs::read(&next_path).map_err(|e| e.to_string())?)?;
        broker.set_next_anchor(Some(next));
    }
    Ok(())
}

fn manutenzione_cmd(args: &[String]) -> Result<(), String> {
    let dati = dati_dir(args)?;
    let path = dati.join("manutenzione");
    if args.iter().any(|a| a == "--fine") {
        let _ = std::fs::remove_file(&path);
        println!("Manutenzione terminata.");
        return Ok(());
    }
    std::fs::create_dir_all(&dati).map_err(|e| e.to_string())?;
    std::fs::write(&path, b"1").map_err(|e| e.to_string())?;
    println!("Manutenzione: nessuna nuova assistenza. Le sessioni aperte restano.");
    Ok(())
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

/// Gestione del servizio acceso, dalla riga di comando.
/// Il PC con questo codice. Se lo stesso PC ha più voci si rifiuta.
fn trova_pc(
    live: &window::Live,
    codice: &str,
    anche_approvati: bool,
) -> Result<ters_industry_server::pc::Id32, String> {
    use ters_industry_server::it::{Domanda, Risposta};
    let Risposta::Pc(tutti) = live.chiedi(&Domanda::Pc)? else {
        return Err("risposta inattesa".into());
    };
    let mut trovati: Vec<_> = tutti
        .into_iter()
        .filter(|p| p.codice.eq_ignore_ascii_case(codice))
        .filter(|p| anche_approvati || p.approvato.is_empty())
        .collect();
    match (trovati.pop(), trovati.is_empty()) {
        (Some(p), true) => Ok(p.impronta),
        (Some(_), false) => Err("più voci per questo PC: usa la finestra del server".into()),
        (None, _) => Err("nessun PC con questo codice".into()),
    }
}

fn it_cmd(args: &[String]) -> Result<(), String> {
    use ters_industry_server::it::{Domanda, Risposta};
    #[cfg(windows)]
    let live = if servizio::acceso() {
        window::Live::verso_servizio()
    } else {
        return Err(
            "il server non gira come servizio / the server is not running as a service".into(),
        );
    };
    #[cfg(not(windows))]
    let live = window::Live::new();
    let id = || {
        args.get(2)
            .cloned()
            .ok_or_else(|| format!("manca l'identificativo\n\n{HELP}"))
    };
    let carica = |sostituisci| {
        live.carica(
            std::path::Path::new(&opt(args, "--cert").ok_or("manca --cert")?),
            std::path::Path::new(&opt(args, "--madre").ok_or("manca --madre")?),
            sostituisci,
        )
    };
    let esito = match args.get(1).map(String::as_str) {
        Some("aggiungi") => carica(false)?,
        Some("sostituisci") => carica(true)?,
        Some("blocca") => live.azione(&Domanda::Blocca {
            id: id()?,
            motivo: opt(args, "--motivo").unwrap_or_default(),
            autore: window::chi(),
        })?,
        Some("sblocca") => live.azione(&Domanda::Sblocca(id()?))?,
        Some("rimuovi") => live.azione(&Domanda::Rimuovi(id()?))?,
        Some("approva-pc") => live.approva_pc(
            &trova_pc(&live, &id()?, false)?,
            std::path::Path::new(&opt(args, "--madre").ok_or("manca --madre")?),
        )?,
        Some("togli-pc") => live.azione(&Domanda::TogliPc(trova_pc(&live, &id()?, true)?))?,
        cosa => {
            let d = match cosa {
                Some("stato") => Domanda::Stato,
                Some("elenco") => Domanda::Elenco(args.get(2).cloned().unwrap_or_default()),
                Some("assistenze") => Domanda::Assistenze,
                Some("registro") => Domanda::Registro,
                Some("pc") => Domanda::Pc,
                _ => return Err(format!("comando it sconosciuto\n\n{HELP}")),
            };
            match live.chiedi(&d)? {
                Risposta::Assistenze(a) => a
                    .iter()
                    .map(|a| {
                        format!(
                            "{} · {} · {} · dal {} · {}",
                            a.macchina, a.cliente, a.tecnico, a.dal, a.stato
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n"),
                Risposta::Stato { righe, guasti } => guasti
                    .iter()
                    .map(|g| format!("GUASTO: {g}"))
                    .chain(righe.iter().map(|(k, v)| format!("{k}: {v}")))
                    .collect::<Vec<_>>()
                    .join("\n"),
                Risposta::Elenco(c) => c
                    .iter()
                    .map(|c| {
                        let b = if c.blocco.is_empty() { "" } else { " · " };
                        format!(
                            "{} {} {} · {} · {} · {}{b}{}",
                            c.ruolo,
                            c.id,
                            c.nome,
                            c.organizzazione,
                            c.certificato,
                            c.contatto,
                            c.blocco
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n"),
                Risposta::Pc(p) => p
                    .iter()
                    .map(|p| {
                        let stato = if p.approvato.is_empty() {
                            "da approvare".to_owned()
                        } else {
                            format!("approvato dal {}", p.approvato)
                        };
                        format!(
                            "{} {} {} {} · {stato}",
                            p.codice, p.ruolo, p.nome, p.cliente
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n"),
                Risposta::Registro(r) => r.join("\n"),
                Risposta::Errore(e) => return Err(e),
                _ => return Err("risposta inattesa".into()),
            }
        }
    };
    println!("{esito}");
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

fn verify_giorno(args: &[String]) -> Result<(), String> {
    let dati = dati_dir(args)?;
    let n = ters_industry_server::giorno::verifica(&dati)?;
    println!("Log giornaliero integro: {n} righe.");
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

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod madre_tests {
    use super::rifiuta_chiave_madre;

    #[test]
    fn server_non_tiene_la_chiave_madre() {
        let dir = std::env::temp_dir().join(format!("ters-industry-madre-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        assert!(rifiuta_chiave_madre(&[dir.as_path()]).is_ok());
        std::fs::write(dir.join("madre.key"), b"x").unwrap();
        let err = rifiuta_chiave_madre(&[dir.as_path()]).unwrap_err();
        assert!(err.contains("TERS Industry"), "{err}");
        let _ = std::fs::remove_file(dir.join("madre.key"));
        std::fs::write(dir.join("ca-dev.key"), b"x").unwrap();
        assert!(rifiuta_chiave_madre(&[dir.as_path()]).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn produzione_senza_radice_dice_cosa_manca() {
        let dir = std::env::temp_dir().join(format!("ters-industry-mat-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let err = super::controlli_materiale(
            "produzione",
            &dir.join("manca.anchor"),
            &dir.join("manca.crl"),
            &dir.join("server.der"),
            &dir,
        )
        .unwrap_err();
        assert!(err.contains("TERS Industry"), "{err}");
        assert!(err.contains("radice") || err.contains("root"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn produzione_senza_certificato_non_lo_crea() {
        let dir = std::env::temp_dir().join(format!("ters-industry-cert-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        std::fs::write(dir.join("radice.anchor"), b"x").unwrap();
        std::fs::write(dir.join("revoche.crl"), b"x").unwrap();
        let err = super::controlli_materiale(
            "produzione",
            &dir.join("radice.anchor"),
            &dir.join("revoche.crl"),
            &dir.join("server.der"),
            &dir,
        )
        .unwrap_err();
        assert!(
            err.contains("certificato") || err.contains("certificate"),
            "{err}"
        );
        assert!(!dir.join("server.der").is_file());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
