//! Pagina web del cellulare e scambio di offerta/risposta (HTTPS).
//!
//! Solo due indirizzi: `GET /t` (la pagina, sempre uguale) e
//! `POST /api/telefono/offerta`. Il segreto dell'invito resta nel frammento
//! `#` dell'indirizzo e non arriva mai qui.

use std::collections::HashMap;
use std::convert::Infallible;
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bytes::Bytes;
use http_body_util::{BodyExt, Full, Limited};
use hyper::body::Incoming;
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::{TokioIo, TokioTimer};
use sha2::{Digest, Sha256};
use ters_industry_transport::PhoneHub;
use ters_industry_transport::telefono::ErroreTelefono;
use tokio::net::TcpListener;
use tokio::sync::Semaphore;
use tokio_rustls::TlsAcceptor;

/// Corpo massimo di una richiesta.
const MAX_CORPO: usize = 64 * 1024;
/// Offerte per indirizzo IP in un minuto.
const OFFERTE_AL_MINUTO: u32 = 20;
/// Connessioni aperte contemporaneamente.
const MAX_CONNESSIONI: usize = 512;
/// Connessioni aperte dallo stesso indirizzo: un solo IP non deve occupare tutti i posti.
const MAX_PER_IP: usize = 32;

/// Pagina con le intestazioni di sicurezza già calcolate.
struct Pagina {
    html: Bytes,
    csp: String,
}

impl Pagina {
    fn new() -> Self {
        let html = ters_industry_phone::PAGINA;
        // Content-Security-Policy: solo lo script e lo stile di questa pagina
        // (impronta SHA-256), nessuna risorsa esterna, nessun invio altrove.
        let script = tra(html, "<script>", "</script>");
        let style = tra(html, "<style>", "</style>");
        let csp = format!(
            "default-src 'none'; script-src 'sha256-{}'; style-src 'sha256-{}'; \
             connect-src 'self'; media-src 'self' blob: mediastream:; img-src 'self' data:; \
             base-uri 'none'; form-action 'none'; frame-ancestors 'none'",
            base64(&Sha256::digest(script.as_bytes())),
            base64(&Sha256::digest(style.as_bytes()))
        );
        Pagina {
            html: Bytes::from_static(html.as_bytes()),
            csp,
        }
    }
}

fn tra<'a>(s: &'a str, inizio: &str, fine: &str) -> &'a str {
    s.split_once(inizio)
        .and_then(|(_, r)| r.split_once(fine))
        .map(|(m, _)| m)
        .unwrap_or("")
}

/// base64 standard con `=` (per le impronte della CSP).
fn base64(d: &[u8]) -> String {
    let mut s = ters_industry_phone::invito::base64url(d)
        .replace('-', "+")
        .replace('_', "/");
    while !s.len().is_multiple_of(4) {
        s.push('=');
    }
    s
}

#[derive(Default)]
struct Limiti {
    per_ip: HashMap<IpAddr, (Instant, u32)>,
}

impl Limiti {
    fn ammetti(&mut self, ip: IpAddr) -> bool {
        let now = Instant::now();
        if self.per_ip.len() > 100_000 {
            self.per_ip
                .retain(|_, (t, _)| now.duration_since(*t) < Duration::from_secs(60));
        }
        let e = self.per_ip.entry(ip).or_insert((now, 0));
        if now.duration_since(e.0) >= Duration::from_secs(60) {
            *e = (now, 0);
        }
        e.1 += 1;
        e.1 <= OFFERTE_AL_MINUTO
    }
}

struct Stato {
    hub: Arc<PhoneHub>,
    pagina: Pagina,
    limiti: Mutex<Limiti>,
    aperte: Mutex<HashMap<IpAddr, usize>>,
    tls: bool,
}

/// Certificato di prova per la pagina del telefono: HTTPS sulla rete locale,
/// senza dominio. Il telefono mostra l'avviso del certificato; va accettato
/// solo in questa prova. I file restano nella cartella dati del centralino.
pub fn certificato_prova(
    dir: &std::path::Path,
    nomi: &[String],
) -> Result<(std::path::PathBuf, std::path::PathBuf), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let cert_path = dir.join("telefono-web.pem");
    let key_path = dir.join("telefono-web.key");
    let mut names = nomi.to_vec();
    if names.is_empty() {
        names.push("localhost".into());
    }
    let params = rcgen::CertificateParams::new(names).map_err(|e| e.to_string())?;
    let key_pair = rcgen::KeyPair::generate().map_err(|e| e.to_string())?;
    let cert = params.self_signed(&key_pair).map_err(|e| e.to_string())?;
    std::fs::write(&cert_path, cert.pem()).map_err(|e| e.to_string())?;
    std::fs::write(&key_path, key_pair.serialize_pem()).map_err(|e| e.to_string())?;
    ters_industry_core_crypto::restrict_secret_file(&key_path).map_err(|e| e.to_string())?;
    Ok((cert_path, key_path))
}

