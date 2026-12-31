//! Prove del motore: ciò che vede il tecnico contro lo schermo vero.
#![allow(clippy::unwrap_used, clippy::panic)]

use crate::motore::{Copia, Quadro, Riquadro, Zona};
use crate::riquadri::comprimi;
use crate::*;

/// Schermata di lavoro: righe di testo diverse, barra a lato, un riquadro.
fn testo(w: u32, h: u32, salto: u32) -> Frame {
    let mut f = Frame::black(w, h);
    for y in 0..h {
        for x in 0..w {
            let v = if x < 120 {
                [40, 60, 90]
            } else {
                let (riga, dentro) = ((y + salto) / 18, (y + salto) % 18);
                let c = (x / 9 + riga * 4099).wrapping_mul(2_654_435_761);
                let g = (c.rotate_left(13).wrapping_add(x % 9 * 31 + dentro * 577))
                    .wrapping_mul(0x9E37_79B1)
                    >> 29;
                if dentro < 12 && x % 9 < 7 && g < 3 {
                    [20, 20, 30]
                } else {
                    [246, 246, 240]
                }
            };
            let i = ((y * w + x) * 4) as usize;
            f.rgba[i..i + 3].copy_from_slice(&v);
        }
    }
    f
}

/// Rumore a colori, come un filmato: non si comprime esatto.
fn rumore(f: &mut Frame, r: Rettangolo, t: u32) {
    for y in r.1..r.1 + r.3 {
        for x in r.0..r.0 + r.2 {
            let i = ((y * f.width + x) * 4) as usize;
            let n = (x * 7919 + y * 104_729 + t * 15_485_863).wrapping_mul(2_654_435_761) >> 24;
            f.rgba[i] = ((x + t * 5) % 256) as u8;
            f.rgba[i + 1] = ((y + t * 3) % 256) as u8;
            f.rgba[i + 2] = n as u8 / 2 + 60;
        }
    }
}

/// Manda un'immagine e restituisce i byte partiti.
fn giro(e: &mut Encoder, d: &mut Decoder, f: &Frame) -> usize {
    let m = e.encode(f.clone()).unwrap();
    m.iter()
        .map(|m| {
            d.apply(m).unwrap();
            m.len()
        })
        .sum()
}

fn sbagliati(a: &Frame, b: &Frame, r: Rettangolo) -> usize {
    a.tile_bytes(r.0, r.1, r.2, r.3)
        .chunks_exact(4)
        .zip(b.tile_bytes(r.0, r.1, r.2, r.3).chunks_exact(4))
        .filter(|(a, b)| a != b)
        .count()
}

/// Fa arrivare lo schermo esatto, da fermo.
fn nitido(e: &mut Encoder, d: &mut Decoder, f: &Frame) -> usize {
    for i in 0..200 {
        giro(e, d, f);
        if d.frame() == Some(f) {
            return i;
        }
    }
    panic!("mai nitido");
}

#[test]
fn muovere_il_mouse_non_sporca_lo_schermo() {
    let f = testo(1280, 720, 0);
    // Anche con la banda minima e lo spazio minimo.
    let mut e = Encoder::video(30, 100_000);
    e.set_spazio(0);
    let mut d = Decoder::new();
    nitido(&mut e, &mut d, &f);
    for i in 0..60u32 {
        let (x, y) = (200 + i * 15, 100 + i * 9);
        e.set_puntatore(Some((x, y)));
        let byte = giro(&mut e, &mut d, &f);
        assert!(byte > 0 && byte < 100, "{byte} byte per un movimento");
        let mut vero = f.clone();
        draw_pointer(&mut vero, x, y);
        assert_eq!(d.frame(), Some(&vero), "tutto esatto, freccia compresa");
        assert_eq!(d.puntatore(), Some((x, y)));
    }
    e.set_puntatore(None);
    giro(&mut e, &mut d, &f);
    assert_eq!(d.frame(), Some(&f), "la freccia non lascia tracce");
}

