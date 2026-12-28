//! Console HTTPS del centralino.
//!
//! Governa macchine, tecnici, sessioni, richieste, blocchi, revoche e registro.
//! Non legge schermo, chat, file né i registri di sessione cifrati: di questi
//! mostra solo nome, dimensione e SHA-256.

use std::collections::HashMap;
use std::convert::Infallible;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bytes::Bytes;
use http_body_util::{BodyExt, Full, Limited};
use hyper::body::Incoming;
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::{TokioIo, TokioTimer};
use ters_industry_core_crypto::hex;
use ters_industry_proto::{Certificate, RevocationList};
use ters_industry_transport::{RelayHealth, RelayLimits};
use tokio::net::TcpListener;
use tokio::sync::Semaphore;
use tokio_rustls::TlsAcceptor;

use crate::Broker;

/// Corpo massimo di una richiesta della console.
const MAX_CORPO: usize = 256 * 1024;
/// Durata della sessione di console (secondi).
const SESSION_TTL: u64 = 8 * 3600;
/// Tentativi di accesso per IP in un minuto.
const LOGIN_AL_MINUTO: u32 = 20;
/// Connessioni aperte insieme.
const MAX_CONNESSIONI: usize = 128;

/// Stato condiviso della console.
pub struct Console {
    /// Centralino.
    pub broker: Arc<Mutex<Broker>>,
    /// Cartella dati.
    pub dati: PathBuf,
    /// File dell'elenco di revoca (aggiornato al carico).
    pub crl_path: PathBuf,
    /// Salute del relay.
    pub relay: RelayHealth,
    /// Limiti del relay.
    pub limits: RelayLimits,
    sessioni: Mutex<HashMap<String, Accesso>>,
    login: Mutex<HashMap<std::net::IpAddr, (Instant, u32)>>,
    /// Ultima consultazione registrata per amministratore e pagina.
    consulti: Mutex<HashMap<(String, String), Instant>>,
}

/// Chi è entrato nella console. Il certificato si ricontrolla a ogni pagina.
struct Accesso {
    chi: String,
    cert: Certificate,
    scade: u64,
}

impl Console {
    /// Nuova console sul centralino già avviato.
    pub fn new(
        broker: Arc<Mutex<Broker>>,
        dati: PathBuf,
        crl_path: PathBuf,
        relay: RelayHealth,
        limits: RelayLimits,
    ) -> Self {
        Console {
            broker,
            dati,
            crl_path,
            relay,
            limits,
            sessioni: Mutex::new(HashMap::new()),
            login: Mutex::new(HashMap::new()),
            consulti: Mutex::new(HashMap::new()),
        }
    }
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn broker(c: &Console) -> std::sync::MutexGuard<'_, Broker> {
    c.broker.lock().unwrap_or_else(|p| p.into_inner())
}

/// Registra la consultazione, senza ripetere la stessa pagina entro un minuto
/// (la pagina sessioni si aggiorna da sola ogni 5 secondi).
fn registra_consultazione(c: &Console, who: &str, pagina: &str, now: u64, what: &str) {
    let key = (who.to_owned(), pagina.to_owned());
    {
        let mut map = c.consulti.lock().unwrap_or_else(|p| p.into_inner());
        if map
            .get(&key)
            .is_some_and(|t| t.elapsed() < Duration::from_secs(60))
        {
            return;
        }
        map.insert(key, Instant::now());
    }
    broker(c).record_console(now, who, what);
}

