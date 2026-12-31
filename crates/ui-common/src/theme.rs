//! Stile TERS 2026: tecnico scuro, cliente chiaro (si cambiano), azione blu,
//! verde solo per conferma e stato, giallo per attesa e movimento, rosso per
//! errore e arresto. Scelto da Dima il 31/12/2026.

use std::sync::atomic::{AtomicBool, Ordering};

use egui::{Color32, CornerRadius, Stroke, Visuals};

static DARK: AtomicBool = AtomicBool::new(false);
/// Programma del cliente.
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
    pair(rgb(0xF4, 0xF6, 0xF9), rgb(0x09, 0x0B, 0x10))
}
/// Superficie secondaria e campi.
pub fn bg_deep() -> Color32 {
    pair(rgb(0xEC, 0xEF, 0xF4), rgb(0x1B, 0x21, 0x2D))
}
/// Schede.
pub fn panel() -> Color32 {
    pair(rgb(0xFF, 0xFF, 0xFF), rgb(0x10, 0x14, 0x1C))
}
/// Menu laterale.
pub fn side() -> Color32 {
    pair(rgb(0xF4, 0xF6, 0xF9), rgb(0x09, 0x0B, 0x10))
}
/// Superficie secondaria.
pub fn soft() -> Color32 {
    bg_deep()
}
/// Selezione.
pub fn hi() -> Color32 {
    pair(rgb(0xDF, 0xE4, 0xEC), rgb(0x26, 0x2D, 0x3A))
}
/// Linee e bordi decorativi.
pub fn line() -> Color32 {
    pair(rgb(0xDF, 0xE3, 0xEA), rgb(0x26, 0x2B, 0x35))
}
/// Contorno dei controlli.
pub fn outline() -> Color32 {
    pair(rgb(0x85, 0x8D, 0x9B), rgb(0x7B, 0x84, 0x94))
}
/// Testo e azione primaria.
pub fn text() -> Color32 {
    pair(rgb(0x0D, 0x11, 0x18), rgb(0xF3, 0xF5, 0xF8))
}
/// Testo secondario.
pub fn muted() -> Color32 {
    pair(rgb(0x56, 0x60, 0x72), rgb(0x9B, 0xA4, 0xB3))
}
/// Dice quale programma è: cambia solo la grandezza dei comandi, non i colori.
pub fn set_cliente(cliente: bool) {
    RUOLO.store(cliente, Ordering::Relaxed);
}

/// Vero nel programma del cliente.
pub fn cliente() -> bool {
    RUOLO.load(Ordering::Relaxed)
}

/// Riempimento tenue dei comandi, sopra qualsiasi fondo.
pub fn fill() -> Color32 {
    pair(velo(13, 17, 24, 0.06), velo(255, 255, 255, 0.08))
}
/// Riempimento dei comandi sotto il puntatore.
pub fn fill2() -> Color32 {
    pair(velo(13, 17, 24, 0.11), velo(255, 255, 255, 0.15))
}
/// Filo attorno a finestre e pannelli.
pub fn filo() -> Color32 {
    pair(velo(13, 17, 24, 0.11), velo(255, 255, 255, 0.13))
}
/// Fondo quasi pieno degli avvisi sopra lo schermo.
pub fn vetro() -> Color32 {
    pair(velo(255, 255, 255, 0.95), velo(13, 16, 23, 0.94))
}
/// Rosso pieno di «Termina».
pub fn stop() -> Color32 {
    pair(rgb(0xD3, 0x30, 0x2F), rgb(0xFF, 0x5A, 0x52))
}
/// Testo sopra «Termina».
pub fn on_stop() -> Color32 {
    pair(Color32::WHITE, rgb(0x1C, 0x03, 0x02))
}
/// Blu della cornice: il tecnico comanda.
pub const COMANDA: Color32 = Color32::from_rgb(0x2F, 0x7D, 0xFF);
/// Giallo della cornice: comando fermo, movimento in attesa.
pub const FERMO: Color32 = Color32::from_rgb(0xFF, 0xB0, 0x20);
/// Grigio della cornice: solo vista.
pub const GUARDA: Color32 = Color32::from_rgb(0x7B, 0x85, 0x95);

fn velo(r: u8, g: u8, b: u8, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, (a * 255.0).round() as u8)
}

