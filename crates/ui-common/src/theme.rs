//! Stile IRSS «grafico»: fondo chiaro, schede bianche, blu notte per testi e
//! disegni, un solo accento corallo per l'azione principale; verde = tutto a
//! posto, rosso = sicurezza e «Termina», blu = vedere, verde acqua = file.

use egui::{Color32, CornerRadius, Stroke, Visuals};

/// Fondo della finestra.
pub const BG: Color32 = Color32::from_rgb(0xEE, 0xF1, 0xF7);
/// Fondo dei campi di testo e dei riquadri spenti.
pub const BG_DEEP: Color32 = Color32::from_rgb(0xF5, 0xF7, 0xFB);
/// Schede.
pub const PANEL: Color32 = Color32::WHITE;
/// Pannelli laterali.
pub const SIDE: Color32 = Color32::WHITE;
/// Linee e bordi.
pub const LINE: Color32 = Color32::from_rgb(0xDD, 0xE3, 0xEE);
/// Testo.
pub const TEXT: Color32 = Color32::from_rgb(0x15, 0x23, 0x3D);
/// Blu notte di disegni, barra laterale e miei fumetti.
pub const NAVY: Color32 = TEXT;
/// Testo secondario (contrasto ≥ 4,5:1 su bianco e sul fondo).
pub const MUTED: Color32 = Color32::from_rgb(0x50, 0x5F, 0x78);
/// Accento: azione principale, «stai comandando».
pub const ACCENT: Color32 = Color32::from_rgb(0xD9, 0x4A, 0x1E);
/// Testo sopra l'accento.
pub const ON_ACCENT: Color32 = Color32::WHITE;
/// Fondo tenue dell'accento.
pub const ACCENT_SOFT: Color32 = Color32::from_rgb(0xFF, 0xE7, 0xDE);
/// Tutto a posto (testo leggibile su bianco).
pub const OK: Color32 = Color32::from_rgb(0x0B, 0x7A, 0x5A);
/// Verde pieno di spunte e tacche.
pub const OK_BRIGHT: Color32 = Color32::from_rgb(0x19, 0xB9, 0x8A);
/// Fondo tenue del verde.
pub const OK_SOFT: Color32 = Color32::from_rgb(0xD9, 0xF5, 0xEC);
/// Sicurezza, errori, «Termina».
pub const DANGER: Color32 = Color32::from_rgb(0xE5, 0x48, 0x4D);
/// Testo rosso leggibile su bianco.
pub const DANGER_TEXT: Color32 = Color32::from_rgb(0xB4, 0x23, 0x18);
/// Fondo tenue del rosso.
pub const DANGER_SOFT: Color32 = Color32::from_rgb(0xFF, 0xF1, 0xF1);
/// Vedere, informazioni.
pub const INFO: Color32 = Color32::from_rgb(0x2F, 0x6F, 0xEB);
/// Fondo tenue del blu.
pub const INFO_SOFT: Color32 = Color32::from_rgb(0xE3, 0xEC, 0xFD);
/// File.
pub const FILES: Color32 = Color32::from_rgb(0x0E, 0x8C, 0x67);
/// Schermo del pannello nei disegni.
pub const SCREEN: Color32 = Color32::from_rgb(0x7E, 0xE2, 0xC3);
/// Giallo delle manopole nei disegni.
pub const AMBER: Color32 = Color32::from_rgb(0xFF, 0xB2, 0x24);
/// Fumetto dei miei messaggi (testo bianco).
pub const MINE: Color32 = NAVY;
/// Fumetto dei messaggi dell'altro capo.
pub const THEIRS: Color32 = Color32::from_rgb(0xF0, 0xF3, 0xF8);
/// Ombra delle schede.
pub const SHADOW: egui::Shadow = egui::Shadow {
    offset: [0, 4],
    blur: 22,
    spread: 0,
    color: Color32::from_rgba_premultiplied(0x15, 0x23, 0x3D, 0x14),
};

