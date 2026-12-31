//! Finestre del cliente: la barra sempre in primo piano, la chat, la cornice
//! dello schermo condiviso e i segni del tecnico. Niente copre il lavoro del
//! cliente oltre a ciò che serve, e i segni lasciano passare i clic.

use eframe::egui;
use egui::{
    Color32, CornerRadius, Pos2, Rect, RichText, Ui, UiBuilder, Vec2, ViewportBuilder,
    ViewportCommand, ViewportId, WindowLevel, pos2, vec2,
};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use ters_industry_ui_common::forma::{self, icone};
use ters_industry_ui_common::lingua::t as tr;
use ters_industry_ui_common::{Area, Segno, aspetto, bold, segni as disegni, theme};

/// Larghezza della finestra del codice e della richiesta.
const LARGA: f32 = 480.0;
const CHAT: Vec2 = vec2(380.0, 540.0);
/// Titoli delle finestre che il tecnico non deve vedere nella cattura.
pub const FUORI_CATTURA: [&str; 2] = ["TERS Industry · segni", "TERS Industry · cornice"];

/// Il PC sa disegnare finestre trasparenti: angoli tondi, ombra e segni.
static TRASPARENTE: AtomicBool = AtomicBool::new(false);

/// Dice se la finestra è partita con lo sfondo trasparente.
pub fn metti_trasparente(si: bool) {
    TRASPARENTE.store(si, Ordering::Relaxed);
}

/// Se il PC può mostrare i segni sopra lo schermo.
pub fn trasparente() -> bool {
    TRASPARENTE.load(Ordering::Relaxed)
}

/// Spazio per l'ombra attorno ai fogli.
fn margine() -> f32 {
    if trasparente() { 12.0 } else { 0.0 }
}

/// Forma della finestra principale.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Modo {
    /// Codice, richiesta, fine.
    Finestra,
    /// Barra in alto durante l'assistenza.
    Barra,
    /// Schermo oscurato.
    Nero,
}

#[derive(Clone, Copy)]
struct Stato {
    modo: Modo,
    /// Ultima misura chiesta.
    chiesta: Vec2,
    /// La finestra va rimessa al suo posto.
    posa: bool,
    monitor: Vec2,
}

fn stato(ctx: &egui::Context) -> Stato {
    ctx.data(|d| d.get_temp(egui::Id::unique("finestra-cliente")))
        .unwrap_or(Stato {
            modo: Modo::Finestra,
            chiesta: Vec2::ZERO,
            posa: true,
            monitor: vec2(1920.0, 1080.0),
        })
}

fn metti_stato(ctx: &egui::Context, s: Stato) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique("finestra-cliente"), s));
}

/// Cambia forma alla finestra principale. Se è già quella non fa nulla.
pub fn modo(ctx: &egui::Context, m: Modo) {
    let mut s = stato(ctx);
    if let Some(v) = ctx.input(|i| i.viewport().monitor_size)
        && v.x > 200.0
        && v.y > 200.0
    {
        s.monitor = v;
    }
    if s.modo != m {
        ctx.send_viewport_cmd(ViewportCommand::Fullscreen(m == Modo::Nero));
        ctx.send_viewport_cmd(ViewportCommand::WindowLevel(if m == Modo::Finestra {
            WindowLevel::Normal
        } else {
            WindowLevel::AlwaysOnTop
        }));
        s.modo = m;
        s.chiesta = Vec2::ZERO;
        s.posa = true;
    }
    metti_stato(ctx, s);
}

/// Misura la finestra sul contenuto e la tiene centrata dov'è.
fn adatta(ctx: &egui::Context, dim: Vec2) {
    let mut s = stato(ctx);
    let dim = dim.ceil().min(s.monitor);
    if (dim - s.chiesta).length() < 1.0 {
        return;
    }
    let fuori = ctx.input(|i| i.viewport().outer_rect);
    let pos = match (s.posa, fuori) {
        (false, Some(r)) => pos2(r.center().x - dim.x / 2.0, r.top()),
        _ => pos2(
            (s.monitor.x - dim.x) / 2.0,
            if s.modo == Modo::Barra {
                (12.0 - margine()).max(0.0)
            } else {
                ((s.monitor.y - dim.y) / 2.0 - 20.0).max(0.0)
            },
        ),
    };
    ctx.send_viewport_cmd(ViewportCommand::InnerSize(dim));
    ctx.send_viewport_cmd(ViewportCommand::OuterPosition(pos.round()));
    s.chiesta = dim;
    s.posa = false;
    metti_stato(ctx, s);
}

