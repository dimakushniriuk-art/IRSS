//! Aiuti per parlare con il centralino dai programmi del tecnico e del cliente.

use crate::ApiClient;
use irss_core_crypto::{Domain, Signer};
use irss_proto::{ApiRequest, ApiResponse, Certificate};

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
