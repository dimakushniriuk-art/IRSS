//! Disegno degli SVG TERS. Nessuna dipendenza nuova: gli SVG del pacchetto
//! usano path, circle e rect. Si rasterizzano in cache, con antialias, così
//! scudo, monogramma e icone restano quelli dei master anche a 16–32 px.

use egui::{Color32, ColorImage, Painter, Rect, TextureHandle, TextureOptions, pos2};
use std::hash::{Hash, Hasher};

const SS: usize = 4;

/// Disegna un SVG nel riquadro, scalato sul viewBox.
pub fn paint(p: &Painter, rect: Rect, svg: &str, tint: Option<Color32>) {
    if rect.width() < 1.0 || rect.height() < 1.0 {
        return;
    }
    let ppp = p.ctx().pixels_per_point().max(1.0);
    let w = ((rect.width() * ppp).round() as usize).clamp(1, 512);
    let h = ((rect.height() * ppp).round() as usize).clamp(1, 512);
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    svg.hash(&mut hasher);
    w.hash(&mut hasher);
    h.hash(&mut hasher);
    tint.map(|c| c.to_array()).hash(&mut hasher);
    let id = egui::Id::unique(("ters-svg", hasher.finish()));
    let ctx = p.ctx();
    let tex = if let Some(tex) = ctx.data(|d| d.get_temp::<TextureHandle>(id)) {
        tex
    } else {
        let image = rasterize(svg, w, h, tint);
        let tex = ctx.load_texture(format!("ters-svg-{id:?}"), image, TextureOptions::LINEAR);
        ctx.data_mut(|d| d.insert_temp(id, tex.clone()));
        tex
    };
    p.image(
        tex.id(),
        rect,
        Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
        Color32::WHITE,
    );
}

/// Rasterizza un SVG in pixel RGBA, con supersampling.
pub(crate) fn rasterize(svg: &str, w: usize, h: usize, tint: Option<Color32>) -> ColorImage {
    let sw = w * SS;
    let sh = h * SS;
    let mut buf = vec![0u8; sw * sh * 4];
    let vb = view_box(svg).unwrap_or([0.0, 0.0, 24.0, 24.0]);
    let sx = sw as f32 / vb[2].max(0.001);
    let sy = sh as f32 / vb[3].max(0.001);
    let s = sx.min(sy);
    let ox = (sw as f32 - vb[2] * s) / 2.0 - vb[0] * s;
    let oy = (sh as f32 - vb[3] * s) / 2.0 - vb[1] * s;
    let map = |x: f32, y: f32| Pt {
        x: ox + x * s,
        y: oy + y * s,
    };
    let default_sw = attr_f32(svg, "stroke-width").unwrap_or(1.8);
    let round_cap = svg.contains("stroke-linecap=\"round\"");

    for el in elements(svg) {
        match el.tag {
            "path" => {
                if let Some(d) = el.attr("d") {
                    let segs = parse_path(d);
                    if let Some(fill) = paint_color(el.fill(), tint, el.opacity()) {
                        let polys: Vec<Vec<Pt>> = flatten_fill(&segs)
                            .into_iter()
                            .filter(|poly| poly.len() >= 3)
                            .map(|poly| poly.iter().map(|q| map(q.x, q.y)).collect())
                            .collect();
                        fill_buf(&mut buf, sw, sh, &polys, fill, el.even_odd());
                    }
                    if let Some(stroke) = paint_color(el.attr("stroke"), tint, el.opacity()) {
                        let width = el.f32("stroke-width").unwrap_or(default_sw) * s;
                        for line in flatten_stroke(&segs) {
                            let pts: Vec<Pt> = line.iter().map(|q| map(q.x, q.y)).collect();
                            stroke_poly(&mut buf, sw, sh, &pts, width, stroke, round_cap);
                        }
                    }
                }
            }
            "circle" => {
                let c = map(el.f32("cx").unwrap_or(0.0), el.f32("cy").unwrap_or(0.0));
                let r = el.f32("r").unwrap_or(0.0) * s;
                if let Some(fill) = paint_color(el.attr("fill"), tint, el.opacity()) {
                    fill_circle(&mut buf, sw, sh, c, r, fill);
                }
                if let Some(stroke) = paint_color(el.attr("stroke"), tint, el.opacity()) {
                    let width = el.f32("stroke-width").unwrap_or(default_sw) * s;
                    stroke_circle(&mut buf, sw, sh, c, r, width, stroke);
                }
            }
            "rect" => {
                let a = map(el.f32("x").unwrap_or(0.0), el.f32("y").unwrap_or(0.0));
                let b = map(
                    el.f32("x").unwrap_or(0.0) + el.f32("width").unwrap_or(0.0),
                    el.f32("y").unwrap_or(0.0) + el.f32("height").unwrap_or(0.0),
                );
                let rr = el.f32("rx").or_else(|| el.f32("ry")).unwrap_or(0.0) * s;
                if let Some(fill) = paint_color(el.attr("fill"), tint, el.opacity()) {
                    fill_round_rect(&mut buf, sw, sh, a, b, rr, fill);
                }
                if let Some(stroke) = paint_color(el.attr("stroke"), tint, el.opacity()) {
                    let width = el.f32("stroke-width").unwrap_or(default_sw) * s;
                    stroke_round_rect(&mut buf, sw, sh, a, b, rr, width, stroke);
                }
            }
            _ => {}
        }
    }
    downsample(&buf, sw, sh, w, h)
}