fn ombra() -> egui::Shadow {
    if !trasparente() {
        return egui::Shadow::NONE;
    }
    egui::Shadow {
        offset: [0, 3],
        blur: 10,
        spread: 0,
        color: Color32::from_black_alpha(70),
    }
}

fn foglio(raggio: u8) -> egui::Frame {
    let bordo = if trasparente() { raggio } else { 0 };
    egui::Frame::new()
        .fill(theme::panel())
        .stroke(egui::Stroke::new(1.0, theme::filo()))
        .corner_radius(CornerRadius::same(bordo))
        .shadow(ombra())
}

fn id_esteso() -> egui::Id {
    egui::Id::unique("schede-estese")
}

/// Disegna barra e schede, una sotto l'altra e centrate, e misura la finestra.
pub fn barra(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    let ctx = ui.ctx().clone();
    let m = margine();
    if !trasparente() {
        ui.painter()
            .rect_filled(ctx.content_rect(), 0.0, theme::panel());
    }
    ctx.data_mut(|d| d.insert_temp(id_esteso(), Vec2::ZERO));
    let centro = ctx.content_rect().center().x;
    let mut c = ui.new_child(
        UiBuilder::new()
            .max_rect(Rect::from_min_size(
                pos2(centro - 700.0, m),
                vec2(1400.0, 4000.0),
            ))
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    c.spacing_mut().item_spacing.y = 8.0;
    add(&mut c);
    let dim: Vec2 = ctx.data(|d| d.get_temp(id_esteso())).unwrap_or(Vec2::ZERO);
    if dim.x > 1.0 {
        adatta(&ctx, dim + Vec2::splat(2.0 * m));
    }
}

/// Un foglio centrato. Senza `largo` prende la misura del contenuto.
pub fn scheda(ui: &mut Ui, raggio: u8, bordo: i8, largo: Option<f32>, add: impl FnOnce(&mut Ui)) {
    let ctx = ui.ctx().clone();
    let id = ui.next_auto_id().with("scheda");
    let w = largo.unwrap_or_else(|| ctx.data(|d| d.get_temp(id)).unwrap_or(300.0));
    let top = ui.cursor().top();
    let sx = (ui.max_rect().center().x - w / 2.0).round();
    let spazio = if largo.is_some() { w } else { 1300.0 };
    let mut k = ui.new_child(
        UiBuilder::new()
            .max_rect(Rect::from_min_size(pos2(sx, top), vec2(spazio, 3000.0)))
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    foglio(raggio)
        .inner_margin(egui::Margin::same(bordo))
        .show(&mut k, |ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 4.0);
            if largo.is_some() {
                ui.set_width(w - 2.0 * f32::from(bordo) - 2.0);
            }
            add(ui);
        });
    let r = k.min_rect();
    if largo.is_none() && (r.width() - w).abs() > 0.5 {
        ctx.data_mut(|d| d.insert_temp(id, r.width()));
        ctx.request_discard("misura della scheda");
    }
    ui.advance_cursor_after_rect(r);
    ctx.data_mut(|d| {
        let e: &mut Vec2 = d.get_temp_mut_or_default(id_esteso());
        e.x = e.x.max(r.width());
        e.y = r.bottom() - margine();
    });
}

