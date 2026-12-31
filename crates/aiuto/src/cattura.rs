//! Cattura su richiesta. La rete dice quando c'è posto per un'immagine e quanta
//! banda ha: qui non si accumula mai uno schermo vecchio.

use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::Duration;
use ters_industry_screen::{Encoder, FrameSource, MonitorInfo, ScreenCtrl};
use ters_industry_sessione_nt::{
    MSG_FATTO, MSG_MONITOR, MSG_SCEGLI, MSG_SCHERMO, MSG_VAI, incornicia_aiuto,
};

/// Immagini al secondo dichiarate al codificatore. Il ritmo vero lo dà la rete.
const FPS: u32 = 30;
/// Banda minima e massima accettate dalla rete, in bit al secondo.
const BANDA: std::ops::RangeInclusive<u32> = 100_000..=50_000_000;

/// Ordine della rete alla cattura.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ordine {
    /// Un'immagine, con la banda di adesso.
    Vai {
        /// Immagine intera, non solo ciò che è cambiato.
        intera: bool,
        /// Bit al secondo per il video.
        banda: u32,
        /// Byte che la linea porta adesso.
        spazio: u32,
    },
    /// Cambiare schermo.
    Scegli(u32),
}

/// Legge un ordine. `None`: il messaggio non è per la cattura, o non è valido.
pub fn ordine_da_tubo(tipo: u8, dati: &[u8]) -> Option<Ordine> {
    match (tipo, dati) {
        (MSG_VAI, [i, b @ ..]) if *i < 2 => {
            let (banda, spazio) = b.split_at_checked(4)?;
            Some(Ordine::Vai {
                intera: *i == 1,
                banda: u32::from_le_bytes(banda.try_into().ok()?)
                    .clamp(*BANDA.start(), *BANDA.end()),
                spazio: u32::from_le_bytes(spazio.try_into().ok()?),
            })
        }
        (MSG_SCEGLI, b) => Some(Ordine::Scegli(u32::from_le_bytes(b.try_into().ok()?))),
        _ => None,
    }
}

/// Dati di [`Ordine::Vai`] da incorniciare con `MSG_VAI`.
pub fn vai(intera: bool, banda: u32, spazio: usize) -> Vec<u8> {
    let mut v = vec![u8::from(intera)];
    v.extend_from_slice(&banda.to_le_bytes());
    v.extend_from_slice(&u32::try_from(spazio).unwrap_or(u32::MAX).to_le_bytes());
    v
}

/// Ciò che la cattura consegna.
#[derive(Debug)]
pub enum Prodotto {
    /// Byte già incorniciati per il tubo.
    Byte(Vec<u8>),
    /// Schermo in uso, per portare il mouse nel posto giusto.
    Monitor(MonitorInfo),
}

