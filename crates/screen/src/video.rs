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
/// Un'immagine chiave ogni tante immagini (ripresa dopo un errore).
pub const KEYFRAME_EVERY: u32 = 300;
/// Pixel massimi in video (oltre: solo riquadri senza perdita).
pub const MAX_VIDEO_PIXELS: u64 = vp8_decoder::DEFAULT_MAX_PIXELS;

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
pub(crate) fn picture_to_rgba(p: &Picture<'_>, out: &mut Frame) {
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
pub(crate) struct VideoState {
    pub enc: vp8_encoder::Encoder,
    /// Decodificatore identico a quello del tecnico: sa cosa il tecnico vede.
    pub mirror: vp8_decoder::Decoder,
    /// Ciò che il tecnico vede adesso.
    pub seen: Frame,
    pub width: u32,
    pub height: u32,
}

impl VideoState {
    pub fn new(width: u32, height: u32, fps: u32, bitrate: u32) -> Result<Self, ScreenError> {
        let cfg = vp8_encoder::EncoderConfig::new(width, height, fps, bitrate)
            .with_keyframe_interval(Some(KEYFRAME_EVERY));
        let enc = vp8_encoder::Encoder::new(cfg).map_err(|_| ScreenError::Invalid("video"))?;
        Ok(VideoState {
            enc,
            mirror: vp8_decoder::Decoder::new(),
            seen: Frame::black(width, height),
            width,
            height,
        })
    }

    /// Codifica un'immagine. `None` se il controllo della banda la salta.
    pub fn encode(&mut self, f: &Frame) -> Result<Option<Vec<u8>>, ScreenError> {
        let i420 = rgba_to_i420(f);
        let pic =
            Picture::from_i420(&i420, f.width, f.height).ok_or(ScreenError::Invalid("immagine"))?;
        let Some(out) = self
            .enc
            .encode(&pic, false)
            .map_err(|_| ScreenError::Invalid("codifica video"))?
        else {
            return Ok(None);
        };
        match self.mirror.decode(&out.data) {
            Ok(Some(p)) => picture_to_rgba(&p, &mut self.seen),
            Ok(None) => {}
            Err(_) => return Err(ScreenError::Invalid("video non decodificabile")),
        }
        Ok(Some(out.data))
    }
}

/// Stato video del tecnico.
#[derive(Default)]
pub(crate) struct VideoDecoder {
    dec: Option<vp8_decoder::Decoder>,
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
            return Err(ScreenError::Invalid("video troppo grande"));
        }
        let info = vp8_decoder::frame_info(data).map_err(|_| ScreenError::Invalid("video"))?;
        if info.keyframe {
            // Ogni immagine chiave deve dichiarare le dimensioni annunciate.
            let fresh = vp8_decoder::Decoder::new();
            self.dec.get_or_insert(fresh);
        }
        let dec = self
            .dec
            .as_mut()
            .ok_or(ScreenError::Invalid("video senza immagine chiave"))?;
        match dec.decode(data) {
            Ok(Some(p)) => {
                if p.width != width || p.height != height {
                    self.dec = None;
                    return Err(ScreenError::Invalid("dimensioni del video"));
                }
                let f = frame.get_or_insert_with(|| Frame::black(width, height));
                picture_to_rgba(&p, f);
                Ok(true)
            }
            Ok(None) => Ok(false),
            Err(_) => {
                self.dec = None;
                Err(ScreenError::Invalid("video corrotto"))
            }
        }
    }
}