#[test]
fn un_filmato_non_sporca_il_resto() {
    let base = testo(1280, 720, 0);
    let film = (640, 192, 320, 192);
    let mut e = Encoder::video(30, 2_000_000);
    e.set_spazio(40_000);
    let mut d = Decoder::new();
    nitido(&mut e, &mut d, &base);
    let mut f = base;
    let mut massimo = 0;
    for t in 0..40 {
        rumore(&mut f, film, t);
        massimo = massimo.max(giro(&mut e, &mut d, &f));
        let visto = d.frame().unwrap();
        for r in [
            (0, 0, 1280, 192),
            (0, 192, 640, 192),
            (960, 192, 320, 192),
            (0, 384, 1280, 336),
        ] {
            assert_eq!(sbagliati(visto, &f, r), 0, "fuori dal filmato, t={t}");
        }
    }
    assert!(massimo < 90_000, "{massimo} byte in un'immagine");
    // Il filmato finisce: torna esatto da solo, mentre altrove si scrive.
    let mut giri = 0;
    while sbagliati(d.frame().unwrap(), &f, film) > 0 {
        giri += 1;
        assert!(giri < 60, "il filmato fermo non torna nitido");
        let i = ((600 * 1280 + 200 + giri) * 4) as usize;
        f.rgba[i] ^= 0x55;
        giro(&mut e, &mut d, &f);
    }
}

#[test]
fn su_linea_veloce_tutto_esatto_subito() {
    let mut e = Encoder::video(30, 20_000_000);
    e.set_spazio(1 << 20);
    let mut d = Decoder::new();
    for salto in [0, 500, 1300, 77] {
        let f = testo(1920, 1080, salto);
        giro(&mut e, &mut d, &f);
        assert_eq!(d.frame(), Some(&f), "esatto alla prima immagine");
    }
}

#[test]
fn scorrere_un_testo_costa_poco_ed_e_esatto() {
    let mut e = Encoder::video(30, 1_000_000);
    e.set_spazio(1 << 20);
    let mut d = Decoder::new();
    let intero = giro(&mut e, &mut d, &testo(1280, 720, 1000));
    for salto in [1054, 1108, 1018, 982] {
        let f = testo(1280, 720, salto);
        let byte = giro(&mut e, &mut d, &f);
        assert_eq!(d.frame(), Some(&f), "salto {salto}");
        assert!(
            byte * 4 < intero,
            "salto {salto}: {byte} byte contro {intero}"
        );
    }
}

#[test]
fn linea_lenta_resta_nei_limiti_e_finisce_nitida() {
    let mut e = Encoder::video(30, 300_000);
    e.set_spazio(16_000);
    let mut d = Decoder::new();
    let mut f = testo(1280, 720, 0);
    rumore(&mut f, (200, 100, 500, 400), 1);
    for t in 0..10 {
        let mut g = testo(1280, 720, t * 211);
        rumore(&mut g, (200, 100, 500, 400), t);
        let byte = giro(&mut e, &mut d, &g);
        // La prima chiave del video può pesare di più.
        assert!(t < 2 || byte < 48_000, "{byte} byte, t={t}");
    }
    nitido(&mut e, &mut d, &f);
    giro(&mut e, &mut d, &f);
    assert!(!e.da_rifinire());
}

#[test]
fn esatto_senza_limiti_diviso_in_messaggi() {
    let (w, h) = (2560, 1440);
    let mut f = Frame::black(w, h);
    let mut s = 1u32;
    for p in f.rgba.chunks_exact_mut(4) {
        s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        p[..3].copy_from_slice(&s.to_be_bytes()[..3]);
    }
    let msgs = Encoder::new().encode(f.clone()).unwrap();
    assert!(msgs.len() > 1);
    assert!(msgs.iter().all(|m| m.len() < 2 * MAX_MESSAGE));
    let mut d = Decoder::new();
    for m in &msgs {
        d.apply(m).unwrap();
    }
    assert_eq!(d.frame(), Some(&f));
}

#[test]
fn cambio_di_misura_reset_e_trasparenza() {
    let mut e = Encoder::video(30, 1_000_000);
    e.set_spazio(1 << 20);
    let mut d = Decoder::new();
    for (w, h) in [(640, 480), (801, 601), (64, 64), (1, 1), (320, 200)] {
        let mut f = testo(w, h, 3);
        giro(&mut e, &mut d, &f);
        assert_eq!(d.frame(), Some(&f));
        // Trasparenza a caso dalla cattura: non è un cambiamento.
        let vero = f.clone();
        f.rgba.iter_mut().skip(3).step_by(4).for_each(|a| *a = 0);
        assert_eq!(giro(&mut e, &mut d, &f), 0);
        assert_eq!(d.frame(), Some(&vero));
    }
    let f = testo(320, 200, 3);
    e.reset();
    d.reset();
    giro(&mut e, &mut d, &f);
    assert_eq!(d.frame(), Some(&f));
    assert!(
        e.encode(Frame {
            width: 4,
            height: 4,
            rgba: vec![0; 3]
        })
        .is_err()
    );
}

