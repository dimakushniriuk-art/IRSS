//! Segni del tecnico: gli stessi disegni sul suo schermo e su quello del cliente.

use egui::{Align2, Color32, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, pos2, vec2};
use std::f32::consts::PI;
use ters_industry_chat::{Forma, Segno};

use crate::forma::forte;

/// Colori dei segni, leggibili su uno schermo chiaro o scuro.
pub const COLORI: [(Color32, &str); 5] = [
    (Color32::from_rgb(0x2f, 0x7d, 0xff), "Blue"),
    (Color32::from_rgb(0xff, 0x51, 0x47), "Red"),
    (Color32::from_rgb(0xff, 0xcf, 0x33), "Yellow"),
    (Color32::from_rgb(0x35, 0xbc, 0xff), "Light blue"),
    (Color32::WHITE, "White"),
];

/// Colore di un segno; un indice sconosciuto vale il primo.
pub fn colore(i: u8) -> Color32 {
    COLORI.get(usize::from(i)).unwrap_or(&COLORI[0]).0
}

/// Punto del segno dentro il riquadro dello schermo.
pub fn punto(r: Rect, p: [u16; 2]) -> Pos2 {
    pos2(
        r.left() + f32::from(p[0]) / 65535.0 * r.width(),
        r.top() + f32::from(p[1]) / 65535.0 * r.height(),
    )
}

/// Il contrario di [`punto`].
pub fn da_punto(r: Rect, p: Pos2) -> [u16; 2] {
    let k = |v: f32, d: f32| ((v / d.max(1.0)).clamp(0.0, 1.0) * 65535.0).round() as u16;
    [k(p.x - r.left(), r.width()), k(p.y - r.top(), r.height())]
}

/// Riquadro che contiene il segno, per sceglierlo.
pub fn riquadro(s: &Segno, r: Rect) -> Rect {
    let mut q = Rect::NOTHING;
    for p in &s.punti {
        q.extend_with(punto(r, *p));
    }
    match s.forma {
        Forma::Testo => {
            q.max += vec2(s.testo.chars().count() as f32 * 11.0, 22.0);
        }
        Forma::Numero => q = q.expand(15.0),
        _ => {}
    }
    q.expand(7.0)
}

/// Disegna un segno. `t` è il tempo, per il respiro degli archi; `None`: fermi.
pub fn dipingi(p: &Painter, r: Rect, s: &Segno, t: Option<f32>) {
    let c = colore(s.colore);
    let pts: Vec<Pos2> = s.punti.iter().map(|q| punto(r, *q)).collect();
    let (Some(a), Some(b)) = (pts.first().copied(), pts.last().copied()) else {
        return;
    };
    let k = (r.width() / 1200.0).clamp(0.7, 1.6);
    let sotto = Stroke::new(6.5 * k, Color32::from_rgba_unmultiplied(16, 24, 31, 130));
    let sopra = Stroke::new(3.5 * k, c);
    let linea = |v: Vec<Pos2>, chiusa: bool| {
        for s in [sotto, sopra] {
            p.add(if chiusa {
                Shape::closed_line(v.clone(), s)
            } else {
                Shape::line(v.clone(), s)
            });
        }
    };
    match s.forma {
        Forma::Archi => archi(p, Rect::from_two_pos(a, b), c, 3.6 * k, t),
        Forma::Freccia => {
            let d = b - a;
            let g = d.y.atan2(d.x);
            let punta = |x: f32| b - vec2((g + x).cos(), (g + x).sin()) * 22.0 * k;
            linea(vec![a, b], false);
            linea(vec![punta(0.5), b, punta(-0.5)], false);
        }
        Forma::Riquadro => {
            let q = Rect::from_two_pos(a, b);
            for s in [sotto, sopra] {
                p.rect_stroke(q, 3.0, s, StrokeKind::Middle);
            }
        }
        Forma::Ovale => {
            let q = Rect::from_two_pos(a, b);
            let v = (0..48)
                .map(|i| {
                    let x = i as f32 / 48.0 * 2.0 * PI;
                    q.center() + vec2(x.cos() * q.width() / 2.0, x.sin() * q.height() / 2.0)
                })
                .collect();
            linea(v, true);
        }
        Forma::Penna => linea(pts, false),
        Forma::Testo => {
            let f = forte(20.0 * k);
            for d in [
                vec2(-1.5, 0.0),
                vec2(1.5, 0.0),
                vec2(0.0, -1.5),
                vec2(0.0, 1.5),
            ] {
                p.text(
                    a + d,
                    Align2::LEFT_TOP,
                    &s.testo,
                    f.clone(),
                    Color32::from_rgb(16, 24, 31),
                );
            }
            p.text(a, Align2::LEFT_TOP, &s.testo, f, c);
        }
        Forma::Numero => {
            p.circle_filled(
                a,
                15.5 * k,
                Color32::from_rgba_unmultiplied(16, 24, 31, 130),
            );
            p.circle_filled(a, 14.0 * k, c);
            p.text(
                a,
                Align2::CENTER_CENTER,
                &s.testo,
                forte(17.0 * k),
                crate::theme::on_fill(c),
            );
        }
    }
}

/// I due archi del marchio attorno a ciò che si indica. Si aprono e si
/// chiudono in prospettiva, come due porte.
pub fn archi(p: &Painter, q: Rect, c: Color32, w: f32, t: Option<f32>) {
    let apre = t.map_or(0.0, |t| (0.5 - 0.5 * (t * 2.0 * PI / 1.8).cos()) * 0.75);
    let ry = q.height() / 2.0;
    let rx = ry.min(q.width() / 2.0);
    for lato in [-1.0_f32, 1.0] {
        let orlo = if lato < 0.0 { q.left() } else { q.right() } + lato * apre * 7.0;
        let v: Vec<Pos2> = (0..=28)
            .map(|i| {
                let a = -PI / 2.0 + i as f32 / 28.0 * PI;
                // Il bordo esterno gira verso chi guarda: più grande e più stretto.
                let z = a.cos() * apre * 0.5;
                let f = 1.0 + z * 0.35;
                pos2(
                    orlo - lato * rx + lato * rx * a.cos() * (1.0 - apre * 0.35),
                    q.center().y + a.sin() * ry * f,
                )
            })
            .collect();
        for s in [Stroke::new(w * 2.0, Color32::WHITE), Stroke::new(w, c)] {
            for e in [v[0], v[v.len() - 1]] {
                p.circle_filled(e, s.width / 2.0, s.color);
            }
            p.add(Shape::line(v.clone(), s));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn andata_e_ritorno_dei_punti() {
        let r = Rect::from_min_size(pos2(10.0, 20.0), vec2(1000.0, 500.0));
        let p = pos2(510.0, 270.0);
        assert!(punto(r, da_punto(r, p)).distance(p) < 0.05);
        assert_eq!(da_punto(r, pos2(-50.0, 9999.0)), [0, 65535]);
        assert_eq!(colore(200), COLORI[0].0);
    }
}
