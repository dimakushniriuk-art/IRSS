//! Collegamento con l'aiuto: immagini su richiesta, copiate a ogni tecnico, e
//! comandi già controllati.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TryRecvError, sync_channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use ters_industry_input::InputEvent;
use ters_industry_screen::ScreenCtrl;
use ters_industry_sessione_nt::{
    AssemblaTubo, MSG_COMANDO, MSG_FATTO, MSG_LASCIA, MSG_MONITOR, MSG_SCEGLI, MSG_SCHERMO,
    MSG_VAI, comando_aiuto_ok, incornicia_aiuto,
};
use ters_industry_transport::tubo::Sessione;
use ters_industry_transport::{Flow, Outgoing};
use tokio::sync::mpsc;

/// Tempo minimo tra due immagini: 15 al secondo.
const PASSO: Duration = Duration::from_millis(33);
/// Un aiuto che non risponde per questo tempo si lascia: ne parte un altro.
const MUTO: Duration = Duration::from_secs(10);
/// Un invitato non fa ripartire il video di tutti più spesso di così.
const CALMA: Duration = Duration::from_secs(1);
/// Comandi tenuti se l'aiuto non legge.
const COMANDI: usize = 1024;

/// Un tubo a byte. Vero su Windows, in memoria nelle prove.
pub trait Tubo {
    /// Byte pronti. `Ok(0)`: niente per ora. `Err`: l'altro capo ha chiuso.
    fn leggi(&mut self, buf: &mut [u8]) -> Result<usize, String>;
    /// Scrive tutto.
    fn scrivi(&mut self, b: &[u8]) -> Result<(), String>;
}

struct Posto {
    out: mpsc::Sender<Outgoing>,
    flow: Flow,
    /// Vero dopo la prima immagine su questo collegamento.
    visto: bool,
    /// Falso mentre il tecnico si ricollega.
    vivo: bool,
}

#[derive(Default)]
struct Stato {
    primo: Option<Sessione>,
    posti: BTreeMap<Sessione, Posto>,
    monitor: Option<Vec<u8>>,
    scelto: Option<u32>,
    ultima_intera: Option<Instant>,
}

/// Schermo e comandi, condivisi tra le sessioni e il filo dell'aiuto.
#[derive(Clone)]
pub struct Schermo {
    stato: Arc<Mutex<Stato>>,
    comandi: Arc<Mutex<Option<SyncSender<Vec<u8>>>>>,
    video: Arc<AtomicBool>,
    intera: Arc<AtomicBool>,
    /// L'assistenza è finita: il filo dell'aiuto esce.
    finito: Arc<AtomicBool>,
}

impl Default for Schermo {
    fn default() -> Self {
        Self {
            stato: Arc::default(),
            comandi: Arc::default(),
            video: Arc::new(AtomicBool::new(true)),
            intera: Arc::default(),
            finito: Arc::default(),
        }
    }
}

impl Schermo {
    fn stato(&self) -> MutexGuard<'_, Stato> {
        self.stato.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Un tecnico in più. `primo`: il ritmo del video lo dà la sua rete.
    pub fn entra(&self, id: Sessione, out: mpsc::Sender<Outgoing>, flow: Flow, primo: bool) {
        let mut s = self.stato();
        if primo {
            s.primo = Some(id);
        }
        // L'elenco degli schermi serve anche a chi entra dopo.
        if let Some(m) = &s.monitor {
            let _ = out.try_send(Outgoing::Ctrl(m.clone()));
        }
        s.posti.insert(
            id,
            Posto {
                out,
                flow,
                visto: false,
                vivo: true,
            },
        );
        self.intera.store(true, Ordering::Relaxed);
    }

    /// Il tecnico è uscito.
    pub fn esce(&self, id: &Sessione) {
        self.stato().posti.remove(id);
    }

