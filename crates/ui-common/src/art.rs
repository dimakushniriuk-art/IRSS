//! Icone e disegni TERS, tracciati con le primitive di egui (linee, cerchi,
//! rettangoli): nessun carattere di icone né immagine inclusa, quindi nessuna
//! licenza in più. Le icone sono pensate su una griglia di 24 unità, tratto 1,75.

use egui::{Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, Vec2, pos2, vec2};

use crate::theme;

/// Icone disponibili.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    /// Scudo TERS.
    Logo,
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
    /// Annotazione sullo schermo.
    Pen,
    /// Selezione di un segno.
    MarkSelect,
    /// Rettangolo di annotazione.
    MarkBox,
    /// Ellisse di annotazione.
    MarkOval,
    /// Testo di annotazione.
    MarkText,
    /// Passo numerato.
    MarkStep,
    /// Annulla l'ultimo segno.
    MarkUndo,
}

/// Disegna un'icona nel riquadro `rect` con il colore `color`.
pub fn paint_icon(p: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let k = rect.width().min(rect.height()) / 24.0;
    let o = rect.center() - vec2(12.0, 12.0) * k;
    let at = |x: f32, y: f32| o + vec2(x, y) * k;
    let w = (1.75 * k).max(1.2);
    let s = Stroke::new(w, color);
    let line = |pts: &[(f32, f32)]| {
        p.add(Shape::line(pts.iter().map(|&(x, y)| at(x, y)).collect(), s));
    };
    let closed = |pts: &[(f32, f32)]| {
        p.add(Shape::closed_line(
            pts.iter().map(|&(x, y)| at(x, y)).collect(),
            s,
        ));
    };
    let circle = |x: f32, y: f32, r: f32| p.circle_stroke(at(x, y), r * k, s);
    let rrect = |x0: f32, y0: f32, x1: f32, y1: f32, r: f32| {
        p.rect_stroke(
            Rect::from_min_max(at(x0, y0), at(x1, y1)),
            CornerRadius::same((r * k) as u8),
            s,
            egui::StrokeKind::Middle,
        );
    };
    match icon {
        Icon::Logo => {
            // Scudo 24×24: M12 2 21 5 v6 q0 7-9 11 Q3 18 3 11 V5 Z, più T.
            closed(&[
                (12.0, 2.0),
                (21.0, 5.0),
                (21.0, 11.0),
                (12.0, 22.0),
                (3.0, 11.0),
                (3.0, 5.0),
            ]);
            line(&[(7.0, 8.0), (17.0, 8.0)]);
            line(&[(12.0, 8.0), (12.0, 17.0)]);
        }
        Icon::Home => {
            closed(&[
                (4.0, 11.0),
                (12.0, 4.0),
                (20.0, 11.0),
                (20.0, 20.0),
                (4.0, 20.0),
            ]);
            line(&[(10.0, 20.0), (10.0, 14.0), (14.0, 14.0), (14.0, 20.0)]);
        }
        Icon::Clock => {
            circle(12.0, 12.0, 9.0);
            line(&[(12.0, 7.0), (12.0, 12.0), (15.0, 14.0)]);
        }
        Icon::Key => {
            circle(8.0, 15.0, 4.0);
            line(&[(11.0, 12.0), (20.0, 3.0)]);
            line(&[(17.0, 6.0), (20.0, 9.0)]);
            line(&[(15.0, 8.0), (17.0, 10.0)]);
        }
        Icon::Eye => {
            let mut top = Vec::new();
            let mut bottom = Vec::new();
            for i in 0..=16 {
                let t = i as f32 / 16.0;
                let x = 2.0 + 20.0 * t;
                let h = 7.0 * (std::f32::consts::PI * t).sin();
                top.push(at(x, 12.0 - h));
                bottom.push(at(x, 12.0 + h));
            }
            p.add(Shape::line(top, s));
            p.add(Shape::line(bottom, s));
            circle(12.0, 12.0, 3.0);
        }
        Icon::Cursor => {
            p.add(Shape::convex_polygon(
                vec![at(5.0, 3.0), at(19.0, 10.0), at(13.0, 12.0), at(11.0, 18.0)],
                color,
                Stroke::NONE,
            ));
        }
        Icon::Folder => closed(&[
            (3.0, 6.0),
            (9.0, 6.0),
            (11.0, 8.0),
            (21.0, 8.0),
            (21.0, 19.0),
            (3.0, 19.0),
        ]),
        Icon::Lock => {
            rrect(5.0, 10.0, 19.0, 21.0, 2.0);
            line(&[(8.0, 10.0), (8.0, 7.0)]);
            line(&[(16.0, 10.0), (16.0, 7.0)]);
            let arc: Vec<Pos2> = (0..=12)
                .map(|i| {
                    let a = std::f32::consts::PI * (1.0 + i as f32 / 12.0);
                    at(12.0 + 4.0 * a.cos(), 7.0 + 4.0 * a.sin())
                })
                .collect();
            p.add(Shape::line(arc, s));
        }
        Icon::Check => line(&[(5.0, 12.0), (10.0, 17.0), (19.0, 7.0)]),
        Icon::Shield => {
            closed(&[
                (12.0, 3.0),
                (20.0, 6.0),
                (20.0, 12.0),
                (17.0, 18.0),
                (12.0, 21.0),
                (7.0, 18.0),
                (4.0, 12.0),
                (4.0, 6.0),
            ]);
            line(&[(12.0, 8.0), (12.0, 13.0)]);
            p.circle_filled(at(12.0, 16.0), 1.2 * k, color);
        }
        Icon::Alert => {
            line(&[(12.0, 6.0), (12.0, 14.0)]);
            p.circle_filled(at(12.0, 18.0), 1.4 * k, color);
        }
        Icon::Search => {
            circle(11.0, 11.0, 7.0);
            line(&[(16.0, 16.0), (20.0, 20.0)]);
        }
        Icon::Power => {
            line(&[(12.0, 3.0), (12.0, 12.0)]);
            let arc: Vec<Pos2> = (0..=20)
                .map(|i| {
                    let a = -std::f32::consts::FRAC_PI_2
                        + 0.75
                        + (std::f32::consts::TAU - 1.5) * i as f32 / 20.0;
                    at(12.0 + 8.0 * a.cos(), 13.0 + 8.0 * a.sin())
                })
                .collect();
            p.add(Shape::line(arc, s));
        }
        Icon::Upload => {
            line(&[(12.0, 16.0), (12.0, 4.0)]);
            line(&[(7.0, 9.0), (12.0, 4.0), (17.0, 9.0)]);
            line(&[(4.0, 20.0), (20.0, 20.0)]);
        }
        Icon::Expand => {
            line(&[(4.0, 9.0), (4.0, 4.0), (9.0, 4.0)]);
            line(&[(15.0, 4.0), (20.0, 4.0), (20.0, 9.0)]);
            line(&[(4.0, 15.0), (4.0, 20.0), (9.0, 20.0)]);
            line(&[(15.0, 20.0), (20.0, 20.0), (20.0, 15.0)]);
        }
        Icon::File => {
            closed(&[
                (6.0, 2.0),
                (15.0, 2.0),
                (20.0, 7.0),
                (20.0, 22.0),
                (6.0, 22.0),
            ]);
            line(&[(15.0, 2.0), (15.0, 7.0), (20.0, 7.0)]);
        }
        Icon::Send => closed(&[(4.0, 12.0), (20.0, 4.0), (14.0, 20.0), (12.0, 13.0)]),
        Icon::Clip => {
            line(&[(8.0, 13.0), (14.0, 7.0)]);
            line(&[(7.0, 17.0), (17.0, 7.0)]);
            circle(17.0, 9.0, 2.5);
            circle(8.0, 15.0, 2.5);
        }
        Icon::Close => {
            line(&[(6.0, 6.0), (18.0, 18.0)]);
            line(&[(18.0, 6.0), (6.0, 18.0)]);
        }
        Icon::Plus => {
            line(&[(12.0, 5.0), (12.0, 19.0)]);
            line(&[(5.0, 12.0), (19.0, 12.0)]);
        }
        Icon::Chat => {
            closed(&[
                (4.0, 5.0),
                (20.0, 5.0),
                (20.0, 16.0),
                (10.0, 16.0),
                (5.0, 20.0),
                (5.0, 16.0),
                (4.0, 16.0),
            ]);
        }
        Icon::Qr => {
            rrect(3.0, 3.0, 10.0, 10.0, 1.0);
            rrect(14.0, 3.0, 21.0, 10.0, 1.0);
            rrect(3.0, 14.0, 10.0, 21.0, 1.0);
            line(&[(14.0, 14.0), (17.0, 14.0), (17.0, 17.0)]);
            line(&[(21.0, 17.0), (21.0, 21.0), (17.0, 21.0)]);
            line(&[(14.0, 18.0), (14.0, 21.0)]);
        }
        Icon::Arrow => {
            line(&[(5.0, 12.0), (19.0, 12.0)]);
            line(&[(13.0, 6.0), (19.0, 12.0), (13.0, 18.0)]);
        }
        Icon::Phone => {
            rrect(7.0, 2.0, 17.0, 22.0, 2.5);
            line(&[(10.5, 5.0), (13.5, 5.0)]);
            p.circle_filled(at(12.0, 18.5), 1.2 * k, color);
        }
        Icon::Mic => {
            rrect(9.0, 3.0, 15.0, 14.0, 3.0);
            line(&[
                (6.0, 11.0),
                (6.0, 12.0),
                (8.0, 16.0),
                (12.0, 17.5),
                (16.0, 16.0),
                (18.0, 12.0),
                (18.0, 11.0),
            ]);
            line(&[(12.0, 17.5), (12.0, 21.0)]);
        }
        Icon::Copy => {
            rrect(8.0, 8.0, 20.0, 21.0, 2.0);
            rrect(4.0, 3.0, 16.0, 16.0, 2.0);
        }
        Icon::Mail => {
            rrect(3.0, 6.0, 21.0, 18.0, 2.0);
            line(&[(3.0, 6.0), (12.0, 13.0), (21.0, 6.0)]);
        }
        Icon::Refresh => {
            let arc: Vec<Pos2> = (0..=18)
                .map(|i| {
                    let a = -0.4 + (std::f32::consts::TAU - 1.1) * i as f32 / 18.0;
                    at(12.0 + 7.5 * a.cos(), 12.0 + 7.5 * a.sin())
                })
                .collect();
            p.add(Shape::line(arc, s));
            line(&[(16.5, 4.5), (19.5, 7.5), (15.5, 8.5)]);
        }
        Icon::Camera => {
            rrect(3.0, 7.0, 21.0, 19.0, 2.0);
            circle(12.0, 13.0, 3.5);
            line(&[(8.0, 7.0), (10.0, 4.0), (14.0, 4.0), (16.0, 7.0)]);
            line(&[(9.0, 21.0), (15.0, 21.0)]);
        }
        Icon::Pause => {
            line(&[(8.0, 5.0), (8.0, 19.0)]);
            line(&[(16.0, 5.0), (16.0, 19.0)]);
        }
        Icon::Pen => {
            line(&[
                (5.0, 19.0),
                (8.0, 16.0),
                (17.0, 7.0),
                (19.0, 9.0),
                (10.0, 18.0),
                (5.0, 19.0),
            ]);
            line(&[(15.5, 5.5), (18.5, 8.5)]);
        }
        Icon::MarkSelect => {
            line(&[
                (6.0, 4.0),
                (6.0, 18.0),
                (10.0, 14.0),
                (13.0, 20.0),
                (15.5, 19.0),
                (12.5, 13.0),
                (18.0, 13.0),
                (6.0, 4.0),
            ]);
        }
        Icon::MarkBox => {
            rrect(5.0, 6.0, 19.0, 18.0, 1.5);
        }
        Icon::MarkOval => {
            circle(12.0, 12.0, 7.0);
        }
        Icon::MarkText => {
            line(&[(6.0, 6.0), (18.0, 6.0)]);
            line(&[(12.0, 6.0), (12.0, 18.0)]);
            line(&[(9.0, 18.0), (15.0, 18.0)]);
        }
        Icon::MarkStep => {
            circle(12.0, 12.0, 7.5);
            line(&[(12.0, 8.0), (12.0, 16.0)]);
            line(&[(9.5, 10.0), (12.0, 8.0)]);
        }
        Icon::MarkUndo => {
            line(&[(8.0, 7.0), (4.0, 11.0), (8.0, 15.0)]);
            line(&[(4.0, 11.0), (14.0, 11.0)]);
            let arc: Vec<Pos2> = (0..=12)
                .map(|i| {
                    let a = -0.2 + 2.4 * i as f32 / 12.0;
                    at(14.0 + 5.0 * a.cos(), 13.5 + 5.0 * a.sin())
                })
                .collect();
            p.add(Shape::line(arc, s));
        }
    }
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

/// Un pulsante disegnato a mano non ha testo: qui riceve il nome per il lettore
/// di schermo e il contorno quando ci si arriva con Tab.
pub fn accessibile(ui: &egui::Ui, resp: &egui::Response, nome: &str) {
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, resp.enabled(), nome));
    theme::focus_ring(ui, resp);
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
    let (rect, resp) = ui.allocate_exact_size(
        Vec2::splat(size),
        egui::Sense::click().union(egui::Sense::FOCUSABLE),
    );
    let fill = if resp.hovered() {
        fill.gamma_multiply(0.85)
    } else {
        fill
    };
    ui.painter().rect_filled(rect, CornerRadius::same(20), fill);
    let stroke = if resp.has_focus() {
        Stroke::new(2.0, theme::focus())
    } else {
        Stroke::new(1.0, theme::LINE())
    };
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(20),
        stroke,
        egui::StrokeKind::Inside,
    );
    paint_icon(ui.painter(), rect.shrink(10.0), icon, color);
    accessibile(ui, &resp, tip);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tip)
}

