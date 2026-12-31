//! Indicare e disegnare sullo schermo del cliente. I segni si vedono qui e, se
//! il tecnico vuole, anche sul PC del cliente.

use super::Viewer;
use eframe::egui;
use egui::{CornerRadius, Rect, Stroke, StrokeKind, Vec2, pos2, vec2};
use ters_industry_ui_common::forma::{self, Comando, icone};
use ters_industry_ui_common::lingua::t;
use ters_industry_ui_common::{Area, ChatAction, Forma, Segno, segni, theme};

/// Strumento in mano.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Penna {
    /// Sceglie e sposta.
    Scegli,
    /// Disegna questa forma.
    Forma(Forma),
}

/// Segni della sessione e strumento in uso.
pub(super) struct Disegno {
    /// Si sta disegnando.
    pub acceso: bool,
    penna: Penna,
    colore: u8,
    pub segni: Vec<Segno>,
    bozza: Option<Segno>,
    scelto: Option<usize>,
    prima: Vec<Vec<Segno>>,
    testo: Option<([u16; 2], String)>,
    presa: Option<[u16; 2]>,
    /// Il cliente li vede.
    visibili: bool,
    /// Ultimi segni mandati al cliente.
    mandati: Vec<Segno>,
    schermo: u32,
}

impl Default for Disegno {
    fn default() -> Self {
        Disegno {
            acceso: false,
            penna: Penna::Forma(Forma::Archi),
            colore: 0,
            segni: Vec::new(),
            bozza: None,
            scelto: None,
            prima: Vec::new(),
            testo: None,
            presa: None,
            visibili: true,
            mandati: Vec::new(),
            schermo: 0,
        }
    }
}

impl Disegno {
    /// Allinea lo schermo dei segni messi dalla vetrina.
    #[cfg(debug_assertions)]
    pub fn mostra_schermo(&mut self, s: &std::sync::Mutex<super::Shared>) {
        self.schermo = s.lock().map(|s| s.monitor).unwrap_or(0);
    }

    fn ricorda(&mut self) {
        self.prima.push(self.segni.clone());
        if self.prima.len() > 40 {
            self.prima.remove(0);
        }
    }

    pub fn annulla(&mut self) {
        if let Some(p) = self.prima.pop() {
            self.segni = p;
            self.bozza = None;
            self.scelto = None;
            self.testo = None;
        }
    }

    pub fn pulisci(&mut self) {
        if !self.segni.is_empty() {
            self.ricorda();
            self.segni.clear();
        }
        self.bozza = None;
        self.scelto = None;
        self.testo = None;
    }

    fn elimina(&mut self) {
        if let Some(i) = self.scelto.take()
            && i < self.segni.len()
        {
            self.ricorda();
            self.segni.remove(i);
        }
    }

    /// Chiude il segno in corso. Un clic con gli archi vale un'indicazione.
    fn chiudi(&mut self, r: Rect) {
        let Some(mut b) = self.bozza.take() else {
            return;
        };
        let (Some(a), Some(z)) = (b.punti.first().copied(), b.punti.last().copied()) else {
            return;
        };
        let (pa, pz) = (segni::punto(r, a), segni::punto(r, z));
        let lungo = pa.distance(pz);
        if b.forma == Forma::Archi && lungo < 16.0 {
            let d = vec2(56.0, 28.0);
            b.punti = vec![segni::da_punto(r, pa - d), segni::da_punto(r, pa + d)];
        } else if lungo < 5.0 && b.punti.len() < 4 {
            return;
        }
        self.ricorda();
        self.segni.push(b);
    }

    fn metti_testo(&mut self) {
        if let Some((p, s)) = self.testo.take()
            && !s.trim().is_empty()
        {
            self.ricorda();
            self.segni.push(Segno {
                forma: Forma::Testo,
                colore: self.colore,
                punti: vec![p],
                testo: s.trim().chars().take(120).collect(),
            });
        }
    }

    pub fn finito(&mut self, r: Rect) {
        self.metti_testo();
        self.chiudi(r);
        self.acceso = false;
        self.scelto = None;
    }

