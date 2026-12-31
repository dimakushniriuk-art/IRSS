//! Sorgenti delle immagini: schermo vero (Windows) o immagine sintetica (prove).

use crate::monitors::{MonitorInfo, synthetic_monitors};
use crate::{Frame, ScreenError};

/// Qualcosa che fornisce immagini dello schermo. Non è `Send`: va creata
/// nel thread che cattura (su Windows lo schermo è legato al thread).
pub trait FrameSource {
    /// Cattura l'immagine attuale.
    fn capture(&mut self) -> Result<Frame, ScreenError>;
    /// Come [`FrameSource::capture`], ma `None` se niente è cambiato
    /// dall'ultima immagine: lo schermo fermo non costa nulla.
    fn capture_nuova(&mut self) -> Result<Option<Frame>, ScreenError> {
        self.capture().map(Some)
    }
    /// Schermi disponibili.
    fn monitors(&self) -> Vec<MonitorInfo> {
        synthetic_monitors()
    }
    /// Sceglie lo schermo da catturare.
    fn select(&mut self, _id: u32) -> Result<(), ScreenError> {
        Ok(())
    }
    /// Schermo attualmente inviato.
    fn current(&self) -> u32 {
        0
    }
    /// Posizione del puntatore sullo schermo scelto, se nota.
    fn cursor(&mut self) -> Option<(u32, u32)> {
        None
    }
}

/// Immagine sintetica in movimento, per prove e sviluppo su sistemi senza cattura.
#[derive(Debug)]
pub struct SyntheticSource {
    width: u32,
    height: u32,
    tick: u32,
    current: u32,
    cursor: (u32, u32),
}

impl SyntheticSource {
    /// Nuova sorgente sintetica.
    pub fn new(width: u32, height: u32) -> Self {
        SyntheticSource {
            width,
            height,
            tick: 0,
            current: 0,
            cursor: (40, 40),
        }
    }

    /// Sposta il puntatore finto (prove e input simulato).
    pub fn set_cursor(&mut self, x: u32, y: u32) {
        self.cursor = (
            x.min(self.width.saturating_sub(1)),
            y.min(self.height.saturating_sub(1)),
        );
    }
}

impl FrameSource for SyntheticSource {
    fn capture(&mut self) -> Result<Frame, ScreenError> {
        let mut f = Frame::black(self.width, self.height);
        // Sfondo fisso a sfumature, più un quadrato che si sposta.
        let w = self.width as usize;
        let tint = if self.current == 0 { 90 } else { 180 };
        for (i, px) in f.rgba.chunks_exact_mut(4).enumerate() {
            let (x, y) = (i % w, i / w);
            px[0] = (x * 255 / w.max(1)) as u8;
            px[1] = (y * 255 / (self.height as usize).max(1)) as u8;
            px[2] = tint;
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

    fn monitors(&self) -> Vec<MonitorInfo> {
        synthetic_monitors()
    }

    fn select(&mut self, id: u32) -> Result<(), ScreenError> {
        let Some(m) = synthetic_monitors().into_iter().find(|m| m.id == id) else {
            return Err(ScreenError::Capture("schermo sconosciuto".into()));
        };
        self.current = id;
        self.width = m.width;
        self.height = m.height;
        Ok(())
    }

    fn current(&self) -> u32 {
        self.current
    }

    fn cursor(&mut self) -> Option<(u32, u32)> {
        Some(self.cursor)
    }
}

/// Uguali, senza guardare la trasparenza: le due catture la riempiono diversa.
#[cfg(any(windows, test))]
fn stessi_colori(a: &Frame, b: &Frame) -> bool {
    (a.width, a.height) == (b.width, b.height)
        && a.rgba
            .chunks_exact(4)
            .zip(b.rgba.chunks_exact(4))
            .all(|(a, b)| a[..3] == b[..3])
}

/// Cattura dello schermo su Windows (Windows.Graphics.Capture, con DXGI
/// per la registrazione continua).
#[cfg(windows)]
pub struct WindowsSource {
    monitors: Vec<xcap::Monitor>,
    current: usize,
    recorder: Option<(xcap::VideoRecorder, xcap::FrameReceiver)>,
    last: Option<Frame>,
    cursor_reader: Option<enigo::Enigo>,
    /// Quando è arrivata l'ultima immagine.
    arrivata: std::time::Instant,
    refreshed: std::time::Instant,
}

#[cfg(windows)]
impl std::fmt::Debug for WindowsSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WindowsSource")
            .field("current", &self.current)
            .finish_non_exhaustive()
    }
}

#[cfg(windows)]
impl WindowsSource {
    /// Apre lo schermo principale.
    pub fn primary() -> Result<Self, ScreenError> {
        let monitors = xcap::Monitor::all().map_err(|e| ScreenError::Capture(e.to_string()))?;
        if monitors.is_empty() {
            return Err(ScreenError::Capture("nessuno schermo trovato".into()));
        }
        let current = monitors
            .iter()
            .position(|m| m.is_primary().unwrap_or(false))
            .unwrap_or(0);
        let mut s = WindowsSource {
            monitors,
            current,
            recorder: None,
            last: None,
            cursor_reader: enigo::Enigo::new(&enigo::Settings::default()).ok(),
            arrivata: std::time::Instant::now(),
            refreshed: std::time::Instant::now(),
        };
        s.start_recorder()?;
        Ok(s)
    }