/// Applica lo stile IRSS.
pub fn apply(ctx: &egui::Context) {
    let mut v = Visuals::light();
    v.panel_fill = BG;
    v.window_fill = PANEL;
    v.extreme_bg_color = BG_DEEP;
    v.faint_bg_color = PANEL;
    v.window_stroke = Stroke::new(1.0, LINE);
    v.window_corner_radius = CornerRadius::same(20);
    v.window_shadow = SHADOW;
    v.popup_shadow = SHADOW;
    v.menu_corner_radius = CornerRadius::same(10);
    v.override_text_color = Some(TEXT);
    v.hyperlink_color = ACCENT;
    v.selection.bg_fill = Color32::from_rgb(0xFF, 0xD3, 0xC2);
    v.selection.stroke = Stroke::new(1.0, ACCENT);
    v.text_cursor.stroke = Stroke::new(2.0, ACCENT);
    let r = CornerRadius::same(12);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
    v.widgets.noninteractive.corner_radius = r;
    v.widgets.inactive.bg_fill = BG_DEEP;
    v.widgets.inactive.weak_bg_fill = BG_DEEP;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, LINE);
    v.widgets.inactive.corner_radius = r;
    v.widgets.hovered.bg_fill = Color32::from_rgb(0xE9, 0xEE, 0xF6);
    v.widgets.hovered.weak_bg_fill = Color32::from_rgb(0xE9, 0xEE, 0xF6);
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, Color32::from_rgb(0xB8, 0xC4, 0xD8));
    v.widgets.hovered.corner_radius = r;
    v.widgets.active.bg_fill = Color32::from_rgb(0xDD, 0xE5, 0xF1);
    v.widgets.active.weak_bg_fill = Color32::from_rgb(0xDD, 0xE5, 0xF1);
    v.widgets.active.bg_stroke = Stroke::new(1.0, ACCENT);
    v.widgets.active.corner_radius = r;
    v.widgets.open.corner_radius = r;
    ctx.set_visuals(v);
    ctx.global_style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(8.0, 8.0);
        s.spacing.button_padding = egui::vec2(12.0, 6.0);
        s.spacing.interact_size.y = 30.0;
        use egui::{FontFamily, FontId, TextStyle};
        s.text_styles
            .insert(TextStyle::Body, FontId::new(14.5, FontFamily::Proportional));
        s.text_styles.insert(
            TextStyle::Button,
            FontId::new(14.5, FontFamily::Proportional),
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
            FontId::new(22.0, FontFamily::Name(crate::BOLD.into())),
        );
    });
}

/// Pulsante pieno dell'accento (azione principale); testo sempre al centro,
/// anche quando il pulsante è largo quanto la colonna.
pub fn primary(text: &str, size: f32) -> egui::Button<'static> {
    egui::Button::new((
        egui::Atom::grow(),
        crate::bold(text.to_string(), size).color(ON_ACCENT),
        egui::Atom::grow(),
    ))
    .fill(ACCENT)
    .stroke(Stroke::NONE)
    .corner_radius(CornerRadius::same(18))
}

/// Pulsante rosso («Termina»).
pub fn danger(text: &str) -> egui::Button<'static> {
    egui::Button::new(crate::bold(text.to_string(), 14.0).color(Color32::WHITE))
        .fill(DANGER)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(16))
}

/// Etichetta piccola in maiuscolo sopra una sezione.
pub fn kicker(text: &str, color: Color32) -> egui::RichText {
    crate::bold(text.to_uppercase(), 11.5).color(color)
}

/// Scheda con fondo e angoli arrotondati.
pub fn card(fill: Color32, stroke: Color32) -> egui::Frame {
    egui::Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0, stroke))
        .corner_radius(CornerRadius::same(16))
        .inner_margin(egui::Margin::same(14))
}

/// Pallino colorato in linea con il testo.
pub fn dot(ui: &mut egui::Ui, color: Color32, radius: f32) {
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(radius * 2.0, radius * 2.0), egui::Sense::hover());
    ui.painter().circle_filled(rect.center(), radius, color);
}

/// Scheda bianca grande con ombra leggera (blocchi principali).
pub fn sheet(radius: u8, margin: i8) -> egui::Frame {
    egui::Frame::new()
        .fill(PANEL)
        .corner_radius(CornerRadius::same(radius))
        .inner_margin(egui::Margin::same(margin))
        .shadow(SHADOW)
}