/// Avviso su una riga, con un pulsante se serve. Vero se premuto.
pub fn riga(ui: &mut Ui, punto: Color32, testo: &str, azione: Option<&str>) -> bool {
    let mut premuto = false;
    scheda(ui, 14, 10, None, |ui| {
        ui.horizontal(|ui| {
            ui.add_space(4.0);
            let (r, _) = ui.allocate_exact_size(vec2(8.0, 20.0), egui::Sense::hover());
            ui.painter().circle_filled(r.center(), 4.0, punto);
            ui.scope(|ui| {
                ui.set_max_width(520.0);
                ui.add(egui::Label::new(testo).wrap());
            });
            if let Some(a) = azione {
                premuto = ui.add(forma::normale(a, 32.0)).clicked();
            } else {
                ui.add_space(4.0);
            }
        });
    });
    premuto
}

/// Trascinare questa parte sposta la finestra.
pub fn trascina(ui: &Ui, r: Rect) {
    let resp = ui
        .interact(
            r,
            ui.scope_id().with("trascina"),
            egui::Sense::click_and_drag(),
        )
        .on_hover_cursor(egui::CursorIcon::Grab);
    if resp.drag_started_by(egui::PointerButton::Primary) {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }
}

/// Finestra con testata propria: codice, chiave, richiesta, fine.
/// `lingua` mostra anche la scelta della lingua.
pub fn pagina_con(ui: &mut Ui, lingua: Option<&mut String>, add: impl FnOnce(&mut Ui)) {
    let ctx = ui.ctx().clone();
    let m = margine();
    let tutto = ctx.content_rect();
    if !trasparente() {
        ui.painter().rect_filled(tutto, 0.0, theme::panel());
    }
    let sx = (tutto.center().x - LARGA / 2.0).round();
    let mut c = ui.new_child(
        UiBuilder::new()
            .max_rect(Rect::from_min_size(pos2(sx, m), vec2(LARGA, 4000.0)))
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    let max = (stato(&ctx).monitor.y - 80.0).max(320.0);
    foglio(20).show(&mut c, |ui| {
        ui.set_width(LARGA - 2.0);
        ui.spacing_mut().item_spacing = vec2(8.0, 4.0);
        let (testa, _) = ui.allocate_exact_size(vec2(LARGA - 2.0, 46.0), egui::Sense::hover());
        trascina(ui, testa);
        let mut h = ui.new_child(
            UiBuilder::new()
                .max_rect(testa.shrink2(vec2(12.0, 4.0)))
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        let (r, _) = h.allocate_exact_size(vec2(22.0, 22.0), egui::Sense::hover());
        forma::segno(h.painter(), r, 0.0);
        h.label(bold("TERS Industry", 14.0));
        h.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            if forma::icona(ui, icone::CHIUDI, 34.0, false, tr("Close window")).clicked() {
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            if forma::icona(ui, icone::RIDUCI, 34.0, false, tr("Minimize")).clicked() {
                ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
            }
            let piatto = |s: &str| egui::Button::new(RichText::new(s).size(13.0)).frame(false);
            let scuro = theme::is_dark();
            let tema = if scuro {
                tr("Light theme")
            } else {
                tr("Dark theme")
            };
            if ui.add(piatto(tema)).clicked() {
                aspetto::metti_scuro(ui.ctx(), !scuro);
            }
            if let Some(l) = lingua {
                ui.add_space(12.0);
                let it = l == "it";
                if ui
                    .add(piatto(if it { "English" } else { "Italiano" }))
                    .clicked()
                {
                    *l = if it { "en" } else { "it" }.to_owned();
                }
            }
        });
        egui::ScrollArea::vertical()
            .max_height(max - 46.0)
            .show(ui, |ui| {
                egui::Frame::new()
                    .inner_margin(egui::Margin {
                        left: 32,
                        right: 32,
                        top: 16,
                        bottom: 24,
                    })
                    .show(ui, |ui| {
                        ui.set_width(LARGA - 66.0);
                        add(ui);
                    });
            });
    });
    adatta(&ctx, c.min_rect().size() + Vec2::splat(2.0 * m));
}

/// Come [`pagina_con`], senza la scelta della lingua.
pub fn pagina(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    pagina_con(ui, None, add);
}

fn sopra(titolo: &str) -> ViewportBuilder {
    ViewportBuilder::default()
        .with_title(titolo)
        .with_decorations(false)
        .with_transparent(trasparente())
        .with_window_level(WindowLevel::AlwaysOnTop)
        .with_taskbar(false)
        .with_active(false)
}

/// Che cosa ha chiesto il cliente dalla testata della chat.
#[derive(Debug, Clone, Copy, Default)]
pub struct EsitoChat {
    /// Altezza sullo schermo, per mettere lì la linguetta.
    pub y: Option<f32>,
    /// Nascondere sul bordo.
    pub nascondi: bool,
    /// Ridurre al passo da fare, o riaprire.
    pub riduci: bool,
}

fn id_lato() -> egui::Id {
    egui::Id::unique("chat-a-destra")
}

/// Finestra della chat. `alta`: altezza del solo passo da fare.
pub fn chat(
    ctx: &egui::Context,
    titolo: &str,
    alta: Option<f32>,
    add: impl FnOnce(&mut Ui, bool),
) -> EsitoChat {
    let monitor = stato(ctx).monitor;
    let ridotta = alta.is_some();
    let dim = vec2(
        CHAT.x,
        alta.map_or(CHAT.y.min(monitor.y - 120.0), |a| a + forma::TESTATA + 12.0),
    );
    let posto = pos2(20.0, monitor.y - 64.0 - dim.y);
    // La posizione di partenza resta quella: cambiarla riporterebbe indietro la finestra.
    let k = egui::Id::unique("chat-partenza");
    let posto = ctx.data_mut(|d| *d.get_temp_mut_or_insert_with(k, || posto));
    let mut e = EsitoChat::default();
    let mut add = Some(add);
    ctx.show_viewport_immediate(
        ViewportId::from_hash_of("ters-customer-chat"),
        sopra(&format!("TERS Industry · {titolo}"))
            .with_position(posto)
            .with_inner_size(dim)
            .with_min_inner_size([300.0, 160.0])
            .with_resizable(true),
        |ui, _| {
            let ctx = ui.ctx().clone();
            let r = ctx.content_rect();
            let raggio = CornerRadius::same(if trasparente() { 14 } else { 0 });
            ui.painter().rect_filled(r, raggio, theme::panel());
            let (su, fuori, giu) = ctx.input(|i| {
                (
                    i.viewport().close_requested(),
                    i.viewport().outer_rect,
                    i.pointer.any_down(),
                )
            });
            e.nascondi = su;
            let mut a_destra = false;
            if let Some(f) = fuori {
                e.y = Some(f.top());
                a_destra = f.center().x > monitor.x / 2.0;
                ctx.data_mut(|d| d.insert_temp(id_lato(), a_destra));
                // Riaprendola vicino al fondo non deve uscire dallo schermo.
                let troppo = f.bottom() - (monitor.y - 48.0);
                if troppo > 1.0 && !giu && f.top() > 1.0 {
                    let y = (f.top() - troppo).max(0.0);
                    ctx.send_viewport_cmd(ViewportCommand::OuterPosition(pos2(f.left(), y)));
                }
            }
            let testa = Rect::from_min_size(r.min, vec2(r.width(), forma::TESTATA));
            trascina(ui, testa);
            let mut h = ui.new_child(
                UiBuilder::new()
                    .max_rect(testa.shrink2(vec2(6.0, 4.0)))
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
            );
            h.spacing_mut().item_spacing.x = 4.0;
            forma::presa(&mut h);
            h.add(egui::Label::new(bold(titolo, 13.0)).selectable(false));
            h.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                let via = if a_destra {
                    icone::DESTRA
                } else {
                    icone::SINISTRA
                };
                if forma::icona(ui, via, 26.0, false, tr("Hide on the edge")).clicked() {
                    e.nascondi = true;
                }
                let (d, n) = if ridotta {
                    (icone::SU, tr("Open again"))
                } else {
                    (icone::RIDUCI, tr("Reduce"))
                };
                if forma::icona(ui, d, 26.0, false, n).clicked() {
                    e.riduci = true;
                }
            });
            let mut c = ui.new_child(
                UiBuilder::new()
                    .max_rect(Rect::from_min_max(
                        pos2(r.left(), testa.bottom()),
                        r.max - vec2(0.0, 6.0),
                    ))
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            if let Some(add) = add.take() {
                add(&mut c, ridotta);
            }
            ui.painter().rect_stroke(
                r,
                raggio,
                egui::Stroke::new(1.0, theme::filo()),
                egui::StrokeKind::Inside,
            );
            if !ridotta {
                forma::bordi_ridimensiona(&ctx);
            }
        },
    );
    e
}