    /// Collegamento perso o ripreso: dopo una ripresa i comandi aspettano di
    /// nuovo la prima immagine.
    pub fn vivo(&self, id: &Sessione, vivo: bool) {
        let mut s = self.stato();
        let monitor = s.monitor.clone();
        if let Some(p) = s.posti.get_mut(id) {
            p.vivo = vivo;
            p.visto = false;
            if vivo && let Some(m) = monitor {
                let _ = p.out.try_send(Outgoing::Ctrl(m));
            }
        }
        self.intera.store(true, Ordering::Relaxed);
    }

    /// Vero se questo tecnico vede già lo schermo di adesso.
    pub fn visto(&self, id: &Sessione) -> bool {
        self.stato().posti.get(id).is_some_and(|p| p.visto)
    }

    /// Accende o ferma il video. Riaccendendolo si riparte da un'immagine intera.
    pub fn video(&self, acceso: bool) {
        if acceso && !self.video.swap(true, Ordering::Relaxed) {
            self.intera.store(true, Ordering::Relaxed);
        } else if !acceso {
            self.video.store(false, Ordering::Relaxed);
        }
    }

    /// Serve un'immagine intera.
    pub fn intera(&self, subito: bool) {
        let mut s = self.stato();
        if !subito && s.ultima_intera.is_some_and(|t| t.elapsed() < CALMA) {
            return;
        }
        s.ultima_intera = Some(Instant::now());
        self.intera.store(true, Ordering::Relaxed);
    }

    /// Il tecnico sceglie uno schermo.
    pub fn scegli(&self, id: u32) {
        self.stato().scelto = Some(id);
    }

    /// Comando già ammesso dal filtro della rete.
    pub fn comando(&self, ev: &InputEvent) {
        let b = ev.to_bytes();
        if comando_aiuto_ok(MSG_COMANDO, &b) {
            self.accoda(MSG_COMANDO, &b);
        }
    }

    /// Alza tutto ciò che il tecnico teneva premuto.
    pub fn lascia(&self) {
        self.accoda(MSG_LASCIA, &[]);
    }

    fn accoda(&self, tipo: u8, dati: &[u8]) {
        let Ok(f) = incornicia_aiuto(tipo, dati) else {
            return;
        };
        let mut g = self.comandi.lock().unwrap_or_else(|e| e.into_inner());
        // Perdere un rilascio lascerebbe un tasto premuto: se la coda è piena si
        // chiude il collegamento con l'aiuto, che rilascia tutto, e se ne apre un altro.
        if g.as_ref().is_some_and(|tx| tx.try_send(f).is_err()) {
            *g = None;
        }
    }

    /// Fine dell'assistenza.
    pub fn finisci(&self) {
        self.finito.store(true, Ordering::Relaxed);
        *self.comandi.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }

    /// Vero se l'assistenza è finita.
    pub fn finito(&self) -> bool {
        self.finito.load(Ordering::Relaxed)
    }

    /// Chi dà il ritmo: il primo tecnico, o un altro se manca.
    fn guida(&self) -> Option<Flow> {
        let s = self.stato();
        s.primo
            .and_then(|p| s.posti.get(&p))
            .filter(|p| p.vivo)
            .or_else(|| s.posti.values().find(|p| p.vivo))
            .map(|p| p.flow.clone())
    }

