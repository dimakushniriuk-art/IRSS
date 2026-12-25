//! Stile TERS: tema scuro grafite/lime predefinito, tema chiaro coerente.
//! Token da `assets/ters/design_tokens.json`. Un accento lime per l'azione
//! principale; lime non significa macchina sicura.

use egui::{Color32, CornerRadius, Stroke, Visuals};
use std::sync::atomic::{AtomicU8, Ordering};

/// Tema chiaro = 1, scuro = 0 (predefinito).
static MODE: AtomicU8 = AtomicU8::new(0);

/// Tema attivo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Grafite e lime.
    Dark,
    /// Superfici chiare, accento lime sul pulsante, verde scuro per testo e linee.
    Light,
}

/// Imposta il tema. Va richiamato prima di [`apply`].
pub fn set_mode(mode: Mode) {
    MODE.store(
        match mode {
            Mode::Dark => 0,
            Mode::Light => 1,
        },
        Ordering::Relaxed,
    );
}

/// Tema corrente.
pub fn mode() -> Mode {
    if MODE.load(Ordering::Relaxed) == 1 {
        Mode::Light
    } else {
        Mode::Dark
    }
}

/// `true` se il tema scuro è attivo.
pub fn is_dark() -> bool {
    mode() == Mode::Dark
}

fn pick(dark: Color32, light: Color32) -> Color32 {
    if is_dark() { dark } else { light }
}

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

/// Grafite del marchio.
pub fn graphite() -> Color32 {
    rgb(0x19, 0x1D, 0x21)
}
/// Lime del marchio (fondo pulsante).
pub fn lime() -> Color32 {
    rgb(0xB5, 0xFF, 0x00)
}

/// Fondo della finestra.
pub fn bg() -> Color32 {
    pick(rgb(0x10, 0x14, 0x17), rgb(0xF4, 0xF6, 0xF8))
}
/// Superficie / title bar.
pub fn surface() -> Color32 {
    pick(rgb(0x19, 0x1D, 0x21), rgb(0xFF, 0xFF, 0xFF))
}
/// Fondo dei campi e riquadri elevati.
pub fn bg_deep() -> Color32 {
    pick(rgb(0x29, 0x32, 0x38), rgb(0xE9, 0xED, 0xF0))
}
/// Schede e pannelli.
pub fn panel() -> Color32 {
    pick(rgb(0x22, 0x29, 0x2E), rgb(0xFF, 0xFF, 0xFF))
}
/// Pannelli laterali.
pub fn side() -> Color32 {
    surface()
}
/// Linee e divisori.
pub fn line() -> Color32 {
    pick(rgb(0x34, 0x3D, 0x44), rgb(0xD5, 0xDC, 0xE1))
}
/// Bordo dei controlli.
pub fn border_control() -> Color32 {
    pick(rgb(0x65, 0x72, 0x7C), rgb(0x68, 0x74, 0x7D))
}
/// Testo principale.
pub fn text() -> Color32 {
    pick(rgb(0xF4, 0xF6, 0xF8), rgb(0x19, 0x1D, 0x21))
}
/// Testo secondario.
pub fn text_secondary() -> Color32 {
    pick(rgb(0xB9, 0xC1, 0xC7), rgb(0x48, 0x53, 0x5B))
}
/// Testo attenuato.
pub fn muted() -> Color32 {
    pick(rgb(0x89, 0x93, 0x9D), rgb(0x59, 0x65, 0x6D))
}
/// Disegni e titoli: sul scuro il testo chiaro, sul chiaro il grafite.
pub fn navy() -> Color32 {
    text()
}
/// Accento in primo piano (testo, linee, focus).
pub fn accent() -> Color32 {
    pick(rgb(0xB5, 0xFF, 0x00), rgb(0x52, 0x75, 0x00))
}
/// Fondo del pulsante primario.
pub fn accent_fill() -> Color32 {
    lime()
}
/// Hover del primario.
pub fn accent_hover() -> Color32 {
    rgb(0xC6, 0xFF, 0x40)
}
/// Pressed del primario.
pub fn accent_pressed() -> Color32 {
    rgb(0x9D, 0xE0, 0x00)
}
/// Testo sopra il lime.
pub fn on_accent() -> Color32 {
    graphite()
}
/// Fondo tenue dell'accento / selezione.
pub fn accent_soft() -> Color32 {
    pick(rgb(0x26, 0x35, 0x1A), rgb(0xEA, 0xF3, 0xD7))
}
/// Conferma, con etichetta.
pub fn ok() -> Color32 {
    accent()
}
/// Verde pieno di spunte.
pub fn ok_bright() -> Color32 {
    lime()
}
/// Fondo tenue del verde.
pub fn ok_soft() -> Color32 {
    accent_soft()
}
/// Errore, revoca, Termina (testo).
pub fn danger() -> Color32 {
    pick(rgb(0xFF, 0x5C, 0x62), rgb(0xB4, 0x23, 0x2D))
}
/// Testo rosso leggibile.
pub fn danger_text() -> Color32 {
    danger()
}
/// Fondo tenue del rosso.
pub fn danger_soft() -> Color32 {
    pick(rgb(0x3A, 0x1C, 0x20), rgb(0xF8, 0xE4, 0xE6))
}
/// Fondo pieno dell'azione distruttiva.
pub fn danger_fill() -> Color32 {
    pick(rgb(0xC9, 0x36, 0x45), rgb(0xB4, 0x23, 0x2D))
}
/// Informazione.
pub fn info() -> Color32 {
    pick(rgb(0x63, 0xB3, 0xFF), rgb(0x07, 0x5E, 0xA8))
}
/// Fondo tenue del blu.
pub fn info_soft() -> Color32 {
    pick(rgb(0x1A, 0x2C, 0x3D), rgb(0xE3, 0xEE, 0xF8))
}
/// File: stesso lime semantico, con etichetta.
pub fn files() -> Color32 {
    accent()
}
/// Schermo nei disegni.
pub fn screen() -> Color32 {
    pick(rgb(0xB5, 0xFF, 0x00), rgb(0x52, 0x75, 0x00))
}
/// Avviso.
pub fn amber() -> Color32 {
    pick(rgb(0xFF, 0xC8, 0x57), rgb(0x82, 0x55, 0x00))
}
/// Fumetto dei propri messaggi.
pub fn mine() -> Color32 {
    pick(rgb(0x29, 0x32, 0x38), rgb(0xE9, 0xED, 0xF0))
}
/// Fumetto dell'altro capo.
pub fn theirs() -> Color32 {
    pick(rgb(0x22, 0x29, 0x2E), rgb(0xFF, 0xFF, 0xFF))
}
/// Ombra ridotta: in dark bastano superficie e bordo.
pub fn shadow() -> egui::Shadow {
    if is_dark() {
        egui::Shadow {
            offset: [0, 2],
            blur: 10,
            spread: 0,
            color: Color32::from_rgba_premultiplied(0, 0, 0, 0x40),
        }
    } else {
        egui::Shadow {
            offset: [0, 2],
            blur: 10,
            spread: 0,
            color: Color32::from_rgba_premultiplied(0x19, 0x1D, 0x21, 0x18),
        }
    }
}

