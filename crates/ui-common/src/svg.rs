//! Disegno degli SVG TERS con il painter di egui. Nessuna dipendenza nuova:
//! gli SVG del pacchetto usano path, circle e rect, senza testo né raster.

use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, pos2};

/// Disegna un SVG nel riquadro, scalato sul viewBox.
pub fn paint(p: &Painter, rect: Rect, svg: &str, tint: Option<Color32>) {
    let vb = view_box(svg).unwrap_or([0.0, 0.0, 24.0, 24.0]);
    let sx = rect.width() / vb[2].max(0.001);
    let sy = rect.height() / vb[3].max(0.001);
    let s = sx.min(sy);
    let ox = rect.center().x - (vb[0] + vb[2] / 2.0) * s;
    let oy = rect.center().y - (vb[1] + vb[3] / 2.0) * s;
    let map = |x: f32, y: f32| pos2(ox + x * s, oy + y * s);
    let default_sw = attr_f32(svg, "stroke-width").unwrap_or(1.8);

    for el in elements(svg) {
        match el.tag {
            "path" => {
                if let Some(d) = el.attr("d") {
                    let segs = parse_path(d);
                    paint_segs(p, &map, s, &segs, &el, default_sw, tint);
                }
            }
            "circle" => {
                let cx = el.f32("cx").unwrap_or(0.0);
                let cy = el.f32("cy").unwrap_or(0.0);
                let r = el.f32("r").unwrap_or(0.0);
                let c = map(cx, cy);
                if let Some(fill) = paint_color(el.attr("fill"), tint, el.opacity()) {
                    p.circle_filled(c, r * s, fill);
                }
                if let Some(stroke) = paint_color(el.attr("stroke"), tint, el.opacity()) {
                    let w = el.f32("stroke-width").unwrap_or(default_sw) * s;
                    p.circle_stroke(c, r * s, Stroke::new(w.max(1.0), stroke));
                }
            }
            "rect" => {
                let x = el.f32("x").unwrap_or(0.0);
                let y = el.f32("y").unwrap_or(0.0);
                let w = el.f32("width").unwrap_or(0.0);
                let h = el.f32("height").unwrap_or(0.0);
                let rr = el.f32("rx").or_else(|| el.f32("ry")).unwrap_or(0.0) * s;
                let r = Rect::from_min_max(map(x, y), map(x + w, y + h));
                let radius = egui::CornerRadius::same(rr.round().clamp(0.0, 255.0) as u8);
                if let Some(fill) = paint_color(el.attr("fill"), tint, el.opacity()) {
                    p.rect_filled(r, radius, fill);
                }
                if let Some(stroke) = paint_color(el.attr("stroke"), tint, el.opacity()) {
                    let sw = el.f32("stroke-width").unwrap_or(default_sw) * s;
                    p.rect_stroke(
                        r,
                        radius,
                        Stroke::new(sw.max(1.0), stroke),
                        egui::StrokeKind::Middle,
                    );
                }
            }
            _ => {}
        }
    }
}

fn paint_segs(
    p: &Painter,
    map: &dyn Fn(f32, f32) -> Pos2,
    scale: f32,
    segs: &[Seg],
    el: &Elem,
    default_sw: f32,
    tint: Option<Color32>,
) {
    let opacity = el.opacity();
    if let Some(fill) = paint_color(el.fill(), tint, opacity) {
        let polys: Vec<Vec<Pos2>> = flatten_fill(segs)
            .into_iter()
            .filter(|poly| poly.len() >= 3)
            .map(|poly| poly.iter().map(|q| map(q.x, q.y)).collect())
            .collect();
        fill_polygons(p, &polys, fill, el.even_odd());
    }
    if let Some(stroke) = paint_color(el.attr("stroke"), tint, opacity) {
        let w = (el.f32("stroke-width").unwrap_or(default_sw) * scale).max(1.0);
        for line in flatten_stroke(segs) {
            if line.len() >= 2 {
                let pts: Vec<Pos2> = line.iter().map(|q| map(q.x, q.y)).collect();
                p.add(Shape::line(pts, Stroke::new(w, stroke)));
            }
        }
    }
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

/// Riempie poligoni anche concavi, con fori `evenodd` o `nonzero`.
fn fill_polygons(p: &Painter, polys: &[Vec<Pos2>], color: Color32, even_odd: bool) {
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
    let mut mesh = egui::Mesh::default();
    let y0 = min_y.floor();
    let y1 = max_y.ceil();
    let mut y = y0;
    while y < y1 {
        let scan = y + 0.5;
        let mut hits: Vec<(f32, i32)> = Vec::new();
        for poly in polys {
            let n = poly.len();
            for i in 0..n {
                let a = poly[i];
                let b = poly[(i + 1) % n];
                if (a.y <= scan && b.y > scan) || (b.y <= scan && a.y > scan) {
                    let t = (scan - a.y) / (b.y - a.y);
                    let x = a.x + t * (b.x - a.x);
                    let wind = if b.y > a.y { 1 } else { -1 };
                    hits.push((x, wind));
                }
            }
        }
        hits.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        let mut wind = 0;
        let mut start_x = 0.0;
        let mut inside = false;
        for (x, w) in hits {
            let was = if even_odd { wind % 2 != 0 } else { wind != 0 };
            wind += if even_odd { 1 } else { w };
            let now = if even_odd { wind % 2 != 0 } else { wind != 0 };
            if !was && now {
                start_x = x;
                inside = true;
            } else if was && !now && inside {
                add_span(&mut mesh, start_x, x, y, y + 1.0, color);
                inside = false;
            }
        }
        y += 1.0;
    }
    if !mesh.is_empty() {
        p.add(Shape::mesh(mesh));
    }
}

fn add_span(mesh: &mut egui::Mesh, x0: f32, x1: f32, y0: f32, y1: f32, color: Color32) {
    if x1 - x0 < 0.2 {
        return;
    }
    let i = mesh.vertices.len() as u32;
    mesh.colored_vertex(pos2(x0, y0), color);
    mesh.colored_vertex(pos2(x1, y0), color);
    mesh.colored_vertex(pos2(x1, y1), color);
    mesh.colored_vertex(pos2(x0, y1), color);
    mesh.add_triangle(i, i + 1, i + 2);
    mesh.add_triangle(i, i + 2, i + 3);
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
}
