//! Microfono e altoparlante del tecnico per il cellulare del cliente.
//!
//! Il telefono parla G.711 a 8 kHz mono: qui si converte da e verso la
//! frequenza della scheda audio con un ricampionamento lineare (voce, non
//! musica). Consigliata la cuffia: il PC del tecnico non cancella l'eco.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, StreamConfig};
use tokio::sync::mpsc;

/// Frequenza dell'audio del telefono.
pub const FREQUENZA: u32 = irss_phone::g711::FREQUENZA;
/// Campioni in un pacchetto (20 ms).
const BLOCCO: usize = irss_phone::g711::CAMPIONI_20MS;
/// Ritardo massimo dell'altoparlante: oltre, si scarta il più vecchio.
const MAX_CODA: usize = FREQUENZA as usize * 3 / 10;
/// Riserva prima di cominciare a suonare (contro i salti della rete).
const RISERVA: usize = FREQUENZA as usize * 6 / 100;

/// Ricampionamento lineare da una frequenza a un'altra, a pezzi.
#[derive(Debug, Clone)]
pub struct Ricampiona {
    passo: f64,
    pos: f64,
    prec: f32,
}

impl Ricampiona {
    /// Da `da` Hz ad `a` Hz.
    pub fn new(da: u32, a: u32) -> Self {
        Ricampiona {
            passo: f64::from(da.max(1)) / f64::from(a.max(1)),
            pos: 0.0,
            prec: 0.0,
        }
    }

    /// Converte un pezzo; lo stato passa al pezzo dopo senza scatti.
    pub fn pezzo(&mut self, ingresso: &[f32], uscita: &mut Vec<f32>) {
        // `pos` è la posizione nel pezzo, dove -1 è l'ultimo campione del
        // pezzo precedente (`prec`).
        let n = ingresso.len() as f64;
        while self.pos < n - 1.0 {
            let i = self.pos.floor();
            let f = (self.pos - i) as f32;
            let a = if i < 0.0 {
                self.prec
            } else {
                ingresso[i as usize]
            };
            let b = ingresso[(i + 1.0) as usize];
            uscita.push(a + (b - a) * f);
            self.pos += self.passo;
        }
        if let Some(&u) = ingresso.last() {
            self.prec = u;
            self.pos -= n;
        }
    }
}

/// Coda dell'altoparlante (8 kHz), riempita dalle notizie del telefono.
#[derive(Debug, Default)]
struct Coda {
    campioni: VecDeque<i16>,
    suona: bool,
}

/// Microfono e altoparlante aperti. Si chiudono quando si lascia cadere.
pub struct Audio {
    _ingresso: Option<cpal::Stream>,
    _uscita: Option<cpal::Stream>,
    coda: Arc<Mutex<Coda>>,
    muto: Arc<AtomicBool>,
    /// Il microfono è aperto.
    pub microfono: bool,
    /// Problemi da mostrare al tecnico (dispositivo mancante...).
    pub avvisi: Vec<String>,
}

impl std::fmt::Debug for Audio {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Audio")
            .field("avvisi", &self.avvisi)
            .finish_non_exhaustive()
    }
}

impl Audio {
    /// Apre i dispositivi predefiniti. Se uno manca, l'altro funziona lo
    /// stesso e il problema finisce in `avvisi`.
    pub fn apri(microfono: mpsc::Sender<Vec<i16>>) -> Self {
        let host = cpal::default_host();
        let coda = Arc::new(Mutex::new(Coda::default()));
        let muto = Arc::new(AtomicBool::new(false));
        let mut avvisi = Vec::new();
        let ingresso = match host.default_input_device() {
            Some(d) => match apri_ingresso(&d, microfono, muto.clone()) {
                Ok(s) => Some(s),
                Err(e) => {
                    avvisi.push(format!("Microfono non disponibile: {e}"));
                    None
                }
            },
            None => {
                avvisi.push("Nessun microfono su questo PC.".into());
                None
            }
        };
        let uscita = match host.default_output_device() {
            Some(d) => match apri_uscita(&d, coda.clone()) {
                Ok(s) => Some(s),
                Err(e) => {
                    avvisi.push(format!("Altoparlante non disponibile: {e}"));
                    None
                }
            },
            None => {
                avvisi.push("Nessun altoparlante su questo PC.".into());
                None
            }
        };
        Audio {
            microfono: ingresso.is_some(),
            _ingresso: ingresso,
            _uscita: uscita,
            coda,
            muto,
            avvisi,
        }
    }

