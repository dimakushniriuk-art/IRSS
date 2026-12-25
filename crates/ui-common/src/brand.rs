//! Logo e icona TERS dai master SVG.

use crate::svg;
use crate::theme;
use egui::{Color32, Painter, Rect, Vec2};

const ICON: &str = include_str!("../../../assets/ters/brand/TERS_Icon.svg");
const LOGO: &str = include_str!("../../../assets/ters/brand/TERS_Logo.svg");

/// Scritta TERS dai tracciati del master `TERS_Logo.svg`.
const WORDMARK: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="363 656 807 167">
<g fill="#191D21">
  <path d="M363 656 H559 V699 H489 V823 H432 V699 H363 Z"/>
  <path d="M579 656 H752 V699 H634 V718 H744 L730 758 H634 V780 H752 V823 H579 Z"/>
  <path fill-rule="evenodd" d="M774 656 H899 C939 656 965 678 965 713 C965 740 947 758 923 766 L967 823 H904 L852 768 H830 V823 H774 Z M830 699 V727 H896 C906 727 911 721 911 713 S906 699 896 699 Z"/>
  <path d="M1039 656 H1170 L1153 699 H1044 Q1035 699 1035 708 Q1035 718 1045 718 H1111 C1151 718 1173 738 1173 771 C1173 803 1148 823 1112 823 H977 L1003 781 H1107 Q1118 781 1118 771 Q1118 761 1107 761 H1041 C1002 761 981 741 981 709 C981 677 1003 656 1039 656 Z"/>
</g>
</svg>"##;

fn icon_svg() -> std::borrow::Cow<'static, str> {
    if theme::is_dark() {
        // Scudo più chiaro del fondo, sagoma invariata, bordo lime sulla sagoma.
        let mut s = ICON.replace("#191D21", "#293238");
        s = s.replace(
            r##"fill="#293238" d="M768 66"##,
            r##"fill="#293238" stroke="#B5FF00" stroke-width="22" d="M768 66"##,
        );
        std::borrow::Cow::Owned(s)
    } else {
        std::borrow::Cow::Borrowed(ICON)
    }
}

fn wordmark_svg() -> std::borrow::Cow<'static, str> {
    if theme::is_dark() {
        std::borrow::Cow::Owned(WORDMARK.replace("#191D21", "#F4F6F8"))
    } else {
        std::borrow::Cow::Borrowed(WORDMARK)
    }
}

/// Icona scudo, lato `size`. Sul tema scuro lo scudo resta distinguibile.
pub fn paint_icon(p: &Painter, rect: Rect) {
    svg::paint(p, rect, &icon_svg(), None);
}

/// Logo completo (scudo + scritta). Sul tema scuro la scritta è chiara.
pub fn paint_logo(p: &Painter, rect: Rect) {
    if theme::is_dark() {
        let mut dark = LOGO.replace("#191D21", "#F4F6F8");
        dark = dark.replace(
            r##"fill="#F4F6F8" d="M768 66"##,
            r##"fill="#293238" stroke="#B5FF00" stroke-width="22" d="M768 66"##,
        );
        svg::paint(p, rect, &dark, None);
    } else {
        svg::paint(p, rect, LOGO, None);
    }
}

/// Lockup orizzontale per barre: icona 24–32 px, gap 10 px, scritta master.
pub fn paint_lockup(ui: &mut egui::Ui, height: f32) {
    let icon_side = height.clamp(24.0, 32.0);
    let word_h = (icon_side * 0.50).clamp(12.0, 16.0);
    let word_w = word_h * (807.0 / 167.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let (r, _) = ui.allocate_exact_size(Vec2::splat(icon_side), egui::Sense::hover());
        paint_icon(ui.painter(), r);
        ui.add_space(10.0);
        let (w, _) = ui.allocate_exact_size(Vec2::new(word_w, icon_side), egui::Sense::hover());
        let mark = Rect::from_center_size(w.center(), Vec2::new(word_w, word_h));
        svg::paint(ui.painter(), mark, &wordmark_svg(), None);
    });
}

/// Sfondo scudo per favicon/console: grafite.
pub fn shield_fill() -> Color32 {
    theme::graphite()
}
