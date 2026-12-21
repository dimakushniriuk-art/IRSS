//! Sorgenti delle immagini: schermo vero (Windows) o immagine sintetica (prove).

use crate::{Frame, ScreenError};

/// Qualcosa che fornisce immagini dello schermo. Non è `Send`: va creata
/// nel thread che cattura (su Windows lo schermo è legato al thread).
pub trait FrameSource {
    /// Cattura l'immagine attuale.
    fn capture(&mut self) -> Result<Frame, ScreenError>;
}

/// Immagine sintetica in movimento, per prove e sviluppo su sistemi senza cattura.
#[derive(Debug)]
pub struct SyntheticSource {
    width: u32,
    height: u32,
    tick: u32,
}

impl SyntheticSource {
    /// Nuova sorgente sintetica.
    pub fn new(width: u32, height: u32) -> Self {
        SyntheticSource {
            width,
            height,
            tick: 0,
        }
    }
}

impl FrameSource for SyntheticSource {
    fn capture(&mut self) -> Result<Frame, ScreenError> {
        let mut f = Frame::black(self.width, self.height);
        // Sfondo fisso a sfumature, più un quadrato che si sposta.
        let w = self.width as usize;
        for (i, px) in f.rgba.chunks_exact_mut(4).enumerate() {
            let (x, y) = (i % w, i / w);
            px[0] = (x * 255 / w.max(1)) as u8;
            px[1] = (y * 255 / (self.height as usize).max(1)) as u8;
            px[2] = 90;
        }
        let side = 80u32.min(self.width).min(self.height);
        let span = self.width.saturating_sub(side).max(1);
        let sx = (self.tick * 8) % span;
        let sy = (self.height.saturating_sub(side)) / 2;
        for y in sy..sy + side {
            for x in sx..sx + side {
                let i = (y as usize * w + x as usize) * 4;
                f.rgba[i..i + 3].copy_from_slice(&[255, 255, 255]);
            }
        }
        self.tick = self.tick.wrapping_add(1);
        Ok(f)
    }
}

/// Cattura dello schermo principale su Windows.
#[cfg(windows)]
#[derive(Debug)]
pub struct WindowsSource {
    monitor: xcap::Monitor,
}

#[cfg(windows)]
impl WindowsSource {
    /// Apre lo schermo principale.
    pub fn primary() -> Result<Self, ScreenError> {
        let monitors = xcap::Monitor::all().map_err(|e| ScreenError::Capture(e.to_string()))?;
        let mut first = None;
        for m in monitors {
            if m.is_primary().unwrap_or(false) {
                return Ok(WindowsSource { monitor: m });
            }
            if first.is_none() {
                first = Some(m);
            }
        }
        first
            .map(|monitor| WindowsSource { monitor })
            .ok_or_else(|| ScreenError::Capture("nessuno schermo trovato".into()))
    }
}

#[cfg(windows)]
impl FrameSource for WindowsSource {
    fn capture(&mut self) -> Result<Frame, ScreenError> {
        let img = self
            .monitor
            .capture_image()
            .map_err(|e| ScreenError::Capture(e.to_string()))?;
        let (width, height) = img.dimensions();
        Ok(Frame {
            width,
            height,
            rgba: img.into_raw(),
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn sorgente_sintetica_si_muove() {
        let mut s = SyntheticSource::new(320, 200);
        let a = s.capture().unwrap();
        let b = s.capture().unwrap();
        assert_eq!(a.rgba.len(), 320 * 200 * 4);
        assert_ne!(a, b);
    }
}
