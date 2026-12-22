//! Aiuti per parlare con il centralino dai programmi del tecnico e del cliente.

use crate::ApiClient;
use irss_core_crypto::{Domain, Signer};
use irss_proto::{ApiRequest, ApiResponse, Certificate};

/// Battito a sessione aperta. `Ok(None)` se la sessione può continuare;
/// `Ok(Some(motivo))` se il centralino l'ha chiusa.
pub async fn session_pulse(
    api: &mut ApiClient,
    token: [u8; 16],
    session_id: [u8; 16],
) -> Result<Option<String>, String> {
    match call(api, &ApiRequest::SessionPulse { token, session_id }).await? {
        ApiResponse::SessionPulse { open: true, .. } => Ok(None),
        ApiResponse::SessionPulse {
            open: false,
            reason,
        } => Ok(Some(reason)),
        _ => Err("risposta inattesa del centralino".into()),
    }
}

/// Invia una richiesta e restituisce la risposta; gli errori del centralino
/// diventano `Err` con il motivo.
pub async fn call(api: &mut ApiClient, req: &ApiRequest) -> Result<ApiResponse, String> {
    let bytes = req.to_bytes().map_err(|e| e.to_string())?;
    let resp = api.call(&bytes).await.map_err(|e| e.to_string())?;
    match ApiResponse::from_bytes(&resp).map_err(|e| e.to_string())? {
        ApiResponse::Error(e) => Err(e),
        other => Ok(other),
    }
}

/// Login con certificato e chiave. Restituisce token, nome verificato e
/// differenza tra l'orologio del server e quello locale (secondi).
pub async fn login(
    api: &mut ApiClient,
    cert: &Certificate,
    key: &(dyn Signer + Sync),
    local_now: u64,
) -> Result<([u8; 16], String, i64), String> {
    let ApiResponse::Challenge {
        challenge,
        server_time,
    } = call(api, &ApiRequest::Challenge).await?
    else {
        return Err("risposta inattesa del centralino".into());
    };
    let sig = key
        .sign(Domain::TechLogin, &challenge)
        .map_err(|e| e.to_string())?;
    let cert = cert.to_bytes().map_err(|e| e.to_string())?;
    match call(
        api,
        &ApiRequest::Login {
            cert,
            challenge,
            sig,
        },
    )
    .await?
    {
        ApiResponse::LoggedIn { token, subject } => {
            let offset =
                i64::try_from(server_time).unwrap_or(0) - i64::try_from(local_now).unwrap_or(0);
            Ok((token, subject, offset))
        }
        _ => Err("risposta inattesa del centralino".into()),
    }
}

/// Ora locale corretta con la differenza dal server.
pub fn server_now(offset: i64) -> u64 {
    let local = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    u64::try_from(i64::try_from(local).unwrap_or(0) + offset).unwrap_or(local)
}

/// Consegna un registro chiuso: in un messaggio solo se è piccolo, altrimenti
/// a pezzi di [`irss_proto::api::LOG_PART`] byte.
pub async fn upload_log(
    api: &mut ApiClient,
    token: [u8; 16],
    bytes: Vec<u8>,
) -> Result<ApiResponse, String> {
    let part = irss_proto::api::LOG_PART;
    if bytes.len() <= part {
        return call(api, &ApiRequest::UploadLog { token, log: bytes }).await;
    }
    let total = bytes.len() as u64;
    let mut offset = 0usize;
    loop {
        let end = (offset + part).min(bytes.len());
        let r = call(
            api,
            &ApiRequest::UploadLogPart {
                token,
                offset: offset as u64,
                total,
                data: bytes[offset..end].to_vec(),
            },
        )
        .await?;
        match r {
            ApiResponse::LogPart(next) if next == end as u64 && end < bytes.len() => offset = end,
            other => return Ok(other),
        }
    }
}

/// Consegna al centralino i registri di sessione chiusi che aspettano in
/// `dir` (`*.irsslog`). Quelli consegnati, o che il centralino ha già,
/// passano in `dir/consegnati/`. Restituisce un messaggio per ciascuno.
pub async fn send_pending_logs(
    api: &mut ApiClient,
    token: [u8; 16],
    dir: &std::path::Path,
) -> Vec<String> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return out;
    };
    let mut files: Vec<_> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "irsslog"))
        .collect();
    files.sort();
    for p in files {
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let Ok(bytes) = std::fs::read(&p) else {
            continue;
        };
        let done = match upload_log(api, token, bytes).await {
            Ok(ApiResponse::LogStored(h)) => {
                out.push(format!(
                    "Registro di sessione consegnato al centralino: {name} (SHA-256 {})",
                    irss_core_crypto::hex(&h)
                ));
                true
            }
            Ok(_) => {
                out.push(format!("Registro {name}: risposta inattesa del centralino"));
                false
            }
            Err(e) if e.contains("already stored") => true,
            Err(e) => {
                out.push(format!(
                    "Registro {name} non consegnato ({e}): riprovo al prossimo avvio"
                ));
                false
            }
        };
        if done {
            let sent = dir.join("consegnati");
            if std::fs::create_dir_all(&sent).is_ok() {
                let _ = std::fs::rename(&p, sent.join(&name));
            }
        }
    }
    out
}