fn paint_color(raw: Option<&str>, tint: Option<Color32>, opacity: f32) -> Option<Color32> {
    let raw = raw?;
    if raw == "none" {
        return None;
    }
    let base = if let Some(t) = tint {
        t
    } else if raw == "currentColor" {
        Color32::BLACK
    } else {
        parse_hex(raw)?
    };
    Some(base.gamma_multiply(opacity))
}

fn parse_hex(s: &str) -> Option<Color32> {
    let s = s.strip_prefix('#')?;
    if s.len() != 6 {
        return None;
    }
    let n = u32::from_str_radix(s, 16).ok()?;
    Some(Color32::from_rgb(
        ((n >> 16) & 0xff) as u8,
        ((n >> 8) & 0xff) as u8,
        (n & 0xff) as u8,
    ))
}

#[derive(Clone, Copy)]
struct Pt {
    x: f32,
    y: f32,
}

enum Seg {
    Move(Pt),
    Line(Pt),
    Cubic(Pt, Pt, Pt),
    Close,
}

fn parse_path(d: &str) -> Vec<Seg> {
    let mut p = PathParser {
        s: d.as_bytes(),
        i: 0,
    };
    let mut out = Vec::new();
    let mut cx = 0.0;
    let mut cy = 0.0;
    let mut start = Pt { x: 0.0, y: 0.0 };
    let mut cmd = b'M';
    while p.skip() {
        if p.cmd() {
            cmd = p.s[p.i];
            p.i += 1;
        }
        let rel = cmd.is_ascii_lowercase();
        match cmd.to_ascii_uppercase() {
            b'M' => {
                let x = p.num();
                let y = p.num();
                cx = if rel { cx + x } else { x };
                cy = if rel { cy + y } else { y };
                start = Pt { x: cx, y: cy };
                out.push(Seg::Move(start));
                cmd = if rel { b'l' } else { b'L' };
            }
            b'L' => {
                let x = p.num();
                let y = p.num();
                cx = if rel { cx + x } else { x };
                cy = if rel { cy + y } else { y };
                out.push(Seg::Line(Pt { x: cx, y: cy }));
            }
            b'H' => {
                let x = p.num();
                cx = if rel { cx + x } else { x };
                out.push(Seg::Line(Pt { x: cx, y: cy }));
            }
            b'V' => {
                let y = p.num();
                cy = if rel { cy + y } else { y };
                out.push(Seg::Line(Pt { x: cx, y: cy }));
            }
            b'C' => {
                let x1 = p.num();
                let y1 = p.num();
                let x2 = p.num();
                let y2 = p.num();
                let x = p.num();
                let y = p.num();
                let (x1, y1, x2, y2, x, y) = if rel {
                    (cx + x1, cy + y1, cx + x2, cy + y2, cx + x, cy + y)
                } else {
                    (x1, y1, x2, y2, x, y)
                };
                out.push(Seg::Cubic(
                    Pt { x: x1, y: y1 },
                    Pt { x: x2, y: y2 },
                    Pt { x, y },
                ));
                cx = x;
                cy = y;
            }
            b'Q' => {
                let x1 = p.num();
                let y1 = p.num();
                let x = p.num();
                let y = p.num();
                let (qx, qy, x, y) = if rel {
                    (cx + x1, cy + y1, cx + x, cy + y)
                } else {
                    (x1, y1, x, y)
                };
                // Quadratica → cubica.
                let c1 = Pt {
                    x: cx + 2.0 / 3.0 * (qx - cx),
                    y: cy + 2.0 / 3.0 * (qy - cy),
                };
                let c2 = Pt {
                    x: x + 2.0 / 3.0 * (qx - x),
                    y: y + 2.0 / 3.0 * (qy - y),
                };
                out.push(Seg::Cubic(c1, c2, Pt { x, y }));
                cx = x;
                cy = y;
            }
            b'A' => {
                let rx = p.num();
                let ry = p.num();
                let rot = p.num();
                let large = p.num() != 0.0;
                let sweep = p.num() != 0.0;
                let x = p.num();
                let y = p.num();
                let (x, y) = if rel { (cx + x, cy + y) } else { (x, y) };
                arc_to_cubics(cx, cy, rx, ry, rot, large, sweep, x, y, &mut out);
                cx = x;
                cy = y;
            }
            b'Z' => {
                out.push(Seg::Close);
                cx = start.x;
                cy = start.y;
            }
            _ => break,
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn arc_to_cubics(
    x1: f32,
    y1: f32,
    mut rx: f32,
    mut ry: f32,
    phi_deg: f32,
    large: bool,
    sweep: bool,
    x2: f32,
    y2: f32,
    out: &mut Vec<Seg>,
) {
    if rx.abs() < 1e-6 || ry.abs() < 1e-6 {
        out.push(Seg::Line(Pt { x: x2, y: y2 }));
        return;
    }
    rx = rx.abs();
    ry = ry.abs();
    let phi = phi_deg.to_radians();
    let (sin_phi, cos_phi) = phi.sin_cos();
    let dx = (x1 - x2) / 2.0;
    let dy = (y1 - y2) / 2.0;
    let x1p = cos_phi * dx + sin_phi * dy;
    let y1p = -sin_phi * dx + cos_phi * dy;
    let mut rx2 = rx * rx;
    let mut ry2 = ry * ry;
    let x1p2 = x1p * x1p;
    let y1p2 = y1p * y1p;
    let lambda = x1p2 / rx2 + y1p2 / ry2;
    if lambda > 1.0 {
        let s = lambda.sqrt();
        rx *= s;
        ry *= s;
        rx2 = rx * rx;
        ry2 = ry * ry;
    }
    let sign = if large == sweep { -1.0 } else { 1.0 };
    let num = (rx2 * ry2 - rx2 * y1p2 - ry2 * x1p2).max(0.0);
    let den = rx2 * y1p2 + ry2 * x1p2;
    let c = if den == 0.0 {
        0.0
    } else {
        sign * (num / den).sqrt()
    };
    let cxp = c * (rx * y1p / ry);
    let cyp = c * -(ry * x1p / rx);
    let cx = cos_phi * cxp - sin_phi * cyp + (x1 + x2) / 2.0;
    let cy = sin_phi * cxp + cos_phi * cyp + (y1 + y2) / 2.0;
    let v1x = (x1p - cxp) / rx;
    let v1y = (y1p - cyp) / ry;
    let v2x = (-x1p - cxp) / rx;
    let v2y = (-y1p - cyp) / ry;
    let start = angle(1.0, 0.0, v1x, v1y);
    let mut delta = angle(v1x, v1y, v2x, v2y);
    if !sweep && delta > 0.0 {
        delta -= std::f32::consts::TAU;
    } else if sweep && delta < 0.0 {
        delta += std::f32::consts::TAU;
    }
    let n = (delta.abs() / std::f32::consts::FRAC_PI_2).ceil().max(1.0) as usize;
    let step = delta / n as f32;
    for i in 0..n {
        let t1 = start + step * i as f32;
        let t2 = t1 + step;
        cubic_arc(cx, cy, rx, ry, phi, t1, t2, out);
    }
}

fn angle(ux: f32, uy: f32, vx: f32, vy: f32) -> f32 {
    let dot = ux * vx + uy * vy;
    let len = ((ux * ux + uy * uy) * (vx * vx + vy * vy)).sqrt();
    let mut a = (dot / len.max(1e-6)).clamp(-1.0, 1.0).acos();
    if ux * vy - uy * vx < 0.0 {
        a = -a;
    }
    a
}

#[allow(clippy::too_many_arguments)]
fn cubic_arc(cx: f32, cy: f32, rx: f32, ry: f32, phi: f32, t1: f32, t2: f32, out: &mut Vec<Seg>) {
    let dt = t2 - t1;
    let alpha = (4.0 / 3.0) * (dt / 4.0).tan();
    let (s1, c1) = t1.sin_cos();
    let (s2, c2) = t2.sin_cos();
    let (sin_phi, cos_phi) = phi.sin_cos();
    let map = |x: f32, y: f32| Pt {
        x: cx + cos_phi * rx * x - sin_phi * ry * y,
        y: cy + sin_phi * rx * x + cos_phi * ry * y,
    };
    let p1 = map(c1, s1);
    let p2 = map(c2, s2);
    let q1 = map(c1 - alpha * s1, s1 + alpha * c1);
    let q2 = map(c2 + alpha * s2, s2 - alpha * c2);
    let _ = p1;
    out.push(Seg::Cubic(q1, q2, p2));
}

fn flatten_stroke(segs: &[Seg]) -> Vec<Vec<Pt>> {
    let mut lines = Vec::new();
    let mut cur = Vec::new();
    let mut last = Pt { x: 0.0, y: 0.0 };
    let mut start = last;
    for seg in segs {
        match *seg {
            Seg::Move(p) => {
                if cur.len() >= 2 {
                    lines.push(std::mem::take(&mut cur));
                } else {
                    cur.clear();
                }
                cur.push(p);
                last = p;
                start = p;
            }
            Seg::Line(p) => {
                if cur.is_empty() {
                    cur.push(last);
                }
                cur.push(p);
                last = p;
            }
            Seg::Cubic(c1, c2, p) => {
                if cur.is_empty() {
                    cur.push(last);
                }
                let from = last;
                for i in 1..=12 {
                    let t = i as f32 / 12.0;
                    cur.push(cubic(from, c1, c2, p, t));
                }
                last = p;
            }
            Seg::Close => {
                if cur.is_empty() {
                    cur.push(last);
                }
                cur.push(start);
                last = start;
                if cur.len() >= 2 {
                    lines.push(std::mem::take(&mut cur));
                }
            }
        }
    }
    if cur.len() >= 2 {
        lines.push(cur);
    }
    lines
}

fn flatten_fill(segs: &[Seg]) -> Vec<Vec<Pt>> {
    flatten_stroke(segs)
}

fn fill_buf(buf: &mut [u8], w: usize, h: usize, polys: &[Vec<Pt>], color: Color32, even_odd: bool) {
    let mut min_y = f32::MAX;
    let mut max_y = f32::MIN;
    for poly in polys {
        for q in poly {
            min_y = min_y.min(q.y);
            max_y = max_y.max(q.y);
        }
    }
    if !min_y.is_finite() || max_y <= min_y {
        return;
    }
    let y0 = min_y.floor().max(0.0) as i32;
    let y1 = max_y.ceil().min(h as f32) as i32;
    for y in y0..y1 {
        let scan = y as f32 + 0.5;
        let mut hits: Vec<(f32, i32)> = Vec::new();
        for poly in polys {
            let n = poly.len();
            for i in 0..n {
                let a = poly[i];
                let b = poly[(i + 1) % n];
                if (a.y <= scan && b.y > scan) || (b.y <= scan && a.y > scan) {
                    let t = (scan - a.y) / (b.y - a.y);
                    hits.push((a.x + t * (b.x - a.x), if b.y > a.y { 1 } else { -1 }));
                }
            }
        }
        hits.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        let mut wind = 0;
        let mut start_x = 0.0;
        let mut inside = false;
        for (x, wind_delta) in hits {
            let was = if even_odd { wind % 2 != 0 } else { wind != 0 };
            wind += if even_odd { 1 } else { wind_delta };
            let now = if even_odd { wind % 2 != 0 } else { wind != 0 };
            if !was && now {
                start_x = x;
                inside = true;
            } else if was && !now && inside {
                fill_span(buf, w, h, y, start_x, x, color);
                inside = false;
            }
        }
    }
}

fn fill_span(buf: &mut [u8], w: usize, h: usize, y: i32, x0: f32, x1: f32, color: Color32) {
    if y < 0 || y >= h as i32 {
        return;
    }
    let xa = x0.min(x1).floor().max(0.0) as i32;
    let xb = x0.max(x1).ceil().min(w as f32) as i32;
    for x in xa..xb {
        put(buf, w, x, y, color);
    }
}

fn stroke_poly(
    buf: &mut [u8],
    w: usize,
    h: usize,
    pts: &[Pt],
    width: f32,
    color: Color32,
    round_cap: bool,
) {
    if pts.len() < 2 || width <= 0.0 {
        return;
    }
    let r = width * 0.5;
    for pair in pts.windows(2) {
        stroke_seg(buf, w, h, pair[0], pair[1], r, color);
    }
    if round_cap {
        fill_circle(buf, w, h, pts[0], r, color);
        fill_circle(buf, w, h, pts[pts.len() - 1], r, color);
        for p in pts.iter().skip(1).take(pts.len().saturating_sub(2)) {
            fill_circle(buf, w, h, *p, r, color);
        }
    }
}

fn stroke_seg(buf: &mut [u8], w: usize, h: usize, a: Pt, b: Pt, r: f32, color: Color32) {
    let min_x = (a.x.min(b.x) - r).floor().max(0.0) as i32;
    let max_x = (a.x.max(b.x) + r).ceil().min(w as f32) as i32;
    let min_y = (a.y.min(b.y) - r).floor().max(0.0) as i32;
    let max_y = (a.y.max(b.y) + r).ceil().min(h as f32) as i32;
    for y in min_y..max_y {
        for x in min_x..max_x {
            if dist_seg(x as f32 + 0.5, y as f32 + 0.5, a, b) <= r {
                put(buf, w, x, y, color);
            }
        }
    }
}

fn dist_seg(px: f32, py: f32, a: Pt, b: Pt) -> f32 {
    let vx = b.x - a.x;
    let vy = b.y - a.y;
    let len2 = vx * vx + vy * vy;
    let t = if len2 <= 1e-8 {
        0.0
    } else {
        ((px - a.x) * vx + (py - a.y) * vy) / len2
    }
    .clamp(0.0, 1.0);
    let dx = px - (a.x + t * vx);
    let dy = py - (a.y + t * vy);
    (dx * dx + dy * dy).sqrt()
}

fn fill_circle(buf: &mut [u8], w: usize, h: usize, c: Pt, r: f32, color: Color32) {
    if r <= 0.0 {
        return;
    }
    let min_x = (c.x - r).floor().max(0.0) as i32;
    let max_x = (c.x + r).ceil().min(w as f32) as i32;
    let min_y = (c.y - r).floor().max(0.0) as i32;
    let max_y = (c.y + r).ceil().min(h as f32) as i32;
    let r2 = r * r;
    for y in min_y..max_y {
        for x in min_x..max_x {
            let dx = x as f32 + 0.5 - c.x;
            let dy = y as f32 + 0.5 - c.y;
            if dx * dx + dy * dy <= r2 {
                put(buf, w, x, y, color);
            }
        }
    }
}

fn stroke_circle(buf: &mut [u8], w: usize, h: usize, c: Pt, r: f32, width: f32, color: Color32) {
    let outer = r + width * 0.5;
    let inner = (r - width * 0.5).max(0.0);
    let min_x = (c.x - outer).floor().max(0.0) as i32;
    let max_x = (c.x + outer).ceil().min(w as f32) as i32;
    let min_y = (c.y - outer).floor().max(0.0) as i32;
    let max_y = (c.y + outer).ceil().min(h as f32) as i32;
    let o2 = outer * outer;
    let i2 = inner * inner;
    for y in min_y..max_y {
        for x in min_x..max_x {
            let dx = x as f32 + 0.5 - c.x;
            let dy = y as f32 + 0.5 - c.y;
            let d2 = dx * dx + dy * dy;
            if d2 <= o2 && d2 >= i2 {
                put(buf, w, x, y, color);
            }
        }
    }
}

fn fill_round_rect(buf: &mut [u8], w: usize, h: usize, a: Pt, b: Pt, rr: f32, color: Color32) {
    let min_x = a.x.min(b.x);
    let max_x = a.x.max(b.x);
    let min_y = a.y.min(b.y);
    let max_y = a.y.max(b.y);
    let rr = rr
        .min((max_x - min_x) * 0.5)
        .min((max_y - min_y) * 0.5)
        .max(0.0);
    let x0 = min_x.floor().max(0.0) as i32;
    let x1 = max_x.ceil().min(w as f32) as i32;
    let y0 = min_y.floor().max(0.0) as i32;
    let y1 = max_y.ceil().min(h as f32) as i32;
    for y in y0..y1 {
        for x in x0..x1 {
            if in_round_rect(
                x as f32 + 0.5,
                y as f32 + 0.5,
                min_x,
                min_y,
                max_x,
                max_y,
                rr,
            ) {
                put(buf, w, x, y, color);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn stroke_round_rect(
    buf: &mut [u8],
    w: usize,
    h: usize,
    a: Pt,
    b: Pt,
    rr: f32,
    width: f32,
    color: Color32,
) {
    let min_x = a.x.min(b.x);
    let max_x = a.x.max(b.x);
    let min_y = a.y.min(b.y);
    let max_y = a.y.max(b.y);
    let rr = rr
        .min((max_x - min_x) * 0.5)
        .min((max_y - min_y) * 0.5)
        .max(0.0);
    let hw = width * 0.5;
    let x0 = (min_x - hw).floor().max(0.0) as i32;
    let x1 = (max_x + hw).ceil().min(w as f32) as i32;
    let y0 = (min_y - hw).floor().max(0.0) as i32;
    let y1 = (max_y + hw).ceil().min(h as f32) as i32;
    for y in y0..y1 {
        for x in x0..x1 {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            let inside_out = in_round_rect(
                px,
                py,
                min_x - hw,
                min_y - hw,
                max_x + hw,
                max_y + hw,
                rr + hw,
            );
            let inside_in = in_round_rect(
                px,
                py,
                min_x + hw,
                min_y + hw,
                max_x - hw,
                max_y - hw,
                (rr - hw).max(0.0),
            );
            if inside_out && !inside_in {
                put(buf, w, x, y, color);
            }
        }
    }
}

fn in_round_rect(
    px: f32,
    py: f32,
    min_x: f32,
    min_y: f32,
    max_x: f32,
    max_y: f32,
    rr: f32,
) -> bool {
    if px < min_x || px > max_x || py < min_y || py > max_y {
        return false;
    }
    if rr <= 0.0 {
        return true;
    }
    let cx = px.clamp(min_x + rr, max_x - rr);
    let cy = py.clamp(min_y + rr, max_y - rr);
    let dx = px - cx;
    let dy = py - cy;
    dx * dx + dy * dy <= rr * rr
        || (px >= min_x + rr && px <= max_x - rr)
        || (py >= min_y + rr && py <= max_y - rr)
}

fn put(buf: &mut [u8], w: usize, x: i32, y: i32, color: Color32) {
    if x < 0 || y < 0 {
        return;
    }
    let i = ((y as usize) * w + x as usize) * 4;
    if i + 3 >= buf.len() {
        return;
    }
    let src_a = color.a() as u16;
    if src_a == 0 {
        return;
    }
    if src_a == 255 || buf[i + 3] == 0 {
        buf[i] = color.r();
        buf[i + 1] = color.g();
        buf[i + 2] = color.b();
        buf[i + 3] = color.a();
        return;
    }
    let dst_a = buf[i + 3] as u16;
    let out_a = src_a + dst_a * (255 - src_a) / 255;
    if out_a == 0 {
        return;
    }
    for c in 0..3 {
        let src = [color.r(), color.g(), color.b()][c] as u16;
        let dst = buf[i + c] as u16;
        buf[i + c] = ((src * src_a + dst * dst_a * (255 - src_a) / 255) / out_a) as u8;
    }
    buf[i + 3] = out_a as u8;
}

fn downsample(src: &[u8], sw: usize, sh: usize, w: usize, h: usize) -> ColorImage {
    let mut px = vec![0u8; w * h * 4];
    let area = (SS * SS) as u32;
    for y in 0..h {
        for x in 0..w {
            let mut acc = [0u32; 4];
            for oy in 0..SS {
                for ox in 0..SS {
                    let i = ((y * SS + oy) * sw + x * SS + ox) * 4;
                    acc[0] += src[i] as u32;
                    acc[1] += src[i + 1] as u32;
                    acc[2] += src[i + 2] as u32;
                    acc[3] += src[i + 3] as u32;
                }
            }
            let o = (y * w + x) * 4;
            px[o] = (acc[0] / area) as u8;
            px[o + 1] = (acc[1] / area) as u8;
            px[o + 2] = (acc[2] / area) as u8;
            px[o + 3] = (acc[3] / area) as u8;
        }
    }
    let _ = sh;
    ColorImage::from_rgba_unmultiplied([w, h], &px)
}

fn cubic(p0: Pt, p1: Pt, p2: Pt, p3: Pt, t: f32) -> Pt {
    let u = 1.0 - t;
    Pt {
        x: u * u * u * p0.x + 3.0 * u * u * t * p1.x + 3.0 * u * t * t * p2.x + t * t * t * p3.x,
        y: u * u * u * p0.y + 3.0 * u * u * t * p1.y + 3.0 * u * t * t * p2.y + t * t * t * p3.y,
    }
}

struct PathParser<'a> {
    s: &'a [u8],
    i: usize,
}

impl PathParser<'_> {
    fn skip(&mut self) -> bool {
        while self.i < self.s.len()
            && (self.s[self.i].is_ascii_whitespace() || self.s[self.i] == b',')
        {
            self.i += 1;
        }
        self.i < self.s.len()
    }
    fn cmd(&self) -> bool {
        self.i < self.s.len() && self.s[self.i].is_ascii_alphabetic()
    }
    fn num(&mut self) -> f32 {
        self.skip();
        let start = self.i;
        if self.i < self.s.len() && (self.s[self.i] == b'+' || self.s[self.i] == b'-') {
            self.i += 1;
        }
        while self.i < self.s.len() && (self.s[self.i].is_ascii_digit() || self.s[self.i] == b'.') {
            self.i += 1;
        }
        if self.i < self.s.len() && (self.s[self.i] == b'e' || self.s[self.i] == b'E') {
            self.i += 1;
            if self.i < self.s.len() && (self.s[self.i] == b'+' || self.s[self.i] == b'-') {
                self.i += 1;
            }
            while self.i < self.s.len() && self.s[self.i].is_ascii_digit() {
                self.i += 1;
            }
        }
        std::str::from_utf8(&self.s[start..self.i])
            .ok()
            .and_then(|t| t.parse().ok())
            .unwrap_or(0.0)
    }
}

struct Elem {
    tag: &'static str,
    attrs: Vec<(String, String)>,
    inherited_fill: Option<String>,
}

impl Elem {
    fn attr(&self, k: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(a, _)| a == k)
            .map(|(_, v)| v.as_str())
    }
    fn f32(&self, k: &str) -> Option<f32> {
        self.attr(k)?.parse().ok()
    }
    fn opacity(&self) -> f32 {
        self.f32("opacity").unwrap_or(1.0)
    }
    fn fill(&self) -> Option<&str> {
        self.attr("fill").or(self.inherited_fill.as_deref())
    }
    fn even_odd(&self) -> bool {
        self.attr("fill-rule") == Some("evenodd")
    }
}

fn elements(svg: &str) -> Vec<Elem> {
    let mut out = Vec::new();
    let bytes = svg.as_bytes();
    let mut i = 0;
    let mut fill_stack: Vec<Option<String>> = vec![None];
    while i < bytes.len() {
        if bytes[i] == b'<' {
            let rest = &svg[i + 1..];
            if rest.starts_with("/g") {
                if fill_stack.len() > 1 {
                    fill_stack.pop();
                }
                i += 1;
                continue;
            }
            if rest.starts_with('g')
                && rest
                    .as_bytes()
                    .get(1)
                    .is_none_or(|c| !c.is_ascii_alphabetic())
            {
                let end = rest.find('>').unwrap_or(rest.len());
                let attrs = parse_attrs(&rest[..end]);
                let fill = attrs
                    .iter()
                    .find(|(k, _)| k == "fill")
                    .map(|(_, v)| v.clone())
                    .or_else(|| fill_stack.last().cloned().flatten());
                fill_stack.push(fill);
                i += 1 + end;
                continue;
            }
            let tag = if rest.starts_with("path") {
                Some("path")
            } else if rest.starts_with("circle") {
                Some("circle")
            } else if rest.starts_with("rect") {
                Some("rect")
            } else {
                None
            };
            if let Some(tag) = tag {
                let end = rest.find('>').unwrap_or(rest.len());
                out.push(Elem {
                    tag,
                    attrs: parse_attrs(&rest[..end]),
                    inherited_fill: fill_stack.last().cloned().flatten(),
                });
                i += 1 + end;
                continue;
            }
        }
        i += 1;
    }
    out
}

fn parse_attrs(s: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() && b[i].is_ascii_alphabetic() {
        i += 1;
    }
    while i < b.len() {
        while i < b.len() && !b[i].is_ascii_alphabetic() {
            i += 1;
        }
        let ks = i;
        while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'-') {
            i += 1;
        }
        if ks == i {
            break;
        }
        let key = s[ks..i].to_string();
        while i < b.len() && b[i] != b'=' && b[i] != b'>' {
            i += 1;
        }
        if i >= b.len() || b[i] != b'=' {
            continue;
        }
        i += 1;
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= b.len() {
            break;
        }
        let quote = b[i];
        if quote != b'"' && quote != b'\'' {
            continue;
        }
        i += 1;
        let vs = i;
        while i < b.len() && b[i] != quote {
            i += 1;
        }
        out.push((key, s[vs..i].to_string()));
        if i < b.len() {
            i += 1;
        }
    }
    out
}

fn view_box(svg: &str) -> Option<[f32; 4]> {
    let key = "viewBox=\"";
    let i = svg.find(key)? + key.len();
    let j = svg[i..].find('"')? + i;
    let mut n = svg[i..j].split_whitespace();
    Some([
        n.next()?.parse().ok()?,
        n.next()?.parse().ok()?,
        n.next()?.parse().ok()?,
        n.next()?.parse().ok()?,
    ])
}

fn attr_f32(svg: &str, name: &str) -> Option<f32> {
    let key = format!("{name}=\"");
    let i = svg.find(&key)? + key.len();
    let j = svg[i..].find('"')? + i;
    svg[i..j].parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_path_si_legge() {
        let svg = include_str!("../../../assets/ters/icons/dark/ui/Home.svg");
        let els = elements(svg);
        assert!(els.iter().any(|e| e.tag == "path"));
        let path = els.iter().find(|e| e.tag == "path");
        assert!(path.is_some());
        let d = path.and_then(|p| p.attr("d")).unwrap_or("");
        assert!(!parse_path(d).is_empty());
    }

    #[test]
    fn tutte_le_icone_ui_si_leggono() {
        let icons = [
            crate::icons_data::UI_HOME_DARK,
            crate::icons_data::UI_LOCK_DARK,
            crate::icons_data::UI_CLIP_DARK,
            crate::icons_data::UI_QR_DARK,
            crate::icons_data::UI_REFRESH_DARK,
            crate::icons_data::ILLUSTRATIONS_PERSON_DARK,
            crate::icons_data::ILLUSTRATIONS_RING_DARK,
        ];
        for svg in icons {
            let els = elements(svg);
            assert!(!els.is_empty(), "svg senza forme");
            for el in els {
                if el.tag == "path" {
                    let d = el.attr("d").unwrap_or("");
                    assert!(!d.is_empty(), "path senza d");
                    assert!(!parse_path(d).is_empty(), "{d}");
                }
            }
        }
    }

    #[test]
    fn logo_ters_ha_foro_evenodd() {
        let svg = include_str!("../../../assets/ters/brand/TERS_Icon.svg");
        let els = elements(svg);
        let t = els.iter().find(|e| e.even_odd());
        assert!(t.is_some());
        let d = t.and_then(|e| e.attr("d")).unwrap_or("");
        assert_eq!(flatten_fill(&parse_path(d)).len(), 3);
    }

    #[test]
    fn icona_ters_raster_ha_scudo_e_t() {
        let svg = include_str!("../../../assets/ters/brand/TERS_Icon.svg");
        let img = rasterize(svg, 32, 32, None);
        let px = img.pixels();
        let center = px[16 * 32 + 16];
        assert!(center.a() > 200, "centro opaco");
        assert!(center.g() > 180 && center.r() > 140, "T lime al centro");
        let shield = px[4 * 32 + 16];
        assert!(shield.a() > 200, "scudo opaco");
        assert!(shield.r() < 50 && shield.g() < 50, "scudo grafite");
        let holes = px.iter().filter(|c| c.a() < 40).count();
        assert!(holes > 20, "fori evenodd e fondo trasparente");
    }

    #[test]
    fn chiave_raster_ha_anello_e_stelo() {
        let svg = include_str!("../../../assets/ters/icons/dark/ui/Key.svg");
        let img = rasterize(svg, 24, 24, None);
        let px = img.pixels();
        assert!(
            px.iter().any(|c| c.a() > 80 && c.r() > 180 && c.g() > 180),
            "anello chiaro"
        );
        assert!(
            px.iter()
                .any(|c| c.a() > 80 && c.g() > 180 && c.r() > 140 && c.b() < 80),
            "stelo lime"
        );
    }
}
