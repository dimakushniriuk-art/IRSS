//! TERS Industry - modulo `screen`: cattura dello schermo e trasmissione delle parti cambiate.
//!
//! Due modi:
//! - **senza perdita**: schermo diviso in riquadri di 64×64 pixel, si inviano
//!   solo quelli cambiati, compressi con LZ4;
//! - **video** (predefinito): VP8 durante il movimento, poi ritocco senza
//!   perdita appena lo schermo è fermo (vedi [`video`]).
#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};

mod monitors;
mod pointer;
mod record;
mod source;
pub mod video;
pub use monitors::{
    MonitorInfo, RECORD_LOST_MS, ScreenCtrl, SessionWant, record_confirm_alive, synthetic_monitors,
};
pub use pointer::draw_pointer;
pub use record::ScreenRecord;
#[cfg(windows)]
pub use source::WindowsSource;
pub use source::{FrameSource, SyntheticSource};

/// Lato del riquadro in pixel.
pub const TILE: u32 = 64;
/// Dimensione massima accettata dello schermo (per lato).
pub const MAX_SIDE: u32 = 8192;
/// Dimensione massima indicativa di un messaggio di aggiornamento (byte compressi).
pub const MAX_MESSAGE: usize = 512 * 1024;

/// Errori del modulo schermo.
#[derive(Debug, thiserror::Error)]
pub enum ScreenError {
    /// Messaggio non valido o fuori dai limiti.
    #[error("invalid screen update: {0}")]
    Invalid(&'static str),
    /// Cattura non riuscita.
    #[error("screen capture failed: {0}")]
    Capture(String),
}

/// Un'immagine dello schermo in RGBA (4 byte per pixel).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    /// Larghezza in pixel.
    pub width: u32,
    /// Altezza in pixel.
    pub height: u32,
    /// Pixel RGBA, riga per riga.
    pub rgba: Vec<u8>,
}

impl Frame {
    /// Crea un'immagine nera.
    pub fn black(width: u32, height: u32) -> Self {
        let mut rgba = vec![0u8; width as usize * height as usize * 4];
        for px in rgba.chunks_exact_mut(4) {
            px[3] = 255;
        }
        Frame {
            width,
            height,
            rgba,
        }
    }

    fn tile_rect(&self, tx: u32, ty: u32) -> (u32, u32, u32, u32) {
        let x = tx * TILE;
        let y = ty * TILE;
        (x, y, TILE.min(self.width - x), TILE.min(self.height - y))
    }

    fn tile_bytes(&self, x: u32, y: u32, w: u32, h: u32) -> Vec<u8> {
        let mut out = Vec::with_capacity(w as usize * h as usize * 4);
        let stride = self.width as usize * 4;
        for row in y..y + h {
            let start = row as usize * stride + x as usize * 4;
            out.extend_from_slice(&self.rgba[start..start + w as usize * 4]);
        }
        out
    }

    fn tile_differs(&self, other: &Frame, x: u32, y: u32, w: u32, h: u32) -> bool {
        let stride = self.width as usize * 4;
        (y..y + h).any(|row| {
            let start = row as usize * stride + x as usize * 4;
            let end = start + w as usize * 4;
            self.rgba[start..end] != other.rgba[start..end]
        })
    }
}

/// Un riquadro cambiato.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Tile {
    x: u32,
    y: u32,
    w: u32,
    h: u32,
    /// Compressione: 0 LZ4, 1 deflate, 2 deflate dopo il filtro «differenza
    /// col pixel a sinistra».
    #[serde(default)]
    z: u8,
    #[serde(with = "serde_bytes")]
    lz4: Vec<u8>,
}

const Z_LZ4: u8 = 0;
const Z_DEFLATE: u8 = 1;
const Z_DEFLATE_SUB: u8 = 2;

/// Filtro sulle righe: ogni byte diventa la differenza col pixel a sinistra.
fn sub_filter(px: &[u8], w: u32) -> Vec<u8> {
    let mut out = px.to_vec();
    for row in out.chunks_exact_mut(w as usize * 4) {
        for i in (4..row.len()).rev() {
            row[i] = row[i].wrapping_sub(row[i - 4]);
        }
    }
    out
}

