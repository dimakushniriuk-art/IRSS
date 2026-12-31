//! Pezzi comuni dell'interfaccia: icone a tratto, pulsanti, scelta tra due
//! voci, finestre libere, linguette sul bordo, avvisi. Stessa grandezza e
//! stessi raggi ovunque.

use egui::{
    Align2, Color32, CornerRadius, FontFamily, FontId, Painter, Pos2, Rect, Response, Sense, Shape,
    Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};
use std::f32::consts::{PI, TAU};

use crate::lingua::t;
use crate::{BOLD, MEDIO, aspetto, theme};

/// Icone: tratti su una griglia di 24 unità.
pub mod icone {
    #![allow(missing_docs)]
    pub const CHAT: &str =
        "M4 4h16q1.5 0 1.5 1.5v10q0 1.5 -1.5 1.5H10l-5 4v-4H4q-1.5 0 -1.5 -1.5v-10Q2.5 4 4 4Z";
    pub const INDICA: &str = "M9 5a7.5 7.5 0 0 0 0 14M15 5a7.5 7.5 0 0 1 0 14M12 11.9v.2";
    pub const TELEFONO: &str =
        "M7 1.5h10a2 2 0 0 1 2 2v17a2 2 0 0 1 -2 2H7a2 2 0 0 1 -2 -2v-17a2 2 0 0 1 2 -2ZM11 20h2";
    pub const FILE: &str = "M12 15V4M8 8l4 -4 4 4M4 15v3q0 2 2 2h12q2 0 2 -2v-3";
    pub const REC: &str = "M19.5 12a7.5 7.5 0 1 1 -15 0 7.5 7.5 0 1 1 15 0M14.5 12a2.5 2.5 0 1 1 -5 0 2.5 2.5 0 1 1 5 0";
    pub const MOVIMENTO: &str = "M12 3v18M12 3L8.5 6.5M12 3l3.5 3.5M12 21l-3.5 -3.5M12 21l3.5 -3.5";
    pub const ALTRO: &str = "M5 11.5v1M12 11.5v1M19 11.5v1";
    pub const PIU: &str = "M5 12h14M12 5v14";
    pub const SU: &str = "M6 15l6 -6 6 6";
    pub const GIU: &str = "M6 9l6 6 6 -6";
    pub const SINISTRA: &str = "M15 5l-7 7 7 7";
    pub const DESTRA: &str = "M9 5l7 7 -7 7";
    pub const FUORI: &str = "M14 4h6v6M20 4l-9 9M18 14v6H4V6h6";
    pub const RIDUCI: &str = "M5 13h14";
    pub const INGRANDISCI: &str = "M14 4h6v6M10 20H4v-6M20 4l-7 7M4 20l7 -7";
    pub const FOTO: &str = "M3 7h4l2 -3h6l2 3h4v13H3ZM16 13a4 4 0 1 1 -8 0 4 4 0 1 1 8 0";
    pub const MICROFONO: &str = "M9 6a3 3 0 0 1 6 0v6a3 3 0 0 1 -6 0ZM5 11a7 7 0 0 0 14 0M12 18v4";
    pub const MUTO: &str =
        "M9 6a3 3 0 0 1 6 0v6a3 3 0 0 1 -6 0ZM5 11a7 7 0 0 0 14 0M12 18v4M3 3l18 18";
    pub const SCHERMO: &str = "M2 4h20v13H2ZM12 17v4M8 21h8";
    pub const CHIUDI: &str = "M5 5l14 14M19 5L5 19";
    pub const SCEGLI: &str = "M4 3l16 9 -7 1 -3 8Z";
    pub const ARCHI: &str = "M9 5a7.5 7.5 0 0 0 0 14M15 5a7.5 7.5 0 0 1 0 14";
    pub const FRECCIA: &str = "M4 20L20 4M9 4h11v11";
    pub const RIQUADRO: &str = "M3 5h18v14H3Z";
    pub const OVALE: &str = "M22 12a10 8 0 1 1 -20 0 10 8 0 1 1 20 0Z";
    pub const PENNA: &str = "M3 17c4 -12 7 -12 7 -4s4 8 11 -6";
    pub const TESTO: &str = "M5 8V4h14v4M12 4v16M9 20h6";
    pub const NUMERO: &str = "M22 12a10 10 0 1 1 -20 0 10 10 0 1 1 20 0ZM10 9l2.5 -2v10";
    pub const SPUNTA: &str = "M5 12l5 5L19 7";
    pub const QR: &str =
        "M4 4h6v6H4ZM14 4h6v6h-6ZM4 14h6v6H4ZM14 14h2M18 14h2M14 18h2M18 20h2M16 16h2";
    pub const LUCCHETTO: &str = "M6 10h12v10H6ZM8.5 10V7a3.5 3.5 0 0 1 7 0v3";
    pub const COPIA: &str = "M8 8h12v12H8ZM4 16V4h12";
}

fn arco_svg(
    da: Pos2,
    mut rx: f32,
    mut ry: f32,
    grande: bool,
    verso: bool,
    a: Pos2,
    out: &mut Vec<Pos2>,
) {
    let d = (da - a) / 2.0;
    let l = (d.x / rx).powi(2) + (d.y / ry).powi(2);
    if l > 1.0 {
        rx *= l.sqrt();
        ry *= l.sqrt();
    }
    let den = (rx * d.y).powi(2) + (ry * d.x).powi(2);
    let num = ((rx * ry).powi(2) - den).max(0.0);
    let k =
        if den > 0.0 { (num / den).sqrt() } else { 0.0 } * if grande == verso { -1.0 } else { 1.0 };
    let c1 = vec2(k * rx * d.y / ry, -k * ry * d.x / rx);
    let c = pos2((da.x + a.x) / 2.0 + c1.x, (da.y + a.y) / 2.0 + c1.y);
    let ang = |p: Pos2| ((p.y - c.y) / ry).atan2((p.x - c.x) / rx);
    let (t0, t1) = (ang(da), ang(a));
    let mut dt = t1 - t0;
    if verso && dt < 0.0 {
        dt += TAU;
    } else if !verso && dt > 0.0 {
        dt -= TAU;
    }
    let n = ((dt.abs() / PI * 14.0).ceil() as usize).max(2);
    for i in 1..=n {
        let t = t0 + dt * i as f32 / n as f32;
        out.push(pos2(c.x + rx * t.cos(), c.y + ry * t.sin()));
    }
}