    fn puntatore(&mut self, resp: &egui::Response, r: Rect) {
        let Some(p) = resp.interact_pointer_pos() else {
            if resp.drag_stopped() {
                self.chiudi(r);
            }
            return;
        };
        if !r.contains(p) && !resp.dragged() && !resp.drag_stopped() {
            return;
        }
        let q = segni::da_punto(r, p);
        match self.penna {
            Penna::Scegli => {
                if resp.drag_started() || resp.clicked() {
                    self.scelto = self
                        .segni
                        .iter()
                        .rposition(|s| segni::riquadro(s, r).contains(p));
                    if self.scelto.is_some() && resp.drag_started() {
                        self.ricorda();
                        self.presa = Some(q);
                    }
                } else if resp.dragged()
                    && let (Some(i), Some(da)) = (self.scelto, self.presa)
                    && let Some(s) = self.segni.get_mut(i)
                {
                    for x in &mut s.punti {
                        for k in 0..2 {
                            let v = i32::from(x[k]) + i32::from(q[k]) - i32::from(da[k]);
                            x[k] = v.clamp(0, 65535) as u16;
                        }
                    }
                    self.presa = Some(q);
                }
                if resp.drag_stopped() {
                    self.presa = None;
                }
            }
            Penna::Forma(Forma::Testo) => {
                if resp.clicked() {
                    self.metti_testo();
                    self.testo = Some((q, String::new()));
                }
            }
            Penna::Forma(Forma::Numero) => {
                if resp.clicked() {
                    let n = 1 + self
                        .segni
                        .iter()
                        .filter(|s| s.forma == Forma::Numero)
                        .filter_map(|s| s.testo.parse::<u8>().ok())
                        .max()
                        .unwrap_or(0);
                    self.ricorda();
                    self.segni.push(Segno {
                        forma: Forma::Numero,
                        colore: self.colore,
                        punti: vec![q],
                        testo: n.min(99).to_string(),
                    });
                }
            }
            Penna::Forma(forma) => {
                if resp.drag_started() || resp.clicked() {
                    self.scelto = None;
                    self.bozza = Some(Segno {
                        forma,
                        colore: self.colore,
                        punti: vec![q, q],
                        testo: String::new(),
                    });
                } else if resp.dragged()
                    && let Some(b) = &mut self.bozza
                {
                    if forma == Forma::Penna {
                        // Tratti lunghi: un punto ogni 2 px basta.
                        if b.punti.len() < 1500
                            && b.punti
                                .last()
                                .is_none_or(|u| segni::punto(r, *u).distance(p) > 2.0)
                        {
                            b.punti.push(q);
                        }
                    } else if let Some(u) = b.punti.last_mut() {
                        *u = q;
                    }
                }
                if resp.drag_stopped() || resp.clicked() {
                    self.chiudi(r);
                }
            }
        }
    }

    pub fn dipingi(&self, p: &egui::Painter, r: Rect) {
        for (i, s) in self.segni.iter().chain(&self.bozza).enumerate() {
            segni::dipingi(p, r, s, None);
            if self.scelto == Some(i) {
                p.rect_stroke(
                    segni::riquadro(s, r),
                    CornerRadius::same(4),
                    Stroke::new(1.5, egui::Color32::WHITE),
                    StrokeKind::Outside,
                );
            }
        }
    }

    /// I segni da mandare, se sono cambiati dall'ultima volta.
    fn da_mandare(&mut self) -> Option<Vec<Segno>> {
        let ora = if self.visibili {
            self.segni.clone()
        } else {
            Vec::new()
        };
        if ora == self.mandati {
            return None;
        }
        self.mandati.clone_from(&ora);
        Some(ora)
    }
}