fn sub_unfilter(px: &mut [u8], w: u32) {
    for row in px.chunks_exact_mut(w as usize * 4) {
        for i in 4..row.len() {
            row[i] = row[i].wrapping_add(row[i - 4]);
        }
    }
}

/// Comprime un riquadro: LZ4 (veloce) oppure il più piccolo tra deflate
/// semplice e deflate con filtro (3-5 volte meno byte sulle schermate, per
/// il ritocco su rete lenta).
fn compress_tile(px: &[u8], w: u32, small: bool) -> (u8, Vec<u8>) {
    if !small {
        return (Z_LZ4, lz4_flex::block::compress(px));
    }
    let plain = miniz_oxide::deflate::compress_to_vec(px, 6);
    let filtered = miniz_oxide::deflate::compress_to_vec(&sub_filter(px, w), 6);
    if filtered.len() < plain.len() {
        (Z_DEFLATE_SUB, filtered)
    } else {
        (Z_DEFLATE, plain)
    }
}

/// Riquadri cambiati.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Update {
    width: u32,
    height: u32,
    tiles: Vec<Tile>,
}

/// Messaggio di aggiornamento dello schermo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
enum Msg {
    /// Riquadri senza perdita.
    Tiles(Update),
    /// Un'immagine VP8 grezza.
    Video {
        width: u32,
        height: u32,
        #[serde(with = "serde_bytes")]
        data: Vec<u8>,
    },
}

/// Lato macchina: trasforma ogni immagine catturata nei messaggi da inviare.
#[derive(Default)]
pub struct Encoder {
    prev: Option<Frame>,
    video: Option<(u32, u32)>,
    state: Option<video::VideoState>,
    still: u32,
    /// Copia esatta di ciò che vede il tecnico (stessi messaggi applicati).
    mirror: Decoder,
    /// Da quando la banda chiede un'altra risoluzione.
    rescale_since: Option<(u32, std::time::Instant)>,
    /// Scala dell'ultimo flusso, da riusare dopo un `reset`.
    last_scale: Option<u32>,
}

impl std::fmt::Debug for Encoder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Encoder")
            .field("video", &self.video)
            .finish_non_exhaustive()
    }
}

impl Encoder {
    /// Codificatore senza perdita: la prima immagine viene inviata per intero,
    /// poi solo i riquadri cambiati.
    pub fn new() -> Self {
        Self::default()
    }

    /// Codificatore video VP8 con ritocco senza perdita da fermo.
    /// `fps`: immagini al secondo previste; `bitrate`: bit al secondo.
    pub fn video(fps: u32, bitrate: u32) -> Self {
        Encoder {
            video: Some((fps.max(1), bitrate)),
            ..Self::default()
        }
    }

    /// Banda del video in bit al secondo (dal controllo del flusso).
    pub fn set_bitrate(&mut self, bitrate: u32) {
        if let Some((fps, b)) = &mut self.video {
            *b = bitrate;
            let fps = *fps;
            if let Some(s) = &mut self.state {
                s.fps = fps;
                s.set_bitrate(bitrate);
            }
        }
    }

    /// Dopo un cambio di schermo o una riconnessione: la prossima immagine
    /// parte di nuovo per intero.
    pub fn reset(&mut self) {
        let video = self.video;
        let last_scale = self.state.as_ref().map(|s| s.scale).or(self.last_scale);
        *self = Encoder {
            video,
            last_scale,
            ..Self::default()
        };
    }

    /// Restituisce i messaggi da inviare (vuoto se nulla è cambiato).
    pub fn encode(&mut self, frame: Frame) -> Result<Vec<Vec<u8>>, ScreenError> {
        check_size(frame.width, frame.height)?;
        if frame.rgba.len() != frame.width as usize * frame.height as usize * 4 {
            return Err(ScreenError::Invalid("data size"));
        }
        let pixels = frame.width as u64 * frame.height as u64;
        match self.video {
            Some((fps, bitrate)) if pixels <= video::MAX_VIDEO_PIXELS => {
                self.encode_video(frame, fps, bitrate)
            }
            _ => {
                let msgs = tiles_between(self.prev.as_ref(), &frame)?;
                self.prev = Some(frame);
                Ok(msgs)
            }
        }
    }

