//! Lettura del codice di assistenza da un file immagine (PNG, JPEG, …).
//! La finestra del tecnico apre l'immagine e mette il testo nel campo.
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

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use image::{GrayImage, Luma};

    fn png_qr(text: &str, path: &Path) {
        let qr = qrcodegen::QrCode::encode_text(text, qrcodegen::QrCodeEcc::Medium).unwrap();
        let n = qr.size() as u32;
        let quiet = 4u32;
        let scale = 8u32;
        let side = (n + quiet * 2) * scale;
        let mut img = GrayImage::from_pixel(side, side, Luma([255]));
        for y in 0..n {
            for x in 0..n {
                if qr.get_module(x as i32, y as i32) {
                    for dy in 0..scale {
                        for dx in 0..scale {
                            img.put_pixel(
                                (x + quiet) * scale + dx,
                                (y + quiet) * scale + dy,
                                Luma([0]),
                            );
                        }
                    }
                }
            }
        }
        img.save(path).unwrap();
    }

    #[test]
    fn qr_valido_e_immagine_senza_qr() {
        let dir = tempfile::tempdir().unwrap();
        let good = dir.path().join("qr.png");
        png_qr("K7M4-X9PR", &good);
        assert_eq!(decode_file(&good).unwrap(), "K7M4-X9PR");
        let blank = dir.path().join("blank.png");
        GrayImage::from_pixel(64, 64, Luma([255]))
            .save(&blank)
            .unwrap();
        assert!(decode_file(&blank).is_err());
    }
}
