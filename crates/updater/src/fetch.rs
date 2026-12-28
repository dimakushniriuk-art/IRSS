//! Scarica un aggiornamento dal centralino e lo verifica prima di tenerlo.

use crate::{FileEntry, Install, Manifest, Policy, UpdateError};
use std::path::Path;
use std::time::Duration;
use ters_industry_core_crypto::sha256;
use ters_industry_proto::{ApiRequest, ApiResponse};
use ters_industry_transport::ApiClient;
use ters_industry_transport::client_api::call;

/// Pausa tra due richieste: il centralino chiude chi ne fa più di 20 al secondo,
/// e un programma intero ne chiede centinaia.
const PACE: Duration = Duration::from_millis(60);

/// Scarica un file a pezzi, non oltre la dimensione firmata nel manifesto.
pub async fn download(
    api: &mut ApiClient,
    component: &str,
    file: &FileEntry,
) -> Result<Vec<u8>, String> {
    let mut data = Vec::new();
    loop {
        tokio::time::sleep(PACE).await;
        let req = ApiRequest::FetchUpdateFile {
            component: component.into(),
            name: file.name.clone(),
            offset: data.len() as u64,
        };
        match call(api, &req).await? {
            ApiResponse::UpdateChunk { data: chunk, last } => {
                let stuck = chunk.is_empty() && !last;
                data.extend(chunk);
                if stuck || data.len() as u64 > file.size {
                    return Err(format!("{}: diverso dal manifesto", file.name));
                }
                if last {
                    return Ok(data);
                }
            }
            other => return Err(format!("risposta inattesa: {other:?}")),
        }
    }
}

/// Scrive i file già scaricati in `dest`, dopo aver aperto il manifesto firmato.
pub fn save_verified(
    manifest_bytes: &[u8],
    files: &[(String, Vec<u8>)],
    dest: &Path,
    policy: &Policy,
) -> Result<Manifest, UpdateError> {
    let m = Manifest::open(manifest_bytes, &policy.key)?;
    if m.product != "TERS Industry" {
        return Err(UpdateError::Mismatch("product"));
    }
    if m.component != policy.component {
        return Err(UpdateError::Mismatch("component"));
    }
    if m.channel != policy.channel {
        return Err(UpdateError::Mismatch("channel"));
    }
    std::fs::create_dir_all(dest).map_err(|e| UpdateError::Io(e.to_string()))?;
    std::fs::write(dest.join("manifesto.ters-industry"), manifest_bytes)
        .map_err(|e| UpdateError::Io(e.to_string()))?;
    for f in &m.files {
        let Some((_, data)) = files.iter().find(|(n, _)| n == &f.name) else {
            return Err(UpdateError::BadFile(f.name.clone()));
        };
        if data.len() as u64 != f.size || sha256(data).as_slice() != f.sha256.as_slice() {
            return Err(UpdateError::BadFile(f.name.clone()));
        }
        std::fs::write(dest.join(&f.name), data).map_err(|e| UpdateError::Io(e.to_string()))?;
    }
    Ok(m)
}

/// Applica un aggiornamento già scaricato e verificato.
pub fn apply_saved(
    dir: &Path,
    install: &Install,
    policy: &Policy,
    now: u64,
) -> Result<Manifest, UpdateError> {
    let manifest = std::fs::read(dir.join("manifesto.ters-industry"))
        .map_err(|e| UpdateError::Io(e.to_string()))?;
    install.apply(&manifest, dir, policy, now)
}
