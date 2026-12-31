//! Misura banda e tempi dei due modi dello schermo su contenuti di prova.
//!
//! `cargo run --release -p ters-industry-screen --example misura-schermo [larghezza altezza]`
#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used, missing_docs)]

use std::time::Instant;
use ters_industry_screen::{Decoder, Encoder, Frame};

/// Finestra con righe di testo e una finestra trascinata sopra uno sfondo.
fn scena(w: u32, h: u32, t: u32, moving: bool) -> Frame {
    let mut f = Frame::black(w, h);
    let off = if moving { t * 12 } else { 0 };
    for y in 0..h {
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            let mut c = [40u8, 60, 90];
            if y % 18 < 12 && (x * 7 + y * 3) % 11 < 6 && x % 300 < 260 {
                c = [235, 235, 235];
            }
            let (bx, by) = ((200 + off) % w, h / 4);
            if x >= bx && x < bx + w / 3 && y >= by && y < by + h / 3 {
                c = if (y - by) % 20 < 14 && (x + y) % 9 < 5 {
                    [20, 20, 20]
                } else {
                    [245, 245, 240]
                };
            }
            f.rgba[i..i + 3].copy_from_slice(&c);
        }
    }
    f
}

fn prova(nome: &str, mut enc: Encoder, frames: &[Frame]) {
    let mut dec = Decoder::new();
    let (mut bytes, mut te, mut td) = (0usize, 0f64, 0f64);
    for f in frames {
        let t = Instant::now();
        let msgs = enc.encode(f.clone()).unwrap();
        te += t.elapsed().as_secs_f64();
        let t = Instant::now();
        for m in &msgs {
            bytes += m.len();
            dec.apply(m).unwrap();
        }
        td += t.elapsed().as_secs_f64();
    }
    let n = frames.len() as f64;
    println!(
        "{nome:<14} {:>8.1} kB/immagine  {:>6.1} Mbit/s a 10 img/s  codifica {:>6.1} ms  decodifica {:>5.1} ms",
        bytes as f64 / n / 1000.0,
        bytes as f64 / n * 8.0 * 10.0 / 1e6,
        te / n * 1000.0,
        td / n * 1000.0
    );
}

fn main() {
    let a: Vec<u32> = std::env::args()
        .skip(1)
        .filter_map(|s| s.parse().ok())
        .collect();
    let (w, h) = (*a.first().unwrap_or(&1920), *a.get(1).unwrap_or(&1080));
    println!("Schermo {w}x{h}, 30 immagini con una finestra trascinata:");
    let frames: Vec<Frame> = (0..30).map(|t| scena(w, h, t, true)).collect();
    prova("linea senza limiti", Encoder::new(), &frames);
    prova("linea da 2 Mbit/s", Encoder::video(10, 2_000_000), &frames);
}
