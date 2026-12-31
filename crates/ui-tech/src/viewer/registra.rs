//! Registrazione della sessione: la compressione gira su un suo thread, così la
//! finestra e lo schermo del cliente restano fluidi mentre si registra.

use std::sync::mpsc::{SyncSender, sync_channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use ters_industry_screen::{Frame, ScreenError, ScreenRecord};

/// Immagini al secondo nel file.
const FPS: u32 = 10;
/// Senza cambi si scrive comunque un'immagine ogni tanto: tiene giusta la durata.
const FERMO: Duration = Duration::from_secs(1);

pub(super) struct Registra {
    canale: SyncSender<(Frame, u64)>,
    lavoro: JoinHandle<Result<Vec<u8>, ScreenError>>,
    inizio: Instant,
    ultima: Option<(u64, Instant)>,
}

impl Registra {
    /// Avvia il thread.
    pub fn nuova() -> Option<Self> {
        let (canale, arrivo) = sync_channel::<(Frame, u64)>(2);
        let lavoro = std::thread::Builder::new()
            .name("registrazione".into())
            .spawn(move || {
                let mut file = ScreenRecord::new(FPS);
                while let Ok((f, ms)) = arrivo.recv() {
                    file.push_at(&f, ms)?;
                }
                file.finish()
            })
            .ok()?;
        Some(Self {
            canale,
            lavoro,
            inizio: Instant::now(),
            ultima: None,
        })
    }

    /// Fra quanto serve la prossima immagine; zero se subito.
    pub fn attesa(&self, versione: u64) -> Duration {
        let passo = Duration::from_millis(1000 / u64::from(FPS));
        match self.ultima {
            None => Duration::ZERO,
            Some((v, quando)) => {
                let ogni = if v == versione { FERMO } else { passo };
                ogni.saturating_sub(quando.elapsed())
            }
        }
    }

    /// Consegna un'immagine. Se il thread è indietro la salta e riprova al giro dopo.
    pub fn aggiungi(&mut self, f: Frame, versione: u64) {
        let ms = u64::try_from(self.inizio.elapsed().as_millis()).unwrap_or(u64::MAX);
        if self.canale.try_send((f, ms)).is_ok() {
            self.ultima = Some((versione, Instant::now()));
        }
    }

    /// Chiude con l'ultima immagine e restituisce il file.
    pub fn chiudi(self, ultima: Option<Frame>) -> Result<Vec<u8>, ScreenError> {
        let ms = u64::try_from(self.inizio.elapsed().as_millis()).unwrap_or(u64::MAX);
        if let Some(f) = ultima {
            let _ = self.canale.send((f, ms));
        }
        drop(self.canale);
        self.lavoro
            .join()
            .unwrap_or_else(|_| Err(ScreenError::Capture("recording".into())))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn registra_senza_fermare_chi_disegna() {
        let mut r = Registra::nuova().unwrap();
        assert_eq!(r.attesa(1), Duration::ZERO);
        let f = Frame::black(320, 200);
        r.aggiungi(f.clone(), 1);
        assert!(r.attesa(1) > Duration::from_millis(500));
        assert!(r.attesa(2) <= Duration::from_millis(100));
        let t = Instant::now();
        for v in 0..50 {
            r.aggiungi(f.clone(), v);
        }
        assert!(t.elapsed() < Duration::from_secs(1));
        let b = r.chiudi(Some(f)).unwrap();
        assert_eq!(&b[..4], &[0x1A, 0x45, 0xDF, 0xA3]);
    }
}