/// Trasforma un tratto SVG in linee. Il vero dice se la linea è chiusa.
fn linee(d: &str) -> Vec<(Vec<Pos2>, bool)> {
    let mut pezzi: Vec<String> = Vec::new();
    for c in d.chars() {
        if c.is_ascii_alphabetic() {
            pezzi.push(c.to_string());
            pezzi.push(String::new());
        } else if c == ' ' || c == ',' {
            pezzi.push(String::new());
        } else if let Some(u) = pezzi.last_mut() {
            if c == '-' && !u.is_empty() {
                pezzi.push(c.to_string());
            } else {
                u.push(c);
            }
        }
    }
    let mut it = pezzi.into_iter().filter(|p| !p.is_empty()).peekable();
    let mut out = Vec::new();
    let mut ora: Vec<Pos2> = Vec::new();
    let (mut p, mut inizio, mut ctrl) = (Pos2::ZERO, Pos2::ZERO, Pos2::ZERO);
    let mut cmd = 'M';
    loop {
        match it.peek() {
            None => break,
            Some(s) if s.starts_with(|c: char| c.is_ascii_alphabetic()) => {
                cmd = s.chars().next().unwrap_or('M');
                it.next();
                if cmd.eq_ignore_ascii_case(&'z') {
                    out.push((std::mem::take(&mut ora), true));
                    p = inizio;
                    continue;
                }
            }
            Some(_) => {}
        }
        let rel = cmd.is_ascii_lowercase();
        let base = if rel { p } else { Pos2::ZERO };
        let mut n = || it.next().and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0);
        match cmd.to_ascii_uppercase() {
            'M' => {
                if ora.len() > 1 {
                    out.push((std::mem::take(&mut ora), false));
                }
                p = pos2(base.x + n(), base.y + n());
                inizio = p;
                ora = vec![p];
                cmd = if rel { 'l' } else { 'L' };
            }
            'L' => {
                p = pos2(base.x + n(), base.y + n());
                ora.push(p);
            }
            'H' => {
                p.x = base.x + n();
                ora.push(p);
            }
            'V' => {
                p.y = base.y + n();
                ora.push(p);
            }
            'Q' => {
                let c = pos2(base.x + n(), base.y + n());
                let a = pos2(base.x + n(), base.y + n());
                for i in 1..=6 {
                    let t = i as f32 / 6.0;
                    let u = 1.0 - t;
                    ora.push(pos2(
                        u * u * p.x + 2.0 * u * t * c.x + t * t * a.x,
                        u * u * p.y + 2.0 * u * t * c.y + t * t * a.y,
                    ));
                }
                p = a;
            }
            'C' | 'S' => {
                let c1 = if cmd.eq_ignore_ascii_case(&'s') {
                    p + (p - ctrl)
                } else {
                    pos2(base.x + n(), base.y + n())
                };
                let c2 = pos2(base.x + n(), base.y + n());
                let a = pos2(base.x + n(), base.y + n());
                for i in 1..=10 {
                    let t = i as f32 / 10.0;
                    let u = 1.0 - t;
                    let k = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
                    ora.push(pos2(
                        k[0] * p.x + k[1] * c1.x + k[2] * c2.x + k[3] * a.x,
                        k[0] * p.y + k[1] * c1.y + k[2] * c2.y + k[3] * a.y,
                    ));
                }
                ctrl = c2;
                p = a;
            }
            'A' => {
                let (rx, ry, _, g, v) = (n(), n(), n(), n(), n());
                let a = pos2(base.x + n(), base.y + n());
                arco_svg(p, rx, ry, g != 0.0, v != 0.0, a, &mut ora);
                p = a;
            }
            _ => break,
        }
    }
    if ora.len() > 1 {
        out.push((ora, false));
    }
    out
}

/// Disegna un'icona nel riquadro.
pub fn dipingi(p: &Painter, rect: Rect, d: &str, colore: Color32, tratto: f32) {
    let k = rect.width().min(rect.height()) / 24.0;
    let o = rect.center() - vec2(12.0, 12.0) * k;
    let s = Stroke::new((tratto * k).max(1.1), colore);
    for (pts, chiusa) in linee(d) {
        let pts: Vec<Pos2> = pts.iter().map(|q| o + q.to_vec2() * k).collect();
        if !chiusa {
            // Punte tonde, come nella bozza.
            for q in [pts.first(), pts.last()].into_iter().flatten() {
                p.circle_filled(*q, s.width / 2.0, colore);
            }
        }
        p.add(if chiusa {
            Shape::closed_line(pts, s)
        } else {
            Shape::line(pts, s)
        });
    }
}

/// I due archi del marchio, piatti.
pub fn segno(p: &Painter, rect: Rect, aperti: f32) {
    let k = rect.width().min(rect.height()) / 24.0;
    let o = rect.center() - vec2(12.0, 12.0) * k;
    for (lato, c) in [(-1.0, theme::text()), (1.0, theme::accent())] {
        let pts: Vec<Pos2> = (0..=24)
            .map(|i| {
                let a = PI / 2.0 + i as f32 / 24.0 * PI;
                o + vec2(
                    12.0 + lato * (1.5 + aperti) - lato * a.cos() * 7.0,
                    12.0 - a.sin() * 7.0,
                ) * k
            })
            .collect();
        let w = 2.7 * k;
        for q in [pts[0], pts[24]] {
            p.circle_filled(q, w / 2.0, c);
        }
        p.add(Shape::line(pts, Stroke::new(w, c)));
    }
}

/// Carattere semi-grassetto.
pub fn forte(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(BOLD.into()))
}

/// Carattere medio.
pub fn medio(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(MEDIO.into()))
}