/// Cerchio verde con il segno di spunta.
pub fn check_badge(p: &Painter, c: Pos2, r: f32) {
    p.circle_filled(c, r, theme::OK_BRIGHT());
    paint_icon(
        p,
        Rect::from_center_size(c, Vec2::splat(r * 1.3)),
        Icon::Check,
        theme::on_fill(theme::OK_BRIGHT()),
    );
}

/// Disegno del tecnico con le cuffie, dentro un cerchio di fondo.
pub fn person(p: &Painter, c: Pos2, r: f32, ground: Color32) {
    p.circle_filled(c, r, ground);
    let head = c + vec2(0.0, -r * 0.27);
    p.circle_filled(head, r * 0.3, theme::NAVY());
    // Spalle: mezzo disco tagliato dal cerchio di fondo.
    let n = 24;
    let base = c.y + r * 0.62;
    let mut pts = Vec::new();
    for i in 0..=n {
        let a = std::f32::consts::PI * (1.0 + i as f32 / n as f32);
        pts.push(pos2(c.x + r * 0.58 * a.cos(), base + r * 0.52 * a.sin()));
    }
    p.add(Shape::convex_polygon(pts, theme::NAVY(), Stroke::NONE));
    // Cuffie.
    let arc: Vec<Pos2> = (0..=16)
        .map(|i| {
            let a = std::f32::consts::PI * (1.0 + i as f32 / 16.0);
            head + vec2(r * 0.38 * a.cos(), r * 0.38 * a.sin())
        })
        .collect();
    p.add(Shape::line(arc, Stroke::new(r * 0.09, theme::ACCENT())));
    p.rect_filled(
        Rect::from_center_size(head + vec2(r * 0.38, r * 0.02), vec2(r * 0.16, r * 0.26)),
        CornerRadius::same((r * 0.07) as u8),
        theme::ACCENT(),
    );
}

