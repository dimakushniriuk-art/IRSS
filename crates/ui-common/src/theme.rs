//! Stile TERS: fondo chiaro o scuro, testo inchiostro, azione primaria nera
//! (chiara sul tema scuro), verde solo per conferma e stato, rosso per errore
//! e arresto. Token da TERS Design System 1.0.

use std::sync::atomic::{AtomicBool, Ordering};

use egui::{Color32, CornerRadius, Stroke, Visuals};

static DARK: AtomicBool = AtomicBool::new(false);
/// 0 tecnico (nero), 1 cliente (blu `#1F78F0`).
static RUOLO: AtomicBool = AtomicBool::new(false);

/// Tema scuro attivo.
pub fn is_dark() -> bool {
    DARK.load(Ordering::Relaxed)
}

/// Imposta il tema e lo applica al contesto.
pub fn set_dark(ctx: &egui::Context, dark: bool) {
    DARK.store(dark, Ordering::Relaxed);
    apply(ctx);
}

/// Inverte chiaro e scuro.
pub fn toggle(ctx: &egui::Context) {
    set_dark(ctx, !is_dark());
}

fn pair(light: Color32, dark: Color32) -> Color32 {
    if is_dark() { dark } else { light }
}

fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

/// Fondo della finestra.
pub fn bg() -> Color32 {
    pair(rgb(0xFF, 0xFF, 0xFF), rgb(0x21, 0x21, 0x21))
}
/// Superficie secondaria e campi.
pub fn bg_deep() -> Color32 {
    pair(rgb(0xF4, 0xF4, 0xF4), rgb(0x30, 0x30, 0x30))
}
/// Schede.
pub fn panel() -> Color32 {
    bg()
}
/// Menu laterale.
pub fn side() -> Color32 {
    pair(rgb(0xF9, 0xF9, 0xF9), rgb(0x17, 0x17, 0x17))
}
/// Superficie secondaria.
pub fn soft() -> Color32 {
    bg_deep()
}
/// Selezione.
pub fn hi() -> Color32 {
    pair(rgb(0xEA, 0xEA, 0xEA), rgb(0x38, 0x38, 0x38))
}
/// Linee e bordi decorativi.
pub fn line() -> Color32 {
    pair(rgb(0xE5, 0xE5, 0xE5), rgb(0x41, 0x41, 0x41))
}
/// Contorno dei controlli.
pub fn outline() -> Color32 {
    pair(rgb(0x85, 0x85, 0x85), rgb(0x92, 0x92, 0x92))
}
/// Testo e azione primaria.
pub fn text() -> Color32 {
    pair(rgb(0x0D, 0x0D, 0x0D), rgb(0xF3, 0xF3, 0xF3))
}
/// Testo secondario.
pub fn muted() -> Color32 {
    pair(rgb(0x67, 0x67, 0x67), rgb(0xB4, 0xB4, 0xB4))
}
/// Imposta il colore del programma: tecnico nero, cliente blu.
pub fn set_cliente(cliente: bool) {
    RUOLO.store(cliente, Ordering::Relaxed);
}

/// Azione principale: tecnico nero, cliente blu `#1F78F0`.
pub fn accent() -> Color32 {
    if RUOLO.load(Ordering::Relaxed) {
        rgb(0x1F, 0x78, 0xF0)
    } else {
        text()
    }
}
/// Testo sopra l'azione principale.
/// Sul blu del cliente il bianco resta sotto 4,5:1: si usa l'inchiostro.
pub fn on_accent() -> Color32 {
    if RUOLO.load(Ordering::Relaxed) {
        rgb(0x0D, 0x0D, 0x0D)
    } else {
        bg()
    }
}
fn channel(c: u8) -> f32 {
    let c = f32::from(c) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}