fn reload_crl(c: &Console) {
    if let Ok(bytes) = std::fs::read(&c.crl_path)
        && let Ok(crl) = RevocationList::from_bytes(&bytes)
    {
        broker(c).update_revocations(crl, now());
    }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn pagina(titolo: &str, corpo: &str, who: Option<&str>) -> String {
    let nav = if who.is_some() {
        "<nav>\
         <a href=\"/console\">◉ Salute</a>\
         <a href=\"/console/macchine\">▣ Macchine</a>\
         <a href=\"/console/tecnici\">☺ Tecnici</a>\
         <a href=\"/console/sessioni\">▶ Sessioni</a>\
         <a href=\"/console/richieste\">✉ Richieste</a>\
         <a href=\"/console/revoche\">⊘ Revoche</a>\
         <a href=\"/console/registro\">☰ Registro</a>\
         <a href=\"/console/esci\">⎋ Esci</a>\
         </nav>"
    } else {
        ""
    };
    let chi = who
        .map(|w| format!("<p class=\"chi\">Amministratore: {}</p>", esc(w)))
        .unwrap_or_default();
    format!(
        "<!DOCTYPE html><html lang=\"it\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
         <title>TERS Industry · {titolo}</title>\
         <style>\
         :root{{--bg:#fff;--side:#f9f9f9;--panel:#fff;--text:#0d0d0d;--muted:#676767;--line:#e5e5e5;--accent:#0d0d0d;--ok:#108462;--hi:#eaeaea}}\
         *{{box-sizing:border-box}}\
         html,body{{margin:0;min-height:100%;background:var(--bg);color:var(--text);\
         font:14px/1.5 system-ui,-apple-system,\"Segoe UI\",sans-serif;letter-spacing:-.12px}}\
         body{{padding:1rem;overflow:auto}}\
         main{{max-width:1100px;margin:0 auto}}\
         h1{{margin:.2rem 0 .6rem;font-size:1.8rem;letter-spacing:-1px;display:flex;align-items:center;gap:.5rem}}\
         h1 svg{{width:1.5rem;height:1.5rem;flex:0 0 auto}}\
         .chi{{color:var(--muted);margin:.2rem 0 .8rem}}\
         nav{{display:flex;flex-wrap:wrap;gap:.4rem;margin:0 0 1rem}}\
         nav a{{background:var(--panel);border:1px solid var(--line);border-radius:999px;\
         padding:.45rem .9rem;color:var(--text);text-decoration:none;min-height:40px;display:inline-flex;align-items:center}}\
         nav a:hover{{background:var(--hi)}}\
         .tabella{{overflow:auto;background:var(--panel);border:1px solid var(--line);border-radius:20px}}\
         table{{border-collapse:collapse;width:100%;min-width:520px}}\
         th,td{{border-bottom:1px solid var(--line);padding:.7rem .7rem;text-align:left;vertical-align:top}}\
         th{{color:var(--muted);font-weight:500;background:var(--side)}}\
         .avviso{{background:var(--side);padding:.9rem 1rem;border:1px solid var(--line);border-radius:16px;margin-top:1rem}}\
         button,input,textarea{{font:inherit;max-width:100%}}\
         textarea,input[name=firma]{{width:100%;border:1px solid #858585;border-radius:16px;padding:.75rem .9rem;min-height:46px}}\
         button{{background:var(--accent);color:#fff;border:0;border-radius:999px;padding:0 16px;min-height:40px;cursor:pointer;font-weight:500}}\
         code{{word-break:break-all;background:var(--hi);padding:.1rem .35rem;border-radius:5px}}\
         @media (max-width:640px){{body{{padding:.7rem}} h1{{font-size:1.4rem}}}}\
         </style></head><body><main>\
         <h1><svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.75\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\"><path d=\"M12 2 21 5v6q0 7-9 11Q3 18 3 11V5Z\"/><path d=\"M7 8h10m-5 0v9\"/></svg>TERS Industry · {titolo}</h1>{chi}{nav}{corpo}\
         <p class=\"avviso\">La console governa il servizio. Non legge schermo, chat, file né i registri di sessione cifrati.</p>\
         </main></body></html>",
        titolo = esc(titolo),
    )
}

fn html(status: StatusCode, body: String, cookie: Option<&str>) -> Response<Full<Bytes>> {
    let mut r = Response::new(Full::new(Bytes::from(body)));
    *r.status_mut() = status;
    let h = r.headers_mut();
    let _ = h.insert(
        "content-type",
        hyper::header::HeaderValue::from_static("text/html; charset=utf-8"),
    );
    let _ = h.insert(
        "cache-control",
        hyper::header::HeaderValue::from_static("no-store"),
    );
    let _ = h.insert(
        "x-content-type-options",
        hyper::header::HeaderValue::from_static("nosniff"),
    );
    let _ = h.insert(
        "x-frame-options",
        hyper::header::HeaderValue::from_static("DENY"),
    );
    let _ = h.insert(
        "referrer-policy",
        hyper::header::HeaderValue::from_static("no-referrer"),
    );
    let _ = h.insert(
        "content-security-policy",
        hyper::header::HeaderValue::from_static(
            "default-src 'none'; style-src 'unsafe-inline'; form-action 'self'; base-uri 'none'; frame-ancestors 'none'",
        ),
    );
    let _ = h.insert(
        "strict-transport-security",
        hyper::header::HeaderValue::from_static("max-age=31536000"),
    );
    if let Some(c) = cookie
        && let Ok(v) = hyper::header::HeaderValue::from_str(c)
    {
        h.insert("set-cookie", v);
    }
    r
}

fn redirect(to: &str, cookie: Option<&str>) -> Response<Full<Bytes>> {
    let mut r = html(StatusCode::SEE_OTHER, String::new(), cookie);
    if let Ok(v) = hyper::header::HeaderValue::from_str(to) {
        r.headers_mut().insert("location", v);
    }
    r
}

fn cookie_sessione(req: &Request<Incoming>) -> Option<String> {
    let raw = req.headers().get("cookie")?.to_str().ok()?;
    for part in raw.split(';') {
        let part = part.trim();
        if let Some(v) = part.strip_prefix("ters_industry_console=") {
            return Some(v.to_owned());
        }
    }
    None
}

fn chi(c: &Console, req: &Request<Incoming>, now: u64) -> Option<String> {
    let id = cookie_sessione(req)?;
    let mut s = c.sessioni.lock().unwrap_or_else(|p| p.into_inner());
    s.retain(|_, a| a.scade >= now);
    let valido = broker(c).admin_still_valid(&s.get(&id)?.cert, now);
    if !valido {
        s.remove(&id);
    }
    s.get(&id).map(|a| a.chi.clone())
}

fn ammetti_login(c: &Console, ip: std::net::IpAddr) -> bool {
    let mut m = c.login.lock().unwrap_or_else(|p| p.into_inner());
    let now = Instant::now();
    if m.len() > 10_000 {
        m.retain(|_, (t, _)| now.duration_since(*t) < Duration::from_secs(60));
    }
    let e = m.entry(ip).or_insert((now, 0));
    if now.duration_since(e.0) >= Duration::from_secs(60) {
        *e = (now, 0);
    }
    e.1 += 1;
    e.1 <= LOGIN_AL_MINUTO
}

fn campo<'a>(form: &'a [(String, String)], nome: &str) -> &'a str {
    form.iter()
        .find(|(k, _)| k == nome)
        .map(|(_, v)| v.as_str())
        .unwrap_or("")
}

fn parse_form(body: &[u8]) -> Vec<(String, String)> {
    let text = String::from_utf8_lossy(body);
    text.split('&')
        .filter(|p| !p.is_empty())
        .map(|p| {
            let (k, v) = p.split_once('=').unwrap_or((p, ""));
            (urldecode(k), urldecode(v))
        })
        .collect()
}

fn urldecode(s: &str) -> String {
    let mut out = Vec::new();
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < b.len() => {
                let h = std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or("");
                if let Ok(v) = u8::from_str_radix(h, 16) {
                    out.push(v);
                    i += 3;
                } else {
                    out.push(b[i]);
                    i += 1;
                }
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn parse_hex(s: &str) -> Option<Vec<u8>> {
    let s = s.trim();
    if s.is_empty() || !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok())
        .collect()
}

fn disk_line(dir: &Path) -> String {
    let mut used = 0u64;
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            if let Ok(m) = e.metadata()
                && m.is_file()
            {
                used += m.len();
            }
        }
    }
    match fs4::available_space(dir) {
        Ok(f) => format!("cartella dati {used} byte usati, {f} byte liberi sul disco"),
        Err(_) => format!("cartella dati {used} byte usati"),
    }
}

fn tabella(headers: &[&str], rows: &[Vec<String>]) -> String {
    let mut s = String::from("<div class=\"tabella\"><table><tr>");
    for h in headers {
        s.push_str(&format!("<th>{}</th>", esc(h)));
    }
    s.push_str("</tr>");
    for r in rows {
        s.push_str("<tr>");
        for c in r {
            s.push_str(&format!("<td>{}</td>", c));
        }
        s.push_str("</tr>");
    }
    s.push_str("</table></div>");
    s
}

fn login_page(c: &Console, err: Option<&str>) -> String {
    let now = now();
    let challenge = broker(c).login_challenge(now).ok();
    let hex_c = challenge.map(|c| hex(&c)).unwrap_or_default();
    let err = err
        .map(|e| format!("<p class=\"avviso\">{}</p>", esc(e)))
        .unwrap_or_default();
    pagina(
        "Accesso",
        &format!(
            "{err}<p>Accesso con la chiave dell'amministratore, non con una password.</p>\
             <p>Sfida (valida 60 secondi): <code>{hex_c}</code></p>\
             <p>Firma: <code>ters-industry-server firma-console --usb CHIAVE --pin PIN --sfida {hex_c}</code></p>\
             <form method=\"post\" action=\"/console/accedi\">\
             <input type=\"hidden\" name=\"sfida\" value=\"{hex_c}\">\
             <p>Certificato (esadecimale del file <code>admin.cert</code>)<br>\
             <textarea name=\"cert\" rows=\"4\"></textarea></p>\
             <p>Firma (esadecimale)<br><input name=\"firma\"></p>\
             <p><button type=\"submit\">Entra</button></p></form>"
        ),
        None,
    )
}

fn salute(c: &Console, who: &str) -> String {
    let now = now();
    let mut rows: Vec<Vec<String>> = broker(c)
        .health_view(now)
        .into_iter()
        .map(|(k, v)| vec![esc(&k), esc(&v)])
        .collect();
    let (open, refused) = c.relay.snapshot();
    rows.push(vec![
        "relay".into(),
        esc(&format!(
            "{open} connessioni aperte, {refused} rifiutate per limite"
        )),
    ]);
    rows.push(vec![
        "limiti relay".into(),
        esc(&format!(
            "{} per IP, {} in tutto, {} nuove/10 s per IP, {} API/s",
            c.limits.per_ip, c.limits.total, c.limits.new_per_ip_10s, c.limits.api_per_sec
        )),
    ]);
    rows.push(vec!["disco".into(), esc(&disk_line(&c.dati))]);
    pagina("Salute", &tabella(&["Voce", "Stato"], &rows), Some(who))
}

fn macchine(c: &Console, who: &str) -> String {
    let rows: Vec<Vec<String>> = broker(c)
        .machines_view()
        .into_iter()
        .map(|(id, cliente, blocked)| {
            let azione = if blocked {
                format!(
                    "<form method=\"post\" action=\"/console/sblocca\"><input type=\"hidden\" name=\"soggetto\" value=\"{}\"><button>Sblocca</button></form>",
                    esc(&id)
                )
            } else {
                format!(
                    "<form method=\"post\" action=\"/console/blocca\"><input type=\"hidden\" name=\"soggetto\" value=\"{}\"><input name=\"motivo\" placeholder=\"motivo\"><button>Blocca</button></form>",
                    esc(&id)
                )
            };
            vec![
                esc(&id),
                esc(&cliente),
                if blocked { "bloccata".into() } else { "attiva".into() },
                azione,
            ]
        })
        .collect();
    let carico = "<h2>Carica certificato firmato</h2>\
        <form method=\"post\" action=\"/console/carica-cert\">\
        <p>Certificato macchina o tecnico (esadecimale)<br>\
        <textarea name=\"cert\" rows=\"4\" cols=\"72\"></textarea></p>\
        <button>Carica</button></form>";
    pagina(
        "Macchine",
        &format!(
            "{}{carico}",
            tabella(&["Macchina", "Cliente", "Stato", ""], &rows)
        ),
        Some(who),
    )
}

fn tecnici(c: &Console, who: &str) -> String {
    let rows: Vec<Vec<String>> = broker(c)
        .technicians_view()
        .into_iter()
        .map(|(id, ruolo, blocked)| {
            let azione = if blocked {
                format!(
                    "<form method=\"post\" action=\"/console/sblocca\"><input type=\"hidden\" name=\"soggetto\" value=\"{}\"><button>Sblocca</button></form>",
                    esc(&id)
                )
            } else {
                format!(
                    "<form method=\"post\" action=\"/console/blocca\"><input type=\"hidden\" name=\"soggetto\" value=\"{}\"><input name=\"motivo\" placeholder=\"motivo\"><button>Blocca</button></form>",
                    esc(&id)
                )
            };
            vec![
                esc(&id),
                esc(&ruolo),
                if blocked { "bloccato".into() } else { "attivo".into() },
                azione,
            ]
        })
        .collect();
    pagina(
        "Tecnici",
        &tabella(&["Tecnico", "Ruolo", "Stato", ""], &rows),
        Some(who),
    )
}

fn sessioni(c: &Console, who: &str) -> String {
    let rows: Vec<Vec<String>> = broker(c)
        .sessions_view()
        .into_iter()
        .map(|(id, m, t, at)| {
            let hid = hex(&id);
            vec![
                esc(&hid),
                esc(&m),
                esc(&t),
                at.to_string(),
                format!(
                    "<form method=\"post\" action=\"/console/chiudi\"><input type=\"hidden\" name=\"sessione\" value=\"{hid}\"><button>Chiudi</button></form>"
                ),
            ]
        })
        .collect();
    let mut html = pagina(
        "Sessioni attive",
        &tabella(&["Sessione", "Macchina", "Tecnico", "Accettata", ""], &rows),
        Some(who),
    );
    html = html.replace(
        "<title>TERS Industry · Sessioni attive</title>",
        "<title>TERS Industry · Sessioni attive</title><meta http-equiv=\"refresh\" content=\"5\">",
    );
    html
}

fn richieste(c: &Console, who: &str) -> String {
    let rows: Vec<Vec<String>> = broker(c)
        .requests_view()
        .into_iter()
        .map(|(id, m, t, st)| vec![esc(&hex(&id)), esc(&m), esc(&t), esc(&st)])
        .collect();
    pagina(
        "Richieste",
        &tabella(&["Richiesta", "Macchina", "Tecnico", "Stato"], &rows),
        Some(who),
    )
}

fn revoche(c: &Console, who: &str) -> String {
    let now = now();
    let list = match broker(c).revocations_view(now) {
        Ok(v) => v
            .into_iter()
            .map(|s| format!("<li><code>{}</code></li>", hex(&s)))
            .collect::<String>(),
        Err(e) => format!("<li>{}</li>", esc(&e.to_string())),
    };
    let blocks = broker(c)
        .blocks_view()
        .into_iter()
        .map(|(s, r)| format!("<li>{} — {}</li>", esc(&s), esc(&r)))
        .collect::<String>();
    pagina(
        "Revoche",
        &format!(
            "<h2>Seriali revocati</h2><ul>{list}</ul>\
             <h2>Blocchi</h2><ul>{blocks}</ul>\
             <h2>Carica elenco firmato</h2>\
             <form method=\"post\" action=\"/console/carica-revoche\">\
             <p>File <code>revoche.crl</code> in esadecimale<br>\
             <textarea name=\"crl\" rows=\"4\" cols=\"72\"></textarea></p>\
             <button>Carica</button></form>"
        ),
        Some(who),
    )
}

fn quando(ts: u64) -> String {
    let secs = ts % 86_400;
    let days = (ts / 86_400) as i64;
    let (y, m, d) = civil_from_days(days);
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02} UTC",
        secs / 3600,
        (secs % 3600) / 60,
        secs % 60
    )
}

