//! Puntatore disegnato sullo schermo inviato: la cattura Windows non include
//! il cursore, quindi lo si sovrappone prima della codifica.

use crate::Frame;

/// Disegna una freccia sul fotogramma, se il punto è dentro lo schermo.
pub fn draw_pointer(frame: &mut Frame, x: u32, y: u32) {
    const ARROW: &[(i32, i32)] = &[
        (0, 0),
        (0, 1),
        (0, 2),
        (0, 3),
        (0, 4),
        (0, 5),
        (0, 6),
        (0, 7),
        (0, 8),
        (0, 9),
        (0, 10),
        (0, 11),
        (0, 12),
        (1, 1),
        (1, 2),
        (1, 3),
        (1, 4),
        (1, 5),
        (1, 6),
        (1, 7),
        (1, 8),
        (1, 9),
        (1, 10),
        (2, 2),
        (2, 3),
        (2, 4),
        (2, 5),
        (2, 6),
        (2, 7),
        (2, 8),
        (2, 9),
        (3, 3),
        (3, 4),
        (3, 5),
        (3, 6),
        (3, 7),
        (3, 8),
        (4, 4),
        (4, 5),
        (4, 6),
        (4, 7),
        (5, 5),
        (5, 6),
        (5, 7),
        (6, 6),
        (6, 7),
        (7, 7),
        (7, 8),
        (8, 8),
        (8, 9),
        (4, 8),
        (4, 9),
        (4, 10),
        (5, 9),
        (5, 10),
        (5, 11),
        (6, 10),
        (6, 11),
        (6, 12),
    ];
    for &(dx, dy) in ARROW {
        let px = x as i32 + dx;
        let py = y as i32 + dy;
        if px < 0 || py < 0 {
            continue;
        }
        let (px, py) = (px as u32, py as u32);
        if px >= frame.width || py >= frame.height {
            continue;
        }
        let i = ((py * frame.width + px) * 4) as usize;
        if i + 3 >= frame.rgba.len() {
            continue;
        }
        // Bordo scuro e interno chiaro, visibile su sfondi chiari e scuri.
        let edge = dx == 0 || dy == dx || dy == 12;
        let c = if edge { 20 } else { 250 };
        frame.rgba[i] = c;
        frame.rgba[i + 1] = c;
        frame.rgba[i + 2] = c;
        frame.rgba[i + 3] = 255;
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn freccia_cambia_i_pixel() {
        let mut f = Frame::black(32, 32);
        draw_pointer(&mut f, 2, 2);
        assert_ne!(f.rgba[(2 * 32 + 2) * 4], 0);
    }
}