fn luminance(c: Color32) -> f32 {
    let [r, g, b, _] = c.to_array();
    0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b)
}
/// Rapporto di contrasto WCAG tra due colori.
pub fn contrasto(a: Color32, b: Color32) -> f32 {
    let (hi, lo) = {
        let (x, y) = (luminance(a), luminance(b));
        if x >= y { (x, y) } else { (y, x) }
    };
    (hi + 0.05) / (lo + 0.05)
}
/// Testo o icona sopra un riempimento pieno: inchiostro o bianco, il più leggibile.
pub fn on_fill(fill: Color32) -> Color32 {
    let ink = rgb(0x0D, 0x0D, 0x0D);
    if contrasto(ink, fill) >= contrasto(Color32::WHITE, fill) {
        ink
    } else {
        Color32::WHITE
    }
}
/// Blu del cliente usato come testo piccolo. Il riempimento resta `#1F78F0`.
pub fn accent_text() -> Color32 {
    if !RUOLO.load(Ordering::Relaxed) {
        return accent();
    }
    pair(rgb(0x1B, 0x6C, 0xD8), rgb(0x5F, 0x98, 0xF0))
}
/// Verde usato come testo piccolo sul tema chiaro.
pub fn ok_text() -> Color32 {
    pair(rgb(0x0E, 0x7A, 0x5B), ok())
}
/// Fondo tenue dell'azione principale.
pub fn accent_soft() -> Color32 {
    hi()
}
/// Conferma.
pub fn ok() -> Color32 {
    pair(rgb(0x10, 0x84, 0x62), rgb(0x6B, 0xDF, 0xB9))
}
/// Verde di stato (punto).
pub fn ok_bright() -> Color32 {
    ok()
}
/// Fondo conferma.
pub fn ok_soft() -> Color32 {
    pair(rgb(0xE7, 0xF7, 0xF0), rgb(0x18, 0x3E, 0x33))
}
/// Menta di stato.
pub fn mint() -> Color32 {
    ok_soft()
}
/// Errore e arresto.
pub fn danger_color() -> Color32 {
    pair(rgb(0xC5, 0x2E, 0x32), rgb(0xFF, 0x88, 0x88))
}
/// Testo di errore.
pub fn danger_text() -> Color32 {
    danger_color()
}
/// Fondo tenue dell'errore.
pub fn danger_soft() -> Color32 {
    pair(rgb(0xF8, 0xE8, 0xE8), rgb(0x3A, 0x22, 0x22))
}
/// Avviso.
pub fn warning() -> Color32 {
    pair(rgb(0x89, 0x51, 0x00), rgb(0xFF, 0xCA, 0x80))
}
/// Anello di focus.
pub fn focus() -> Color32 {
    pair(rgb(0x14, 0x6B, 0x57), rgb(0x6B, 0xDF, 0xB9))
}

/// Contorno visibile quando il controllo ha il fuoco da tastiera.
pub fn focus_ring(ui: &egui::Ui, resp: &egui::Response) {
    if resp.has_focus() {
        ui.painter().rect_stroke(
            resp.rect.expand(2.0),
            egui::CornerRadius::same(8),
            egui::Stroke::new(2.0, focus()),
            egui::StrokeKind::Outside,
        );
    }
}
/// Informazioni: in TERS restano inchiostro, senza blu decorativo.
pub fn info() -> Color32 {
    text()
}
/// Fondo tenue informazioni.
pub fn info_soft() -> Color32 {
    soft()
}
/// File.
pub fn files() -> Color32 {
    text()
}
/// Superficie video.
pub fn screen() -> Color32 {
    rgb(0x14, 0x1C, 0x25)
}
/// Testo sul video.
pub fn on_video() -> Color32 {
    rgb(0xEF, 0xF8, 0xFF)
}
/// Avatar.
pub fn avatar() -> Color32 {
    rgb(0x23, 0x6E, 0x61)
}
/// Avviso (alias storico).
pub fn amber() -> Color32 {
    warning()
}
/// Fumetto dei propri messaggi.
pub fn mine() -> Color32 {
    hi()
}
/// Fumetto dell'altro capo.
pub fn theirs() -> Color32 {
    soft()
}
/// Ombra del compositore.
pub fn shadow() -> egui::Shadow {
    egui::Shadow {
        offset: [0, 3],
        blur: 14,
        spread: 0,
        color: Color32::from_rgba_premultiplied(0, 0, 0, 12),
    }
}

