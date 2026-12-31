//! Lo schermo del cliente sulla scheda video: si carica solo la parte cambiata
//! e, quando le misure lo permettono, un punto del cliente è un punto qui.

use eframe::egui::{self, ColorImage, Rect, TextureFilter, TextureOptions, Vec2};
use ters_industry_screen::{Decoder, Frame, Rettangolo};

/// Quanto si può restare sotto lo spazio disponibile pur di avere punti esatti.
const TOLLERANZA: f32 = 0.08;

/// Filtro per la grandezza mostrata. Sotto la metà servono le copie ridotte,
/// altrimenti spariscono le righe sottili; sopra renderebbero i testi molli.
fn filtro(scala: f32) -> TextureOptions {
    let o = TextureOptions::LINEAR;
    if scala < 0.5 {
        o.with_mipmap_mode(Some(TextureFilter::Linear))
    } else {
        o
    }
}

fn ritaglio(f: &Frame, (x, y, w, h): Rettangolo) -> Option<ColorImage> {
    let (x, y, w, h) = (x as usize, y as usize, w as usize, h as usize);
    let passo = f.width as usize * 4;
    let mut punti = Vec::with_capacity(w * h);
    for riga in f.rgba.chunks_exact(passo).skip(y).take(h) {
        let pezzo = riga.get(x * 4..(x + w) * 4)?;
        punti.extend(
            pezzo
                .as_chunks::<4>()
                .0
                .iter()
                .map(|p| egui::Color32::from_rgb(p[0], p[1], p[2])),
        );
    }
    (punti.len() == w * h).then(|| ColorImage::new([w, h], punti))
}

/// Porta sulla scheda video ciò che è cambiato.
pub(super) fn aggiorna(
    ctx: &egui::Context,
    tex: &mut Option<egui::TextureHandle>,
    decoder: &mut Decoder,
    ridotta: bool,
) {
    let sporco = decoder.prendi_sporco();
    let Some(f) = decoder.frame() else { return };
    let opzioni = filtro(if ridotta { 0.0 } else { 1.0 });
    let intero = (0, 0, f.width, f.height);
    let misura = [f.width as usize, f.height as usize];
    match tex {
        Some(t) if t.resolution() == misura => {
            let Some(r) = sporco else { return };
            if let Some(img) = ritaglio(f, r) {
                if r == intero {
                    t.set(img, opzioni);
                } else {
                    t.set_partial([r.0 as usize, r.1 as usize], img, opzioni);
                }
            }
        }
        _ => {
            if let Some(img) = ritaglio(f, intero) {
                *tex = Some(ctx.load_texture("schermo", img, opzioni));
            }
        }
    }
}

/// Vero se l'immagine è mostrata a meno di metà della sua grandezza.
pub(super) fn ridotta(r: Rect, img: Vec2, ppp: f32) -> bool {
    img.x > 0.0 && r.width() * ppp / img.x < 0.5
}

/// Grandezza in punti della finestra per mostrare l'immagine punto per punto.
pub(super) fn vera(img: Vec2, ppp: f32) -> Vec2 {
    img / ppp.max(0.1)
}

/// Aggancia il riquadro ai punti dello schermo; se la scala è quasi 1 la fa
/// diventare proprio 1, così i testi sono identici a quelli del cliente.
pub(super) fn aggancia(r: Rect, img: Vec2, ppp: f32) -> Rect {
    if img.x <= 0.0 || img.y <= 0.0 || ppp <= 0.0 {
        return r;
    }
    let scala = r.width() * ppp / img.x;
    let misura = if (1.0..=1.0 + TOLLERANZA).contains(&(scala + 1e-3)) {
        img
    } else {
        (r.size() * ppp).round()
    };
    let da = (r.center().to_vec2() * ppp - misura * 0.5).round();
    Rect::from_min_size((da / ppp).to_pos2(), misura / ppp)
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{pos2, vec2};

    #[test]
    fn quasi_uno_diventa_uno_e_cade_sui_punti() {
        for ppp in [1.0, 1.25, 1.5] {
            let img = vec2(1366.0, 768.0);
            let r = Rect::from_center_size(pos2(700.3, 400.7), img * 1.05 / ppp);
            let a = aggancia(r, img, ppp);
            assert!((a.width() * ppp - img.x).abs() < 0.01);
            assert!((a.height() * ppp - img.y).abs() < 0.01);
            let da = a.min.to_vec2() * ppp;
            assert!((da - da.round()).length() < 0.01);
        }
    }

    #[test]
    fn le_altre_scale_restano() {
        let img = vec2(1920.0, 1080.0);
        for k in [0.4, 0.75, 0.97, 1.3] {
            let r = Rect::from_center_size(pos2(500.0, 300.0), img * k);
            assert!((aggancia(r, img, 1.0).width() - r.width()).abs() <= 1.0);
        }
        assert!(ridotta(
            Rect::from_min_size(pos2(0.0, 0.0), img * 0.4),
            img,
            1.0
        ));
        assert!(!ridotta(
            Rect::from_min_size(pos2(0.0, 0.0), img * 0.4),
            img,
            1.5
        ));
    }

    #[test]
    fn si_carica_solo_la_parte_chiesta() {
        let mut f = Frame::black(8, 4);
        f.rgba[(2 * 8 + 3) * 4] = 9;
        let i = ritaglio(&f, (3, 2, 2, 1));
        assert!(i.is_some_and(|i| i.resolution() == [2, 1] && i.pixels()[0].r() == 9));
        assert!(ritaglio(&f, (7, 0, 4, 1)).is_none());
        assert!(ritaglio(&f, (0, 3, 1, 4)).is_none());
    }
}