impl Viewer {
    /// Puntatore, casella di testo e strumenti, mentre si disegna.
    pub(super) fn disegna(
        &mut self,
        ui: &mut egui::Ui,
        resp: &egui::Response,
        r: Rect,
        campo: Rect,
    ) {
        let ctx = ui.ctx().clone();
        self.disegno.puntatore(resp, r);
        if let Some((p, s)) = &mut self.disegno.testo {
            let mut fine = false;
            let mut via = false;
            egui::Area::new(egui::Id::unique("testo-segno"))
                .order(egui::Order::Foreground)
                .fixed_pos(segni::punto(r, *p))
                .show(&ctx, |ui| {
                    forma::foglio(4).show(ui, |ui| {
                        let e = ui.add(
                            egui::TextEdit::singleline(s)
                                .hint_text(t("Write, then Enter"))
                                .desired_width(200.0)
                                .char_limit(120),
                        );
                        e.request_focus();
                        fine = ui.input(|i| i.key_pressed(egui::Key::Enter));
                        via = ui.input(|i| i.key_pressed(egui::Key::Escape));
                    });
                });
            if via {
                self.disegno.testo = None;
            } else if fine {
                self.disegno.metti_testo();
            }
        } else if !ctx.egui_wants_keyboard_input() {
            if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Z)) {
                self.disegno.annulla();
            }
            if ctx
                .input(|i| i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace))
            {
                self.disegno.elimina();
            }
        }
        self.strumenti_disegno(&ctx, r, campo);
    }

    fn strumenti_disegno(&mut self, ctx: &egui::Context, r: Rect, campo: Rect) {
        let d = &mut self.disegno;
        let id = egui::Id::unique("strumenti-disegno");
        let k = forma::entrata(ctx, id, 0.3);
        egui::Area::new(id)
            .order(egui::Order::Foreground)
            .pivot(egui::Align2::CENTER_BOTTOM)
            .fixed_pos(pos2(
                campo.center().x,
                campo.bottom() - 14.0 + 20.0 * (1.0 - k),
            ))
            .constrain_to(campo)
            .show(ctx, |ui| {
                ui.multiply_opacity(k);
                forma::foglio(4)
                    .fill(theme::vetro())
                    .corner_radius(CornerRadius::same(12))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            for (penna, icona, nome) in [
                                (Penna::Scegli, icone::SCEGLI, t("Select and move")),
                                (
                                    Penna::Forma(Forma::Archi),
                                    icone::ARCHI,
                                    t("Arcs: click or drag"),
                                ),
                                (Penna::Forma(Forma::Freccia), icone::FRECCIA, t("Arrow")),
                                (
                                    Penna::Forma(Forma::Riquadro),
                                    icone::RIQUADRO,
                                    t("Rectangle"),
                                ),
                                (Penna::Forma(Forma::Ovale), icone::OVALE, t("Ellipse")),
                                (Penna::Forma(Forma::Penna), icone::PENNA, t("Freehand")),
                                (Penna::Forma(Forma::Testo), icone::TESTO, t("Text")),
                                (
                                    Penna::Forma(Forma::Numero),
                                    icone::NUMERO,
                                    t("Numbered step"),
                                ),
                            ] {
                                if forma::icona(ui, icona, 32.0, d.penna == penna, nome).clicked() {
                                    d.metti_testo();
                                    d.penna = penna;
                                    d.scelto = None;
                                }
                            }
                            ui.separator();
                            for (i, (c, nome)) in segni::COLORI.iter().enumerate() {
                                let (q, resp) =
                                    ui.allocate_exact_size(vec2(26.0, 30.0), egui::Sense::click());
                                let on = usize::from(d.colore) == i;
                                ui.painter().circle_filled(q.center(), 7.5, *c);
                                ui.painter().circle_stroke(
                                    q.center(),
                                    if on { 11.0 } else { 8.0 },
                                    Stroke::new(
                                        if on { 2.0 } else { 1.0 },
                                        if on { theme::accent() } else { theme::muted() },
                                    ),
                                );
                                let nome = ters_industry_ui_common::lingua::tm(nome);
                                ters_industry_ui_common::art::accessibile(ui, &resp, &nome);
                                if resp.clicked() {
                                    d.colore = i as u8;
                                    if let Some(s) = d.scelto.and_then(|i| d.segni.get_mut(i)) {
                                        s.colore = d.colore;
                                    }
                                }
                                resp.on_hover_text(nome);
                            }
                            ui.separator();
                            let testo = |ui: &mut egui::Ui, nome| {
                                Comando {
                                    nome,
                                    scritta: true,
                                    colore: Some(theme::text()),
                                    ..Default::default()
                                }
                                .show(ui)
                                .clicked()
                            };
                            if testo(ui, t("Undo")) {
                                d.annulla();
                            }
                            if d.scelto.is_some() {
                                if testo(ui, t("Delete")) {
                                    d.elimina();
                                }
                            } else if testo(ui, t("Clear")) {
                                d.pulisci();
                            }
                            forma::spunta(ui, &mut d.visibili, t("The customer sees them"));
                            ui.add_space(4.0);
                            if ui.add(forma::primario(t("Finish"), 32.0)).clicked() {
                                d.finito(r);
                            }
                        });
                    });
            });
    }

    /// Manda al cliente i segni cambiati, con lo schermo su cui stanno.
    pub(super) fn manda_segni(&mut self) {
        // Mentre si sposta un segno si aspetta la fine del gesto.
        if self.disegno.presa.is_some() {
            return;
        }
        let Some(area) = self.shared.lock().ok().and_then(|s| {
            let m = s.monitors.iter().find(|m| m.id == s.monitor)?;
            Some((
                m.id,
                Area {
                    x: m.x,
                    y: m.y,
                    w: m.width,
                    h: m.height,
                },
            ))
        }) else {
            return;
        };
        // Altro schermo: i segni di prima indicherebbero il posto sbagliato.
        if self.disegno.schermo != area.0 {
            self.disegno.schermo = area.0;
            self.disegno.segni.clear();
            self.disegno.prima.clear();
            self.disegno.scelto = None;
        }
        if let Some(s) = self.disegno.da_mandare() {
            self.da_mandare.push(ChatAction::Segni(area.1, s));
        }
    }
}

