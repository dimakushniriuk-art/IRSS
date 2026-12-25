//! Video VP8 per lo schermo, con ritocco senza perdita quando lo schermo è fermo.
//!
//! Durante il movimento si invia VP8 (poca banda, immagine un po' morbida).
//! Appena lo schermo resta fermo, la macchina confronta ciò che il tecnico
//! vede (decodifica la propria uscita, in modo identico) con lo schermo vero e
//! invia i riquadri diversi senza perdita: testi e numeri tornano nitidi.

use crate::{Frame, ScreenError};
use vp8_decoder::Picture;

/// Banda di partenza del video (bit al secondo).
pub const DEFAULT_BITRATE: u32 = 2_000_000;
/// Immagini ferme prima del ritocco senza perdita.
pub const REFINE_AFTER: u32 = 2;
/// Byte compressi massimi di ogni messaggio di ritocco: il ritocco procede a
/// passi e un nuovo movimento lo interrompe subito, anche su rete lenta.
pub const REFINE_BUDGET: usize = 48 * 1024;
/// Pixel massimi in video (oltre: solo riquadri senza perdita).
pub const MAX_VIDEO_PIXELS: u64 = vp8_decoder::DEFAULT_MAX_PIXELS;

/// Riduzione massima della risoluzione su rete lenta (per lato).
pub const MAX_SCALE: u32 = 4;
/// Bit al secondo per pixel codificato sotto cui si riduce la risoluzione.
const BITS_PER_PIXEL: f64 = 0.6;

/// Riduzione consigliata per questa banda e queste dimensioni.
pub fn scale_for(bitrate: u32, width: u32, height: u32) -> u32 {
    let px = width as f64 * height as f64;
    (1..MAX_SCALE)
        .find(|s| bitrate as f64 >= px / (s * s) as f64 * BITS_PER_PIXEL)
        .unwrap_or(MAX_SCALE)
}

/// Riduce l'immagine di `s` per lato (media dei pixel).
pub(crate) fn downscale(f: &Frame, s: u32) -> Frame {
    if s <= 1 {
        return f.clone();
    }
    let (w, h) = (f.width.div_ceil(s), f.height.div_ceil(s));
    let mut out = Frame::black(w, h);
    for y in 0..h {
        for x in 0..w {
            let (mut acc, mut n) = ([0u32; 3], 0u32);
            for sy in y * s..((y + 1) * s).min(f.height) {
                for sx in x * s..((x + 1) * s).min(f.width) {
                    let i = ((sy * f.width + sx) * 4) as usize;
                    for (a, v) in acc.iter_mut().zip(&f.rgba[i..i + 3]) {
                        *a += *v as u32;
                    }
                    n += 1;
                }
            }
            let o = ((y * w + x) * 4) as usize;
            for (d, a) in out.rgba[o..o + 3].iter_mut().zip(acc) {
                *d = (a / n.max(1)) as u8;
            }
        }
    }
    out
}

/// Ingrandisce `small` alle dimensioni di `out` (bilineare, solo interi:
/// identico sulla macchina e sul PC del tecnico).
pub(crate) fn upscale(small: &Frame, out: &mut Frame) {
    let (sw, sh) = (small.width as i64, small.height as i64);
    let (w, h) = (out.width as i64, out.height as i64);
    for y in 0..h {
        // Coordinate sorgente in 1/256 di pixel, centrate.
        let fy = (((2 * y + 1) * sh * 256) / (2 * h) - 128).clamp(0, (sh - 1) * 256);
        let (y0, wy) = (fy >> 8, fy & 255);
        let y1 = (y0 + 1).min(sh - 1);
        for x in 0..w {
            let fx = (((2 * x + 1) * sw * 256) / (2 * w) - 128).clamp(0, (sw - 1) * 256);
            let (x0, wx) = (fx >> 8, fx & 255);
            let x1 = (x0 + 1).min(sw - 1);
            let p =
                |xx: i64, yy: i64, c: usize| small.rgba[((yy * sw + xx) * 4) as usize + c] as i64;
            let o = ((y * w + x) * 4) as usize;
            for c in 0..3 {
                let top = p(x0, y0, c) * (256 - wx) + p(x1, y0, c) * wx;
                let bot = p(x0, y1, c) * (256 - wx) + p(x1, y1, c) * wx;
                out.rgba[o + c] = ((top * (256 - wy) + bot * wy + (1 << 15)) >> 16) as u8;
            }
            out.rgba[o + 3] = 255;
        }
    }
}

