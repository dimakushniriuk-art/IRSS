//! Icone e disegni TERS dagli SVG del pacchetto. `signal` e `ring` restano
//! dinamici: il livello segue i valori veri, non un disegno fisso.

use egui::{Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, Vec2, pos2, vec2};

use crate::icons_data;
use crate::svg;
use crate::theme;

/// Icone disponibili.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    /// Casa (schermata iniziale).
    Home,
    /// Orologio (durata, cronologia).
    Clock,
    /// Chiave hardware.
    Key,
    /// Vedere lo schermo.
    Eye,
    /// Mouse e tastiera.
    Cursor,
    /// File.
    Folder,
    /// Lucchetto (cifrato, registro).
    Lock,
    /// Spunta.
    Check,
    /// Sicurezza.
    Shield,
    /// Cerca (Ctrl+K).
    Search,
    /// Termina.
    Power,
    /// Invia un file.
    Upload,
    /// Adatta o dimensione reale.
    Expand,
    /// Documento.
    File,
    /// Invia il messaggio.
    Send,
    /// Allega.
    Clip,
    /// Chiudi, annulla.
    Close,
    /// Nuovo.
    Plus,
    /// Chat.
    Chat,
    /// Codice QR.
    Qr,
    /// Avanti.
    Arrow,
    /// Attenzione.
    Alert,
    /// Cellulare (video dal telefono del cliente).
    Phone,
    /// Microfono.
    Mic,
    /// Copia negli appunti.
    Copy,
    /// Posta elettronica.
    Mail,
    /// Rinnova.
    Refresh,
    /// Schermata / cattura.
    Camera,
    /// Pausa del video.
    Pause,
}

