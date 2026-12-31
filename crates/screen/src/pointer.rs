//! Puntatore del cliente, disegnato sul PC del tecnico: sul canale viaggia solo
//! la posizione, così muovere il mouse non tocca l'immagine.

use crate::Frame;

/// Freccia: `#` bordo scuro, `.` interno chiaro. Si legge su ogni sfondo.
const FRECCIA: [&[u8]; 19] = [
    b"#           ",
    b"##          ",
    b"#.#         ",
    b"#..#        ",
    b"#...#       ",
    b"#....#      ",
    b"#.....#     ",
    b"#......#    ",
    b"#.......#   ",
    b"#........#  ",
    b"#.........# ",
    b"#..........#",
    b"#......#####",
    b"#...#..#    ",
    b"#..# #..#   ",
    b"#.#  #..#   ",
    b"##    #..#  ",
    b"#     #..#  ",
    b"       ##   ",
];

/// Larghezza e altezza della freccia.
pub(crate) const MISURA: (u32, u32) = (12, 19);

/// Disegna la freccia con la punta in `x`,`y`. Fuori dallo schermo si taglia.
pub fn draw_pointer(frame: &mut Frame, x: u32, y: u32) {
    for (dy, riga) in FRECCIA.iter().enumerate() {
        for (dx, c) in riga.iter().enumerate() {
            let v = match c {
                b'#' => 20,
                b'.' => 250,
                _ => continue,
            };
            let (px, py) = (x.saturating_add(dx as u32), y.saturating_add(dy as u32));
            if px < frame.width && py < frame.height {
                let i = (py as usize * frame.width as usize + px as usize) * 4;
                frame.rgba[i..i + 4].copy_from_slice(&[v, v, v, 255]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn freccia_disegnata_e_tagliata_al_bordo() {
        assert_eq!(
            (FRECCIA[0].len() as u32, FRECCIA.len() as u32),
            MISURA,
            "la misura serve a rimettere i pixel coperti"
        );
        let mut f = Frame::black(32, 32);
        draw_pointer(&mut f, 2, 2);
        assert_eq!(f.rgba[(4 * 32 + 3) * 4], 250);
        draw_pointer(&mut f, 31, 31);
        draw_pointer(&mut f, u32::MAX, u32::MAX);
        assert_eq!(f.rgba.len(), 32 * 32 * 4);
    }
}