/// Applica lo stile TERS del tema corrente.
pub fn apply(ctx: &egui::Context) {
    let mut v = if is_dark() {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    v.panel_fill = bg();
    v.window_fill = panel();
    v.extreme_bg_color = bg_deep();
    v.faint_bg_color = panel();
    v.window_stroke = Stroke::new(1.0, line());
    v.window_corner_radius = CornerRadius::same(8);
    v.window_shadow = shadow();
    v.popup_shadow = shadow();
    v.menu_corner_radius = CornerRadius::same(6);
    v.override_text_color = Some(text());
    v.hyperlink_color = accent();
    v.selection.bg_fill = accent_soft();
    v.selection.stroke = Stroke::new(1.0, accent());
    v.text_cursor.stroke = Stroke::new(2.0, accent());
    let r = CornerRadius::same(6);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, line());
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, text());
    v.widgets.noninteractive.corner_radius = r;
    v.widgets.inactive.bg_fill = bg_deep();
    v.widgets.inactive.weak_bg_fill = bg_deep();
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, border_control());
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, text());
    v.widgets.inactive.corner_radius = r;
    v.widgets.hovered.bg_fill = bg_deep();
    v.widgets.hovered.weak_bg_fill = bg_deep();
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, accent());
    v.widgets.hovered.fg_stroke = Stroke::new(1.5, text());
    v.widgets.hovered.corner_radius = r;
    v.widgets.active.bg_fill = accent_soft();
    v.widgets.active.weak_bg_fill = accent_soft();
    v.widgets.active.bg_stroke = Stroke::new(1.0, accent());
    v.widgets.active.fg_stroke = Stroke::new(1.5, text());
    v.widgets.active.corner_radius = r;
    v.widgets.open.corner_radius = r;
    ctx.set_visuals(v);
    ctx.global_style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(8.0, 8.0);
        s.spacing.button_padding = egui::vec2(12.0, 8.0);
        s.spacing.interact_size.y = 36.0;
        s.spacing.scroll.floating = false;
        s.spacing.scroll.bar_width = 10.0;
        s.spacing.scroll.handle_min_length = 28.0;
        s.spacing.scroll.bar_inner_margin = 4.0;
        s.spacing.scroll.bar_outer_margin = 2.0;
        use egui::{FontFamily, FontId, TextStyle};
        s.text_styles
            .insert(TextStyle::Body, FontId::new(14.0, FontFamily::Proportional));
        s.text_styles.insert(
            TextStyle::Button,
            FontId::new(14.0, FontFamily::Proportional),
        );
        s.text_styles.insert(
            TextStyle::Small,
            FontId::new(12.0, FontFamily::Proportional),
        );
        s.text_styles.insert(
            TextStyle::Monospace,
            FontId::new(14.0, FontFamily::Monospace),
        );
        s.text_styles.insert(
            TextStyle::Heading,
            FontId::new(26.0, FontFamily::Name(crate::BOLD.into())),
        );
    });
}