/// Compatibilità: i nomi storici restano funzioni, così il tema scuro cambia i colori.
/// Fondo.
#[allow(non_snake_case)]
pub fn BG() -> Color32 {
    bg()
}
/// Superficie secondaria.
#[allow(non_snake_case)]
pub fn BG_DEEP() -> Color32 {
    bg_deep()
}
/// Schede.
#[allow(non_snake_case)]
pub fn PANEL() -> Color32 {
    panel()
}
/// Menu laterale.
#[allow(non_snake_case)]
pub fn SIDE() -> Color32 {
    side()
}
/// Bordi.
#[allow(non_snake_case)]
pub fn LINE() -> Color32 {
    line()
}
/// Testo.
#[allow(non_snake_case)]
pub fn TEXT() -> Color32 {
    text()
}
/// Testo (alias storico).
#[allow(non_snake_case)]
pub fn NAVY() -> Color32 {
    text()
}
/// Testo secondario.
#[allow(non_snake_case)]
pub fn MUTED() -> Color32 {
    muted()
}
/// Azione principale.
#[allow(non_snake_case)]
pub fn ACCENT() -> Color32 {
    accent()
}
/// Blu o inchiostro per il testo piccolo.
#[allow(non_snake_case)]
pub fn ACCENT_TEXT() -> Color32 {
    accent_text()
}
/// Verde per il testo piccolo.
#[allow(non_snake_case)]
pub fn OK_TEXT() -> Color32 {
    ok_text()
}
/// Testo sull'azione principale.
#[allow(non_snake_case)]
pub fn ON_ACCENT() -> Color32 {
    on_accent()
}
/// Fondo tenue.
#[allow(non_snake_case)]
pub fn ACCENT_SOFT() -> Color32 {
    accent_soft()
}
/// Conferma.
#[allow(non_snake_case)]
pub fn OK() -> Color32 {
    ok()
}
/// Verde di stato.
#[allow(non_snake_case)]
pub fn OK_BRIGHT() -> Color32 {
    ok_bright()
}
/// Fondo conferma.
#[allow(non_snake_case)]
pub fn OK_SOFT() -> Color32 {
    ok_soft()
}
/// Errore.
#[allow(non_snake_case)]
pub fn DANGER() -> Color32 {
    danger_color()
}
/// Testo di errore.
#[allow(non_snake_case)]
pub fn DANGER_TEXT() -> Color32 {
    danger_text()
}
/// Fondo errore.
#[allow(non_snake_case)]
pub fn DANGER_SOFT() -> Color32 {
    danger_soft()
}
/// Informazioni.
#[allow(non_snake_case)]
pub fn INFO() -> Color32 {
    info()
}
/// Fondo informazioni.
#[allow(non_snake_case)]
pub fn INFO_SOFT() -> Color32 {
    info_soft()
}
/// File.
#[allow(non_snake_case)]
pub fn FILES() -> Color32 {
    files()
}
/// Superficie video.
#[allow(non_snake_case)]
pub fn SCREEN() -> Color32 {
    screen()
}
/// Avviso.
#[allow(non_snake_case)]
pub fn AMBER() -> Color32 {
    amber()
}
/// Fumetto proprio.
#[allow(non_snake_case)]
pub fn MINE() -> Color32 {
    mine()
}
/// Fumetto dell'altro capo.
#[allow(non_snake_case)]
pub fn THEIRS() -> Color32 {
    theirs()
}
/// Ombra.
#[allow(non_snake_case)]
pub fn SHADOW() -> egui::Shadow {
    shadow()
}