/// TLS per la pagina dai file PEM del certificato (catena) e della chiave.
pub fn tls_da_file(cert: &str, chiave: &str) -> Result<TlsAcceptor, String> {
    use rustls::pki_types::pem::PemObject;
    use rustls::pki_types::{CertificateDer, PrivateKeyDer};
    let certs: Vec<CertificateDer<'static>> = CertificateDer::pem_file_iter(cert)
        .map_err(|e| format!("{cert}: {e}"))?
        .collect::<Result<_, _>>()
        .map_err(|e| format!("{cert}: {e}"))?;
    let key = PrivateKeyDer::from_pem_file(chiave).map_err(|e| format!("{chiave}: {e}"))?;
    // Stesso fornitore `ring` del resto di TERS Industry (scambio post-quantistico da valutare).
    #[allow(deprecated)]
    let fornitore = Arc::new(rustls::crypto::ring::default_provider());
    let mut cfg = rustls::ServerConfig::builder_with_provider(fornitore)
        .with_safe_default_protocol_versions()
        .map_err(|e| e.to_string())?
        .with_no_client_auth()
        .with_single_cert(certs, key)
        .map_err(|e| e.to_string())?;
    cfg.alpn_protocols = vec![b"http/1.1".to_vec()];
    Ok(TlsAcceptor::from(Arc::new(cfg)))
}

/// Serve la pagina e le offerte. Senza `tls` (HTTP in chiaro) accetta solo un
/// indirizzo locale: serve alle prove, i telefoni veri richiedono HTTPS.
pub async fn serve(
    listener: TcpListener,
    tls: Option<TlsAcceptor>,
    hub: Arc<PhoneHub>,
) -> Result<(), String> {
    let locale = listener.local_addr().map_err(|e| e.to_string())?;
    if tls.is_none() && !locale.ip().is_loopback() {
        return Err(
            "senza certificato HTTPS la pagina del cellulare ascolta solo in locale".into(),
        );
    }
    let stato = Arc::new(Stato {
        hub,
        pagina: Pagina::new(),
        limiti: Mutex::new(Limiti::default()),
        aperte: Mutex::new(HashMap::new()),
        tls: tls.is_some(),
    });
    let posti = Arc::new(Semaphore::new(MAX_CONNESSIONI));
    loop {
        let Ok((tcp, da)) = listener.accept().await else {
            tokio::time::sleep(Duration::from_millis(50)).await;
            continue;
        };
        let Ok(posto) = posti.clone().try_acquire_owned() else {
            continue;
        };
        {
            let Ok(mut aperte) = stato.aperte.lock() else {
                continue;
            };
            let n = aperte.entry(da.ip()).or_insert(0);
            if *n >= MAX_PER_IP {
                continue;
            }
            *n += 1;
        }
        let stato = stato.clone();
        let tls = tls.clone();
        tokio::spawn(async move {
            let _posto = posto;
            struct ChiudiIp {
                stato: Arc<Stato>,
                ip: IpAddr,
            }
            impl Drop for ChiudiIp {
                fn drop(&mut self) {
                    if let Ok(mut aperte) = self.stato.aperte.lock()
                        && let Some(n) = aperte.get_mut(&self.ip)
                    {
                        *n = n.saturating_sub(1);
                        if *n == 0 {
                            aperte.remove(&self.ip);
                        }
                    }
                }
            }
            let _chiudi_ip = ChiudiIp {
                stato: stato.clone(),
                ip: da.ip(),
            };
            let servizio = hyper::service::service_fn(move |r| {
                let stato = stato.clone();
                async move { Ok::<_, Infallible>(rispondi(&stato, r, da).await) }
            });
            let mut http = hyper::server::conn::http1::Builder::new();
            http.timer(TokioTimer::new())
                .header_read_timeout(Duration::from_secs(10))
                .max_buf_size(32 * 1024);
            let lavoro = async {
                match tls {
                    Some(a) => {
                        let Ok(Ok(s)) =
                            tokio::time::timeout(Duration::from_secs(10), a.accept(tcp)).await
                        else {
                            return;
                        };
                        let _ = http.serve_connection(TokioIo::new(s), servizio).await;
                    }
                    None => {
                        let _ = http.serve_connection(TokioIo::new(tcp), servizio).await;
                    }
                }
            };
            // Nessuna connessione resta aperta oltre un minuto.
            let _ = tokio::time::timeout(Duration::from_secs(60), lavoro).await;
        });
    }
}