/// Scritta media, per i comandi.
pub fn scritta(testo: &str, size: f32) -> egui::RichText {
    egui::RichText::new(testo).font(medio(size))
}

fn stile(testo: egui::RichText, fondo: Color32, alto: f32) -> egui::Button<'static> {
    egui::Button::new((egui::Atom::grow(), testo, egui::Atom::grow()))
        .fill(fondo)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(if alto > 36.0 { 12 } else { 10 }))
        .min_size(vec2(0.0, alto))
}

/// Pulsante normale.
pub fn normale(testo: &str, alto: f32) -> egui::Button<'static> {
    stile(
        scritta(testo, if alto > 36.0 { 16.0 } else { 14.0 }).color(theme::text()),
        theme::fill(),
        alto,
    )
}

/// Pulsante dell'azione principale.
pub fn primario(testo: &str, alto: f32) -> egui::Button<'static> {
    stile(
        crate::bold(testo, if alto > 36.0 { 16.0 } else { 14.0 }).color(Color32::WHITE),
        theme::accent(),
        alto,
    )
}

/// Pulsante rosso: termina, scollega, riavvia.
pub fn rosso(testo: &str, alto: f32) -> egui::Button<'static> {
    stile(
        crate::bold(testo, if alto > 40.0 { 16.0 } else { 14.0 }).color(theme::on_stop()),
        theme::stop(),
        alto,
    )
}

/// Contatore dei messaggi nuovi.
pub fn contatore(p: &Painter, centro: Pos2, n: usize) {
    if n == 0 {
        return;
    }
    let r = Rect::from_center_size(centro, vec2(if n > 9 { 24.0 } else { 18.0 }, 18.0));
    p.rect_filled(r, CornerRadius::same(8), theme::accent());
    p.text(
        r.center(),
        Align2::CENTER_CENTER,
        n.min(99).to_string(),
        forte(12.0),
        Color32::WHITE,
    );
}

/// Comando con icona, e con la scritta se c'è posto.
#[derive(Clone, Copy)]
pub struct Comando<'a> {
    /// Tratto dell'icona.
    pub icona: &'a str,
    /// Nome, per la scritta e per il lettore di schermo.
    pub nome: &'a str,
    /// Spiegazione al passaggio.
    pub aiuto: &'a str,
    /// Mostra il nome accanto all'icona.
    pub scritta: bool,
    /// Acceso.
    pub acceso: bool,
    /// Messaggi nuovi.
    pub nuovi: usize,
    /// Colore, se diverso dal normale.
    pub colore: Option<Color32>,
    /// Altezza.
    pub alto: f32,
}

impl Default for Comando<'_> {
    fn default() -> Self {
        Comando {
            icona: "",
            nome: "",
            aiuto: "",
            scritta: false,
            acceso: false,
            nuovi: 0,
            colore: None,
            alto: 32.0,
        }
    }
}

impl Comando<'_> {
    /// Disegna il comando.
    pub fn show(self, ui: &mut Ui) -> Response {
        let abil = ui.is_enabled();
        let grande = self.alto >= 44.0;
        let font = medio(if grande {
            16.0
        } else if self.alto >= 36.0 {
            13.0
        } else {
            14.0
        });
        let ic = if self.icona.is_empty() {
            0.0
        } else if self.alto < 30.0 {
            13.0
        } else {
            17.0
        };
        let colore = self.colore.unwrap_or(if self.acceso {
            theme::text()
        } else {
            theme::muted()
        });
        let g = self.scritta.then(|| {
            ui.painter()
                .layout_no_wrap(self.nome.to_owned(), font, colore)
        });
        let gap = if ic > 0.0 && g.is_some() { 6.0 } else { 0.0 };
        let pad = if grande { 12.0 } else { 7.0 };
        let badge = if self.nuovi > 0 { 24.0 } else { 0.0 };
        let w = pad * 2.0 + ic + gap + g.as_ref().map_or(0.0, |g| g.size().x) + badge;
        let (r, resp) =
            ui.allocate_exact_size(vec2(w.max(self.alto.min(34.0)), self.alto), Sense::click());
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        let fondo = if self.acceso {
            Some(theme::fill2())
        } else if resp.hovered() && abil {
            Some(theme::fill())
        } else {
            None
        };
        let p = ui.painter();
        if let Some(f) = fondo {
            p.rect_filled(r, CornerRadius::same(if grande { 12 } else { 10 }), f);
        }
        let velo = if abil { 1.0 } else { 0.4 };
        let col = if resp.hovered() && abil && self.colore.is_none() {
            theme::text()
        } else {
            colore
        };
        let tot = ic + gap + g.as_ref().map_or(0.0, |g| g.size().x) + badge;
        let mut x = r.center().x - tot / 2.0;
        // La freccia di apertura sta dopo il nome, come nei menu.
        let dopo = self.icona == icone::GIU && g.is_some();
        if ic > 0.0 {
            let xi = if dopo { x + tot - badge - ic } else { x };
            dipingi(
                p,
                Rect::from_min_size(pos2(xi, r.center().y - ic / 2.0), Vec2::splat(ic)),
                self.icona,
                col.gamma_multiply(velo),
                1.8,
            );
            if !dopo {
                x += ic + gap;
            }
        }
        if let Some(g) = g {
            let gx = g.size();
            p.galley_with_override_text_color(
                pos2(x, r.center().y - gx.y / 2.0),
                g,
                col.gamma_multiply(velo),
            );
            x += gx.x;
        }
        contatore(p, pos2(x + 14.0, r.center().y), self.nuovi);
        fuoco(ui, &resp, r);
        crate::art::accessibile(ui, &resp, self.nome);
        if self.aiuto.is_empty() {
            resp
        } else {
            resp.on_hover_text(self.aiuto)
        }
    }
}

/// Contorno quando il comando ha la tastiera.
pub fn fuoco(ui: &Ui, resp: &Response, r: Rect) {
    if resp.has_focus() {
        ui.painter().rect_stroke(
            r,
            CornerRadius::same(10),
            Stroke::new(2.0, theme::focus()),
            StrokeKind::Inside,
        );
    }
}