/// RGBA → I420 (BT.601, gamma limitata), media 2×2 per il colore.
pub(crate) fn rgba_to_i420(f: &Frame) -> Vec<u8> {
    let (w, h) = (f.width as usize, f.height as usize);
    let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
    let mut out = vec![0u8; w * h + 2 * cw * ch];
    let (y_plane, uv) = out.split_at_mut(w * h);
    let (u_plane, v_plane) = uv.split_at_mut(cw * ch);
    for (row, ys) in y_plane.chunks_exact_mut(w).enumerate() {
        let src = &f.rgba[row * w * 4..(row + 1) * w * 4];
        for (y, px) in ys.iter_mut().zip(src.chunks_exact(4)) {
            let (r, g, b) = (px[0] as i32, px[1] as i32, px[2] as i32);
            *y = (((66 * r + 129 * g + 25 * b + 128) >> 8) + 16) as u8;
        }
    }
    for cy in 0..ch {
        for cx in 0..cw {
            let (mut r, mut g, mut b, mut n) = (0i32, 0i32, 0i32, 0i32);
            for dy in 0..2 {
                for dx in 0..2 {
                    let (x, y) = (cx * 2 + dx, cy * 2 + dy);
                    if x < w && y < h {
                        let i = (y * w + x) * 4;
                        r += f.rgba[i] as i32;
                        g += f.rgba[i + 1] as i32;
                        b += f.rgba[i + 2] as i32;
                        n += 1;
                    }
                }
            }
            let (r, g, b) = (r / n, g / n, b / n);
            u_plane[cy * cw + cx] = (((-38 * r - 74 * g + 112 * b + 128) >> 8) + 128) as u8;
            v_plane[cy * cw + cx] = (((112 * r - 94 * g - 18 * b + 128) >> 8) + 128) as u8;
        }
    }
    out
}

/// I420 decodificato → RGBA.
pub fn picture_to_rgba(p: &Picture<'_>, out: &mut Frame) {
    let (w, h) = (p.width as usize, p.height as usize);
    if out.width != p.width || out.height != p.height {
        *out = Frame::black(p.width, p.height);
    }
    for row in 0..h {
        let yr = &p.y[row * p.y_stride..row * p.y_stride + w];
        let ur = &p.u[(row / 2) * p.uv_stride..];
        let vr = &p.v[(row / 2) * p.uv_stride..];
        let dst = &mut out.rgba[row * w * 4..(row + 1) * w * 4];
        for (x, px) in dst.chunks_exact_mut(4).enumerate() {
            let c = 298 * (yr[x] as i32 - 16);
            let d = ur[x / 2] as i32 - 128;
            let e = vr[x / 2] as i32 - 128;
            px[0] = ((c + 409 * e + 128) >> 8).clamp(0, 255) as u8;
            px[1] = ((c - 100 * d - 208 * e + 128) >> 8).clamp(0, 255) as u8;
            px[2] = ((c + 516 * d + 128) >> 8).clamp(0, 255) as u8;
            px[3] = 255;
        }
    }
}

/// Stato video della macchina.
pub struct VideoState {
    /// Codificatore VP8.
    pub enc: vp8_encoder::Encoder,
    /// Dimensioni dello schermo.
    pub width: u32,
    /// Altezza dello schermo.
    pub height: u32,
    /// Riduzione per lato (1 = piena risoluzione).
    pub scale: u32,
    /// Immagini al secondo.
    pub fps: u32,
    /// Banda obiettivo in bit/s.
    pub bitrate: u32,
}

impl VideoState {
    /// Nuovo codificatore per uno schermo di queste misure.
    pub fn new(
        width: u32,
        height: u32,
        scale: u32,
        fps: u32,
        bitrate: u32,
    ) -> Result<Self, ScreenError> {
        // Nessuna immagine chiave periodica: il canale è affidabile e una
        // chiave grande su rete lenta bloccherebbe tutto per secondi.
        let cfg = vp8_encoder::EncoderConfig::new(
            width.div_ceil(scale),
            height.div_ceil(scale),
            fps,
            bitrate,
        )
        .with_keyframe_interval(None);
        let enc = vp8_encoder::Encoder::new(cfg).map_err(|_| ScreenError::Invalid("video"))?;
        Ok(VideoState {
            enc,
            width,
            height,
            scale,
            fps,
            bitrate,
        })
    }

    /// Cambia la banda (solo se la differenza è sensibile).
    pub fn set_bitrate(&mut self, bitrate: u32) {
        let diff = bitrate.abs_diff(self.bitrate);
        if diff > self.bitrate / 10 {
            self.bitrate = bitrate;
            self.enc.set_rates(bitrate, self.fps);
        }
    }

