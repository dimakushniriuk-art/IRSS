//! Lettura del codice di assistenza da un file immagine (PNG, JPEG, …).
//! Resta nel repository fino alla fase 7; la finestra usa il codice breve.
#![allow(dead_code)]

use std::path::Path;

/// Legge il primo QR trovato nell'immagine. `None` se non c'è un QR leggibile.
pub fn decode_file(path: &Path) -> Result<String, String> {
    let img = image::open(path).map_err(|e| format!("cannot read image: {e}"))?;
    let luma = img.to_luma8();
    let mut prepared = rqrr::PreparedImage::prepare(luma);
    let grids = prepared.detect_grids();
    for g in grids {
        if let Ok((_meta, content)) = g.decode()
            && !content.is_empty()
        {
            return Ok(content);
        }
    }
    Err("no TERS Industry QR code found in the image".into())
}

/// Apre la finestra per scegliere un'immagine e ne legge il QR.
pub fn pick_and_decode() -> Result<String, String> {
    let Some(path) = rfd::FileDialog::new()
        .add_filter("Image", &["png", "jpg", "jpeg", "bmp", "gif"])
        .pick_file()
    else {
        return Err("no image selected".into());
    };
    decode_file(&path)
}