/// Finestra per lo scambio di file, grande quanto serve al gestore.
pub fn gestore_file(ctx: &egui::Context, titolo: &str, add: impl FnOnce(&mut Ui)) -> bool {
    let mut chiudi = false;
    let mut add = Some(add);
    ctx.show_viewport_immediate(
        ViewportId::from_hash_of("ters-customer-file"),
        ViewportBuilder::default()
            .with_title(format!("TERS Industry · {titolo}"))
            .with_inner_size([820.0, 600.0])
            .with_transparent(false),
        |ui, _| {
            let ctx = ui.ctx().clone();
            chiudi = ctx.input(|i| i.viewport().close_requested());
            if let Some(add) = add.take() {
                egui::CentralPanel::default()
                    .frame(
                        egui::Frame::new()
                            .fill(theme::panel())
                            .inner_margin(egui::Margin::same(20)),
                    )
                    .show(ui, add);
            }
        },
    );
    chiudi
}

/// Linguetta sul bordo dello schermo per riaprire la chat.
pub fn linguetta(ctx: &egui::Context, nome: &str, nuovi: usize, y: Option<f32>) -> bool {
    let monitor = stato(ctx).monitor;
    let destra: bool = ctx.data(|d| d.get_temp(id_lato())).unwrap_or(false);
    let alta: f32 = ctx
        .data(|d| d.get_temp(egui::Id::unique("alta-linguetta")))
        .unwrap_or(130.0);
    let largo = 40.0;
    let y = y
        .unwrap_or(monitor.y * 0.55)
        .clamp(60.0, (monitor.y - alta - 60.0).max(60.0));
    let mut aperta = false;
    ctx.show_viewport_immediate(
        ViewportId::from_hash_of("ters-customer-linguetta"),
        sopra("TERS Industry · linguetta")
            .with_position([if destra { monitor.x - largo } else { 0.0 }, y])
            .with_inner_size([largo, alta])
            .with_min_inner_size([1.0, 1.0])
            .with_resizable(false),
        |ui, _| {
            let serve = forma::alta_linguetta(ui, nome, nuovi).ceil();
            if (serve - alta).abs() > 0.5 {
                ui.ctx()
                    .data_mut(|d| d.insert_temp(egui::Id::unique("alta-linguetta"), serve));
            }
            let r = ui.ctx().content_rect();
            aperta = forma::linguetta(ui, r, !destra, icone::CHAT, nome, nuovi).clicked();
        },
    );
    aperta
}