/// Serve gli ordini finché la rete resta collegata.
pub fn cattura(src: &mut dyn FrameSource, ordini: &Receiver<Ordine>, tx: &Sender<Prodotto>) {
    let mut enc = Encoder::video(FPS, 1_500_000);
    let mut elenco = Vec::new();
    let mut in_uso = None;
    loop {
        let ordine = match ordini.recv_timeout(Duration::from_millis(500)) {
            Ok(o) => Some(o),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        if let Some(Ordine::Scegli(id)) = ordine {
            let _ = src.select(id);
        }
        let adesso = src.monitors();
        // Lo schermo in uso è stato staccato: si passa al primo.
        if !adesso.iter().any(|m| m.id == src.current())
            && let Some(primo) = adesso.first()
        {
            let _ = src.select(primo.id);
        }
        if adesso != elenco || in_uso != Some(src.current()) {
            enc.reset();
            in_uso = Some(src.current());
            if let Some(m) = adesso.iter().find(|m| m.id == src.current())
                && tx.send(Prodotto::Monitor(m.clone())).is_err()
            {
                return;
            }
            if !manda(
                tx,
                MSG_MONITOR,
                &ScreenCtrl::Monitors(adesso.clone()).to_bytes(),
            ) {
                return;
            }
            elenco = adesso;
        }
        let Some(Ordine::Vai {
            intera,
            banda,
            spazio,
        }) = ordine
        else {
            continue;
        };
        if intera {
            enc.reset();
        }
        enc.set_bitrate(banda);
        enc.set_spazio(spazio as usize);
        // Un'immagine non riuscita non ferma il video: la rete ne chiede un'altra.
        let nuova = src.capture_nuova();
        enc.set_puntatore(src.cursor());
        let msgs = nuova.and_then(|f| match f {
            Some(f) => enc.encode(f),
            None => enc.continua(),
        });
        for m in msgs.unwrap_or_default() {
            if !manda(tx, MSG_SCHERMO, &m) {
                return;
            }
        }
        if !manda(tx, MSG_FATTO, &[]) {
            return;
        }
    }
}

fn manda(tx: &Sender<Prodotto>, tipo: u8, dati: &[u8]) -> bool {
    match incornicia_aiuto(tipo, dati) {
        Ok(b) => tx.send(Prodotto::Byte(b)).is_ok(),
        // Troppo grande per il tubo: si salta, il collegamento resta.
        Err(_) => true,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use ters_industry_screen::{Decoder, SyntheticSource};
    use ters_industry_sessione_nt::AssemblaTubo;

    #[test]
    fn ordini_validi_e_no() {
        assert_eq!(
            ordine_da_tubo(MSG_VAI, &vai(true, 2_000_000, 70_000)),
            Some(Ordine::Vai {
                intera: true,
                banda: 2_000_000,
                spazio: 70_000
            })
        );
        assert_eq!(
            ordine_da_tubo(MSG_VAI, &vai(false, 0, 0)),
            Some(Ordine::Vai {
                intera: false,
                banda: 100_000,
                spazio: 0
            })
        );
        assert_eq!(ordine_da_tubo(MSG_VAI, &[2, 0, 0, 0, 0]), None);
        assert_eq!(ordine_da_tubo(MSG_VAI, &[1, 0]), None);
        assert_eq!(
            ordine_da_tubo(MSG_SCEGLI, &1u32.to_le_bytes()),
            Some(Ordine::Scegli(1))
        );
        assert_eq!(ordine_da_tubo(MSG_SCEGLI, b"abcde"), None);
        assert_eq!(ordine_da_tubo(MSG_SCHERMO, b""), None);
    }

    /// Un'immagine per ogni ordine, mai di più, e il cambio di schermo si annuncia.
    #[test]
    fn una_immagine_per_ordine() {
        let (o_tx, o_rx) = mpsc::channel();
        let (p_tx, p_rx) = mpsc::channel();
        let t = std::thread::spawn(move || {
            let mut src = SyntheticSource::new(320, 200);
            cattura(&mut src, &o_rx, &p_tx);
        });
        let mut asm = AssemblaTubo::aiuto();
        let mut dec = Decoder::new();
        let mut giro = |ordine| {
            o_tx.send(ordine).unwrap();
            let (mut schermi, mut monitor) = (0, 0);
            loop {
                match p_rx.recv_timeout(Duration::from_secs(5)).unwrap() {
                    Prodotto::Monitor(m) => assert!(m.width > 0),
                    Prodotto::Byte(b) => asm.push(&b),
                }
                while let Some((tipo, dati)) = asm.prossimo().unwrap() {
                    match tipo {
                        MSG_MONITOR => {
                            assert!(matches!(
                                ScreenCtrl::from_bytes(&dati),
                                Some(ScreenCtrl::Monitors(v)) if !v.is_empty()
                            ));
                            monitor += 1;
                        }
                        MSG_SCHERMO => {
                            dec.apply(&dati).unwrap();
                            schermi += 1;
                        }
                        MSG_FATTO => return (schermi, monitor),
                        t => assert_eq!(t, MSG_FATTO),
                    }
                }
            }
        };
        let vai = Ordine::Vai {
            intera: true,
            banda: 1_000_000,
            spazio: 100_000,
        };
        let (s, m) = giro(vai);
        assert!(s > 0 && m == 1);
        let (_, m) = giro(vai);
        assert_eq!(m, 0);
        std::thread::sleep(Duration::from_millis(700));
        assert!(p_rx.try_recv().is_err(), "nessuna immagine senza ordine");
        assert!(dec.frame().is_some());
        drop(o_tx);
        t.join().unwrap();
    }
}