    /// Audio arrivato dal telefono.
    pub fn suona(&self, pcm: &[i16]) {
        if let Ok(mut c) = self.coda.lock() {
            accoda(&mut c, pcm);
        }
    }

    /// Spegne o riaccende il microfono del tecnico.
    pub fn imposta_muto(&self, muto: bool) {
        self.muto.store(muto, Ordering::Relaxed);
    }

    /// Microfono spento?
    pub fn muto(&self) -> bool {
        self.muto.load(Ordering::Relaxed)
    }
}

fn accoda(c: &mut Coda, pcm: &[i16]) {
    c.campioni.extend(pcm.iter().copied());
    while c.campioni.len() > MAX_CODA {
        c.campioni.pop_front();
    }
    if c.campioni.len() >= RISERVA {
        c.suona = true;
    }
}

/// Riempie `n` campioni a 8 kHz per l'altoparlante; silenzio se la coda è
/// vuota (e allora si aspetta di nuovo la riserva).
fn preleva(c: &mut Coda, n: usize, uscita: &mut Vec<f32>) {
    for _ in 0..n {
        let v = if c.suona {
            c.campioni.pop_front()
        } else {
            None
        };
        match v {
            Some(s) => uscita.push(f32::from(s) / 32768.0),
            None => {
                c.suona = false;
                uscita.push(0.0);
            }
        }
    }
}

fn errore(e: cpal::Error) {
    eprintln!("audio del cellulare: {e}");
}

fn apri_ingresso(
    d: &cpal::Device,
    microfono: mpsc::Sender<Vec<i16>>,
    muto: Arc<AtomicBool>,
) -> Result<cpal::Stream, String> {
    let c = d.default_input_config().map_err(|e| e.to_string())?;
    let formato = c.sample_format();
    let cfg = c.config();
    let s = match formato {
        SampleFormat::F32 => ingresso::<f32>(d, cfg, microfono, muto),
        SampleFormat::I16 => ingresso::<i16>(d, cfg, microfono, muto),
        SampleFormat::I32 => ingresso::<i32>(d, cfg, microfono, muto),
        SampleFormat::U16 => ingresso::<u16>(d, cfg, microfono, muto),
        f => return Err(format!("formato {f} non gestito")),
    }?;
    s.play().map_err(|e| e.to_string())?;
    Ok(s)
}

fn ingresso<T>(
    d: &cpal::Device,
    cfg: StreamConfig,
    microfono: mpsc::Sender<Vec<i16>>,
    muto: Arc<AtomicBool>,
) -> Result<cpal::Stream, String>
where
    T: SizedSample + Send + 'static,
    f32: FromSample<T>,
{
    let canali = usize::from(cfg.channels.max(1));
    let mut rc = Ricampiona::new(cfg.sample_rate, FREQUENZA);
    let mut mono = Vec::new();
    let mut otto = Vec::new();
    let mut blocco: Vec<i16> = Vec::with_capacity(BLOCCO);
    d.build_input_stream(
        cfg,
        move |dati: &[T], _: &cpal::InputCallbackInfo| {
            let spento = muto.load(Ordering::Relaxed);
            mono.clear();
            mono.extend(
                dati.chunks(canali)
                    .map(|f| f.iter().map(|s| s.to_sample::<f32>()).sum::<f32>() / canali as f32),
            );
            otto.clear();
            rc.pezzo(&mono, &mut otto);
            for &v in &otto {
                let s = if spento {
                    0
                } else {
                    (v.clamp(-1.0, 1.0) * 32767.0) as i16
                };
                blocco.push(s);
                if blocco.len() == BLOCCO {
                    // Se la rete è indietro il blocco si perde: meglio di un ritardo.
                    let _ = microfono
                        .try_send(std::mem::replace(&mut blocco, Vec::with_capacity(BLOCCO)));
                }
            }
        },
        errore,
        None,
    )
    .map_err(|e| e.to_string())
}