    fn distribuisci(&self, m: &Outgoing) {
        let schermo = matches!(m, Outgoing::Screen(_));
        let mut s = self.stato();
        let primo = s.primo;
        let mut attesa = None;
        let mut indietro = false;
        for (id, p) in s.posti.iter_mut().filter(|(_, p)| p.vivo) {
            if let Outgoing::Screen(b) = m {
                p.flow.screen_submitted(b.len());
            }
            match p.out.try_send(m.clone()) {
                Ok(()) => p.visto |= schermo,
                Err(mpsc::error::TrySendError::Full(m)) if primo == Some(*id) => {
                    attesa = Some((*id, p.out.clone(), m));
                }
                Err(_) => {
                    if let Outgoing::Screen(b) = m {
                        p.flow.screen_withdrawn(b.len());
                    }
                    indietro = true;
                }
            }
        }
        drop(s);
        // Il primo tecnico ha dato lui il ritmo: per lui si aspetta, fuori dal lucchetto.
        if let Some((id, out, m)) = attesa
            && out.blocking_send(m).is_ok()
            && let Some(p) = self.stato().posti.get_mut(&id)
        {
            p.visto |= schermo;
        }
        // A chi è indietro manca un pezzo: serve un'immagine intera.
        if indietro && schermo {
            self.intera(false);
        }
    }

    /// Serve un collegamento con l'aiuto finché dura. Va chiamato da un filo suo.
    pub fn ciclo(&self, tubo: &mut dyn Tubo) -> Result<(), String> {
        let (tx, rx) = sync_channel(COMANDI);
        *self.comandi.lock().unwrap_or_else(|e| e.into_inner()) = Some(tx);
        self.intera.store(true, Ordering::Relaxed);
        let r = self.serve(tubo, &rx);
        *self.comandi.lock().unwrap_or_else(|e| e.into_inner()) = None;
        // Senza aiuto non c'è schermo: i comandi aspettano la prossima immagine.
        for p in self.stato().posti.values_mut() {
            p.visto = false;
        }
        r
    }

    fn serve(&self, tubo: &mut dyn Tubo, rx: &Receiver<Vec<u8>>) -> Result<(), String> {
        let mut asm = AssemblaTubo::aiuto();
        let mut buf = vec![0u8; 64 * 1024];
        let mut chiesta: Option<Instant> = None;
        let mut ultima: Option<Instant> = None;
        loop {
            if self.finito() {
                return Ok(());
            }
            let mut fermo = true;
            loop {
                match rx.try_recv() {
                    Ok(f) => tubo.scrivi(&f)?,
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => return Err("comandi persi".into()),
                }
                fermo = false;
            }
            let scelto = self.stato().scelto.take();
            if let Some(id) = scelto {
                manda(tubo, MSG_SCEGLI, &id.to_le_bytes())?;
                self.intera.store(true, Ordering::Relaxed);
            }
            match chiesta {
                Some(t) if t.elapsed() > MUTO => return Err("aiuto muto".into()),
                Some(_) => {}
                None if self.video.load(Ordering::Relaxed)
                    && ultima.is_none_or(|t| t.elapsed() >= PASSO) =>
                {
                    if let Some(f) = self.guida().filter(Flow::screen_ready) {
                        let intera = self.intera.swap(false, Ordering::Relaxed);
                        manda(
                            tubo,
                            MSG_VAI,
                            &ters_industry_aiuto::vai(intera, f.bitrate(), f.spazio()),
                        )?;
                        chiesta = Some(Instant::now());
                        ultima = chiesta;
                    }
                }
                None => {}
            }
            let n = tubo.leggi(&mut buf)?;
            if n > 0 {
                fermo = false;
                asm.push(&buf[..n]);
                while let Some((tipo, dati)) = asm.prossimo()? {
                    match tipo {
                        MSG_SCHERMO => self.distribuisci(&Outgoing::Screen(dati)),
                        MSG_MONITOR
                            if matches!(
                                ScreenCtrl::from_bytes(&dati),
                                Some(ScreenCtrl::Monitors(_))
                            ) =>
                        {
                            self.stato().monitor = Some(dati.clone());
                            self.distribuisci(&Outgoing::Ctrl(dati));
                        }
                        MSG_FATTO => chiesta = None,
                        _ => {}
                    }
                }
            }
            if fermo {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    }
}

fn manda(tubo: &mut dyn Tubo, tipo: u8, dati: &[u8]) -> Result<(), String> {
    tubo.scrivi(&incornicia_aiuto(tipo, dati)?)
}
