//! Immagine QR del codice di assistenza, disegnata dal programma del cliente.
//!
//! Il contenuto è la forma QR del codice (base45, solo caratteri del modo
//! alfanumerico del QR: immagine più piccola e più facile da leggere).
//! Generatore: crate `qrcodegen` (MIT, Project Nayuki), nessun codice C.

use eframe::egui;
use qrcodegen::{QrCode, QrCodeEcc};

/// Moduli bianchi attorno al codice (margine richiesto dallo standard).
pub const QUIET: usize = 4;

/// Matrice del QR: `true` = modulo nero. Lato in moduli, margine compreso.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QrMatrix {
    /// Lato in moduli (margine compreso).
    pub side: usize,
    /// Moduli riga per riga.
    pub dark: Vec<bool>,
}

impl QrMatrix {
    /// Codifica il testo con correzione d'errore media (15%): resta leggibile
    /// anche da una foto dello schermo un po' sfocata o con riflessi.
    pub fn encode(text: &str) -> Result<Self, String> {
        let qr = QrCode::encode_text(text, QrCodeEcc::Medium)
            .map_err(|_| "codice troppo lungo per un QR".to_string())?;
        let n = usize::try_from(qr.size()).map_err(|_| "QR non valido".to_string())?;
        let side = n + 2 * QUIET;
        let mut dark = vec![false; side * side];
        for y in 0..n {
            for x in 0..n {
                // Dentro i limiti: x, y < size, che è un i32 positivo.
                let on = qr.get_module(x as i32, y as i32);
                dark[(y + QUIET) * side + x + QUIET] = on;
            }
        }
        Ok(QrMatrix { side, dark })
    }

    /// Immagine con `scale` pixel per modulo (nero su bianco).
    pub fn image(&self, scale: usize) -> egui::ColorImage {
        let px = self.side * scale;
        let mut pixels = vec![egui::Color32::WHITE; px * px];
        for y in 0..px {
            for x in 0..px {
                if self.dark[(y / scale) * self.side + x / scale] {
                    pixels[y * px + x] = egui::Color32::BLACK;
                }
            }
        }
        egui::ColorImage::new([px, px], pixels)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn codice_vero_in_un_qr_leggibile() {
        // Un codice di assistenza in forma QR (base45) è sui 160-200 caratteri.
        let text = "6BF:Q8$-GRR0%2N:.6$SKZB86AGOF8K9I9QO7YI4P9JPJ6O7QP6N+1Q-HM:2Y-A Z2L*UB2E/F1-75*$2JBRD39 R8:/K*-S7M9C/8O 4C1C3:XAV3LH0GO7R:2MJ1/ZKL00";
        let m = QrMatrix::encode(text).unwrap();
        // Versione piccola (al massimo la 10: 57 moduli): leggibile da lontano.
        assert!(m.side <= 57 + 2 * QUIET, "lato {}", m.side);
        // Margine bianco intatto e i tre quadrati d'angolo presenti.
        assert!((0..m.side).all(|i| !m.dark[i] && !m.dark[i * m.side]));
        let at = |x: usize, y: usize| m.dark[(y + QUIET) * m.side + x + QUIET];
        let n = m.side - 2 * QUIET;
        for (x, y) in [(0, 0), (n - 7, 0), (0, n - 7)] {
            assert!(at(x, y) && at(x + 6, y) && at(x, y + 6) && at(x + 6, y + 6));
            assert!(!at(x + 1, y + 1) && at(x + 3, y + 3));
        }
        let img = m.image(4);
        assert_eq!(img.resolution(), [m.side * 4, m.side * 4]);
        assert_eq!(img.pixels()[0], egui::Color32::WHITE);
    }

    #[test]
    fn testo_troppo_lungo_rifiutato() {
        assert!(QrMatrix::encode(&"A".repeat(5000)).is_err());
    }
}