fn icon_svg(icon: Icon, mono: bool) -> &'static str {
    let dark = theme::is_dark();
    match (icon, mono, dark) {
        (Icon::Home, true, _) => icons_data::UI_HOME_MONO,
        (Icon::Home, false, true) => icons_data::UI_HOME_DARK,
        (Icon::Home, false, false) => icons_data::UI_HOME_LIGHT,
        (Icon::Clock, true, _) => icons_data::UI_CLOCK_MONO,
        (Icon::Clock, false, true) => icons_data::UI_CLOCK_DARK,
        (Icon::Clock, false, false) => icons_data::UI_CLOCK_LIGHT,
        (Icon::Key, true, _) => icons_data::UI_KEY_MONO,
        (Icon::Key, false, true) => icons_data::UI_KEY_DARK,
        (Icon::Key, false, false) => icons_data::UI_KEY_LIGHT,
        (Icon::Eye, true, _) => icons_data::UI_EYE_MONO,
        (Icon::Eye, false, true) => icons_data::UI_EYE_DARK,
        (Icon::Eye, false, false) => icons_data::UI_EYE_LIGHT,
        (Icon::Cursor, true, _) => icons_data::UI_CURSOR_MONO,
        (Icon::Cursor, false, true) => icons_data::UI_CURSOR_DARK,
        (Icon::Cursor, false, false) => icons_data::UI_CURSOR_LIGHT,
        (Icon::Folder, true, _) => icons_data::UI_FOLDER_MONO,
        (Icon::Folder, false, true) => icons_data::UI_FOLDER_DARK,
        (Icon::Folder, false, false) => icons_data::UI_FOLDER_LIGHT,
        (Icon::Lock, true, _) => icons_data::UI_LOCK_MONO,
        (Icon::Lock, false, true) => icons_data::UI_LOCK_DARK,
        (Icon::Lock, false, false) => icons_data::UI_LOCK_LIGHT,
        (Icon::Check, true, _) => icons_data::UI_CHECK_MONO,
        (Icon::Check, false, true) => icons_data::UI_CHECK_DARK,
        (Icon::Check, false, false) => icons_data::UI_CHECK_LIGHT,
        (Icon::Shield, true, _) => icons_data::UI_SHIELD_MONO,
        (Icon::Shield, false, true) => icons_data::UI_SHIELD_DARK,
        (Icon::Shield, false, false) => icons_data::UI_SHIELD_LIGHT,
        (Icon::Search, true, _) => icons_data::UI_SEARCH_MONO,
        (Icon::Search, false, true) => icons_data::UI_SEARCH_DARK,
        (Icon::Search, false, false) => icons_data::UI_SEARCH_LIGHT,
        (Icon::Power, true, _) => icons_data::UI_POWER_MONO,
        (Icon::Power, false, true) => icons_data::UI_POWER_DARK,
        (Icon::Power, false, false) => icons_data::UI_POWER_LIGHT,
        (Icon::Upload, true, _) => icons_data::UI_UPLOAD_MONO,
        (Icon::Upload, false, true) => icons_data::UI_UPLOAD_DARK,
        (Icon::Upload, false, false) => icons_data::UI_UPLOAD_LIGHT,
        (Icon::Expand, true, _) => icons_data::UI_EXPAND_MONO,
        (Icon::Expand, false, true) => icons_data::UI_EXPAND_DARK,
        (Icon::Expand, false, false) => icons_data::UI_EXPAND_LIGHT,
        (Icon::File, true, _) => icons_data::UI_FILE_MONO,
        (Icon::File, false, true) => icons_data::UI_FILE_DARK,
        (Icon::File, false, false) => icons_data::UI_FILE_LIGHT,
        (Icon::Send, true, _) => icons_data::UI_SEND_MONO,
        (Icon::Send, false, true) => icons_data::UI_SEND_DARK,
        (Icon::Send, false, false) => icons_data::UI_SEND_LIGHT,
        (Icon::Clip, true, _) => icons_data::UI_CLIP_MONO,
        (Icon::Clip, false, true) => icons_data::UI_CLIP_DARK,
        (Icon::Clip, false, false) => icons_data::UI_CLIP_LIGHT,
        (Icon::Close, true, _) => icons_data::UI_CLOSE_MONO,
        (Icon::Close, false, true) => icons_data::UI_CLOSE_DARK,
        (Icon::Close, false, false) => icons_data::UI_CLOSE_LIGHT,
        (Icon::Plus, true, _) => icons_data::UI_PLUS_MONO,
        (Icon::Plus, false, true) => icons_data::UI_PLUS_DARK,
        (Icon::Plus, false, false) => icons_data::UI_PLUS_LIGHT,
        (Icon::Chat, true, _) => icons_data::UI_CHAT_MONO,
        (Icon::Chat, false, true) => icons_data::UI_CHAT_DARK,
        (Icon::Chat, false, false) => icons_data::UI_CHAT_LIGHT,
        (Icon::Qr, true, _) => icons_data::UI_QR_MONO,
        (Icon::Qr, false, true) => icons_data::UI_QR_DARK,
        (Icon::Qr, false, false) => icons_data::UI_QR_LIGHT,
        (Icon::Arrow, true, _) => icons_data::UI_ARROW_MONO,
        (Icon::Arrow, false, true) => icons_data::UI_ARROW_DARK,
        (Icon::Arrow, false, false) => icons_data::UI_ARROW_LIGHT,
        (Icon::Alert, true, _) => icons_data::UI_ALERT_MONO,
        (Icon::Alert, false, true) => icons_data::UI_ALERT_DARK,
        (Icon::Alert, false, false) => icons_data::UI_ALERT_LIGHT,
        (Icon::Phone, true, _) => icons_data::UI_PHONE_MONO,
        (Icon::Phone, false, true) => icons_data::UI_PHONE_DARK,
        (Icon::Phone, false, false) => icons_data::UI_PHONE_LIGHT,
        (Icon::Mic, true, _) => icons_data::UI_MIC_MONO,
        (Icon::Mic, false, true) => icons_data::UI_MIC_DARK,
        (Icon::Mic, false, false) => icons_data::UI_MIC_LIGHT,
        (Icon::Copy, true, _) => icons_data::UI_COPY_MONO,
        (Icon::Copy, false, true) => icons_data::UI_COPY_DARK,
        (Icon::Copy, false, false) => icons_data::UI_COPY_LIGHT,
        (Icon::Mail, true, _) => icons_data::UI_MAIL_MONO,
        (Icon::Mail, false, true) => icons_data::UI_MAIL_DARK,
        (Icon::Mail, false, false) => icons_data::UI_MAIL_LIGHT,
        (Icon::Refresh, true, _) => icons_data::UI_REFRESH_MONO,
        (Icon::Refresh, false, true) => icons_data::UI_REFRESH_DARK,
        (Icon::Refresh, false, false) => icons_data::UI_REFRESH_LIGHT,
        (Icon::Camera, true, _) => icons_data::UI_CAMERA_MONO,
        (Icon::Camera, false, true) => icons_data::UI_CAMERA_DARK,
        (Icon::Camera, false, false) => icons_data::UI_CAMERA_LIGHT,
        (Icon::Pause, true, _) => icons_data::UI_PAUSE_MONO,
        (Icon::Pause, false, true) => icons_data::UI_PAUSE_DARK,
        (Icon::Pause, false, false) => icons_data::UI_PAUSE_LIGHT,
    }
}