/// Entrata in prospettiva dello schermo del cliente: `k` da 0 a 1.
pub(super) fn entra_in_prospettiva(p: &egui::Painter, tex: egui::TextureId, r: Rect, k: f32) {
    let (nx, ny) = (16_u32, 10_u32);
    let e = 1.0 - (1.0 - k).powi(4);
    let a = (1.0 - e) * 34.0_f32.to_radians();
    let scala = 0.72 + 0.28 * e;
    let (sa, ca) = a.sin_cos();
    let mut m = egui::Mesh::with_texture(tex);
    let c = egui::Color32::from_white_alpha((255.0 * (k * 2.5).min(1.0)) as u8);
    for j in 0..=ny {
        for i in 0..=nx {
            let uv = vec2(i as f32 / nx as f32, j as f32 / ny as f32);
            let q = (uv - Vec2::splat(0.5)) * r.size() * scala;
            // Gira attorno al bordo basso: il lato alto parte lontano.
            let z = -(q.y - r.height() * 0.5) * sa;
            let f = 1500.0 / (1500.0 + z);
            m.vertices.push(egui::epaint::Vertex {
                pos: r.center() + vec2(q.x * f, q.y * ca * f + 70.0 * (1.0 - e)),
                uv: uv.to_pos2(),
                color: c,
            });
        }
    }
    for j in 0..ny {
        for i in 0..nx {
            let o = j * (nx + 1) + i;
            m.add_triangle(o, o + 1, o + nx + 1);
            m.add_triangle(o + 1, o + nx + 2, o + nx + 1);
        }
    }
    p.add(egui::Shape::mesh(m));
}

#[cfg(test)]
mod tests {
    use super::*;

    const R: Rect = Rect {
        min: pos2(0.0, 0.0),
        max: pos2(1600.0, 900.0),
    };

    fn segno(forma: Forma, a: egui::Pos2, b: egui::Pos2) -> Segno {
        Segno {
            forma,
            colore: 0,
            punti: vec![segni::da_punto(R, a), segni::da_punto(R, b)],
            testo: String::new(),
        }
    }

    #[test]
    fn un_clic_con_gli_archi_indica() {
        let mut d = Disegno::default();
        let p = pos2(800.0, 400.0);
        d.bozza = Some(segno(Forma::Archi, p, p));
        d.chiudi(R);
        let q = segni::riquadro(&d.segni[0], R);
        assert!(q.contains(p) && q.width() > 100.0);
        // Un clic con la freccia invece non lascia nulla.
        d.bozza = Some(segno(Forma::Freccia, p, p));
        d.chiudi(R);
        assert_eq!(d.segni.len(), 1);
        d.annulla();
        assert!(d.segni.is_empty());
    }

    #[test]
    fn i_segni_nascosti_si_tolgono_dal_cliente() {
        let mut d = Disegno::default();
        assert!(d.da_mandare().is_none());
        d.segni
            .push(segno(Forma::Riquadro, pos2(1.0, 1.0), pos2(50.0, 50.0)));
        assert_eq!(d.da_mandare().map(|s| s.len()), Some(1));
        assert!(d.da_mandare().is_none(), "una volta sola");
        d.visibili = false;
        assert_eq!(d.da_mandare().map(|s| s.len()), Some(0));
    }
}
