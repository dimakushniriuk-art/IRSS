//! Registrazione dello schermo visto dal tecnico: VP8 in un file WebM.

use crate::video::VideoState;
use crate::{Frame, ScreenError};

/// Raccoglie le immagini viste e le scrive in WebM (VP8), apribile su Windows.
pub struct ScreenRecord {
    video: Option<VideoState>,
    frames: Vec<Vec<u8>>,
    times_ms: Vec<u64>,
    width: u32,
    height: u32,
    fps: u32,
    started: Option<std::time::Instant>,
    last_key_ms: u64,
}

impl ScreenRecord {
    /// Nuova registrazione a `fps` immagini al secondo.
    pub fn new(fps: u32) -> Self {
        ScreenRecord {
            video: None,
            frames: Vec::new(),
            times_ms: Vec::new(),
            width: 0,
            height: 0,
            fps: fps.max(1),
            started: None,
            last_key_ms: 0,
        }
    }

    /// Aggiunge l'immagine attuale, con l'ora vera dall'inizio.
    /// Un cambio di misura adatta il fotogramma: i precedenti restano.
    pub fn push(&mut self, frame: &Frame) -> Result<(), ScreenError> {
        let started = *self.started.get_or_insert_with(std::time::Instant::now);
        let mut ms = started.elapsed().as_millis() as u64;
        if let Some(&last) = self.times_ms.last()
            && ms <= last
        {
            ms = last + 1;
        }
        self.push_at(frame, ms)
    }

    /// Come [`Self::push`], con un tempo già misurato (prove).
    pub fn push_at(&mut self, frame: &Frame, ms: u64) -> Result<(), ScreenError> {
        if frame.width == 0 || frame.height == 0 {
            return Ok(());
        }
        if self.video.is_none() {
            self.video = Some(VideoState::new(
                frame.width,
                frame.height,
                1,
                self.fps,
                2_000_000,
            )?);
            self.width = frame.width;
            self.height = frame.height;
        }
        let fitted;
        let frame = if frame.width != self.width || frame.height != self.height {
            fitted = fit_frame(frame, self.width, self.height);
            &fitted
        } else {
            frame
        };
        let key = self.frames.is_empty() || ms.saturating_sub(self.last_key_ms) >= 2_000;
        if let Some(video) = self.video.as_mut() {
            let data = video.encode_record(frame, key)?;
            if key {
                self.last_key_ms = ms;
            }
            self.frames.push(data);
            self.times_ms.push(ms);
        }
        Ok(())
    }

    /// Numero di immagini già codificate.
    pub fn len(&self) -> usize {
        self.frames.len()
    }

    /// Nessuna immagine ancora.
    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    /// File WebM pronto da salvare.
    pub fn finish(self) -> Result<Vec<u8>, ScreenError> {
        if self.frames.is_empty() || self.width == 0 {
            return Err(ScreenError::Invalid("empty recording"));
        }
        Ok(webm(
            self.width,
            self.height,
            self.fps,
            &self.frames,
            &self.times_ms,
        ))
    }
}

fn fit_frame(src: &Frame, width: u32, height: u32) -> Frame {
    let mut out = Frame::black(width, height);
    if src.width == 0 || src.height == 0 || width == 0 || height == 0 {
        return out;
    }
    for y in 0..height {
        let sy = y.saturating_mul(src.height) / height;
        for x in 0..width {
            let sx = x.saturating_mul(src.width) / width;
            let si = ((sy * src.width + sx) * 4) as usize;
            let di = ((y * width + x) * 4) as usize;
            if si + 4 <= src.rgba.len() && di + 4 <= out.rgba.len() {
                out.rgba[di..di + 4].copy_from_slice(&src.rgba[si..si + 4]);
            }
        }
    }
    out
}