/// Data civile da giorni Unix, algoritmo di Howard Hinnant.
fn civil_from_days(days: i64) -> (i32, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y as i32, m as u32, d as u32)
}

fn registro(c: &Console, who: &str, page: usize) -> String {
    let log_path = c.dati.join("registro.log");
    let seals_path = c.dati.join("registro.firme");
    let pub_path = c.dati.join("firme-registro.pub");
    let public = crate::audit::load_seal_public(&pub_path).ok();
    let verifica = match crate::audit::verify_with_seals(&log_path, &seals_path, public.as_ref()) {
        Ok((n, _, f)) => format!("Integro: {n} eventi, {f} firme."),
        Err(e) => format!("NON integro: {e}"),
    };
    let rows: Vec<Vec<String>> = crate::audit::entries(&log_path)
        .unwrap_or_default()
        .into_iter()
        .rev()
        .take(200)
        .map(|e| vec![e.at.to_string(), esc(&e.what)])
        .collect();
    let logs = broker(c)
        .session_logs_index()
        .into_iter()
        .map(|(n, h, s)| format!("<li>{} · {} · {}</li>", esc(&n), esc(&h), esc(&s)))
        .collect::<String>();
    let aiuti = {
        let mut rows: Vec<Vec<String>> = broker(c)
            .assistances_view()
            .into_iter()
            .filter(|a| a.ended.is_none())
            .map(|a| {
                vec![
                    a.technician,
                    a.customer,
                    a.machine,
                    quando(a.started),
                    "aperta".into(),
                ]
            })
            .collect();
        rows.extend(
            broker(c)
                .assistances_closed_page(page)
                .into_iter()
                .map(|a| {
                    vec![
                        a.technician,
                        a.customer,
                        a.machine,
                        quando(a.started),
                        a.ended.map(quando).unwrap_or_else(|| "aperta".into()),
                    ]
                }),
        );
        let pages = broker(c)
            .assistances_closed_count()
            .div_ceil(crate::ASSIST_PAGE)
            .max(1);
        let nav = format!(
            "<p>Pagina {} di {pages}. <a href=\"/console/registro?pagina={}\">Precedente</a> · <a href=\"/console/registro?pagina={}\">Successiva</a></p>",
            page + 1,
            page.max(1),
            (page + 2).min(pages),
        );
        format!(
            "{}{nav}",
            tabella(&["Tecnico", "Cliente", "Macchina", "Inizio", "Fine"], &rows)
        )
    };
    pagina(
        "Registro",
        &format!(
            "<p>{}</p>\
             <p><a href=\"/console/registro/esporta\">Esporta per un controllo</a> · il registro non si modifica.</p>\
             <h2>Ultimi eventi del centralino</h2>{}\
             <h2>Assistenze (tecnico, cliente, macchina, inizio, fine)</h2>{aiuti}\
             <h2>Registri di sessione già conservati (solo impronta)</h2><ul>{logs}</ul>",
            esc(&verifica),
            tabella(&["Quando", "Evento"], &rows)
        ),
        Some(who),
    )
}