    fn encode_video(
        &mut self,
        frame: Frame,
        fps: u32,
        bitrate: u32,
    ) -> Result<Vec<Vec<u8>>, ScreenError> {
        let changed = self.prev.as_ref() != Some(&frame);
        let mut want = video::scale_for(bitrate, frame.width, frame.height);
        // Verso una risoluzione più alta solo con banda in abbondanza (+50%):
        // ogni cambio costa un'immagine chiave.
        if let Some(s) = &self.state
            && want < s.scale
        {
            want = video::scale_for(bitrate / 3 * 2, frame.width, frame.height).min(s.scale);
        }
        // Si cambia risoluzione solo se la banda lo chiede con costanza:
        // in fretta verso il basso (2 s), con calma verso l'alto (4 s).
        let rescale = match &self.state {
            Some(s) if s.scale != want => {
                let since = match self.rescale_since {
                    Some((w, t)) if w == want => t,
                    _ => {
                        let t = std::time::Instant::now();
                        self.rescale_since = Some((want, t));
                        t
                    }
                };
                let need = if want > s.scale { 2 } else { 4 };
                since.elapsed() >= std::time::Duration::from_secs(need)
            }
            _ => {
                self.rescale_since = None;
                false
            }
        };
        let st = match &mut self.state {
            Some(s) if s.width == frame.width && s.height == frame.height && !rescale => s,
            slot => {
                // Partenza prudente: mai la piena risoluzione alla prima immagine
                // (arriva subito; il ritocco la rende nitida appena è ferma).
                // Dopo un `reset` a sessione aperta si riparte dalla scala già in uso.
                let scale = if slot.is_none() {
                    self.last_scale.unwrap_or(want.max(2))
                } else {
                    want
                };
                self.rescale_since = None;
                slot.insert(video::VideoState::new(
                    frame.width,
                    frame.height,
                    scale,
                    fps,
                    bitrate,
                )?)
            }
        };
        self.last_scale = Some(st.scale);
        if changed {
            self.still = 0;
            let out = st.encode(&frame)?;
            self.prev = Some(frame);
            let Some(data) = out else {
                return Ok(Vec::new());
            };
            let msg = to_msg(&Msg::Video {
                width: st.width,
                height: st.height,
                data,
            })?;
            self.last_scale = Some(st.scale);
            self.mirror.apply(&msg)?;
            return Ok(vec![msg]);
        }
        self.still = self.still.saturating_add(1);
        if self.still < video::REFINE_AFTER || self.mirror.frame() == Some(&frame) {
            return Ok(Vec::new());
        }
        // Fermo: un passo di ritocco senza perdita dove il tecnico vede diverso.
        let Some(msg) = tiles_limited(self.mirror.frame(), &frame, video::REFINE_BUDGET)? else {
            return Ok(Vec::new());
        };
        self.mirror.apply(&msg)?;
        Ok(vec![msg])
    }
}

/// Un messaggio con i primi riquadri diversi, fino a circa `budget` byte compressi.
fn tiles_limited(
    prev: Option<&Frame>,
    frame: &Frame,
    budget: usize,
) -> Result<Option<Vec<u8>>, ScreenError> {
    let full = prev.is_none_or(|p| p.width != frame.width || p.height != frame.height);
    let mut tiles = Vec::new();
    let mut size = 0;
    'scan: for ty in 0..frame.height.div_ceil(TILE) {
        for tx in 0..frame.width.div_ceil(TILE) {
            let (x, y, w, h) = frame.tile_rect(tx, ty);
            let changed = match prev {
                Some(p) if !full => frame.tile_differs(p, x, y, w, h),
                _ => true,
            };
            if changed {
                let (z, lz4) = compress_tile(&frame.tile_bytes(x, y, w, h), w, true);
                size += lz4.len();
                tiles.push(Tile { x, y, w, h, z, lz4 });
                if size >= budget {
                    break 'scan;
                }
            }
        }
    }
    if tiles.is_empty() {
        return Ok(None);
    }
    to_bytes(frame.width, frame.height, tiles).map(Some)
}