/// Quattro strisce sottili attorno allo schermo: si vede sempre che c'è
/// qualcuno, senza una finestra sopra al lavoro.
pub fn cornice(ctx: &egui::Context, colore: Color32) {
    let m = stato(ctx).monitor;
    let l = 4.0;
    let cambiato = ctx.data_mut(|d| {
        let c = d.get_temp_mut_or_default::<Color32>(egui::Id::unique("colore-cornice"));
        let v = *c != colore;
        *c = colore;
        v
    });
    for (i, r) in [
        Rect::from_min_size(Pos2::ZERO, vec2(m.x, l)),
        Rect::from_min_size(pos2(0.0, m.y - l), vec2(m.x, l)),
        Rect::from_min_size(pos2(0.0, l), vec2(l, m.y - 2.0 * l)),
        Rect::from_min_size(pos2(m.x - l, l), vec2(l, m.y - 2.0 * l)),
    ]
    .into_iter()
    .enumerate()
    {
        let id = ViewportId::from_hash_of(("ters-customer-cornice", i));
        ctx.show_viewport_deferred(
            id,
            sopra(FUORI_CATTURA[1])
                .with_position(r.min)
                .with_inner_size(r.size())
                .with_min_inner_size([1.0, 1.0])
                .with_resizable(false)
                .with_mouse_passthrough(true),
            move |ui, _| {
                ui.painter()
                    .rect_filled(ui.ctx().content_rect(), 0.0, colore);
            },
        );
        if cambiato {
            ctx.request_repaint_of(id);
        }
    }
    fuori_cattura(ctx);
}