#[test]
fn solo_la_parte_sporca_si_ridisegna() {
    let mut e = Encoder::new();
    let mut d = Decoder::new();
    let mut f = testo(640, 480, 0);
    giro(&mut e, &mut d, &f);
    assert_eq!(d.prendi_sporco(), Some((0, 0, 640, 480)));
    assert_eq!(d.prendi_sporco(), None);
    f.rgba[((200 * 640 + 300) * 4) as usize] ^= 0xFF;
    giro(&mut e, &mut d, &f);
    assert_eq!(d.prendi_sporco(), Some((300, 200, 1, 1)));
}

fn cbor(q: &Quadro) -> Vec<u8> {
    let mut v = Vec::new();
    ciborium::into_writer(q, &mut v).unwrap();
    v
}

fn vuoto(w: u32, h: u32) -> Quadro {
    Quadro {
        width: w,
        height: h,
        copie: vec![],
        video: None,
        riquadri: vec![],
        puntatore: None,
    }
}

#[test]
fn messaggi_malformati_rifiutati_senza_toccare_l_immagine() {
    let mut d = Decoder::new();
    let f = testo(128, 128, 0);
    giro(&mut Encoder::new(), &mut d, &f);
    let (tipo, dati) = comprimi(&[9; 64 * 64 * 4], 64);
    let r = |x, y, w, h| Riquadro {
        x,
        y,
        w,
        h,
        tipo,
        dati: dati.clone(),
    };
    let zona = |x, w, n: usize| Zona {
        x,
        y: 0,
        w,
        h: 64,
        mappa: vec![255; n],
        dati: vec![0; 9],
    };
    let mut casi = Vec::new();
    for t in [
        r(65, 0, 64, 64),
        r(u32::MAX, 0, 64, 64),
        r(0, 0, 65, 64),
        r(0, 0, 0, 64),
    ] {
        let mut q = vuoto(128, 128);
        q.riquadri = vec![r(0, 0, 64, 64), t];
        casi.push(q);
    }
    let mut q = vuoto(128, 128);
    q.riquadri = vec![r(0, 0, 64, 64); 5];
    casi.push(q);
    for c in [
        (0, 100, 64, 29, 0),
        (0, 0, 64, 64, -1),
        (0, 0, 64, 64, 65),
        (100, 0, 64, 1, 1),
    ] {
        let mut q = vuoto(128, 128);
        q.copie = vec![Copia {
            x: c.0,
            y: c.1,
            w: c.2,
            h: c.3,
            dy: c.4,
        }];
        casi.push(q);
    }
    for z in [zona(65, 64, 1), zona(0, 64, 0), zona(0, 64, 2)] {
        let mut q = vuoto(128, 128);
        q.video = Some(z);
        casi.push(q);
    }
    let mut q = vuoto(128, 128);
    q.puntatore = Some(vec![1]);
    casi.push(q);
    casi.push(vuoto(100_000, 10));
    casi.push(vuoto(0, 10));
    for q in casi {
        assert!(d.apply(&cbor(&q)).is_err(), "{q:?}");
        assert_eq!(d.frame(), Some(&f));
    }
    assert!(d.apply(&[0xff, 0x00, 0x13]).is_err());
    assert!(d.apply(&vec![0; 4 * MAX_MESSAGE + 1]).is_err());
    // Un video rotto si segnala, e il tecnico chiede un'immagine intera.
    let mut q = vuoto(128, 128);
    q.video = Some(Zona {
        dati: vec![0x10, 0, 0, 0x9d, 0x01, 0x2a, 1, 2, 3, 4],
        ..zona(0, 64, 1)
    });
    assert!(d.apply(&cbor(&q)).is_err());
}

#[test]
fn messaggi_alterati_non_bloccano_il_tecnico() {
    let mut e = Encoder::video(30, 800_000);
    e.set_spazio(20_000);
    let mut validi = Vec::new();
    for t in 0..8 {
        let mut f = testo(320, 256, t * 40);
        rumore(&mut f, (64, 64, 192, 128), t);
        e.set_puntatore(Some((t * 9, t * 5)));
        validi.extend(e.encode(f).unwrap());
    }
    let mut s = 7u32;
    let mut caso = || {
        s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        s >> 8
    };
    for _ in 0..400 {
        let mut d = Decoder::new();
        for m in &validi {
            let mut m = m.clone();
            if caso() % 3 == 0 {
                let i = caso() as usize % m.len();
                m[i] = caso() as u8;
            }
            let _ = d.apply(&m);
        }
    }
}