/// Applica lo stile TERS.
pub fn apply(ctx: &egui::Context) {
    let mut v = if is_dark() {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    v.panel_fill = bg();
    v.window_fill = panel();
    v.extreme_bg_color = bg_deep();
    v.faint_bg_color = side();
    v.window_stroke = Stroke::new(1.0, line());
    v.window_corner_radius = CornerRadius::same(20);
    v.window_shadow = shadow();
    v.popup_shadow = shadow();
    v.menu_corner_radius = CornerRadius::same(16);
    v.override_text_color = Some(text());
    v.hyperlink_color = text();
    v.selection.bg_fill = hi();
    v.selection.stroke = Stroke::new(1.0, text());
    v.text_cursor.stroke = Stroke::new(2.0, text());
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, line());
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, text());
    v.widgets.noninteractive.corner_radius = CornerRadius::same(16);
    v.widgets.inactive.bg_fill = bg();
    v.widgets.inactive.weak_bg_fill = bg();
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, outline());
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, text());
    v.widgets.inactive.corner_radius = CornerRadius::same(16);
    v.widgets.hovered.bg_fill = soft();
    v.widgets.hovered.weak_bg_fill = soft();
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, outline());
    v.widgets.hovered.fg_stroke = Stroke::new(1.0, text());
    v.widgets.hovered.corner_radius = CornerRadius::same(16);
    v.widgets.active.bg_fill = hi();
    v.widgets.active.weak_bg_fill = hi();
    v.widgets.active.bg_stroke = Stroke::new(1.0, text());
    v.widgets.active.fg_stroke = Stroke::new(1.0, text());
    v.widgets.active.corner_radius = CornerRadius::same(16);
    v.widgets.open.corner_radius = CornerRadius::same(16);
    ctx.set_visuals(v);
    ctx.global_style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(8.0, 8.0);
        s.spacing.button_padding = egui::vec2(16.0, 8.0);
        s.spacing.interact_size.y = 40.0;
        // Barra sottile TERS: il preset floating di egui colora il cursore
        // con l'inchiostro e, se resta `foreground_color`, diventa una fascia nera.
        s.spacing.scroll = egui::style::ScrollStyle::thin();
        s.spacing.scroll.bar_width = 8.0;
        s.spacing.scroll.handle_min_length = 28.0;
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
            FontId::new(12.0, FontFamily::Monospace),
        );
        s.text_styles.insert(
            TextStyle::Heading,
            FontId::new(29.0, FontFamily::Name(crate::BOLD.into())),
        );
    });
}

/// Pulsante pieno dell'azione principale.
pub fn primary(label: &str, size: f32) -> egui::Button<'static> {
    egui::Button::new((
        egui::Atom::grow(),
        crate::bold(label.to_string(), size).color(on_accent()),
        egui::Atom::grow(),
    ))
    .fill(accent())
    .stroke(Stroke::NONE)
    .corner_radius(CornerRadius::same(255))
    .min_size(egui::vec2(0.0, 40.0))
}

/// Pulsante di arresto: testo rosso su superficie neutra.
pub fn danger_button(label: &str) -> egui::Button<'static> {
    egui::Button::new(crate::bold(label.to_string(), 14.0).color(danger_color()))
        .fill(bg())
        .stroke(Stroke::new(1.0, line()))
        .corner_radius(CornerRadius::same(255))
        .min_size(egui::vec2(0.0, 40.0))
}

/// Pulsante rosso («Termina»). Resta il nome storico `danger`.
pub fn danger(label: &str) -> egui::Button<'static> {
    danger_button(label)
}

/// Etichetta piccola in maiuscolo sopra una sezione.
pub fn kicker(label: &str, color: Color32) -> egui::RichText {
    crate::bold(label.to_uppercase(), 11.0).color(color)
}

/// Scheda con fondo e angoli arrotondati.
pub fn card(fill: Color32, stroke: Color32) -> egui::Frame {
    egui::Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0, stroke))
        .corner_radius(CornerRadius::same(20))
        .inner_margin(egui::Margin::same(20))
}

/// Pallino colorato in linea con il testo.
pub fn dot(ui: &mut egui::Ui, color: Color32, radius: f32) {
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(radius * 2.0, radius * 2.0), egui::Sense::hover());
    ui.painter().circle_filled(rect.center(), radius, color);
}

/// Scheda con bordo TERS. L'ombra resta solo per superfici sollevate.
pub fn sheet(radius: u8, margin: i8) -> egui::Frame {
    egui::Frame::new()
        .fill(panel())
        .stroke(Stroke::new(1.0, line()))
        .corner_radius(CornerRadius::same(radius.max(16)))
        .inner_margin(egui::Margin::same(margin))
}

/// Compositore di connessione: raggio 28 e ombra TERS.
pub fn composer() -> egui::Frame {
    egui::Frame::new()
        .fill(panel())
        .stroke(Stroke::new(1.0, line()))
        .corner_radius(CornerRadius::same(28))
        .inner_margin(egui::Margin::symmetric(16, 14))
        .shadow(shadow())
}

