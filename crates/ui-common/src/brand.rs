//! Logo e icona TERS dai master SVG.

use crate::svg;
use crate::theme;
use egui::{Color32, Painter, Pos2, Rect, Stroke, Vec2};

const ICON: &str = include_str!("../../../assets/ters/brand/TERS_Icon.svg");
const LOGO: &str = include_str!("../../../assets/ters/brand/TERS_Logo.svg");

fn icon_svg() -> std::borrow::Cow<'static, str> {
    if theme::is_dark() {
        // Trattamento derivato: scudo più chiaro del fondo, sagoma invariata.
        std::borrow::Cow::Owned(ICON.replace("#191D21", "#293238"))
    } else {
        std::borrow::Cow::Borrowed(ICON)
    }
}

/// Icona scudo, lato `size`. Sul tema scuro un bordo lime tiene visibile lo scudo.
pub fn paint_icon(p: &Painter, rect: Rect) {
    svg::paint(p, rect, &icon_svg(), None);
    if theme::is_dark() {
        p.rect_stroke(
            rect.shrink(rect.width() * 0.04),
            egui::CornerRadius::same((rect.width() * 0.22) as u8),
            Stroke::new(1.4, theme::lime()),
            egui::StrokeKind::Inside,
        );
    }
}

/// Logo completo (scudo + scritta). Sul tema scuro la scritta grafite del master
/// non si legge: si disegna l'icona e la scritta TERS in testo chiaro.
pub fn paint_logo(p: &Painter, rect: Rect) {
    if theme::is_dark() {
        let side = rect.height().min(rect.width() * 0.38);
        let icon = Rect::from_center_size(
            Pos2::new(rect.left() + side / 2.0, rect.center().y),
            Vec2::splat(side),
        );
        paint_icon(p, icon);
        p.text(
            Pos2::new(icon.right() + 8.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            "TERS",
            egui::FontId::proportional((rect.height() * 0.42).clamp(14.0, 28.0)),
            theme::text(),
        );
    } else {
        svg::paint(p, rect, LOGO, None);
    }
}

/// Lockup orizzontale per barre: icona + TERS.
pub fn paint_lockup(ui: &mut egui::Ui, height: f32) {
    let icon_side = height.clamp(24.0, 32.0);
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::splat(icon_side), egui::Sense::hover());
        paint_icon(ui.painter(), r);
        ui.add_space(8.0);
        ui.label(crate::bold("TERS", (height * 0.42).clamp(14.0, 20.0)).color(theme::text()));
    });
}

/// Sfondo scudo per favicon/console: grafite.
pub fn shield_fill() -> Color32 {
    theme::graphite()
}