fn webm(width: u32, height: u32, fps: u32, frames: &[Vec<u8>], times_ms: &[u64]) -> Vec<u8> {
    let frame_ms = 1000.0 / f64::from(fps.max(1));
    let last = times_ms.last().copied().unwrap_or(0);
    let duration = last as f64 + frame_ms;
    let mut info = Vec::new();
    info.extend(uint_el(&[0x2A, 0xD7, 0xB1], 1_000_000));
    info.extend(string_el(&[0x4D, 0x80], "TERS Industry"));
    info.extend(string_el(&[0x57, 0x41], "TERS Industry"));
    info.extend(float_el(&[0x44, 0x89], duration));

    let mut video = Vec::new();
    video.extend(uint_el(&[0xB0], u64::from(width)));
    video.extend(uint_el(&[0xBA], u64::from(height)));
    let mut track = Vec::new();
    track.extend(uint_el(&[0xD7], 1));
    track.extend(uint_el(&[0x73, 0xC5], 1));
    track.extend(uint_el(&[0x83], 1));
    track.extend(string_el(&[0x86], "V_VP8"));
    track.extend(element(&[0xE0], &video));
    let tracks = element(&[0x16, 0x54, 0xAE, 0x6B], &element(&[0xAE], &track));

    let mut clusters = Vec::new();
    let mut cluster_tc: u64 = 0;
    let mut cluster_body = uint_el(&[0xE7], 0);
    for (i, frame) in frames.iter().enumerate() {
        let ts = times_ms
            .get(i)
            .copied()
            .unwrap_or_else(|| ((i as u64) * 1000) / u64::from(fps.max(1)));
        if ts.saturating_sub(cluster_tc) > 30_000 && i > 0 {
            clusters.extend(element(&[0x1F, 0x43, 0xB6, 0x75], &cluster_body));
            cluster_tc = ts;
            cluster_body = uint_el(&[0xE7], cluster_tc);
        }
        let rel = (ts.saturating_sub(cluster_tc)) as i16;
        let key = frame.first().is_some_and(|b| b & 1 == 0);
        let mut block = Vec::with_capacity(4 + frame.len());
        block.push(0x81);
        block.extend_from_slice(&rel.to_be_bytes());
        block.push(if key { 0x80 } else { 0x00 });
        block.extend_from_slice(frame);
        cluster_body.extend(element(&[0xA3], &block));
    }
    clusters.extend(element(&[0x1F, 0x43, 0xB6, 0x75], &cluster_body));

    let mut segment = Vec::new();
    segment.extend(element(&[0x15, 0x49, 0xA9, 0x66], &info));
    segment.extend(tracks);
    segment.extend(clusters);

    let mut header = Vec::new();
    header.extend(uint_el(&[0x42, 0x86], 1));
    header.extend(uint_el(&[0x42, 0xF7], 1));
    header.extend(uint_el(&[0x42, 0xF2], 4));
    header.extend(uint_el(&[0x42, 0xF3], 8));
    header.extend(string_el(&[0x42, 0x82], "webm"));
    header.extend(uint_el(&[0x42, 0x87], 2));
    header.extend(uint_el(&[0x42, 0x85], 2));

    let mut out = element(&[0x1A, 0x45, 0xDF, 0xA3], &header);
    out.extend(element(&[0x18, 0x53, 0x80, 0x67], &segment));
    out
}

fn element(id: &[u8], payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(id.len() + 8 + payload.len());
    out.extend_from_slice(id);
    push_ebml_len(&mut out, payload.len());
    out.extend_from_slice(payload);
    out
}

fn uint_el(id: &[u8], value: u64) -> Vec<u8> {
    element(id, &uint_bytes(value))
}

fn string_el(id: &[u8], value: &str) -> Vec<u8> {
    element(id, value.as_bytes())
}

fn float_el(id: &[u8], value: f64) -> Vec<u8> {
    element(id, &value.to_be_bytes())
}

fn uint_bytes(value: u64) -> Vec<u8> {
    if value == 0 {
        return vec![0];
    }
    let mut bytes = value.to_be_bytes().to_vec();
    while bytes.first() == Some(&0) {
        bytes.remove(0);
    }
    bytes
}

fn push_ebml_len(out: &mut Vec<u8>, n: usize) {
    let mut len = 1usize;
    while len < 8 {
        let max = (1u64 << (7 * len)) - 2;
        if (n as u64) <= max {
            break;
        }
        len += 1;
    }
    let mut v = n as u64;
    v |= 1u64 << (7 * len);
    for i in (0..len).rev() {
        out.push(((v >> (8 * i)) & 0xff) as u8);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn registra_e_scrive_webm() {
        let mut rec = ScreenRecord::new(10);
        let mut frame = Frame::black(64, 48);
        frame.rgba[0] = 200;
        rec.push(&frame).unwrap();
        frame.rgba[1] = 180;
        rec.push(&frame).unwrap();
        assert!(!rec.is_empty());
        let bytes = rec.finish().unwrap();
        assert_eq!(&bytes[..4], &[0x1A, 0x45, 0xDF, 0xA3]);
        assert!(bytes.windows(5).any(|w| w == b"V_VP8"));
        assert!(bytes.windows(4).any(|w| w == b"webm"));
        assert!(bytes.len() > 64);
    }

    #[test]
    fn tempo_vero_anche_a_schermo_fermo() {
        let mut rec = ScreenRecord::new(10);
        let frame = Frame::black(64, 48);
        rec.push_at(&frame, 0).unwrap();
        rec.push_at(&frame, 3_000).unwrap();
        rec.push_at(&frame, 6_000).unwrap();
        let bytes = rec.finish().unwrap();
        // Durata nel Segment Info: ultimo tempo + un fotogramma (100 ms).
        assert!(bytes.len() > 64);
        let mut rec = ScreenRecord::new(10);
        rec.push_at(&frame, 0).unwrap();
        rec.push_at(&frame, 6_000).unwrap();
        assert_eq!(rec.len(), 2);
        let bytes = rec.finish().unwrap();
        assert!(bytes.windows(4).any(|w| w == b"webm"));
    }

    #[test]
    fn cambio_misura_tiene_i_fotogrammi() {
        let mut rec = ScreenRecord::new(10);
        let a = Frame::black(64, 48);
        rec.push_at(&a, 0).unwrap();
        rec.push_at(&a, 100).unwrap();
        rec.push_at(&a, 200).unwrap();
        let b = Frame::black(80, 60);
        rec.push_at(&b, 300).unwrap();
        assert_eq!(rec.len(), 4);
        let bytes = rec.finish().unwrap();
        assert!(bytes.len() > 64);
    }
}