/// Icona da sola, per le testate.
pub fn icona(ui: &mut Ui, d: &str, alto: f32, acceso: bool, nome: &str) -> Response {
    Comando {
        icona: d,
        nome,
        aiuto: nome,
        acceso,
        alto,
        ..Default::default()
    }
    .show(ui)
}

/// Scelta tra poche voci. Restituisce quella premuta.
pub fn scelta(ui: &mut Ui, voci: &[(&str, &str)], attiva: usize, colore: Color32) -> Option<usize> {
    let mut premuta = None;
    let abil = ui.is_enabled();
    let larghi: Vec<f32> = voci
        .iter()
        .map(|(n, _)| {
            ui.painter()
                .layout_no_wrap((*n).to_owned(), forte(14.0), theme::text())
                .size()
                .x
                + 32.0
        })
        .collect();
    let (r, _) =
        ui.allocate_exact_size(vec2(larghi.iter().sum::<f32>() + 8.0, 36.0), Sense::hover());
    ui.painter()
        .rect_filled(r, CornerRadius::same(12), theme::fill());
    let mut x = r.left() + 4.0;
    for (i, ((nome, aiuto), w)) in voci.iter().zip(&larghi).enumerate() {
        let q = Rect::from_min_size(pos2(x, r.top() + 4.0), vec2(*w, 28.0));
        x += w;
        let resp = ui
            .interact(q, ui.scope_id().with(("scelta", nome)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let on = i == attiva;
        if on {
            ui.painter().rect_filled(q, CornerRadius::same(8), colore);
        } else if resp.hovered() && abil {
            ui.painter()
                .rect_filled(q, CornerRadius::same(8), theme::fill());
        }
        let c = if on {
            theme::on_fill(colore)
        } else {
            theme::muted()
        };
        ui.painter().text(
            q.center(),
            Align2::CENTER_CENTER,
            nome,
            if on { forte(14.0) } else { medio(14.0) },
            c.gamma_multiply(if abil { 1.0 } else { 0.4 }),
        );
        fuoco(ui, &resp, q);
        crate::art::accessibile(ui, &resp, nome);
        if resp.clicked() {
            premuta = Some(i);
        }
        if !aiuto.is_empty() {
            resp.on_hover_text(*aiuto);
        }
    }
    premuta
}

/// Foglio dei dialoghi e delle schede.
pub fn foglio(margine: i8) -> egui::Frame {
    egui::Frame::new()
        .fill(theme::panel())
        .stroke(Stroke::new(1.0, theme::filo()))
        .corner_radius(CornerRadius::same(20))
        .inner_margin(egui::Margin::same(margine))
        .shadow(theme::shadow())
}

/// Dialogo in primo piano, con entrata morbida. Vero se si deve chiudere.
pub fn dialogo(
    ctx: &egui::Context,
    id: &str,
    largo: f32,
    margine: i8,
    add: impl FnOnce(&mut Ui),
) -> bool {
    let ident = egui::Id::unique(id);
    let k = entrata(ctx, ident, 0.3);
    let area =
        egui::Modal::default_area(ident).anchor(Align2::CENTER_CENTER, vec2(0.0, 22.0 * (1.0 - k)));
    egui::Modal::new(ident)
        .area(area)
        .backdrop_color(Color32::from_black_alpha((150.0 * k) as u8))
        .frame(foglio(margine))
        .show(ctx, |ui| {
            ui.multiply_opacity(k);
            let m = f32::from(margine) * 2.0;
            ui.set_width((largo - m).min(ctx.content_rect().width() - m - 32.0));
            ui.set_max_height((ctx.content_rect().height() - m - 32.0).max(160.0));
            theme::modal_body(ui, add);
        })
        .should_close()
}

/// Avanzamento da 0 a 1 di ciò che è appena comparso. Se manca per qualche
/// fotogramma, la volta dopo riparte.
pub fn entrata(ctx: &egui::Context, id: egui::Id, durata: f32) -> f32 {
    if !aspetto::effetti() {
        return 1.0;
    }
    let t = ctx.input(|i| i.time);
    let id = id.with("entrata");
    let (mut da, ultima): (f64, f64) = ctx.data(|d| d.get_temp(id)).unwrap_or((t, t));
    if t - ultima > 1.5 {
        da = t;
    }
    ctx.data_mut(|d| d.insert_temp(id, (da, t)));
    let k = ((t - da) as f32 / durata).clamp(0.0, 1.0);
    if k < 1.0 {
        ctx.request_repaint();
    }
    1.0 - (1.0 - k).powi(3)
}

/// Come [`entrata`], ma riparte subito quando `chiave` cambia.
pub fn cambio(ctx: &egui::Context, id: egui::Id, chiave: u64, durata: f32) -> f32 {
    if !aspetto::effetti() {
        return 1.0;
    }
    let t = ctx.input(|i| i.time);
    let id = id.with("cambio");
    let (vecchia, mut da): (u64, f64) = ctx.data(|d| d.get_temp(id)).unwrap_or((chiave, t - 60.0));
    if vecchia != chiave {
        da = t;
    }
    ctx.data_mut(|d| d.insert_temp(id, (chiave, da)));
    let k = ((t - da) as f32 / durata).clamp(0.0, 1.0);
    if k < 1.0 {
        ctx.request_repaint();
    }
    k
}

/// Giro di luce sulla cornice: `k` da 0 a 1.
pub fn lampo(p: &Painter, rect: Rect, raggio: f32, colore: Color32, k: f32) {
    if k >= 1.0 {
        return;
    }
    let giri = contorno(rect, raggio, 160);
    let n = giri.len();
    let testa = k * 1.1 * n as f32;
    let coda = n as f32 * 0.34;
    let velo = 1.0 - ((k - 0.7) / 0.3).max(0.0);
    for i in 0..n {
        let dietro = (testa - i as f32).rem_euclid(n as f32);
        if dietro > coda || i as f32 > testa {
            continue;
        }
        let f = 1.0 - dietro / coda;
        let c = if f > 0.92 { Color32::WHITE } else { colore };
        p.line_segment(
            [giri[i], giri[(i + 1) % n]],
            Stroke::new(4.0, c.gamma_multiply(f * f * velo)),
        );
    }
}

fn contorno(r: Rect, raggio: f32, n: usize) -> Vec<Pos2> {
    let q = r.shrink(raggio);
    let lati = [
        (q.right_top(), -PI / 2.0),
        (q.right_bottom(), 0.0),
        (q.left_bottom(), PI / 2.0),
        (q.left_top(), PI),
    ];
    let mut grezzi = Vec::new();
    for (c, a0) in lati {
        for i in 0..=8 {
            let a = a0 + i as f32 / 8.0 * PI / 2.0;
            grezzi.push(c + vec2(a.cos(), a.sin()) * raggio);
        }
    }
    grezzi.push(grezzi[0]);
    let tot: f32 = grezzi.windows(2).map(|w| w[0].distance(w[1])).sum();
    let mut out = Vec::with_capacity(n);
    let (mut i, mut fatto) = (0, 0.0);
    for j in 0..n {
        let d = tot * j as f32 / n as f32;
        while i + 2 < grezzi.len() && fatto + grezzi[i].distance(grezzi[i + 1]) < d {
            fatto += grezzi[i].distance(grezzi[i + 1]);
            i += 1;
        }
        let l = grezzi[i].distance(grezzi[i + 1]).max(1e-3);
        out.push(grezzi[i].lerp(grezzi[i + 1], (d - fatto) / l));
    }
    out
}

/// Cornice con alone attorno allo schermo del cliente.
pub fn cornice(p: &Painter, rect: Rect, colore: Color32) {
    for (i, a) in [0.22, 0.13, 0.07, 0.03].iter().enumerate() {
        p.rect_stroke(
            rect.expand(2.0),
            CornerRadius::same(12),
            Stroke::new(2.0 + i as f32 * 3.0, colore.gamma_multiply(*a)),
            StrokeKind::Outside,
        );
    }
    p.rect_stroke(
        rect,
        CornerRadius::same(12),
        Stroke::new(2.0, colore),
        StrokeKind::Outside,
    );
}

/// Pallini per trascinare.
pub fn presa(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(vec2(16.0, 26.0), Sense::hover());
    for x in [-2.5, 2.5] {
        for y in [-4.5, 0.0, 4.5] {
            ui.painter()
                .circle_filled(r.center() + vec2(x, y), 1.3, theme::muted());
        }
    }
}

/// Una finestra libera dentro il programma: si trascina, si allarga, si riduce,
/// si nasconde sul bordo e si può portare su un altro monitor.
#[derive(Debug, Clone, Default)]
pub struct Libera {
    /// Posizione scelta, rispetto al campo.
    pub pos: Option<Pos2>,
    /// Misura scelta.
    pub dim: Option<Vec2>,
    /// Ridotta.
    pub ridotta: bool,
    /// In una finestra di Windows a parte.
    pub staccata: bool,
}

/// Che cosa ha chiesto chi usa la finestra libera.
#[derive(Debug, Clone, Copy, Default)]
pub struct EsitoLibera {
    /// Nasconderla sul bordo.
    pub nascondi: bool,
}

/// Dove e come sta una finestra libera.
#[derive(Debug, Clone, Copy)]
pub struct Posto<'a> {
    /// Identificativo stabile.
    pub id: &'a str,
    /// Titolo.
    pub titolo: &'a str,
    /// Spazio in cui si muove.
    pub campo: Rect,
    /// Dove parte, se nessuno l'ha spostata.
    pub base: Rect,
    /// Altezza da ridotta (testata compresa). `None`: solo la testata.
    pub alta_ridotta: Option<f32>,
}

/// Altezza della testata delle finestre libere.
pub const TESTATA: f32 = 34.0;

impl Libera {
    /// Riquadro attuale, sempre dentro il campo.
    pub fn riquadro(&self, q: &Posto<'_>) -> Rect {
        let piena = self.dim.unwrap_or(q.base.size()).min(q.campo.size());
        let alta = if self.ridotta {
            q.alta_ridotta.unwrap_or(TESTATA)
        } else {
            piena.y
        };
        let d = vec2(piena.x, alta);
        // Senza spostamenti la finestra ridotta resta appoggiata in basso.
        let min = self.pos.map_or_else(
            || {
                let basso = q.base.center().y > q.campo.center().y;
                pos2(
                    q.base.left(),
                    if basso {
                        q.base.bottom() - alta
                    } else {
                        q.base.top()
                    },
                )
            },
            |p| q.campo.min + p.to_vec2(),
        );
        let max = q.campo.max
            - vec2(
                d.x,
                TESTATA.max(if self.pos.is_some() { TESTATA } else { d.y }),
            );
        Rect::from_min_size(
            pos2(
                min.x.clamp(q.campo.left(), max.x.max(q.campo.left())),
                min.y.clamp(q.campo.top(), max.y.max(q.campo.top())),
            ),
            d,
        )
    }

    /// Vero se sta nella metà sinistra: la linguetta va su quel bordo.
    pub fn a_sinistra(&self, q: &Posto<'_>) -> bool {
        self.riquadro(q).center().x < q.campo.center().x
    }

    /// Disegna la finestra. `comandi` aggiunge pulsanti alla testata.
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        q: &Posto<'_>,
        mut comandi: impl FnMut(&mut Ui),
        mut corpo: impl FnMut(&mut Ui),
    ) -> EsitoLibera {
        let mut e = EsitoLibera::default();
        if self.staccata {
            let id = egui::ViewportId::from_hash_of(("libera", q.id));
            ctx.show_viewport_immediate(
                id,
                egui::ViewportBuilder::default()
                    .with_title(format!("TERS Industry · {}", q.titolo))
                    .with_inner_size(q.base.size()),
                |ui, _| {
                    if ui.input(|i| i.viewport().close_requested()) {
                        self.staccata = false;
                    }
                    egui::CentralPanel::default()
                        .frame(egui::Frame::new().fill(theme::panel()))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.add_space(8.0);
                                comandi(ui);
                            });
                            corpo(ui);
                        });
                },
            );
            return e;
        }
        let r = self.riquadro(q);
        let ident = egui::Id::unique(("libera", q.id));
        let k = entrata(ctx, ident, 0.4);
        let sinistra = self.a_sinistra(q);
        let sposta = vec2(if sinistra { -36.0 } else { 36.0 } * (1.0 - k), 0.0);
        egui::Area::new(ident)
            .order(egui::Order::Middle)
            .fixed_pos(r.min + sposta)
            .constrain(false)
            .show(ctx, |ui| {
                ui.multiply_opacity(k);
                ui.set_clip_rect(ctx.content_rect());
                let r = Rect::from_min_size(ui.max_rect().min, r.size());
                let (_, sotto) = ui.allocate_exact_size(r.size(), Sense::click_and_drag());
                if sotto.is_pointer_button_down_on() {
                    ctx.move_to_top(ui.layer_id());
                }
                let raggio = CornerRadius::same(16);
                ui.painter().add(theme::shadow().as_shape(r, raggio));
                ui.painter().rect_filled(r, raggio, theme::panel());
                let testa = Rect::from_min_size(r.min, vec2(r.width(), TESTATA));
                self.testata(ui, testa, q, sinistra, comandi, &mut e);
                let dentro = Rect::from_min_max(pos2(r.left(), testa.bottom()), r.max);
                if !self.ridotta || q.alta_ridotta.is_some() {
                    let mut c = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(dentro)
                            .layout(egui::Layout::top_down(egui::Align::Min)),
                    );
                    c.set_clip_rect(dentro.intersect(ui.clip_rect()));
                    corpo(&mut c);
                }
                ui.painter().rect_stroke(
                    r,
                    raggio,
                    Stroke::new(1.0, theme::filo()),
                    StrokeKind::Inside,
                );
                if !self.ridotta {
                    self.angolo(ui, r, q);
                }
            });
        e
    }

    fn testata(
        &mut self,
        ui: &mut Ui,
        testa: Rect,
        q: &Posto<'_>,
        sinistra: bool,
        comandi: impl FnOnce(&mut Ui),
        e: &mut EsitoLibera,
    ) {
        let resp = ui
            .interact(testa, ui.scope_id().with("testa"), Sense::click_and_drag())
            .on_hover_cursor(egui::CursorIcon::Grab);
        crate::art::accessibile(ui, &resp, q.titolo);
        let ora = self.riquadro(q);
        let mut nuova = None;
        if resp.dragged() {
            // Senza calamita durante il trascinamento la finestra non si «stacca» più.
            let id = ui.scope_id().with("presa");
            let da: Pos2 = if resp.drag_started() {
                ora.min
            } else {
                ui.data(|d| d.get_temp(id)).unwrap_or(ora.min)
            };
            let a = da + resp.drag_delta();
            ui.data_mut(|d| d.insert_temp(id, a));
            nuova = Some(a);
        } else if resp.has_focus() {
            let d = ui.input(|i| {
                let k = |a, b| f32::from(i8::from(i.key_pressed(a)) - i8::from(i.key_pressed(b)));
                vec2(
                    k(egui::Key::ArrowRight, egui::Key::ArrowLeft),
                    k(egui::Key::ArrowDown, egui::Key::ArrowUp),
                )
            });
            if d != Vec2::ZERO {
                nuova = Some(ora.min + d * 20.0);
            }
        }
        if let Some(mut a) = nuova {
            let (c, d) = (q.campo, ora.size());
            let guida = Stroke::new(1.0, theme::COMANDA);
            let p = ui.ctx().layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::unique("guide"),
            ));
            for (v, x) in [
                (c.left() + 12.0, c.left() + 12.0),
                (c.right() - d.x - 12.0, c.right() - 12.0),
            ] {
                if (a.x - v).abs() < 12.0 {
                    a.x = v;
                    p.vline(x, c.y_range(), guida);
                }
            }
            for (v, y) in [
                (c.top() + 12.0, c.top() + 12.0),
                (c.bottom() - d.y - 12.0, c.bottom() - 12.0),
            ] {
                if (a.y - v).abs() < 12.0 {
                    a.y = v;
                    p.hline(c.x_range(), y, guida);
                }
            }
            self.pos = Some((a - c.min).to_pos2());
        }
        if resp.double_clicked() {
            self.ridotta = !self.ridotta;
        }
        let mut t_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(testa.shrink2(vec2(6.0, 4.0)))
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        t_ui.spacing_mut().item_spacing.x = 0.0;
        presa(&mut t_ui);
        t_ui.add_space(4.0);
        t_ui.add(
            egui::Label::new(crate::bold(q.titolo, 13.0))
                .selectable(false)
                .truncate(),
        );
        t_ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let via = if sinistra {
                icone::SINISTRA
            } else {
                icone::DESTRA
            };
            if icona(ui, via, 26.0, false, t("Hide on the edge")).clicked() {
                e.nascondi = true;
            }
            let (d, n) = if self.ridotta {
                (icone::GIU, t("Open again"))
            } else {
                (icone::RIDUCI, t("Reduce"))
            };
            if icona(ui, d, 26.0, false, n).clicked() {
                self.ridotta = !self.ridotta;
            }
            if icona(ui, icone::FUORI, 26.0, false, t("Move to another monitor")).clicked() {
                self.staccata = true;
            }
            comandi(ui);
        });
    }

    fn angolo(&mut self, ui: &mut Ui, r: Rect, q: &Posto<'_>) {
        let a = Rect::from_min_max(r.max - vec2(18.0, 18.0), r.max);
        let resp = ui
            .interact(a, ui.scope_id().with("angolo"), Sense::drag())
            .on_hover_cursor(egui::CursorIcon::ResizeNwSe);
        crate::art::accessibile(ui, &resp, t("Resize"));
        let s = Stroke::new(1.5, theme::muted());
        for d in [11.0, 6.0] {
            ui.painter()
                .line_segment([r.max - vec2(d, 4.0), r.max - vec2(4.0, d)], s);
        }
        if resp.dragged() {
            self.pos = Some((r.min - q.campo.min).to_pos2());
            let max = q.campo.max - r.min;
            self.dim = Some(
                (r.size() + resp.drag_delta())
                    .max(vec2(230.0, 180.0))
                    .min(max),
            );
        }
    }
}

