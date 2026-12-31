//! Marchio TERS Industry dal kit 2.0: icone delle finestre, simbolo, PDF.

use egui::{Rect, TextureHandle, TextureOptions, Ui, Vec2, pos2};

/// Quale programma: le icone hanno due colori.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Programma {
    /// Programma del cliente: icona blu.
    Cliente,
    /// Tecnico, server e strumenti dell'azienda: icona nera.
    Azienda,
}

/// Logo orizzontale per fondo chiaro, per il rapporto PDF.
pub const ORIZZONTALE: &[u8] = include_bytes!("../assets/orizzontale-chiaro.png");
/// Larghezza diviso altezza del file [`ORIZZONTALE`].
pub const ORIZZONTALE_RAPPORTO: f32 = 1600.0 / 293.0;

const SIMBOLO_CHIARO: &[u8] = include_bytes!("../assets/simbolo-chiaro.png");
const SIMBOLO_SCURO: &[u8] = include_bytes!("../assets/simbolo-scuro.png");

/// Icona della finestra e della barra delle applicazioni.
pub fn icona_finestra(p: Programma) -> egui::IconData {
    let png: &[u8] = match p {
        Programma::Cliente => include_bytes!("../assets/cliente-256.png"),
        Programma::Azienda => include_bytes!("../assets/tecnico-256.png"),
    };
    match image::load_from_memory(png) {
        Ok(i) => {
            let i = i.to_rgba8();
            let (width, height) = i.dimensions();
            egui::IconData {
                rgba: i.into_raw(),
                width,
                height,
            }
        }
        // Senza icona la finestra si apre lo stesso.
        Err(_) => egui::IconData::default(),
    }
}

fn texture(ctx: &egui::Context) -> Option<TextureHandle> {
    let scuro = crate::theme::is_dark();
    let id = egui::Id::unique(("marchio-simbolo", scuro));
    if let Some(t) = ctx.data(|d| d.get_temp::<TextureHandle>(id)) {
        return Some(t);
    }
    let png = if scuro { SIMBOLO_SCURO } else { SIMBOLO_CHIARO };
    let i = image::load_from_memory(png).ok()?.to_rgba8();
    let lati = [i.width() as usize, i.height() as usize];
    let img = egui::ColorImage::from_rgba_unmultiplied(lati, i.as_raw());
    let opzioni = TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear));
    let t = ctx.load_texture("marchio-simbolo", img, opzioni);
    ctx.data_mut(|d| d.insert_temp(id, t.clone()));
    Some(t)
}

/// Disegna il simbolo nel riquadro, nella versione giusta per il tema.
pub fn dipingi_simbolo(ui: &Ui, rect: Rect) {
    if let Some(t) = texture(ui.ctx()) {
        ui.painter().image(
            t.id(),
            rect,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );
    }
}

/// Simbolo in linea con il testo.
pub fn simbolo(ui: &mut Ui, lato: f32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(lato), egui::Sense::hover());
    dipingi_simbolo(ui, rect);
    resp
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_immagini_del_marchio_si_aprono() {
        let blu = icona_finestra(Programma::Cliente);
        let nera = icona_finestra(Programma::Azienda);
        assert_eq!((blu.width, blu.height), (256, 256));
        assert_eq!((nera.width, nera.height), (256, 256));
        assert_ne!(blu.rgba, nera.rgba, "le due icone devono essere diverse");
        for png in [SIMBOLO_CHIARO, SIMBOLO_SCURO, ORIZZONTALE] {
            assert!(image::load_from_memory(png).is_ok());
        }
        let Ok(l) = image::load_from_memory(ORIZZONTALE) else {
            return;
        };
        let r = l.width() as f32 / l.height() as f32;
        assert!((r - ORIZZONTALE_RAPPORTO).abs() < 0.001);
    }
}