/// Messaggi con i riquadri di `frame` diversi da `prev` (tutti se manca o
/// ha un'altra dimensione).
fn tiles_between(prev: Option<&Frame>, frame: &Frame) -> Result<Vec<Vec<u8>>, ScreenError> {
    let full = prev.is_none_or(|p| p.width != frame.width || p.height != frame.height);
    let cols = frame.width.div_ceil(TILE);
    let rows = frame.height.div_ceil(TILE);
    let mut messages = Vec::new();
    let mut tiles = Vec::new();
    let mut size = 0usize;
    for ty in 0..rows {
        for tx in 0..cols {
            let (x, y, w, h) = frame.tile_rect(tx, ty);
            let changed = match prev {
                Some(p) if !full => frame.tile_differs(p, x, y, w, h),
                _ => true,
            };
            if !changed {
                continue;
            }
            let (z, lz4) = compress_tile(&frame.tile_bytes(x, y, w, h), w, false);
            size += lz4.len();
            tiles.push(Tile { x, y, w, h, z, lz4 });
            if size >= MAX_MESSAGE {
                messages.push(to_bytes(
                    frame.width,
                    frame.height,
                    std::mem::take(&mut tiles),
                )?);
                size = 0;
            }
        }
    }
    if !tiles.is_empty() {
        messages.push(to_bytes(frame.width, frame.height, tiles)?);
    }
    Ok(messages)
}

fn to_bytes(width: u32, height: u32, tiles: Vec<Tile>) -> Result<Vec<u8>, ScreenError> {
    to_msg(&Msg::Tiles(Update {
        width,
        height,
        tiles,
    }))
}

fn to_msg(m: &Msg) -> Result<Vec<u8>, ScreenError> {
    let mut out = Vec::new();
    ciborium::into_writer(m, &mut out).map_err(|_| ScreenError::Invalid("encoding"))?;
    Ok(out)
}

fn check_size(width: u32, height: u32) -> Result<(), ScreenError> {
    if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
        return Err(ScreenError::Invalid("screen size"));
    }
    Ok(())
}

/// Lato tecnico: ricostruisce lo schermo applicando gli aggiornamenti.
///
/// Ogni messaggio viene controllato: riquadri fuori dallo schermo o dati di
/// lunghezza sbagliata vengono rifiutati senza toccare l'immagine.
#[derive(Debug, Default)]
pub struct Decoder {
    frame: Option<Frame>,
    video: video::VideoDecoder,
}

impl Decoder {
    /// Nuovo decodificatore, ancora senza immagine.
    pub fn new() -> Self {
        Self::default()
    }

    /// Immagine attuale, se ne è arrivata almeno una.
    pub fn frame(&self) -> Option<&Frame> {
        self.frame.as_ref()
    }