fn parse_id(s: &str) -> Option<[u8; 16]> {
    parse_hex(s)?.try_into().ok()
}

async fn corpo(req: Request<Incoming>) -> Result<Vec<u8>, Response<Full<Bytes>>> {
    Limited::new(req.into_body(), MAX_CORPO)
        .collect()
        .await
        .map(|b| b.to_bytes().to_vec())
        .map_err(|_| html(StatusCode::PAYLOAD_TOO_LARGE, "troppo grande".into(), None))
}

/// Gestisce una richiesta. Esposto per le prove.
pub async fn rispondi(
    c: &Console,
    req: Request<Incoming>,
    da: SocketAddr,
) -> Response<Full<Bytes>> {
    reload_crl(c);
    let now = now();
    let path = req.uri().path().to_owned();
    let method = req.method().clone();
    if path == "/console" && method == Method::GET {
        return match chi(c, &req, now) {
            Some(who) => {
                registra_consultazione(c, &who, "salute", now, "consultazione della salute");
                html(StatusCode::OK, salute(c, &who), None)
            }
            None => html(StatusCode::OK, login_page(c, None), None),
        };
    }
    if path == "/console/accedi" && method == Method::POST {
        if !ammetti_login(c, da.ip()) {
            return html(
                StatusCode::TOO_MANY_REQUESTS,
                login_page(c, Some("troppi tentativi")),
                None,
            );
        }
        let body = match corpo(req).await {
            Ok(b) => b,
            Err(r) => return r,
        };
        let form = parse_form(&body);
        let Some(challenge) = parse_id(campo(&form, "sfida")) else {
            return html(
                StatusCode::OK,
                login_page(c, Some("sfida non valida")),
                None,
            );
        };
        let Some(cert_bytes) = parse_hex(campo(&form, "cert")) else {
            return html(
                StatusCode::OK,
                login_page(c, Some("certificato non valido")),
                None,
            );
        };
        let Some(sig) = parse_hex(campo(&form, "firma")) else {
            return html(
                StatusCode::OK,
                login_page(c, Some("firma non valida")),
                None,
            );
        };
        let cert = match Certificate::from_bytes(&cert_bytes) {
            Ok(c) => c,
            Err(_) => {
                return html(
                    StatusCode::OK,
                    login_page(c, Some("certificato non leggibile")),
                    None,
                );
            }
        };
        // Il lucchetto va lasciato prima del `match`: la pagina di accesso lo riprende.
        let esito = broker(c).admin_login(&cert, challenge, &sig, now);
        match esito {
            Ok(who) => {
                let Ok(nonce) = ters_industry_core_crypto::random_nonce() else {
                    return html(
                        StatusCode::OK,
                        login_page(c, Some("generatore casuale non disponibile")),
                        None,
                    );
                };
                let token = hex(&nonce);
                c.sessioni.lock().unwrap_or_else(|p| p.into_inner()).insert(
                    token.clone(),
                    Accesso {
                        chi: who,
                        cert,
                        scade: now + SESSION_TTL,
                    },
                );
                let cookie = format!(
                    "ters_industry_console={token}; HttpOnly; Secure; SameSite=Strict; Path=/console"
                );
                redirect("/console", Some(&cookie))
            }
            Err(e) => html(StatusCode::OK, login_page(c, Some(&e.to_string())), None),
        }
    } else {
        let Some(who) = chi(c, &req, now) else {
            return redirect("/console", None);
        };
        match (method, path.as_str()) {
            (Method::GET, "/console/macchine") => {
                registra_consultazione(c, &who, "macchine", now, "consultazione delle macchine");
                html(StatusCode::OK, macchine(c, &who), None)
            }
            (Method::GET, "/console/tecnici") => {
                registra_consultazione(c, &who, "tecnici", now, "consultazione dei tecnici");
                html(StatusCode::OK, tecnici(c, &who), None)
            }
            (Method::GET, "/console/sessioni") => {
                registra_consultazione(c, &who, "sessioni", now, "consultazione delle sessioni");
                html(StatusCode::OK, sessioni(c, &who), None)
            }
            (Method::GET, "/console/richieste") => {
                registra_consultazione(c, &who, "richieste", now, "consultazione delle richieste");
                html(StatusCode::OK, richieste(c, &who), None)
            }
            (Method::GET, "/console/revoche") => {
                registra_consultazione(c, &who, "revoche", now, "consultazione delle revoche");
                html(StatusCode::OK, revoche(c, &who), None)
            }
            (Method::GET, "/console/registro") => {
                registra_consultazione(c, &who, "registro", now, "consultazione del registro");
                let page = req
                    .uri()
                    .query()
                    .and_then(|q| {
                        q.split('&').find_map(|p| {
                            p.strip_prefix("pagina=")
                                .and_then(|n| n.parse::<usize>().ok())
                        })
                    })
                    .unwrap_or(1)
                    .saturating_sub(1);
                html(StatusCode::OK, registro(c, &who, page), None)
            }
            (Method::GET, "/console/esci") => {
                if let Some(id) = cookie_sessione(&req) {
                    c.sessioni
                        .lock()
                        .unwrap_or_else(|p| p.into_inner())
                        .remove(&id);
                }
                broker(c).record_console(now, &who, "uscita");
                redirect(
                    "/console",
                    Some(
                        "ters_industry_console=; HttpOnly; Secure; SameSite=Strict; Path=/console; Max-Age=0",
                    ),
                )
            }
            (Method::GET, "/console/registro/esporta") => {
                let out = c.dati.join("registro-export.txt");
                match crate::audit::export(
                    &c.dati.join("registro.log"),
                    &c.dati.join("registro.firme"),
                    &out,
                ) {
                    Ok(()) => {
                        broker(c).record_console(now, &who, "esportazione del registro");
                        match std::fs::read(&out) {
                            Ok(bytes) => {
                                let mut r = Response::new(Full::new(Bytes::from(bytes)));
                                let _ = r.headers_mut().insert(
                                    "content-type",
                                    hyper::header::HeaderValue::from_static(
                                        "text/plain; charset=utf-8",
                                    ),
                                );
                                let _ = r.headers_mut().insert(
                                    "content-disposition",
                                    hyper::header::HeaderValue::from_static(
                                        "attachment; filename=\"registro-export.txt\"",
                                    ),
                                );
                                r
                            }
                            Err(e) => html(
                                StatusCode::OK,
                                pagina("Registro", &esc(&e.to_string()), Some(&who)),
                                None,
                            ),
                        }
                    }
                    Err(e) => html(
                        StatusCode::OK,
                        pagina("Registro", &esc(&e), Some(&who)),
                        None,
                    ),
                }
            }
            (Method::POST, "/console/blocca") => {
                let body = match corpo(req).await {
                    Ok(b) => b,
                    Err(r) => return r,
                };
                let form = parse_form(&body);
                let soggetto = campo(&form, "soggetto");
                let motivo = campo(&form, "motivo");
                let motivo = if motivo.is_empty() { "console" } else { motivo };
                let _ = broker(c).block(soggetto, motivo, now);
                broker(c).record_console(now, &who, &format!("blocco di {soggetto}"));
                let dest = if broker(c)
                    .technicians_view()
                    .iter()
                    .any(|(id, _, _)| id == soggetto)
                {
                    "/console/tecnici"
                } else {
                    "/console/macchine"
                };
                redirect(dest, None)
            }
            (Method::POST, "/console/sblocca") => {
                let body = match corpo(req).await {
                    Ok(b) => b,
                    Err(r) => return r,
                };
                let form = parse_form(&body);
                let soggetto = campo(&form, "soggetto").to_owned();
                let _ = broker(c).unblock(&soggetto, now);
                broker(c).record_console(now, &who, &format!("sblocco di {soggetto}"));
                let dest = if broker(c)
                    .technicians_view()
                    .iter()
                    .any(|(id, _, _)| id == &soggetto)
                {
                    "/console/tecnici"
                } else {
                    "/console/macchine"
                };
                redirect(dest, None)
            }
            (Method::POST, "/console/chiudi") => {
                let body = match corpo(req).await {
                    Ok(b) => b,
                    Err(r) => return r,
                };
                let form = parse_form(&body);
                if let Some(id) = parse_id(campo(&form, "sessione")) {
                    let _ = broker(c).admin_close_session(&id, now);
                    broker(c).record_console(now, &who, &format!("chiusura sessione {}", hex(&id)));
                }
                redirect("/console/sessioni", None)
            }
            (Method::POST, "/console/carica-cert") => {
                let body = match corpo(req).await {
                    Ok(b) => b,
                    Err(r) => return r,
                };
                let form = parse_form(&body);
                let msg = match parse_hex(campo(&form, "cert"))
                    .and_then(|b| Certificate::from_bytes(&b).ok())
                {
                    Some(cert) => {
                        let esito = broker(c).load_signed_cert(cert, now);
                        match esito {
                            Ok(s) => {
                                broker(c).record_console(
                                    now,
                                    &who,
                                    &format!("caricato certificato di {s}"),
                                );
                                format!("Caricato: {s}")
                            }
                            Err(e) => e.to_string(),
                        }
                    }
                    None => "certificato non valido".into(),
                };
                html(
                    StatusCode::OK,
                    pagina("Macchine", &format!("<p>{}</p>", esc(&msg)), Some(&who)),
                    None,
                )
            }
            (Method::POST, "/console/carica-revoche") => {
                let body = match corpo(req).await {
                    Ok(b) => b,
                    Err(r) => return r,
                };
                let form = parse_form(&body);
                let msg = match parse_hex(campo(&form, "crl"))
                    .and_then(|b| RevocationList::from_bytes(&b).ok())
                {
                    Some(crl) => match crl.to_bytes() {
                        Ok(bytes) => {
                            let esito = broker(c).load_signed_crl(crl, now);
                            match esito {
                                Ok(()) => {
                                    broker(c).record_console(
                                        now,
                                        &who,
                                        "caricato elenco di revoca firmato",
                                    );
                                    match std::fs::write(&c.crl_path, bytes) {
                                        Ok(()) => "Elenco di revoca caricato.".into(),
                                        Err(e) => format!(
                                            "Elenco di revoca caricato e conservato nell'archivio, ma {} non è stato aggiornato: {e}",
                                            c.crl_path.display()
                                        ),
                                    }
                                }
                                Err(e) => e.to_string(),
                            }
                        }
                        Err(e) => e.to_string(),
                    },
                    None => "elenco non valido".into(),
                };
                html(
                    StatusCode::OK,
                    pagina("Revoche", &format!("<p>{}</p>", esc(&msg)), Some(&who)),
                    None,
                )
            }
            _ => html(
                StatusCode::NOT_FOUND,
                pagina("Console", "<p>Pagina sconosciuta.</p>", Some(&who)),
                None,
            ),
        }
    }
}

