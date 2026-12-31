//! Piccolo motore 3D disegnato con i poligoni di egui: i due archi del marchio
//! e lo schema della macchina. Niente scheda grafica né librerie in più.

use egui::{Color32, Painter, Pos2, Rect, Sense, Shape, Stroke, Ui, Vec2, pos2, vec2};
use std::f32::consts::{PI, TAU};

use crate::{Parte, aspetto, theme};

type P3 = [f32; 3];

struct Faccia {
    punti: Vec<P3>,
    colore: [f32; 3],
    lucido: f32,
}

#[derive(Clone, Copy)]
struct Vista {
    centro: Pos2,
    yaw: f32,
    pitch: f32,
    scala: f32,
    cam: f32,
}

impl Vista {
    fn gira(&self, [x, y, z]: P3) -> P3 {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        let a = x * cy + z * sy;
        let b = -x * sy + z * cy;
        [a, y * cp - b * sp, y * sp + b * cp]
    }

    fn schermo(&self, q: P3) -> Pos2 {
        let f = self.cam / (self.cam - q[2]).max(0.05) * self.scala;
        pos2(self.centro.x + q[0] * f, self.centro.y - q[1] * f)
    }

    fn punto(&self, p: P3) -> Pos2 {
        self.schermo(self.gira(p))
    }
}