fn tint_for(color: Color32) -> Option<Color32> {
    if color == theme::text()
        || color == theme::navy()
        || color == Color32::WHITE
        || color == theme::accent()
        || color == theme::accent_fill()
    {
        None
    } else {
        Some(color)
    }
}

/// Disegna un'icona TERS nel riquadro `rect`. Il colore pieno si usa per gli
/// stati semantici; altrimenti restano i due colori del tema.
pub fn paint_icon(p: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let tint = tint_for(color);
    svg::paint(p, rect, icon_svg(icon, tint.is_some()), tint);
}

/// Icona in linea con il testo.
pub fn icon(ui: &mut egui::Ui, icon: Icon, size: f32, color: Color32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    paint_icon(ui.painter(), rect, icon, color);
    resp
}

/// Quadrato arrotondato colorato con un'icona al centro (permessi, file...).
pub fn badge(ui: &mut egui::Ui, icon: Icon, size: f32, fill: Color32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same((size * 0.3) as u8), fill);
    paint_icon(ui.painter(), rect.shrink(size * 0.22), icon, color);
}

/// Pulsante con sola icona (barra della sessione); `tip` spiega cosa fa.
pub fn icon_button(
    ui: &mut egui::Ui,
    icon: Icon,
    fill: Color32,
    color: Color32,
    tip: &str,
) -> egui::Response {
    let size = 40.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::click());
    let fill = if resp.hovered() {
        fill.gamma_multiply(0.85)
    } else {
        fill
    };
    ui.painter().rect_filled(rect, CornerRadius::same(13), fill);
    paint_icon(ui.painter(), rect.shrink(10.0), icon, color);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tip)
}

fn illustration(name: &str) -> &'static str {
    let dark = theme::is_dark();
    match (name, dark) {
        ("person", true) => icons_data::ILLUSTRATIONS_PERSON_DARK,
        ("person", false) => icons_data::ILLUSTRATIONS_PERSON_LIGHT,
        ("vault", true) => icons_data::ILLUSTRATIONS_VAULT_DARK,
        ("vault", false) => icons_data::ILLUSTRATIONS_VAULT_LIGHT,
        ("machine", true) => icons_data::ILLUSTRATIONS_MACHINE_DARK,
        ("machine", false) => icons_data::ILLUSTRATIONS_MACHINE_LIGHT,
        ("check_badge", true) => icons_data::ILLUSTRATIONS_CHECK_BADGE_DARK,
        ("check_badge", false) => icons_data::ILLUSTRATIONS_CHECK_BADGE_LIGHT,
        _ => icons_data::ILLUSTRATIONS_CHECK_BADGE_DARK,
    }
}