/// Pulsante per cambiare tema.
pub fn theme_toggle(ui: &mut egui::Ui) {
    let label = if is_dark() {
        crate::lingua::t("Light theme")
    } else {
        crate::lingua::t("Dark theme")
    };
    if ui
        .add(
            egui::Button::new(label)
                .fill(bg())
                .stroke(Stroke::new(1.0, line()))
                .corner_radius(CornerRadius::same(255)),
        )
        .clicked()
    {
        toggle(ui.ctx());
    }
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
    fit_width(want.min(420.0), avail).max(240.0_f32.min(avail))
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Tema e ruolo sono globali: le prove che li cambiano vanno una alla volta.
    static TEMA: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn larghezza_resta_nel_riquadro() {
        assert_eq!(fit_width(340.0, 200.0), 200.0);
        assert_eq!(fit_width(100.0, 400.0), 100.0);
        assert_eq!(fit_width(50.0, -1.0), 0.0);
        assert!(fit_side(340.0, 400.0, 400.0, 0.42) <= 400.0);
        assert!(fit_side(340.0, 200.0, 800.0, 0.42) <= 200.0);
    }

    #[test]
    fn token_chiari_ters() {
        let _una = TEMA.lock().unwrap_or_else(|e| e.into_inner());
        DARK.store(false, Ordering::Relaxed);
        assert_eq!(bg(), rgb(0xFF, 0xFF, 0xFF));
        assert_eq!(text(), rgb(0x0D, 0x0D, 0x0D));
        assert_eq!(ok(), rgb(0x10, 0x84, 0x62));
        assert_eq!(danger_color(), rgb(0xC5, 0x2E, 0x32));
        assert_eq!(on_fill(ok()), Color32::WHITE);
        set_cliente(false);
        assert_eq!(accent(), text());
        assert_eq!(on_accent(), bg());
        set_cliente(true);
        assert_eq!(accent(), rgb(0x1F, 0x78, 0xF0));
        assert_eq!(on_accent(), rgb(0x0D, 0x0D, 0x0D));
        assert_eq!(on_fill(accent()), rgb(0x0D, 0x0D, 0x0D));
        set_cliente(false);
    }

    #[test]
    fn contrasto_testo_tecnico() {
        let _una = TEMA.lock().unwrap_or_else(|e| e.into_inner());
        set_cliente(false);
        for dark in [false, true] {
            DARK.store(dark, Ordering::Relaxed);
            for fondo in [bg(), side(), bg_deep(), panel()] {
                for (nome, colore) in [
                    ("testo", text()),
                    ("secondario", muted()),
                    ("accento", accent()),
                    ("errore", danger_text()),
                    ("verde", ok_text()),
                ] {
                    let c = contrasto(colore, fondo);
                    assert!(c >= 4.5, "{nome} su {fondo:?}, scuro {dark}: {c:.2}");
                }
            }
            for (nome, pieno) in [
                ("azione", accent()),
                ("arresto", danger_color()),
                ("conferma", ok()),
                ("persona", avatar()),
                ("spento", line()),
            ] {
                let c = contrasto(on_fill(pieno), pieno);
                assert!(c >= 4.5, "scritta su {nome}, scuro {dark}: {c:.2}");
            }
        }
        DARK.store(false, Ordering::Relaxed);
    }

    #[test]
    fn contrasto_testo_cliente() {
        let _una = TEMA.lock().unwrap_or_else(|e| e.into_inner());
        set_cliente(true);
        for dark in [false, true] {
            DARK.store(dark, Ordering::Relaxed);
            for fondo in [bg(), side(), bg_deep()] {
                assert!(
                    contrasto(accent_text(), fondo) >= 4.5,
                    "accento testo {dark}"
                );
                assert!(contrasto(ok_text(), fondo) >= 4.5, "verde testo {dark}");
                assert!(contrasto(muted(), fondo) >= 4.5, "secondario {dark}");
                assert!(contrasto(danger_text(), fondo) >= 4.5, "errore {dark}");
                assert!(contrasto(text(), fondo) >= 4.5, "testo {dark}");
            }
            assert!(contrasto(on_accent(), accent()) >= 4.5, "pulsante {dark}");
            assert!(
                contrasto(on_fill(danger_color()), danger_color()) >= 4.5,
                "arresto {dark}"
            );
        }
        DARK.store(false, Ordering::Relaxed);
        set_cliente(false);
    }
}