/// Linguetta sul bordo per riaprire una finestra nascosta.
pub fn linguetta(
    ui: &mut Ui,
    r: Rect,
    sinistra: bool,
    icona: &str,
    nome: &str,
    nuovi: usize,
) -> Response {
    let resp = ui
        .interact(r, ui.scope_id().with(("linguetta", nome)), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let raggio = if sinistra {
        CornerRadius {
            nw: 0,
            sw: 0,
            ne: 11,
            se: 11,
        }
    } else {
        CornerRadius {
            nw: 11,
            sw: 11,
            ne: 0,
            se: 0,
        }
    };
    let (fondo, c) = if resp.hovered() {
        (theme::accent(), Color32::WHITE)
    } else {
        (theme::panel(), theme::text())
    };
    let p = ui.painter();
    p.rect_filled(r, raggio, fondo);
    p.rect_stroke(
        r,
        raggio,
        Stroke::new(1.0, theme::filo()),
        StrokeKind::Inside,
    );
    let x = r.center().x;
    let g = p.layout_no_wrap(nome.to_owned(), forte(14.0), c);
    let alto = 18.0 + 8.0 + g.size().x + 8.0 + if nuovi > 0 { 26.0 } else { 0.0 } + 13.0;
    let mut y = r.center().y - alto / 2.0;
    dipingi(
        p,
        Rect::from_center_size(pos2(x, y + 9.0), Vec2::splat(18.0)),
        icona,
        c,
        1.8,
    );
    y += 26.0;
    let gs = g.size();
    p.add(egui::epaint::TextShape::new(pos2(x + gs.y / 2.0, y), g, c).with_angle(PI / 2.0));
    y += gs.x + 8.0;
    if nuovi > 0 {
        contatore(p, pos2(x, y + 9.0), nuovi);
        y += 26.0;
    }
    dipingi(
        p,
        Rect::from_center_size(pos2(x, y + 6.5), Vec2::splat(13.0)),
        if sinistra {
            icone::DESTRA
        } else {
            icone::SINISTRA
        },
        c,
        2.4,
    );
    fuoco(ui, &resp, r);
    crate::art::accessibile(ui, &resp, nome);
    resp
}

/// Altezza di una linguetta.
pub fn alta_linguetta(ui: &Ui, nome: &str, nuovi: usize) -> f32 {
    ui.painter()
        .layout_no_wrap(nome.to_owned(), forte(14.0), theme::text())
        .size()
        .x
        + 67.0
        + if nuovi > 0 { 26.0 } else { 0.0 }
}

/// Riga allineata a destra, alta quanto serve e non quanto il foglio.
pub fn a_destra(ui: &mut Ui, alto: f32, add: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(
        vec2(ui.available_width(), alto),
        egui::Layout::right_to_left(egui::Align::Center),
        add,
    );
}

/// Casella da spuntare, con il bordo ben visibile anche sul chiaro.
pub fn spunta(ui: &mut Ui, si: &mut bool, testo: &str) -> Response {
    ui.scope(|ui| {
        let w = &mut ui.visuals_mut().widgets;
        for v in [&mut w.inactive, &mut w.hovered, &mut w.active] {
            v.bg_stroke = Stroke::new(1.5, theme::muted());
            v.bg_fill = theme::panel();
        }
        ui.checkbox(si, testo)
    })
    .inner
}

/// Avviso con un pallino e, se serve, un pulsante. Vero se premuto.
pub fn avviso(ui: &mut Ui, punto: Color32, testo: &str, azione: Option<&str>) -> bool {
    let mut premuto = false;
    egui::Frame::new()
        .fill(theme::vetro())
        .stroke(Stroke::new(1.0, theme::filo()))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(egui::Margin {
            left: 14,
            right: if azione.is_some() { 6 } else { 14 },
            top: 6,
            bottom: 6,
        })
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.set_min_height(28.0);
                let (r, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
                ui.painter().circle_filled(r.center(), 4.0, punto);
                ui.label(testo);
                if let Some(a) = azione {
                    premuto = ui.add(normale(a, 28.0)).clicked();
                }
            });
        });
    premuto
}