/// Segni del tecnico sopra lo schermo. I clic passano sotto e la finestra
/// copre solo la zona dei segni, mai tutto lo schermo.
pub fn segni(ctx: &egui::Context, s: Option<&(Area, Arc<Vec<Segno>>)>, nome: &str) {
    let Some((area, lista)) = s else { return };
    if lista.is_empty() || !trasparente() {
        return;
    }
    let ppp = ctx.pixels_per_point().max(0.5);
    let schermo = Rect::from_min_size(
        pos2(area.x as f32, area.y as f32) / ppp,
        vec2(area.w as f32, area.h as f32) / ppp,
    );
    let q = riquadro(schermo, lista);
    let (lista, nome) = (lista.clone(), nome.to_owned());
    let id = ViewportId::from_hash_of("ters-customer-segni");
    ctx.show_viewport_deferred(
        id,
        sopra(FUORI_CATTURA[0])
            .with_position(q.min)
            .with_inner_size(q.size())
            .with_min_inner_size([1.0, 1.0])
            .with_resizable(false)
            .with_mouse_passthrough(true),
        move |ui, _| {
            let r = schermo.translate(-q.min.to_vec2());
            let p = ui.painter();
            let t = aspetto::effetti().then(|| ui.input(|i| i.time) as f32);
            for s in lista.iter() {
                disegni::dipingi(p, r, s, t);
            }
            if let Some(s) = lista.last() {
                let k = disegni::riquadro(s, r);
                let g = p.layout_no_wrap(nome.clone(), forma::forte(13.0), Color32::WHITE);
                let b = Rect::from_min_size(
                    pos2(k.left(), (k.top() - 26.0).max(0.0)),
                    g.size() + vec2(16.0, 6.0),
                );
                p.rect_filled(b, CornerRadius::same(8), theme::COMANDA);
                p.galley(b.min + vec2(8.0, 3.0), g, Color32::WHITE);
            }
            if t.is_some() {
                ui.ctx().request_repaint_after(Duration::from_millis(33));
            }
        },
    );
    ctx.request_repaint_of(id);
    fuori_cattura(ctx);
}

/// Zona dello schermo occupata dai segni, con spazio per il nome.
fn riquadro(schermo: Rect, lista: &[Segno]) -> Rect {
    let mut q = Rect::NOTHING;
    for s in lista {
        q = q.union(disegni::riquadro(s, schermo));
    }
    q = q.expand(18.0);
    q.min.y -= 28.0;
    q.max.x = q.max.x.max(q.min.x + 180.0);
    Rect::from_min_max(q.min.max(schermo.min), q.max.min(schermo.max)).round()
}

/// Cornice e segni restano fuori dalla cattura: il tecnico ha già i suoi.
fn fuori_cattura(ctx: &egui::Context) {
    let id = egui::Id::unique("fuori-cattura");
    let ora = Instant::now();
    let scaduto = ctx.data_mut(|d| {
        let u = d.get_temp::<Instant>(id);
        let s = u.is_none_or(|u| ora - u > Duration::from_millis(700));
        if s {
            d.insert_temp(id, ora);
        }
        s
    });
    if scaduto {
        crate::privacy::exclude_from_capture(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ters_industry_ui_common::Forma;

    #[test]
    fn i_segni_coprono_solo_la_loro_zona() {
        let schermo = Rect::from_min_size(pos2(100.0, 50.0), vec2(1000.0, 800.0));
        let s = Segno {
            forma: Forma::Riquadro,
            colore: 0,
            punti: vec![[32768, 32768], [36000, 36000]],
            testo: String::new(),
        };
        let q = riquadro(schermo, &[s]);
        assert!(schermo.contains_rect(q));
        assert!(q.area() < schermo.area() / 10.0);
        assert!(q.contains(schermo.center()));
    }
}