/// Pulsante pieno lime (azione principale); testo grafite al centro.
pub fn primary(label: &str, size: f32) -> egui::Button<'static> {
    egui::Button::new((
        egui::Atom::grow(),
        crate::bold(label.to_string(), size).color(on_accent()),
        egui::Atom::grow(),
    ))
    .fill(accent_fill())
    .stroke(Stroke::NONE)
    .corner_radius(CornerRadius::same(6))
}

/// Pulsante rosso («Termina»).
pub fn danger_button(label: &str) -> egui::Button<'static> {
    egui::Button::new(crate::bold(label.to_string(), 14.0).color(rgb(0xF4, 0xF6, 0xF8)))
        .fill(danger_fill())
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(6))
}

/// Etichetta piccola sopra una sezione. TERS, QR, REC restano maiuscoli nel testo.
pub fn kicker(label: &str, color: Color32) -> egui::RichText {
    crate::bold(label.to_string(), 12.0).color(color)
}

/// Scheda con fondo e angoli arrotondati.
pub fn card(fill: Color32, stroke: Color32) -> egui::Frame {
    egui::Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0, stroke))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(egui::Margin::same(16))
}

/// Pallino colorato in linea con il testo.
pub fn dot(ui: &mut egui::Ui, color: Color32, radius: f32) {
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(radius * 2.0, radius * 2.0), egui::Sense::hover());
    ui.painter().circle_filled(rect.center(), radius, color);
}

/// Scheda principale.
pub fn sheet(radius: u8, margin: i8) -> egui::Frame {
    egui::Frame::new()
        .fill(panel())
        .corner_radius(CornerRadius::same(radius.min(8)))
        .inner_margin(egui::Margin::same(margin))
        .stroke(Stroke::new(1.0, line()))
}

/// Larghezza da usare: mai oltre lo spazio disponibile.
pub fn fit_width(want: f32, available: f32) -> f32 {
    want.min(available.max(0.0))
}

/// Lato di un disegno o di un QR: sta nella finestra, anche se bassa.
pub fn fit_side(want: f32, avail_w: f32, win_h: f32, height_share: f32) -> f32 {
    let by_h = (win_h * height_share).max(96.0);
    fit_width(want, avail_w)
        .min(by_h)
        .max(96.0_f32.min(avail_w.max(0.0)))
}

/// Larghezza di un dialogo: resta dentro la finestra, con un minimo utile.
pub fn modal_width(ctx: &egui::Context, want: f32) -> f32 {
    let avail = (ctx.content_rect().width() - 40.0).max(0.0);
    fit_width(want, avail).max(240.0_f32.min(avail))
}

/// Pagina che resta nel riquadro e si scorre in verticale.
pub fn page(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    egui::ScrollArea::vertical()
        .id_salt("pagina")
        .auto_shrink([false, false])
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui);
        });
}

/// Come [`page`], con scorrimento anche in orizzontale se serve.
pub fn page_both(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    egui::ScrollArea::both()
        .id_salt("pagina-both")
        .auto_shrink([false, false])
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui);
        });
}

/// Corpo di un dialogo: alto quanto il contenuto, scorrevole se non ci sta.
pub fn modal_body(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    let max_h = ui.available_height().max(120.0);
    egui::ScrollArea::vertical()
        .id_salt("modale")
        .auto_shrink([true, true])
        .max_height(max_h)
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui);
        });
}

/// Finestra stretta: le colonne si impilano.
pub fn stacked(ui: &egui::Ui, breakpoint: f32) -> bool {
    ui.available_width() < breakpoint
}

/// Selettore tema scuro/chiaro. Non è finto: cambia i token e ridisegna.
pub fn theme_toggle(ui: &mut egui::Ui) {
    let label = if is_dark() {
        "Light theme"
    } else {
        "Dark theme"
    };
    if ui
        .add(egui::Button::new(label).corner_radius(CornerRadius::same(6)))
        .clicked()
    {
        set_mode(if is_dark() { Mode::Light } else { Mode::Dark });
        apply(ui.ctx());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn larghezza_resta_nel_riquadro() {
        assert_eq!(fit_width(340.0, 200.0), 200.0);
        assert_eq!(fit_width(100.0, 400.0), 100.0);
        assert_eq!(fit_width(50.0, -1.0), 0.0);
        assert!(fit_side(340.0, 400.0, 400.0, 0.42) <= 400.0);
        assert!(fit_side(340.0, 200.0, 800.0, 0.42) <= 200.0);
    }

    #[test]
    fn tema_scuro_predefinito_e_chiaro_commutabile() {
        set_mode(Mode::Dark);
        assert!(is_dark());
        assert_eq!(bg(), Color32::from_rgb(0x10, 0x14, 0x17));
        assert_eq!(accent_fill(), Color32::from_rgb(0xB5, 0xFF, 0x00));
        set_mode(Mode::Light);
        assert!(!is_dark());
        assert_eq!(bg(), Color32::from_rgb(0xF4, 0xF6, 0xF8));
        assert_eq!(accent(), Color32::from_rgb(0x52, 0x75, 0x00));
        set_mode(Mode::Dark);
    }
}