/// Serve la console. Solo HTTPS: senza certificato non parte.
pub async fn serve(
    listener: TcpListener,
    tls: TlsAcceptor,
    console: Arc<Console>,
) -> Result<(), String> {
    let posti = Arc::new(Semaphore::new(MAX_CONNESSIONI));
    loop {
        let Ok((tcp, da)) = listener.accept().await else {
            tokio::time::sleep(Duration::from_millis(50)).await;
            continue;
        };
        let Ok(posto) = posti.clone().try_acquire_owned() else {
            continue;
        };
        let console = console.clone();
        let tls = tls.clone();
        tokio::spawn(async move {
            let _posto = posto;
            let servizio = hyper::service::service_fn(move |r| {
                let console = console.clone();
                async move { Ok::<_, Infallible>(rispondi(&console, r, da).await) }
            });
            let mut http = hyper::server::conn::http1::Builder::new();
            http.timer(TokioTimer::new())
                .header_read_timeout(Duration::from_secs(10))
                .max_buf_size(32 * 1024);
            let Ok(Ok(s)) = tokio::time::timeout(Duration::from_secs(10), tls.accept(tcp)).await
            else {
                return;
            };
            let _ = tokio::time::timeout(
                Duration::from_secs(60),
                http.serve_connection(TokioIo::new(s), servizio),
            )
            .await;
        });
    }
}