/// Azione principale.
pub fn accent() -> Color32 {
    pair(rgb(0x17, 0x66, 0xE8), rgb(0x1F, 0x69, 0xE6))
}
/// Testo sopra l'azione principale.
pub fn on_accent() -> Color32 {
    Color32::WHITE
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
    pair(rgb(0x0F, 0x56, 0xCC), rgb(0x8F, 0xBA, 0xFF))
}
/// Verde usato come testo piccolo sul tema chiaro.
pub fn ok_text() -> Color32 {
    pair(rgb(0x08, 0x76, 0x4E), rgb(0x46, 0xD3, 0x9A))
}
/// Fondo tenue dell'azione principale.
pub fn accent_soft() -> Color32 {
    pair(rgb(0xE0, 0xEB, 0xFE), rgb(0x15, 0x30, 0x5C))
}
/// Conferma.
pub fn ok() -> Color32 {
    pair(rgb(0x08, 0x76, 0x4E), rgb(0x46, 0xD3, 0x9A))
}
/// Verde di stato (punto).
pub fn ok_bright() -> Color32 {
    ok()
}
/// Fondo conferma.
pub fn ok_soft() -> Color32 {
    pair(rgb(0xDC, 0xF5, 0xEA), rgb(0x12, 0x3C, 0x2E))
}
/// Menta di stato.
pub fn mint() -> Color32 {
    ok_soft()
}
/// Errore e arresto.
pub fn danger_color() -> Color32 {
    pair(rgb(0xC9, 0x2A, 0x29), rgb(0xFF, 0x8F, 0x88))
}
/// Testo di errore.
pub fn danger_text() -> Color32 {
    danger_color()
}
/// Fondo tenue dell'errore.
pub fn danger_soft() -> Color32 {
    pair(rgb(0xFD, 0xE8, 0xE7), rgb(0x46, 0x20, 0x1F))
}
/// Avviso.
pub fn warning() -> Color32 {
    pair(rgb(0x7D, 0x4A, 0x00), rgb(0xFF, 0xD0, 0x8A))
}
/// Anello di focus.
pub fn focus() -> Color32 {
    pair(rgb(0x17, 0x66, 0xE8), rgb(0x8F, 0xBA, 0xFF))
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
    pair(text(), text())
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
    rgb(0x3B, 0x46, 0x52)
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
        offset: [0, 16],
        blur: 40,
        spread: 0,
        color: Color32::from_black_alpha(if is_dark() { 150 } else { 70 }),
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
    v.faint_bg_color = fill();
    v.window_stroke = Stroke::new(1.0, filo());
    v.window_corner_radius = CornerRadius::same(16);
    v.window_shadow = shadow();
    v.popup_shadow = shadow();
    v.menu_corner_radius = CornerRadius::same(12);
    v.override_text_color = Some(text());
    v.hyperlink_color = accent_text();
    v.selection.bg_fill = accent_soft();
    v.selection.stroke = Stroke::new(1.0, accent_text());
    v.text_cursor.stroke = Stroke::new(2.0, accent_text());
    let r = CornerRadius::same(10);
    let w = &mut v.widgets;
    w.noninteractive.bg_stroke = Stroke::new(1.0, filo());
    w.noninteractive.fg_stroke = Stroke::new(1.0, text());
    for (q, f) in [
        (&mut w.inactive, fill()),
        (&mut w.hovered, fill2()),
        (&mut w.active, fill2()),
        (&mut w.open, fill2()),
    ] {
        q.bg_fill = f;
        q.weak_bg_fill = f;
        q.bg_stroke = Stroke::NONE;
        q.fg_stroke = Stroke::new(1.5, text());
        q.corner_radius = r;
        q.expansion = 0.0;
    }
    w.noninteractive.corner_radius = r;
    ctx.set_visuals(v);
    ctx.global_style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(8.0, 8.0);
        s.spacing.button_padding = egui::vec2(14.0, 6.0);
        s.spacing.interact_size.y = 32.0;
        // Barra sottile TERS: il preset floating di egui colora il cursore
        // con l'inchiostro e, se resta `foreground_color`, diventa una fascia nera.
        s.spacing.scroll = egui::style::ScrollStyle::thin();
        s.spacing.scroll.bar_width = 6.0;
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
            FontId::new(24.0, FontFamily::Name(crate::BOLD.into())),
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
    .corner_radius(CornerRadius::same(if size > 14.0 { 12 } else { 10 }))
    .min_size(egui::vec2(0.0, 32.0))
}

/// Pulsante di arresto: rosso pieno.
pub fn danger_button(label: &str) -> egui::Button<'static> {
    egui::Button::new((
        egui::Atom::grow(),
        crate::bold(label.to_string(), if cliente() { 16.0 } else { 14.0 }).color(on_stop()),
        egui::Atom::grow(),
    ))
    .fill(stop())
    .stroke(Stroke::NONE)
    .corner_radius(CornerRadius::same(12))
    .min_size(egui::vec2(0.0, 36.0))
}

/// Pulsante rosso («Termina»). Resta il nome storico `danger`.
pub fn danger(label: &str) -> egui::Button<'static> {
    danger_button(label)
}

/// Etichetta piccola sopra una sezione.
pub fn kicker(label: &str, color: Color32) -> egui::RichText {
    crate::bold(label.to_string(), 12.0).color(color)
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
        .shadow(shadow())
        .inner_margin(egui::Margin::same(margin))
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
    fn i_colori_sono_quelli_scelti() {
        let _una = TEMA.lock().unwrap_or_else(|e| e.into_inner());
        DARK.store(false, Ordering::Relaxed);
        assert_eq!(accent(), rgb(0x17, 0x66, 0xE8));
        assert_eq!(text(), rgb(0x0D, 0x11, 0x18));
        DARK.store(true, Ordering::Relaxed);
        assert_eq!(accent(), rgb(0x1F, 0x69, 0xE6));
        assert_eq!(bg(), rgb(0x09, 0x0B, 0x10));
        // Il ruolo non cambia i colori.
        let prima = accent();
        set_cliente(true);
        assert_eq!(accent(), prima);
        set_cliente(false);
        DARK.store(false, Ordering::Relaxed);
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
                    ("accento", accent_text()),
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
                ("termina", stop()),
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
            assert!(contrasto(on_stop(), stop()) >= 4.5, "termina {dark}");
            assert!(
                contrasto(on_fill(danger_color()), danger_color()) >= 4.5,
                "arresto {dark}"
            );
        }
        DARK.store(false, Ordering::Relaxed);
        set_cliente(false);
    }
}