/// Disegna le facce dalla più lontana; luce dall'alto a sinistra.
fn dipingi(p: &Painter, facce: &[Faccia], v: Vista, opaco: f32) {
    let mut out: Vec<(f32, Vec<Pos2>, Color32)> = Vec::with_capacity(facce.len() / 2);
    for f in facce {
        let q: Vec<P3> = f.punti.iter().map(|x| v.gira(*x)).collect();
        let [a, b, c] = [q[0], q[1], q[2]];
        let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let w = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let mut n = [
            u[1] * w[2] - u[2] * w[1],
            u[2] * w[0] - u[0] * w[2],
            u[0] * w[1] - u[1] * w[0],
        ];
        let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        if l < 1e-9 {
            continue;
        }
        n = n.map(|k| k / l);
        let k = 1.0 / q.len() as f32;
        let m = q.iter().fold([0.0; 3], |m, x| {
            [m[0] + x[0] * k, m[1] + x[1] * k, m[2] + x[2] * k]
        });
        if -n[0] * m[0] - n[1] * m[1] + n[2] * (v.cam - m[2]) <= 0.0 {
            continue;
        }
        let luce = (n[0] * -0.42 + n[1] * 0.68 + n[2] * 0.6).max(0.0);
        let riflesso = (n[0] * -0.24 + n[1] * 0.39 + n[2] * 0.89).max(0.0).powi(26) * f.lucido;
        let bordo = (1.0 - n[2].abs()).powi(3) * 0.22 * f.lucido;
        let col = [0, 1, 2].map(|i| {
            (f.colore[i] * (0.4 + 0.66 * luce) + 255.0 * riflesso + [40.0, 90.0, 200.0][i] * bordo)
                .clamp(0.0, 255.0) as u8
        });
        let col = Color32::from_rgb(col[0], col[1], col[2]).gamma_multiply(opaco);
        out.push((m[2], q.iter().map(|x| v.schermo(*x)).collect(), col));
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    // Un'unica maglia. Ogni faccia copre un pelo più del suo e sfuma nell'ultimo
    // pixel: niente fessure e bordi lisci, senza chiedere nulla alla scheda grafica.
    let mut m = egui::Mesh::default();
    for (_, pts, c) in out {
        let mezzo = pts.iter().fold(Vec2::ZERO, |s, q| s + q.to_vec2()) / pts.len() as f32;
        let n = pts.len() as u32;
        let base = m.vertices.len() as u32;
        for (piu, c) in [(0.3, c), (1.3, Color32::TRANSPARENT)] {
            for q in &pts {
                let d = q.to_vec2() - mezzo;
                m.colored_vertex((mezzo + d * (1.0 + piu / d.length().max(0.5))).to_pos2(), c);
            }
        }
        for i in 1..n - 1 {
            m.add_triangle(base, base + i, base + i + 1);
        }
        for i in 0..n {
            let j = (i + 1) % n;
            m.add_triangle(base + i, base + j, base + n + j);
            m.add_triangle(base + i, base + n + j, base + n + i);
        }
    }
    p.add(Shape::mesh(m));
}

fn arco(
    lato: f32,
    g: f32,
    r: f32,
    fine: bool,
    colore: [f32; 3],
    lucido: f32,
    out: &mut Vec<Faccia>,
) {
    let (n, m) = if fine { (40, 16) } else { (24, 10) };
    let cappa = 4;
    let sez = |a: f32, rr: f32, fuori: f32| -> Vec<P3> {
        let (ny, nx) = a.sin_cos();
        let (tx, ty) = (-ny * fuori, nx * fuori);
        (0..m)
            .map(|i| {
                let b = i as f32 / m as f32 * TAU;
                let (w, k) = ((b.sin() * rr), (b.cos() * rr));
                [lato * g + nx * (1.0 + k) + tx, ny * (1.0 + k) + ty, w]
            })
            .collect()
    };
    let a0 = if lato < 0.0 { PI / 2.0 } else { -PI / 2.0 };
    let mut anelli = Vec::new();
    for i in (1..=cappa).rev() {
        let h = i as f32 / cappa as f32 * PI / 2.0;
        anelli.push(sez(a0, r * h.cos() + 1e-3, -r * h.sin()));
    }
    for i in 0..=n {
        anelli.push(sez(a0 + i as f32 / n as f32 * PI, r, 0.0));
    }
    for i in 1..=cappa {
        let h = i as f32 / cappa as f32 * PI / 2.0;
        anelli.push(sez(a0 + PI, r * h.cos() + 1e-3, r * h.sin()));
    }
    for w in anelli.windows(2) {
        for j in 0..m {
            let k = (j + 1) % m;
            out.push(Faccia {
                punti: vec![w[0][j], w[1][j], w[1][k], w[0][k]],
                colore,
                lucido,
            });
        }
    }
}

fn scatola(c: P3, d: P3, colore: [f32; 3], lucido: f32, out: &mut Vec<Faccia>) {
    let v = |i: f32, j: f32, k: f32| {
        [
            c[0] + i * d[0] / 2.0,
            c[1] + j * d[1] / 2.0,
            c[2] + k * d[2] / 2.0,
        ]
    };
    let (o, u) = (-1.0, 1.0);
    for punti in [
        vec![v(o, o, u), v(u, o, u), v(u, u, u), v(o, u, u)],
        vec![v(u, o, o), v(o, o, o), v(o, u, o), v(u, u, o)],
        vec![v(u, o, u), v(u, o, o), v(u, u, o), v(u, u, u)],
        vec![v(o, o, o), v(o, o, u), v(o, u, u), v(o, u, o)],
        vec![v(o, u, u), v(u, u, u), v(u, u, o), v(o, u, o)],
        vec![v(o, o, o), v(u, o, o), v(u, o, u), v(o, o, u)],
    ] {
        out.push(Faccia {
            punti,
            colore,
            lucido,
        });
    }
}

struct Cilindro {
    c: P3,
    r: f32,
    h: f32,
    giro: f32,
    lati: usize,
    lente: bool,
}

fn cilindro(q: Cilindro, colore: [f32; 3], lucido: f32, out: &mut Vec<Faccia>) {
    let n = q.lati;
    let p = |i: usize, u: f32| -> P3 {
        let b = i as f32 / n as f32 * TAU;
        let k = if q.lente {
            q.r * (1.0 + 0.13 * (2.0 * b).cos() + 0.05 * (3.0 * b).cos())
        } else {
            q.r
        };
        let a = b + q.giro;
        [
            q.c[0] + a.cos() * k,
            q.c[1] + u * q.h / 2.0,
            q.c[2] - a.sin() * k,
        ]
    };
    for i in 0..n {
        out.push(Faccia {
            punti: vec![p(i, -1.0), p(i + 1, -1.0), p(i + 1, 1.0), p(i, 1.0)],
            colore,
            lucido,
        });
    }
    out.push(Faccia {
        punti: (0..n).map(|i| p(i, 1.0)).collect(),
        colore,
        lucido,
    });
}

/// Come si presentano gli archi.
#[derive(Clone, Copy, Debug)]
pub struct Anello {
    /// Quanto sono distanti dal centro, in raggi.
    pub distanza: f32,
    /// Quanto oscillano: 1 pieno, 0 fermi.
    pub ampiezza: f32,
    /// Attraversamento, da 0 (fermi) a 1 (passati attraverso).
    pub via: f32,
}

#[derive(Clone, Copy, Default)]
struct Molla {
    g: f32,
    v: f32,
    topo: Vec2,
    pronta: bool,
}

/// Disegna i due archi del marchio nel riquadro.
pub fn anello(ui: &Ui, rect: Rect, id: &str, a: Anello) {
    let fermo = !aspetto::effetti();
    let ctx = ui.ctx();
    let chiave = egui::Id::unique(("anello", id));
    let mut m: Molla = ctx.data(|d| d.get_temp(chiave)).unwrap_or_default();
    let t = ctx.input(|i| i.time) as f32;
    let dt = (ctx.input(|i| i.stable_dt) * 60.0).clamp(0.2, 3.0);
    if fermo || !m.pronta {
        m.g = a.distanza + if fermo { 0.0 } else { 0.5 };
        m.pronta = true;
        m.v = 0.0;
    } else {
        m.v = m.v * 0.8_f32.powf(dt) + (a.distanza - m.g) * 0.045 * dt;
        m.g += m.v * dt;
    }
    let vuole = ctx.pointer_latest_pos().map_or(Vec2::ZERO, |p| {
        (p - ctx.content_rect().center()) / ctx.content_rect().size()
    });
    m.topo += (if fermo { Vec2::ZERO } else { vuole } - m.topo) * (0.06 * dt).min(1.0);
    ctx.data_mut(|d| d.insert_temp(chiave, m));
    let e = a.via.clamp(0.0, 1.0);
    let (yaw, pitch) = if fermo {
        (0.0, 0.0)
    } else {
        (
            ((t * 0.7).sin() * 0.3 + m.topo.x * 0.7) * a.ampiezza + TAU * (1.0 - (1.0 - e).powi(3)),
            ((t * 0.53 + 1.0).sin() * 0.14 - m.topo.y * 0.5) * a.ampiezza,
        )
    };
    let scala = (rect.height() / 2.36).min(rect.width() / (2.0 * (a.distanza + 1.1)))
        * (1.0 + 3.4 * e * e * e);
    let p = ui.painter().with_clip_rect(if e > 0.0 {
        ui.clip_rect()
    } else {
        rect.expand(rect.height() * 0.08).intersect(ui.clip_rect())
    });
    let scuro = theme::is_dark();
    if a.ampiezza >= 1.0 && !fermo {
        for i in 0..46 {
            let i = i as f32;
            let s = (i * 91.7).sin() * 0.5 + 0.5;
            let u = (i * 47.3).sin() * 0.5 + 0.5;
            let k = (i / 46.0 + t * (0.035 + s * 0.03)).fract();
            let g = i * 2.4 + t * 0.08;
            let r = 1.25 + u * 2.2 - k * 0.9;
            let c = rect.center() + vec2(g.cos(), g.sin() * 0.72) * r * scala * (1.0 + k * 0.3);
            let col = if i % 3.0 == 0.0 {
                theme::text()
            } else {
                theme::COMANDA
            };
            p.circle_filled(
                c,
                0.7 + s * 1.3 * (1.0 + k),
                col.gamma_multiply((k * PI).sin() * 0.5),
            );
        }
    }
    let (chiaro, lucido) = if scuro {
        ([232.0, 237.0, 245.0], 0.5)
    } else {
        ([26.0, 32.0, 44.0], 0.75)
    };
    let fine = rect.height() > 160.0;
    let mut f = Vec::new();
    arco(-1.0, m.g, 0.064, fine, chiaro, lucido, &mut f);
    arco(1.0, m.g, 0.064, fine, [40.0, 116.0, 250.0], 0.65, &mut f);
    let v = Vista {
        centro: rect.center(),
        yaw,
        pitch,
        scala,
        cam: if a.ampiezza < 1.0 { 14.0 } else { 6.0 },
    };
    dipingi(&p, &f, v, 1.0 - ((e - 0.55) / 0.45).max(0.0));
    if !fermo {
        ctx.request_repaint_after(std::time::Duration::from_millis(16));
    }
}

/// Schema della macchina: in giallo la parte che sta per muoversi. Si gira
/// trascinando. È uno schema generico, non la macchina del cliente.
pub fn macchina(ui: &mut Ui, lato: Vec2, parte: Parte) {
    let (rect, resp) = ui.allocate_exact_size(lato, Sense::drag());
    crate::art::accessibile(
        ui,
        &resp,
        crate::lingua::t("Machine diagram: the part that moves is yellow"),
    );
    ui.painter()
        .rect_filled(rect, egui::CornerRadius::same(12), theme::fill());
    let id = resp.id.with("giro");
    let mut giro: Vec2 = ui.ctx().data(|d| d.get_temp(id)).unwrap_or(Vec2::ZERO);
    if resp.dragged() {
        giro += resp.drag_delta() * vec2(0.01, 0.008);
        giro.y = giro.y.clamp(-0.3, 0.9);
        ui.ctx().data_mut(|d| d.insert_temp(id, giro));
    }
    let _ = resp.on_hover_cursor(egui::CursorIcon::Grab);
    let fermo = !aspetto::effetti();
    let t = if fermo {
        1.0
    } else {
        ui.input(|i| i.time) as f32
    };
    let ciclo = parte == Parte::Ciclo;
    let asse = parte == Parte::Asse || ciclo;
    let mandrino = parte == Parte::Mandrino || ciclo;
    let (g, g2) = if theme::is_dark() {
        ([150.0, 162.0, 180.0], [92.0, 103.0, 122.0])
    } else {
        ([168.0, 178.0, 194.0], [122.0, 133.0, 152.0])
    };
    let giallo = [255.0, 176.0, 32.0];
    let zz = if asse {
        -0.2 + (t * 1.5).sin() * 0.2
    } else {
        0.0
    };
    let v = Vista {
        centro: rect.center(),
        yaw: -0.55 + giro.x + if fermo { 0.0 } else { (t * 0.4).sin() * 0.16 },
        pitch: 0.36 + giro.y,
        scala: rect.height() / 3.75,
        cam: 8.0,
    };
    let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    for j in 0..2 {
        let k = if fermo {
            0.5
        } else {
            (t * 0.45 + j as f32 / 2.0).fract()
        };
        let r = 1.35 + k * 0.55;
        let pts = (0..=48)
            .map(|i| {
                let a = i as f32 / 48.0 * TAU;
                v.punto([a.cos() * r, -1.12, a.sin() * r])
            })
            .collect();
        p.add(Shape::line(
            pts,
            Stroke::new(2.0, theme::FERMO.gamma_multiply((1.0 - k) * 0.75)),
        ));
    }
    let f = &mut Vec::new();
    let cil = |c, r, h, giro, lati, lente| Cilindro {
        c,
        r,
        h,
        giro,
        lati,
        lente,
    };
    scatola([0.0, -1.0, 0.0], [2.3, 0.22, 1.7], g2, 0.15, f);
    cilindro(cil([0.0, -0.82, 0.1], 0.5, 0.12, 0.0, 28, false), g, 0.3, f);
    let lente = cil(
        [0.0, -0.7, 0.1],
        0.42,
        0.07,
        if ciclo { t * 0.9 } else { 0.5 },
        36,
        true,
    );
    cilindro(
        lente,
        if ciclo { giallo } else { [96.0, 205.0, 240.0] },
        0.7,
        f,
    );
    scatola([-1.0, 0.06, -0.35], [0.2, 1.9, 0.3], g, 0.2, f);
    scatola([1.0, 0.06, -0.35], [0.2, 1.9, 0.3], g, 0.2, f);
    scatola([0.0, 1.02, -0.35], [2.2, 0.26, 0.36], g, 0.2, f);
    let a = if asse { giallo } else { g };
    scatola([0.0, 0.62 + zz, -0.02], [0.5, 0.62, 0.3], a, 0.25, f);
    cilindro(
        cil([0.0, 0.2 + zz, 0.1], 0.13, 0.34, 0.0, 20, false),
        if asse { giallo } else { g2 },
        0.4,
        f,
    );
    cilindro(
        cil(
            [0.0, -0.12 + zz, 0.1],
            0.09,
            0.34,
            if mandrino { t * 5.0 } else { 0.4 },
            6,
            false,
        ),
        if mandrino {
            giallo
        } else {
            [205.0, 212.0, 224.0]
        },
        0.6,
        f,
    );
    dipingi(&p, f, v, 1.0);
    if asse {
        let s = Stroke::new(2.4, theme::FERMO);
        let (a, b) = (v.punto([0.62, 0.98, 0.1]), v.punto([0.62, 0.02, 0.1]));
        p.line_segment([a, b], s);
        for (q, d) in [(a, 7.0), (b, -7.0)] {
            p.add(Shape::line(vec![q + vec2(-6.0, d), q, q + vec2(6.0, d)], s));
        }
    }
    if !fermo {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(16));
    }
}