    fn start_recorder(&mut self) -> Result<(), ScreenError> {
        if let Some((rec, _)) = self.recorder.take() {
            let _ = rec.stop();
        }
        let mon = self
            .monitors
            .get(self.current)
            .ok_or_else(|| ScreenError::Capture("schermo sconosciuto".into()))?;
        let opts = xcap::VideoRecorderOptions::default().fps(60);
        match mon.video_recorder_with_options(opts) {
            Ok((rec, rx)) => {
                rec.start()
                    .map_err(|e| ScreenError::Capture(e.to_string()))?;
                self.recorder = Some((rec, rx));
                Ok(())
            }
            Err(_) => {
                // Ripiego: cattura a fotogrammi singoli (WGC).
                self.recorder = None;
                Ok(())
            }
        }
    }

    fn grab_still(&self) -> Result<Frame, ScreenError> {
        let mon = self
            .monitors
            .get(self.current)
            .ok_or_else(|| ScreenError::Capture("schermo sconosciuto".into()))?;
        let img = mon
            .capture_image()
            .map_err(|e| ScreenError::Capture(e.to_string()))?;
        let (width, height) = img.dimensions();
        Ok(Frame {
            width,
            height,
            rgba: img.into_raw(),
        })
    }

    fn refresh_monitors(&mut self) {
        if self.refreshed.elapsed() < std::time::Duration::from_secs(1) {
            return;
        }
        self.refreshed = std::time::Instant::now();
        let Ok(monitors) = xcap::Monitor::all() else {
            return;
        };
        if monitors.is_empty() {
            return;
        }
        let changed = monitors.len() != self.monitors.len();
        self.monitors = monitors;
        if self.current >= self.monitors.len() {
            self.current = 0;
            self.last = None;
            let _ = self.start_recorder();
        } else if changed {
            self.last = None;
        }
    }
}

#[cfg(windows)]
impl FrameSource for WindowsSource {
    fn capture(&mut self) -> Result<Frame, ScreenError> {
        match self.capture_nuova()? {
            Some(f) => Ok(f),
            None => match &self.last {
                Some(f) => Ok(f.clone()),
                None => self.grab_still(),
            },
        }
    }

    fn capture_nuova(&mut self) -> Result<Option<Frame>, ScreenError> {
        self.refresh_monitors();
        let Some((_, rx)) = &self.recorder else {
            return self.grab_still().map(Some);
        };
        // Windows consegna un'immagine solo quando qualcosa cambia.
        match rx.recv_timeout(std::time::Duration::from_millis(4)) {
            Ok(f) if f.hdr.is_none() && !f.raw.is_empty() => {
                self.arrivata = std::time::Instant::now();
                let f = Frame {
                    width: f.width,
                    height: f.height,
                    rgba: f.raw,
                };
                self.last = Some(f.clone());
                return Ok(Some(f));
            }
            Ok(_) | Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                std::thread::sleep(std::time::Duration::from_millis(100));
                self.last = None;
                let _ = self.start_recorder();
            }
        }
        if self.last.is_some() && self.arrivata.elapsed() < std::time::Duration::from_secs(5) {
            return Ok(None);
        }
        // Schermo fermo da un po', o cattura bloccata? Lo dice una foto.
        self.arrivata = std::time::Instant::now();
        let foto = self.grab_still()?;
        if self.last.as_ref().is_some_and(|l| stessi_colori(l, &foto)) {
            return Ok(None);
        }
        if self.last.is_some() {
            let _ = self.start_recorder();
        }
        self.last = Some(foto.clone());
        Ok(Some(foto))
    }

    fn monitors(&self) -> Vec<MonitorInfo> {
        self.monitors
            .iter()
            .enumerate()
            .map(|(i, m)| MonitorInfo {
                id: i as u32,
                name: m
                    .friendly_name()
                    .or_else(|_| m.name())
                    .unwrap_or_else(|_| format!("Screen {}", i + 1)),
                width: m.width().unwrap_or(0),
                height: m.height().unwrap_or(0),
                x: m.x().unwrap_or(0),
                y: m.y().unwrap_or(0),
                primary: m.is_primary().unwrap_or(false),
            })
            .collect()
    }

    fn select(&mut self, id: u32) -> Result<(), ScreenError> {
        self.refreshed = std::time::Instant::now() - std::time::Duration::from_secs(2);
        self.refresh_monitors();
        let idx = id as usize;
        if idx >= self.monitors.len() {
            return Err(ScreenError::Capture("schermo sconosciuto".into()));
        }
        if idx != self.current {
            self.current = idx;
            self.last = None;
            self.start_recorder()?;
        }
        Ok(())
    }

    fn current(&self) -> u32 {
        self.current as u32
    }

    fn cursor(&mut self) -> Option<(u32, u32)> {
        use enigo::Mouse;
        let reader = self.cursor_reader.as_mut()?;
        let (cx, cy) = reader.location().ok()?;
        let mon = self.monitors.get(self.current)?;
        let mx = mon.x().ok()?;
        let my = mon.y().ok()?;
        let mw = mon.width().ok()? as i32;
        let mh = mon.height().ok()? as i32;
        let x = cx - mx;
        let y = cy - my;
        if x < 0 || y < 0 || x >= mw || y >= mh {
            return None;
        }
        Some((x as u32, y as u32))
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

    #[test]
    fn la_trasparenza_non_conta() {
        let a = Frame::black(4, 4);
        let mut b = a.clone();
        b.rgba[3] = 0;
        assert!(stessi_colori(&a, &b));
        b.rgba[0] = 1;
        assert!(!stessi_colori(&a, &b));
    }

    #[test]
    fn due_schermi_sintetici() {
        let mut s = SyntheticSource::new(1280, 720);
        assert_eq!(s.monitors().len(), 2);
        s.select(1).unwrap();
        let f = s.capture().unwrap();
        assert_eq!((f.width, f.height), (1024, 768));
    }
}