fn apri_uscita(d: &cpal::Device, coda: Arc<Mutex<Coda>>) -> Result<cpal::Stream, String> {
    let c = d.default_output_config().map_err(|e| e.to_string())?;
    let formato = c.sample_format();
    let cfg = c.config();
    let s = match formato {
        SampleFormat::F32 => uscita::<f32>(d, cfg, coda),
        SampleFormat::I16 => uscita::<i16>(d, cfg, coda),
        SampleFormat::I32 => uscita::<i32>(d, cfg, coda),
        SampleFormat::U16 => uscita::<u16>(d, cfg, coda),
        f => return Err(format!("formato {f} non gestito")),
    }?;
    s.play().map_err(|e| e.to_string())?;
    Ok(s)
}

fn uscita<T>(
    d: &cpal::Device,
    cfg: StreamConfig,
    coda: Arc<Mutex<Coda>>,
) -> Result<cpal::Stream, String>
where
    T: SizedSample + FromSample<f32> + Send + 'static,
{
    let canali = usize::from(cfg.channels.max(1));
    let freq = cfg.sample_rate.max(1);
    let mut rc = Ricampiona::new(FREQUENZA, freq);
    let mut otto = Vec::new();
    let mut pronti: VecDeque<f32> = VecDeque::new();
    let mut nuovi = Vec::new();
    d.build_output_stream(
        cfg,
        move |dati: &mut [T], _: &cpal::OutputCallbackInfo| {
            let servono = dati.len() / canali;
            while pronti.len() < servono {
                // Quanti campioni a 8 kHz servono per i fotogrammi mancanti.
                let mancano = servono - pronti.len();
                let n = (mancano as u64 * u64::from(FREQUENZA) / u64::from(freq)) as usize + 2;
                otto.clear();
                match coda.lock() {
                    Ok(mut c) => preleva(&mut c, n, &mut otto),
                    Err(_) => otto.resize(n, 0.0),
                }
                nuovi.clear();
                rc.pezzo(&otto, &mut nuovi);
                pronti.extend(nuovi.iter().copied());
            }
            for f in dati.chunks_mut(canali) {
                let v = pronti.pop_front().unwrap_or(0.0);
                for s in f {
                    *s = T::from_sample(v);
                }
            }
        },
        errore,
        None,
    )
    .map_err(|e| e.to_string())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn da_48_a_8_khz_a_pezzi_senza_perdere_campioni() {
        let mut rc = Ricampiona::new(48_000, 8_000);
        let mut out = Vec::new();
        // Un secondo in pezzi di lunghezza diversa.
        let tono: Vec<f32> = (0..48_000)
            .map(|i| (i as f32 * 440.0 * std::f32::consts::TAU / 48_000.0).sin())
            .collect();
        for pezzo in tono.chunks(441) {
            rc.pezzo(pezzo, &mut out);
        }
        assert!((out.len() as i64 - 8_000).abs() <= 2, "{}", out.len());
        // Lo stesso tono a 8 kHz.
        for (i, v) in out.iter().enumerate().take(7_990) {
            let atteso = (i as f32 * 440.0 * std::f32::consts::TAU / 8_000.0).sin();
            assert!((v - atteso).abs() < 0.02, "{i}: {v} {atteso}");
        }
    }

    #[test]
    fn da_8_a_44_1_khz() {
        let mut rc = Ricampiona::new(8_000, 44_100);
        let mut out = Vec::new();
        for _ in 0..50 {
            rc.pezzo(&[0.5; 160], &mut out);
        }
        assert!((out.len() as i64 - 44_100).abs() <= 6, "{}", out.len());
        assert!(out.iter().all(|v| (v - 0.5).abs() < 1e-6 || *v == 0.0));
    }

    #[test]
    fn coda_con_riserva_e_ritardo_massimo() {
        let mut c = Coda::default();
        let mut out = Vec::new();
        accoda(&mut c, &[1000; 160]);
        preleva(&mut c, 10, &mut out);
        assert!(
            out.iter().all(|v| *v == 0.0),
            "prima della riserva: silenzio"
        );
        accoda(&mut c, &[1000; 400]);
        out.clear();
        preleva(&mut c, 10, &mut out);
        assert!(out.iter().all(|v| *v > 0.0));
        for _ in 0..100 {
            accoda(&mut c, &[1; 160]);
        }
        assert_eq!(c.campioni.len(), MAX_CODA);
    }
}