/// Cerchio con il segno di spunta TERS.
pub fn check_badge(p: &Painter, c: Pos2, r: f32) {
    svg::paint(
        p,
        Rect::from_center_size(c, Vec2::splat(r * 2.0)),
        illustration("check_badge"),
        None,
    );
}

/// Disegno del tecnico con le cuffie, dentro un cerchio di fondo.
pub fn person(p: &Painter, c: Pos2, r: f32, ground: Color32) {
    p.circle_filled(c, r, ground);
    svg::paint(
        p,
        Rect::from_center_size(c, Vec2::splat(r * 1.7)),
        illustration("person"),
        None,
    );
}

/// Disegno del centralino, dentro un cerchio di fondo.
pub fn vault(p: &Painter, c: Pos2, r: f32, ground: Color32) {
    p.circle_filled(c, r, ground);
    svg::paint(
        p,
        Rect::from_center_size(c, Vec2::splat(r * 1.7)),
        illustration("vault"),
        None,
    );
}

/// Disegno della macchina del cliente, dentro un cerchio di fondo
/// (`ground` trasparente per la sola macchina).
pub fn machine(p: &Painter, c: Pos2, r: f32, ground: Color32) {
    if ground != Color32::TRANSPARENT {
        p.circle_filled(c, r, ground);
    }
    svg::paint(
        p,
        Rect::from_center_size(c, Vec2::splat(r * 1.7)),
        illustration("machine"),
        None,
    );
}

/// Linea tratteggiata tra due punti (collegamento in attesa).
pub fn dashed(p: &Painter, a: Pos2, b: Pos2, color: Color32, width: f32, phase: f32) {
    let d = b - a;
    let len = d.length();
    if len < 1.0 {
        return;
    }
    let dir = d / len;
    let (dash, gap) = (width * 0.8, width * 3.2);
    let mut t = -phase.rem_euclid(dash + gap);
    while t < len {
        let s = t.max(0.0);
        let e = (t + dash).min(len);
        if e > s {
            p.line_segment([a + dir * s, a + dir * e], Stroke::new(width, color));
        }
        t += dash + gap;
    }
}

/// Anello di avanzamento: `frac` da 0 a 1, con il testo al centro.
pub fn ring(p: &Painter, c: Pos2, r: f32, width: f32, frac: f32, color: Color32, track: Color32) {
    p.circle_stroke(c, r, Stroke::new(width, track));
    let frac = frac.clamp(0.0, 1.0);
    if frac <= 0.0 {
        return;
    }
    let n = (90.0 * frac).ceil().max(2.0) as usize;
    let pts: Vec<Pos2> = (0..=n)
        .map(|i| {
            let a =
                -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * frac * i as f32 / n as f32;
            c + r * vec2(a.cos(), a.sin())
        })
        .collect();
    p.add(Shape::line(pts, Stroke::new(width, color)));
    for end in [0.0, frac] {
        let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * end;
        p.circle_filled(c + r * vec2(a.cos(), a.sin()), width / 2.0, color);
    }
}

/// Tacche del segnale (0-4 accese).
pub fn signal(p: &Painter, rect: Rect, on: usize, color: Color32, off: Color32) {
    let w = rect.width() / 4.0;
    for i in 0..4 {
        let h = rect.height() * (0.3 + 0.7 * i as f32 / 3.0);
        let bar = Rect::from_min_max(
            pos2(rect.left() + w * i as f32 + w * 0.15, rect.bottom() - h),
            pos2(rect.left() + w * (i + 1) as f32 - w * 0.15, rect.bottom()),
        );
        p.rect_filled(
            bar,
            CornerRadius::same((w * 0.25) as u8),
            if i < on { color } else { off },
        );
    }
}
