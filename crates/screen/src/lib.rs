//! TERS Industry - modulo `screen`: cattura dello schermo e trasmissione delle parti cambiate.
//!
//! Il tecnico vede gli stessi pixel del cliente. Si manda solo ciò che cambia,
//! esatto; il video VP8 serve solo alle zone che la linea non porta esatte e
//! dura finché quella zona si muove (vedi il modulo `motore`).
#![forbid(unsafe_code)]

mod monitors;
mod motore;
mod pointer;
mod record;
mod riquadri;
mod source;
pub mod video;
pub use monitors::{
    MonitorInfo, RECORD_LOST_MS, ScreenCtrl, SessionWant, record_confirm_alive, synthetic_monitors,
};
pub use motore::{Decoder, Encoder, Rettangolo};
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

    /// Scrive pixel RGBA in righe di `w`, a partire da `x`,`y`.
    fn scrivi(&mut self, x: u32, y: u32, w: u32, px: &[u8]) {
        let (passo, n) = (self.width as usize * 4, w as usize * 4);
        for (i, riga) in px.chunks_exact(n).enumerate() {
            let da = (y as usize + i) * passo + x as usize * 4;
            self.rgba[da..da + n].copy_from_slice(riga);
        }
    }

    /// Copia da `altra`, della stessa misura, un rettangolo.
    fn incolla(&mut self, altra: &Frame, x: u32, y: u32, w: u32, h: u32) {
        let (passo, n) = (self.width as usize * 4, w as usize * 4);
        for riga in y as usize..(y + h) as usize {
            let da = riga * passo + x as usize * 4;
            self.rgba[da..da + n].copy_from_slice(&altra.rgba[da..da + n]);
        }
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

fn check_size(width: u32, height: u32) -> Result<(), ScreenError> {
    if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
        return Err(ScreenError::Invalid("screen size"));
    }
    Ok(())
}

#[cfg(test)]
mod prove;
