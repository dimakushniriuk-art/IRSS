//! IRSS - modulo `screen`: cattura dello schermo e trasmissione delle parti cambiate.
//!
//! Fase 0: lo schermo è diviso in riquadri di 64×64 pixel; si inviano solo i
//! riquadri cambiati, compressi con LZ4 (senza perdita). Il codec video VP8
//! arriverà in una tappa successiva per ridurre la banda con contenuti in movimento.
#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};

mod source;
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
    #[error("aggiornamento dello schermo non valido: {0}")]
    Invalid(&'static str),
    /// Cattura non riuscita.
    #[error("cattura dello schermo non riuscita: {0}")]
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
    #[serde(with = "serde_bytes")]
    lz4: Vec<u8>,
}

/// Messaggio di aggiornamento dello schermo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Update {
    width: u32,
    height: u32,
    tiles: Vec<Tile>,
}

/// Lato macchina: trasforma ogni immagine catturata in messaggi con i soli
/// riquadri cambiati rispetto all'ultima immagine inviata.
#[derive(Debug, Default)]
pub struct Encoder {
    prev: Option<Frame>,
}

impl Encoder {
    /// Nuovo codificatore: la prima immagine viene inviata per intero.
    pub fn new() -> Self {
        Self::default()
    }

    /// Restituisce i messaggi da inviare (vuoto se nulla è cambiato).
    pub fn encode(&mut self, frame: Frame) -> Result<Vec<Vec<u8>>, ScreenError> {
        check_size(frame.width, frame.height)?;
        if frame.rgba.len() != frame.width as usize * frame.height as usize * 4 {
            return Err(ScreenError::Invalid("dimensione dei dati"));
        }
        let full = self
            .prev
            .as_ref()
            .is_none_or(|p| p.width != frame.width || p.height != frame.height);
        let cols = frame.width.div_ceil(TILE);
        let rows = frame.height.div_ceil(TILE);
        let mut messages = Vec::new();
        let mut tiles = Vec::new();
        let mut size = 0usize;
        for ty in 0..rows {
            for tx in 0..cols {
                let (x, y, w, h) = frame.tile_rect(tx, ty);
                let changed = match &self.prev {
                    Some(p) if !full => frame.tile_differs(p, x, y, w, h),
                    _ => true,
                };
                if !changed {
                    continue;
                }
                let lz4 = lz4_flex::block::compress(&frame.tile_bytes(x, y, w, h));
                size += lz4.len();
                tiles.push(Tile { x, y, w, h, lz4 });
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
        self.prev = Some(frame);
        Ok(messages)
    }
}

fn to_bytes(width: u32, height: u32, tiles: Vec<Tile>) -> Result<Vec<u8>, ScreenError> {
    let mut out = Vec::new();
    ciborium::into_writer(
        &Update {
            width,
            height,
            tiles,
        },
        &mut out,
    )
    .map_err(|_| ScreenError::Invalid("codifica"))?;
    Ok(out)
}

fn check_size(width: u32, height: u32) -> Result<(), ScreenError> {
    if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
        return Err(ScreenError::Invalid("dimensioni dello schermo"));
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

    /// Applica un messaggio. Restituisce `true` se l'immagine è cambiata.
    pub fn apply(&mut self, msg: &[u8]) -> Result<bool, ScreenError> {
        let upd: Update =
            ciborium::from_reader(msg).map_err(|_| ScreenError::Invalid("formato"))?;
        check_size(upd.width, upd.height)?;
        // Prima si decodifica e controlla tutto, poi si applica.
        let mut decoded = Vec::with_capacity(upd.tiles.len());
        for t in &upd.tiles {
            if t.w == 0 || t.h == 0 || t.w > TILE || t.h > TILE {
                return Err(ScreenError::Invalid("riquadro"));
            }
            if t.x.checked_add(t.w).is_none_or(|e| e > upd.width)
                || t.y.checked_add(t.h).is_none_or(|e| e > upd.height)
            {
                return Err(ScreenError::Invalid("riquadro fuori dallo schermo"));
            }
            let mut px = vec![0u8; t.w as usize * t.h as usize * 4];
            let n = lz4_flex::block::decompress_into(&t.lz4, &mut px)
                .map_err(|_| ScreenError::Invalid("compressione"))?;
            if n != px.len() {
                return Err(ScreenError::Invalid("lunghezza del riquadro"));
            }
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
#[allow(clippy::unwrap_used)]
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
        let upd: Update = ciborium::from_reader(&msgs[0][..]).unwrap();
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
                &Update {
                    width,
                    height,
                    tiles,
                },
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
}