/// Voce di menu con la spunta.
pub fn voce(ui: &mut Ui, spunta: bool, nome: &str, aiuto: &str) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 31.0), Sense::click());
    let abil = ui.is_enabled();
    if (resp.hovered() || resp.has_focus()) && abil {
        ui.painter()
            .rect_filled(r, CornerRadius::same(8), theme::fill2());
    }
    let c = theme::text().gamma_multiply(if abil { 1.0 } else { 0.4 });
    if spunta {
        dipingi(
            ui.painter(),
            Rect::from_center_size(pos2(r.left() + 14.0, r.center().y), Vec2::splat(13.0)),
            icone::SPUNTA,
            c,
            2.6,
        );
    }
    let g = ui.painter().layout(
        nome.to_owned(),
        FontId::proportional(14.0),
        c,
        r.width() - 40.0,
    );
    ui.painter()
        .galley(pos2(r.left() + 28.0, r.center().y - g.size().y / 2.0), g, c);
    crate::art::accessibile(ui, &resp, nome);
    let premuto = resp.clicked();
    if !aiuto.is_empty() {
        resp.on_hover_text(aiuto);
    }
    premuto
}

/// Titolo di un gruppo di voci.
pub fn gruppo(ui: &mut Ui, nome: &str) {
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.add_space(10.0);
        ui.label(egui::RichText::new(nome).size(12.0).color(theme::muted()));
    });
}