/// Disegno del centralino (lucchetto), dentro un cerchio di fondo.
pub fn vault(p: &Painter, c: Pos2, r: f32, ground: Color32) {
    p.circle_filled(c, r, ground);
    let body = Rect::from_center_size(c + vec2(0.0, r * 0.18), vec2(r * 0.95, r * 0.7));
    let arc: Vec<Pos2> = (0..=16)
        .map(|i| {
            let a = std::f32::consts::PI * (1.0 + i as f32 / 16.0);
            pos2(c.x + r * 0.3 * a.cos(), body.top() + r * 0.3 * a.sin())
        })
        .collect();
    p.add(Shape::line(arc, Stroke::new(r * 0.12, theme::NAVY())));
    p.rect_filled(body, CornerRadius::same((r * 0.16) as u8), theme::NAVY());
    p.circle_filled(body.center(), r * 0.1, Color32::WHITE);
}

/// Disegno della macchina del cliente (fabbrica con pannello), dentro un
/// cerchio di fondo (`ground` trasparente per la sola macchina).
pub fn machine(p: &Painter, c: Pos2, r: f32, ground: Color32) {
    if ground != Color32::TRANSPARENT {
        p.circle_filled(c, r, ground);
    }
    let w = r * 1.35;
    let h = r * 0.75;
    let body = Rect::from_min_size(c + vec2(-w / 2.0, -h * 0.05), vec2(w, h));
    // Tetto a denti di sega e camino.
    let t = body.top();
    let l = body.left();
    let roof = [
        pos2(l, t),
        pos2(l, t - h * 0.5),
        pos2(l + w * 0.22, t - h * 0.2),
        pos2(l + w * 0.22, t - h * 0.5),
        pos2(l + w * 0.44, t - h * 0.2),
        pos2(l + w * 0.44, t - h * 0.7),
        pos2(l + w * 0.62, t - h * 0.7),
        pos2(l + w * 0.62, t),
    ];
    p.add(Shape::convex_polygon(
        roof[0..3].to_vec(),
        theme::NAVY(),
        Stroke::NONE,
    ));
    p.add(Shape::convex_polygon(
        vec![roof[0], roof[2], roof[4], roof[7]],
        theme::NAVY(),
        Stroke::NONE,
    ));
    p.add(Shape::convex_polygon(
        vec![roof[2], roof[3], roof[4]],
        theme::NAVY(),
        Stroke::NONE,
    ));
    p.rect_filled(
        Rect::from_min_max(roof[5], pos2(roof[6].x, t + 1.0)),
        CornerRadius::ZERO,
        theme::NAVY(),
    );
    p.rect_filled(body, CornerRadius::same((r * 0.1) as u8), theme::NAVY());
    let screen = Rect::from_min_size(body.min + vec2(w * 0.12, h * 0.22), vec2(w * 0.42, h * 0.5));
    p.rect_filled(
        screen,
        CornerRadius::same((r * 0.05) as u8),
        theme::SCREEN(),
    );
    p.circle_stroke(
        pos2(body.left() + w * 0.75, body.center().y),
        h * 0.18,
        Stroke::new(r * 0.07, theme::OK()),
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