fn risposta(stato: &Stato, codice: StatusCode, tipo: &str, corpo: Bytes) -> Response<Full<Bytes>> {
    let mut r = Response::new(Full::new(corpo));
    *r.status_mut() = codice;
    let h = r.headers_mut();
    let mut metti = |k: &'static str, v: &str| {
        if let Ok(v) = hyper::header::HeaderValue::from_str(v) {
            h.insert(k, v);
        }
    };
    metti("content-type", tipo);
    metti("cache-control", "no-store");
    metti("x-content-type-options", "nosniff");
    metti("referrer-policy", "no-referrer");
    metti("x-frame-options", "DENY");
    metti(
        "permissions-policy",
        "camera=(self), microphone=(self), geolocation=()",
    );
    metti("cross-origin-opener-policy", "same-origin");
    if stato.tls {
        metti("strict-transport-security", "max-age=31536000");
    }
    r
}

fn errore(stato: &Stato, codice: StatusCode, msg: &str) -> Response<Full<Bytes>> {
    let corpo = serde_json::json!({ "errore": msg }).to_string();
    risposta(stato, codice, "application/json", Bytes::from(corpo))
}

async fn rispondi(stato: &Stato, req: Request<Incoming>, da: SocketAddr) -> Response<Full<Bytes>> {
    match (req.method(), req.uri().path()) {
        (&Method::GET, "/t") => {
            let mut r = risposta(
                stato,
                StatusCode::OK,
                "text/html; charset=utf-8",
                stato.pagina.html.clone(),
            );
            if let Ok(v) = hyper::header::HeaderValue::from_str(&stato.pagina.csp) {
                r.headers_mut().insert("content-security-policy", v);
            }
            r
        }
        (&Method::POST, "/api/telefono/offerta") => {
            let ammesso = stato
                .limiti
                .lock()
                .map(|mut l| l.ammetti(da.ip()))
                .unwrap_or(false);
            if !ammesso {
                return errore(stato, StatusCode::TOO_MANY_REQUESTS, "troppe richieste");
            }
            let Ok(corpo) = Limited::new(req.into_body(), MAX_CORPO).collect().await else {
                return errore(
                    stato,
                    StatusCode::PAYLOAD_TOO_LARGE,
                    "richiesta troppo grande",
                );
            };
            match offerta(stato, &corpo.to_bytes()).await {
                Ok(sdp) => risposta(
                    stato,
                    StatusCode::OK,
                    "application/json",
                    Bytes::from(serde_json::json!({ "sdp": sdp }).to_string()),
                ),
                Err(ErroreTelefono::Invito) => errore(stato, StatusCode::NOT_FOUND, "codice"),
                Err(ErroreTelefono::Tecnico(_)) => errore(stato, StatusCode::FORBIDDEN, "tecnico"),
                Err(ErroreTelefono::Richiesta) => {
                    errore(stato, StatusCode::BAD_REQUEST, "richiesta")
                }
            }
        }
        _ => errore(stato, StatusCode::NOT_FOUND, "?"),
    }
}

async fn offerta(stato: &Stato, corpo: &[u8]) -> Result<String, ErroreTelefono> {
    let v: serde_json::Value =
        serde_json::from_slice(corpo).map_err(|_| ErroreTelefono::Richiesta)?;
    let (Some(id), Some(sdp), Some(mac)) = (v["id"].as_str(), v["sdp"].as_str(), v["mac"].as_str())
    else {
        return Err(ErroreTelefono::Richiesta);
    };
    let id: [u8; 16] = ters_industry_phone::invito::da_base64url(id)
        .ok()
        .and_then(|b| b.try_into().ok())
        .ok_or(ErroreTelefono::Richiesta)?;
    let mac =
        ters_industry_phone::invito::da_base64url(mac).map_err(|_| ErroreTelefono::Richiesta)?;
    stato.hub.offerta(id, sdp.to_string(), mac).await
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod prove {
    use super::*;

    #[test]
    fn csp_con_impronte() {
        let p = Pagina::new();
        assert!(p.csp.contains("script-src 'sha256-"));
        assert!(!p.csp.contains("unsafe"));
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(&[0xfb, 0xff]), "+/8=");
        // Nessuno stile o script in linea fuori dai due blocchi con impronta.
        assert!(!ters_industry_phone::PAGINA.contains(" style=\""));
        assert_eq!(ters_industry_phone::PAGINA.matches("<script").count(), 1);
        assert_eq!(ters_industry_phone::PAGINA.matches("<style").count(), 1);
    }

    #[test]
    fn limite_per_indirizzo() {
        let mut l = Limiti::default();
        let ip: IpAddr = "192.0.2.7".parse().unwrap();
        for _ in 0..OFFERTE_AL_MINUTO {
            assert!(l.ammetti(ip));
        }
        assert!(!l.ammetti(ip));
        assert!(l.ammetti("192.0.2.8".parse().unwrap()));
    }
}