    /// Codifica un'immagine. `None` se il controllo della banda la salta.
    pub fn encode(&mut self, f: &Frame) -> Result<Option<Vec<u8>>, ScreenError> {
        let small;
        let f = if self.scale > 1 {
            small = downscale(f, self.scale);
            &small
        } else {
            f
        };
        let i420 = rgba_to_i420(f);
        let pic =
            Picture::from_i420(&i420, f.width, f.height).ok_or(ScreenError::Invalid("immagine"))?;
        let out = self
            .enc
            .encode(&pic, false)
            .map_err(|_| ScreenError::Invalid("codifica video"))?;
        Ok(out.map(|o| o.data))
    }

    /// Codifica per la registrazione locale: non salta immagini e può
    /// forzare un fotogramma chiave (inizio file, cambio misura, ogni 2 s).
    pub fn encode_record(&mut self, f: &Frame, key: bool) -> Result<Vec<u8>, ScreenError> {
        let small;
        let f = if self.scale > 1 {
            small = downscale(f, self.scale);
            &small
        } else {
            f
        };
        let i420 = rgba_to_i420(f);
        let pic =
            Picture::from_i420(&i420, f.width, f.height).ok_or(ScreenError::Invalid("immagine"))?;
        let mut out = self
            .enc
            .encode(&pic, key)
            .map_err(|_| ScreenError::Invalid("codifica video"))?;
        if out.is_none() {
            out = self
                .enc
                .encode(&pic, true)
                .map_err(|_| ScreenError::Invalid("codifica video"))?;
        }
        out.map(|o| o.data)
            .ok_or(ScreenError::Invalid("codifica video"))
    }
}

/// Stato video del tecnico.
#[derive(Default)]
pub(crate) struct VideoDecoder {
    dec: Option<vp8_decoder::Decoder>,
    /// Dimensioni dell'ultima immagine accettata.
    pic: Option<(u32, u32)>,
}

impl std::fmt::Debug for VideoDecoder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("VideoDecoder")
    }
}

impl VideoDecoder {
    /// Decodifica in `frame`. Restituisce `true` se l'immagine è cambiata.
    pub fn apply(
        &mut self,
        width: u32,
        height: u32,
        data: &[u8],
        frame: &mut Option<Frame>,
    ) -> Result<bool, ScreenError> {
        if width as u64 * height as u64 > MAX_VIDEO_PIXELS {
            return Err(ScreenError::Invalid("video too large"));
        }
        let info = vp8_decoder::frame_info(data).map_err(|_| ScreenError::Invalid("video"))?;
        if info.keyframe {
            // Ogni immagine chiave apre un flusso nuovo: cambio di scala,
            // pezzo perso o ripartenza. Lo stato del flusso precedente non vale.
            self.dec = Some(vp8_decoder::Decoder::new());
            self.pic = None;
        }
        // Un delta senza immagine chiave: il decoder è già in attesa
        // (reset o pezzo perso). Ignorarlo evita di chiedere un fotogramma
        // intero a ogni delta, che sulla rete scarsa riempirebbe il canale.
        let Some(dec) = self.dec.as_mut() else {
            return Ok(false);
        };
        match dec.decode(data) {
            Ok(Some(p)) => {
                // Un delta del flusso precedente, arrivato in ritardo, ha
                // un'altra dimensione: si scarta e si aspetta una chiave nuova.
                if !info.keyframe && self.pic.is_some_and(|sz| sz != (p.width, p.height)) {
                    self.dec = None;
                    self.pic = None;
                    return Err(ScreenError::Invalid("video size"));
                }
                // Video ridotto ammesso solo con una delle riduzioni previste.
                let Some(s) = (1..=MAX_SCALE)
                    .find(|s| p.width == width.div_ceil(*s) && p.height == height.div_ceil(*s))
                else {
                    self.dec = None;
                    self.pic = None;
                    return Err(ScreenError::Invalid("video size"));
                };
                let f = frame.get_or_insert_with(|| Frame::black(width, height));
                if f.width != width || f.height != height {
                    *f = Frame::black(width, height);
                }
                if s == 1 {
                    picture_to_rgba(&p, f);
                } else {
                    let mut small = Frame::black(p.width, p.height);
                    picture_to_rgba(&p, &mut small);
                    upscale(&small, f);
                }
                self.pic = Some((p.width, p.height));
                Ok(true)
            }
            Ok(None) => Ok(false),
            Err(_) => {
                self.dec = None;
                self.pic = None;
                Err(ScreenError::Invalid("video corrotto"))
            }
        }
    }
}