/// Pulsanti riduci, ingrandisci e chiudi, quando la finestra non ha i bordi di Windows.
pub fn comandi_finestra(ui: &mut Ui) {
    comandi(ui, false);
}

/// Come [`comandi_finestra`], per una riga disegnata da destra a sinistra.
pub fn comandi_finestra_al_contrario(ui: &mut Ui) {
    comandi(ui, true);
}

fn comandi(ui: &mut Ui, contrario: bool) {
    if aspetto::bordi() {
        return;
    }
    let max = ui.input(|i| i.viewport().maximized) == Some(true);
    let ctx = ui.ctx().clone();
    let mut voci = [
        (
            "M7 12.5h10",
            t("Minimize"),
            egui::ViewportCommand::Minimized(true),
        ),
        (
            if max {
                "M9 7h8v8M7 9h8v8H7Z"
            } else {
                "M7 7h10v10H7Z"
            },
            t("Maximize"),
            egui::ViewportCommand::Maximized(!max),
        ),
        (
            "M7 7l10 10M17 7L7 17",
            t("Close window"),
            egui::ViewportCommand::Close,
        ),
    ];
    if contrario {
        voci.reverse();
    }
    for (d, nome, cmd) in voci {
        let (r, resp) = ui.allocate_exact_size(vec2(40.0, 36.0), Sense::click());
        if resp.hovered() {
            ui.painter()
                .rect_filled(r, CornerRadius::same(10), theme::fill());
        }
        dipingi(
            ui.painter(),
            Rect::from_center_size(r.center(), Vec2::splat(24.0)),
            d,
            if resp.hovered() {
                theme::text()
            } else {
                theme::muted()
            },
            1.2,
        );
        crate::art::accessibile(ui, &resp, nome);
        if resp.clicked() {
            ctx.send_viewport_cmd(cmd);
        }
        resp.on_hover_text(nome);
    }
}

