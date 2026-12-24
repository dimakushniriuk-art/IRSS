//! Registrazione dello schermo visto dal tecnico: VP8 in un file IVF.

use crate::video::VideoState;
use crate::{Frame, ScreenError};

/// Raccoglie le immagini viste e le scrive in IVF (VP8).
pub struct ScreenRecord {
    video: Option<VideoState>,
    frames: Vec<Vec<u8>>,
    width: u32,
    height: u32,
    fps: u32,
}

impl ScreenRecord {
    /// Nuova registrazione a `fps` immagini al secondo.
    pub fn new(fps: u32) -> Self {
        ScreenRecord {
            video: None,
            frames: Vec::new(),
            width: 0,
            height: 0,
            fps: fps.max(1),
        }
    }

    /// Aggiunge l'immagine attuale. Un cambio di dimensione chiude il flusso
    /// precedente: il file tiene l'ultima misura.
    pub fn push(&mut self, frame: &Frame) -> Result<(), ScreenError> {
        if frame.width == 0 || frame.height == 0 {
            return Ok(());
        }
        if self
            .video
            .as_ref()
            .is_none_or(|v| v.width != frame.width || v.height != frame.height)
        {
            self.video = Some(VideoState::new(
                frame.width,
                frame.height,
                1,
                self.fps,
                2_000_000,
            )?);
            self.width = frame.width;
            self.height = frame.height;
            self.frames.clear();
        }
        if let Some(video) = self.video.as_mut()
            && let Some(data) = video.encode(frame)?
        {
            self.frames.push(data);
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

    /// File IVF pronto da salvare.
    pub fn finish(self) -> Result<Vec<u8>, ScreenError> {
        if self.frames.is_empty() || self.width == 0 {
            return Err(ScreenError::Invalid("empty recording"));
        }
        let mut out = Vec::with_capacity(32 + self.frames.iter().map(Vec::len).sum::<usize>());
        out.extend_from_slice(b"DKIF");
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&32u16.to_le_bytes());
        out.extend_from_slice(b"VP80");
        out.extend_from_slice(&(self.width as u16).to_le_bytes());
        out.extend_from_slice(&(self.height as u16).to_le_bytes());
        out.extend_from_slice(&self.fps.to_le_bytes());
        out.extend_from_slice(&1u32.to_le_bytes());
        out.extend_from_slice(&(self.frames.len() as u32).to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        for (i, frame) in self.frames.iter().enumerate() {
            out.extend_from_slice(&(frame.len() as u32).to_le_bytes());
            out.extend_from_slice(&(i as u64).to_le_bytes());
            out.extend_from_slice(frame);
        }
        Ok(out)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn registra_e_scrive_ivf() {
        let mut rec = ScreenRecord::new(10);
        let mut frame = Frame::black(64, 48);
        frame.rgba[0] = 200;
        rec.push(&frame).unwrap();
        frame.rgba[1] = 180;
        rec.push(&frame).unwrap();
        assert!(!rec.is_empty());
        let bytes = rec.finish().unwrap();
        assert_eq!(&bytes[..4], b"DKIF");
        assert_eq!(&bytes[8..12], b"VP80");
        assert!(bytes.len() > 32);
    }
}