    /// Dopo un pezzo perso o un cambio di schermo: si riparte da zero.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Applica un messaggio. Restituisce `true` se l'immagine è cambiata.
    pub fn apply(&mut self, msg: &[u8]) -> Result<bool, ScreenError> {
        if msg.len() > 4 * MAX_MESSAGE {
            return Err(ScreenError::Invalid("message too large"));
        }
        let upd = match ciborium::from_reader(msg).map_err(|_| ScreenError::Invalid("format"))? {
            Msg::Tiles(u) => u,
            Msg::Video {
                width,
                height,
                data,
            } => {
                check_size(width, height)?;
                return self.video.apply(width, height, &data, &mut self.frame);
            }
        };
        check_size(upd.width, upd.height)?;
        // Ogni riquadro compare al più una volta: di più servirebbero solo a
        // riempire la memoria.
        if upd.tiles.len() as u64
            > u64::from(upd.width.div_ceil(TILE)) * u64::from(upd.height.div_ceil(TILE))
        {
            return Err(ScreenError::Invalid("too many tiles"));
        }
        // Prima si decodifica e controlla tutto, poi si applica.
        let mut decoded = Vec::with_capacity(upd.tiles.len());
        for t in &upd.tiles {
            if t.w == 0 || t.h == 0 || t.w > TILE || t.h > TILE {
                return Err(ScreenError::Invalid("tile"));
            }
            if t.x.checked_add(t.w).is_none_or(|e| e > upd.width)
                || t.y.checked_add(t.h).is_none_or(|e| e > upd.height)
            {
                return Err(ScreenError::Invalid("tile outside the screen"));
            }
            let len = t.w as usize * t.h as usize * 4;
            let px = match t.z {
                Z_LZ4 => {
                    let mut px = vec![0u8; len];
                    let n = lz4_flex::block::decompress_into(&t.lz4, &mut px)
                        .map_err(|_| ScreenError::Invalid("compression"))?;
                    if n != len {
                        return Err(ScreenError::Invalid("tile length"));
                    }
                    px
                }
                Z_DEFLATE | Z_DEFLATE_SUB => {
                    // Mai più byte di quelli del riquadro (difesa dalle «bombe»).
                    let mut px = miniz_oxide::inflate::decompress_to_vec_with_limit(&t.lz4, len)
                        .map_err(|_| ScreenError::Invalid("compression"))?;
                    if px.len() != len {
                        return Err(ScreenError::Invalid("tile length"));
                    }
                    if t.z == Z_DEFLATE_SUB {
                        sub_unfilter(&mut px, t.w);
                    }
                    px
                }
                _ => return Err(ScreenError::Invalid("unknown compression")),
            };
            decoded.push(px);
        }
        let frame = match &mut self.frame {
            Some(f) if f.width == upd.width && f.height == upd.height => f,
            slot => slot.insert(Frame::black(upd.width, upd.height)),
        };
        let stride = frame.width as usize * 4;
        for (t, px) in upd.tiles.iter().zip(decoded) {
            let row_len = t.w as usize * 4;
            for (i, row) in px.chunks_exact(row_len).enumerate() {
                let start = (t.y as usize + i) * stride + t.x as usize * 4;
                frame.rgba[start..start + row_len].copy_from_slice(row);
            }
        }
        Ok(!upd.tiles.is_empty())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;

    fn pattern(w: u32, h: u32, seed: u8) -> Frame {
        let mut f = Frame::black(w, h);
        for (i, px) in f.rgba.chunks_exact_mut(4).enumerate() {
            px[0] = (i as u8).wrapping_mul(seed);
            px[1] = seed;
        }
        f
    }

    #[test]
    fn prima_immagine_completa_poi_solo_le_differenze() {
        let mut enc = Encoder::new();
        let mut dec = Decoder::new();
        let a = pattern(200, 130, 3);
        for m in enc.encode(a.clone()).unwrap() {
            dec.apply(&m).unwrap();
        }
        assert_eq!(dec.frame().unwrap(), &a);

        // Nessun cambiamento: nessun messaggio.
        assert!(enc.encode(a.clone()).unwrap().is_empty());

        // Un pixel cambiato: un solo riquadro.
        let mut b = a.clone();
        b.rgba[(70 * 200 + 150) * 4] ^= 0xff;
        let msgs = enc.encode(b.clone()).unwrap();
        assert_eq!(msgs.len(), 1);
        let Msg::Tiles(upd) = ciborium::from_reader(&msgs[0][..]).unwrap() else {
            panic!("attesi riquadri");
        };
        assert_eq!(upd.tiles.len(), 1);
        assert_eq!((upd.tiles[0].x, upd.tiles[0].y), (128, 64));
        for m in msgs {
            dec.apply(&m).unwrap();
        }
        assert_eq!(dec.frame().unwrap(), &b);
    }

    #[test]
    fn cambio_di_risoluzione() {
        let mut enc = Encoder::new();
        let mut dec = Decoder::new();
        for f in [pattern(100, 100, 1), pattern(300, 70, 2)] {
            for m in enc.encode(f.clone()).unwrap() {
                dec.apply(&m).unwrap();
            }
            assert_eq!(dec.frame().unwrap(), &f);
        }
    }

    #[test]
    fn schermo_grande_diviso_in_piu_messaggi() {
        let mut enc = Encoder::new();
        let mut dec = Decoder::new();
        // Rumore poco comprimibile.
        let mut f = Frame::black(1920, 1080);
        let mut x: u32 = 1;
        for b in f.rgba.iter_mut() {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            *b = x as u8;
        }
        let msgs = enc.encode(f.clone()).unwrap();
        assert!(msgs.len() > 1);
        assert!(msgs.iter().all(|m| m.len() < MAX_MESSAGE + 64 * 1024));
        for m in msgs {
            dec.apply(&m).unwrap();
        }
        assert_eq!(dec.frame().unwrap(), &f);
    }

    #[test]
    fn aggiornamenti_malformati_rifiutati() {
        let mut dec = Decoder::new();
        let bad = |tiles: Vec<Tile>, width, height| {
            let mut out = Vec::new();
            ciborium::into_writer(
                &Msg::Tiles(Update {
                    width,
                    height,
                    tiles,
                }),
                &mut out,
            )
            .unwrap();
            out
        };
        let px = lz4_flex::block::compress(&[0u8; 64 * 64 * 4]);
        let t = |x, y, w, h, lz4: &Vec<u8>| Tile {
            x,
            y,
            w,
            h,
            z: Z_LZ4,
            lz4: lz4.clone(),
        };
        // Fuori dallo schermo.
        assert!(
            dec.apply(&bad(vec![t(64, 0, 64, 64, &px)], 100, 100))
                .is_err()
        );
        // Schermo enorme.
        assert!(dec.apply(&bad(vec![], 100_000, 10)).is_err());
        // Lunghezza sbagliata.
        assert!(
            dec.apply(&bad(vec![t(0, 0, 32, 32, &px)], 100, 100))
                .is_err()
        );
        // Overflow delle coordinate.
        assert!(
            dec.apply(&bad(vec![t(u32::MAX - 10, 0, 64, 64, &px)], 100, 100))
                .is_err()
        );
        // Spazzatura.
        assert!(dec.apply(&[0xff, 0x00, 0x13]).is_err());
        assert!(dec.frame().is_none());
    }

    fn moving(w: u32, h: u32, t: u32) -> Frame {
        // Testo finto (righe nette) e un riquadro che si sposta.
        let mut f = Frame::black(w, h);
        for y in 0..h {
            for x in 0..w {
                let i = ((y * w + x) * 4) as usize;
                let text = y % 16 < 2 && (x / 3) % 4 != 0;
                let boxy = x >= t * 8 % w && x < t * 8 % w + 60 && y > 40 && y < 120;
                let v = if text {
                    230
                } else if boxy {
                    120
                } else {
                    30
                };
                f.rgba[i] = v;
                f.rgba[i + 1] = v / 2;
                f.rgba[i + 2] = 255 - v;
            }
        }
        f
    }

    #[test]
    fn video_poi_nitido_da_fermo() {
        let mut enc = Encoder::video(10, 1_000_000);
        let mut dec = Decoder::new();
        let mut last = Frame::black(1, 1);
        let mut video = 0;
        for t in 0..12 {
            last = moving(320, 180, t);
            for m in enc.encode(last.clone()).unwrap() {
                if matches!(ciborium::from_reader(&m[..]).unwrap(), Msg::Video { .. }) {
                    video += 1;
                }
                dec.apply(&m).unwrap();
            }
        }
        assert!(video >= 6, "immagini video: {video}");
        // In movimento l'immagine è simile ma non identica.
        let f = dec.frame().unwrap();
        let diff: u64 = f
            .rgba
            .iter()
            .zip(&last.rgba)
            .map(|(a, b)| a.abs_diff(*b) as u64)
            .sum();
        assert!(diff / (f.rgba.len() as u64) < 20, "troppo diversa: {diff}");
        // Da fermo: dopo poche immagini, identica al pixel.
        for _ in 0..video::REFINE_AFTER + 1 {
            for m in enc.encode(last.clone()).unwrap() {
                dec.apply(&m).unwrap();
            }
        }
        assert_eq!(dec.frame().unwrap(), &last);
        // E poi silenzio.
        assert!(enc.encode(last.clone()).unwrap().is_empty());
    }

    #[test]
    fn video_cambio_di_risoluzione() {
        let mut enc = Encoder::video(10, 1_000_000);
        let mut dec = Decoder::new();
        for f in [moving(160, 90, 0), moving(250, 141, 1), moving(160, 90, 2)] {
            for _ in 0..video::REFINE_AFTER + 2 {
                for m in enc.encode(f.clone()).unwrap() {
                    dec.apply(&m).unwrap();
                }
            }
            assert_eq!(dec.frame().unwrap(), &f);
        }
    }

    fn video_msg(width: u32, height: u32, data: Vec<u8>) -> Vec<u8> {
        to_msg(&Msg::Video {
            width,
            height,
            data,
        })
        .unwrap()
    }

    fn con_cursore(mut f: Frame, x: u32, y: u32) -> Frame {
        for yy in y..(y + 24).min(f.height) {
            for xx in x..(x + 24).min(f.width) {
                let i = ((yy * f.width + xx) * 4) as usize;
                f.rgba[i..i + 3].copy_from_slice(&[255, 0, 255]);
            }
        }
        f
    }

    fn cursore_visibile(f: &Frame, x: u32, y: u32) -> bool {
        let i = (((y + 12) * f.width + x + 12) * 4) as usize;
        f.rgba[i] > 190 && f.rgba[i + 1] < 90 && f.rgba[i + 2] > 190
    }

    #[test]
    fn video_cambio_scala_tiene_il_cursore() {
        // Stesso schermo, prima a metà risoluzione e poi a piena: l'immagine
        // chiave del flusso nuovo deve far ripartire il decoder, altrimenti
        // il cursore sparisce. I delta vecchi si scartano nel trasporto.
        let mut low = video::VideoState::new(640, 360, 2, 15, 300_000).unwrap();
        let mut high = video::VideoState::new(640, 360, 1, 15, 300_000).unwrap();
        let mut dec = Decoder::new();
        for t in 0..4 {
            let f = con_cursore(moving(640, 360, t), 80 + t * 10, 60);
            let data = low.encode(&f).unwrap().unwrap();
            dec.apply(&video_msg(640, 360, data)).unwrap();
        }
        for t in 4..8 {
            let f = con_cursore(moving(640, 360, t), 200, 140);
            let data = high.encode(&f).unwrap().unwrap();
            dec.apply(&video_msg(640, 360, data)).unwrap();
        }
        assert!(
            cursore_visibile(dec.frame().unwrap(), 200, 140),
            "cursore perso dopo il cambio di scala"
        );
        dec.reset();
        let mut recover = video::VideoState::new(640, 360, 1, 15, 300_000).unwrap();
        let later = con_cursore(moving(640, 360, 9), 220, 150);
        let data = recover.encode(&later).unwrap().unwrap();
        dec.apply(&video_msg(640, 360, data)).unwrap();
        assert!(
            cursore_visibile(dec.frame().unwrap(), 220, 150),
            "cursore perso dopo la chiave di ripresa"
        );
    }

    #[test]
    fn delta_senza_chiave_si_ignora() {
        // Dopo un reset i delta non devono far fallire il decoder: la chiave
        // arriva dopo, e chiedere un fotogramma intero a ogni delta riempirebbe
        // la rete scarsa.
        let mut enc = video::VideoState::new(640, 360, 2, 15, 300_000).unwrap();
        let first = con_cursore(moving(640, 360, 0), 80, 60);
        let key = enc.encode(&first).unwrap().unwrap();
        let second = con_cursore(moving(640, 360, 1), 90, 70);
        let delta = enc.encode(&second).unwrap().unwrap();
        let mut dec = Decoder::new();
        dec.apply(&video_msg(640, 360, key)).unwrap();
        dec.reset();
        assert!(!dec.apply(&video_msg(640, 360, delta)).unwrap());
        assert!(dec.frame().is_none());
        let mut recover = video::VideoState::new(640, 360, 2, 15, 300_000).unwrap();
        let again = con_cursore(moving(640, 360, 2), 100, 80);
        let key2 = recover.encode(&again).unwrap().unwrap();
        assert!(dec.apply(&video_msg(640, 360, key2)).unwrap());
        assert!(cursore_visibile(dec.frame().unwrap(), 100, 80));
    }

    #[test]
    fn video_malformato_rifiutato() {
        let mut dec = Decoder::new();
        let m = |width, height, data: Vec<u8>| {
            to_msg(&Msg::Video {
                width,
                height,
                data,
            })
            .unwrap()
        };
        // Delta senza immagine chiave: si ignora e si aspetta la chiave.
        assert!(!dec.apply(&m(64, 64, vec![1, 0, 0, 0, 0])).unwrap());
        // Troppo grande.
        assert!(dec.apply(&m(8000, 8000, vec![0; 20])).is_err());
        // Spazzatura dopo un'intestazione di immagine chiave.
        let mut junk = vec![0x50, 0x01, 0x00, 0x9d, 0x01, 0x2a, 64, 0, 64, 0];
        junk.extend((0..200).map(|i| (i * 37) as u8));
        assert!(dec.apply(&m(64, 64, junk)).is_err());
        // Dimensioni annunciate diverse da quelle vere.
        let mut enc = Encoder::video(10, 500_000);
        let msgs = enc.encode(moving(96, 64, 0)).unwrap();
        let Msg::Video { data, .. } = ciborium::from_reader(&msgs[0][..]).unwrap() else {
            panic!("atteso video");
        };
        assert!(dec.apply(&m(128, 64, data)).is_err());
        assert!(dec.frame().is_none());
    }

    #[test]
    fn video_alterato_non_blocca_il_tecnico() {
        // Ogni bit dei primi byte di un'immagine chiave vera, poi un'interframe:
        // solo errori o immagini, mai un arresto; poi si riparte dalla chiave buona.
        let mut enc = Encoder::video(10, 500_000);
        let a = enc.encode(moving(96, 64, 0)).unwrap();
        let b = enc.encode(moving(96, 64, 1)).unwrap();
        let data = |m: &Vec<u8>| match ciborium::from_reader(&m[..]).unwrap() {
            Msg::Video { data, .. } => data,
            Msg::Tiles(_) => panic!("atteso video"),
        };
        let (key, inter) = (data(&a[0]), data(&b[0]));
        let wrap = |d: Vec<u8>| {
            to_msg(&Msg::Video {
                width: 96,
                height: 64,
                data: d,
            })
            .unwrap()
        };
        for i in 0..key.len().min(300) * 8 {
            let mut k = key.clone();
            k[i / 8] ^= 1 << (i % 8);
            let mut dec = Decoder::new();
            let _ = dec.apply(&wrap(k));
            let _ = dec.apply(&wrap(inter.clone()));
            dec.apply(&wrap(key.clone())).unwrap();
        }
    }

    #[test]
    fn ritocco_compresso_esatto_e_bomba_rifiutata() {
        // Filtro e ritorno: identico al pixel, anche con riquadri stretti.
        let px: Vec<u8> = (0..37u32 * 5 * 4).map(|i| (i * 31 % 251) as u8).collect();
        let mut f = sub_filter(&px, 37);
        sub_unfilter(&mut f, 37);
        assert_eq!(f, px);
        for small in [false, true] {
            let (z, data) = compress_tile(&px, 37, small);
            let msg = to_msg(&Msg::Tiles(Update {
                width: 37,
                height: 5,
                tiles: vec![Tile {
                    x: 0,
                    y: 0,
                    w: 37,
                    h: 5,
                    z,
                    lz4: data,
                }],
            }))
            .unwrap();
            let mut dec = Decoder::new();
            dec.apply(&msg).unwrap();
            assert_eq!(dec.frame().unwrap().rgba, px);
        }
        // Deflate che si gonfia oltre il riquadro: rifiutato.
        let bomb = miniz_oxide::deflate::compress_to_vec(&vec![0u8; 1 << 20], 9);
        let msg = to_msg(&Msg::Tiles(Update {
            width: 64,
            height: 64,
            tiles: vec![Tile {
                x: 0,
                y: 0,
                w: 64,
                h: 64,
                z: Z_DEFLATE,
                lz4: bomb,
            }],
        }))
        .unwrap();
        assert!(Decoder::new().apply(&msg).is_err());
    }

    #[test]
    fn piu_riquadri_della_griglia_rifiutati() {
        let px = vec![9u8; 64 * 64 * 4];
        let (z, lz4) = compress_tile(&px, 64, false);
        let tile = Tile {
            x: 0,
            y: 0,
            w: 64,
            h: 64,
            z,
            lz4,
        };
        let msg = |n| {
            to_msg(&Msg::Tiles(Update {
                width: 128,
                height: 65,
                tiles: vec![tile.clone(); n],
            }))
            .unwrap()
        };
        assert!(Decoder::new().apply(&msg(4)).is_ok());
        assert!(Decoder::new().apply(&msg(5)).is_err());
    }
}