/// Trascinare la barra sposta la finestra; doppio clic la ingrandisce.
pub fn trascina_finestra(ui: &mut Ui, r: Rect) {
    if aspetto::bordi() {
        return;
    }
    let resp = ui.interact(
        r,
        ui.scope_id().with("trascina-finestra"),
        Sense::click_and_drag(),
    );
    if resp.double_clicked() {
        let max = ui.input(|i| i.viewport().maximized) == Some(true);
        ui.ctx()
            .send_viewport_cmd(egui::ViewportCommand::Maximized(!max));
    } else if resp.drag_started_by(egui::PointerButton::Primary) {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
}

/// Bordi invisibili di 5 px per ridimensionare la finestra senza bordi di Windows.
pub fn bordi_ridimensiona(ctx: &egui::Context) {
    use egui::viewport::ResizeDirection as D;
    if aspetto::bordi() || ctx.input(|i| i.viewport().maximized == Some(true)) {
        return;
    }
    let Some(p) = ctx.pointer_hover_pos() else {
        return;
    };
    let r = ctx.content_rect();
    let b = 5.0;
    let (s, d) = (p.x < r.left() + b, p.x > r.right() - b);
    let (a, g) = (p.y < r.top() + b, p.y > r.bottom() - b);
    let (dir, cur) = match (s, d, a, g) {
        (true, _, true, _) => (D::NorthWest, egui::CursorIcon::ResizeNwSe),
        (_, true, _, true) => (D::SouthEast, egui::CursorIcon::ResizeNwSe),
        (_, true, true, _) => (D::NorthEast, egui::CursorIcon::ResizeNeSw),
        (true, _, _, true) => (D::SouthWest, egui::CursorIcon::ResizeNeSw),
        (true, ..) => (D::West, egui::CursorIcon::ResizeHorizontal),
        (_, true, ..) => (D::East, egui::CursorIcon::ResizeHorizontal),
        (_, _, true, _) => (D::North, egui::CursorIcon::ResizeVertical),
        (.., true) => (D::South, egui::CursorIcon::ResizeVertical),
        _ => return,
    };
    ctx.set_cursor_icon(cur);
    if ctx.input(|i| i.pointer.primary_pressed()) {
        ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(dir));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn i_tratti_delle_icone_restano_nella_griglia() {
        for d in [
            icone::CHAT,
            icone::INDICA,
            icone::TELEFONO,
            icone::REC,
            icone::PENNA,
            icone::OVALE,
            icone::MICROFONO,
            icone::FOTO,
            icone::QR,
        ] {
            let l = linee(d);
            assert!(!l.is_empty(), "{d}");
            for (pts, _) in l {
                assert!(pts.len() > 1, "{d}");
                for p in pts {
                    assert!(
                        (-0.5..=24.5).contains(&p.x) && (-0.5..=24.5).contains(&p.y),
                        "{d}: {p:?}"
                    );
                }
            }
        }
        // Un cerchio fatto di due archi torna al punto di partenza.
        let c = linee(icone::OVALE);
        assert!((c[0].0[0] - c[0].0[c[0].0.len() - 1]).length() < 0.05);
    }

    #[test]
    fn la_finestra_libera_resta_nel_campo() {
        let campo = Rect::from_min_size(pos2(0.0, 52.0), vec2(1000.0, 600.0));
        let q = Posto {
            id: "x",
            titolo: "x",
            campo,
            base: Rect::from_min_size(pos2(12.0, 300.0), vec2(336.0, 340.0)),
            alta_ridotta: Some(160.0),
        };
        let mut f = Libera::default();
        assert_eq!(f.riquadro(&q), q.base);
        assert!(f.a_sinistra(&q));
        f.ridotta = true;
        assert_eq!(f.riquadro(&q).bottom(), q.base.bottom());
        f.ridotta = false;
        f.pos = Some(pos2(5000.0, 5000.0));
        let r = f.riquadro(&q);
        assert!(r.right() <= campo.right() && r.top() <= campo.bottom() - TESTATA);
        assert!(!f.a_sinistra(&q));
        // Finestra più grande del programma: si adatta.
        f.dim = Some(vec2(3000.0, 3000.0));
        assert!(f.riquadro(&q).width() <= campo.width());
    }
}
