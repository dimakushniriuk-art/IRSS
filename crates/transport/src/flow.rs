//! Controllo del flusso per schermo e file, pensato per reti scarse.
//!
//! Il problema: se si scrive più di quanto la rete porta, i dati si accumulano
//! nei buffer (QUIC, relay, router) e ogni nuovo aggiornamento arriva in
//! ritardo di secondi. La soluzione: l'altro capo conferma ogni pezzo ricevuto
//! e qui si tengono «in volo» solo i byte che la rete smaltisce senza fare coda.
//!
//! - Finestra in byte: cresce finché il tempo di andata e ritorno resta vicino
//!   al minimo visto; si riduce appena sale (segno di coda).
//! - Lo schermo si cattura solo quando la finestra ha spazio: l'immagine
//!   inviata è sempre la più recente, mai una vecchia rimasta in coda.
//! - Mouse, tastiera, chat e battito non passano dalla finestra.
//! - Banda suggerita al video in base alla finestra e al ritardo.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// Pezzo massimo di schermo o file sul canale.
pub const FRAGMENT: usize = 16 * 1024;
/// Finestra iniziale.
const INITIAL_WINDOW: usize = 16 * 1024;
/// Finestra minima (un pezzo resta sempre consentito se nulla è in volo).
const MIN_WINDOW: usize = 6 * 1024;
/// Finestra massima.
const MAX_WINDOW: usize = 8 * 1024 * 1024;
/// File in attesa oltre i quali chi invia un file aspetta.
const FILE_QUEUE: usize = 4 * 1024 * 1024;
/// Per quanto tempo vale il minimo del ritardo.
const MIN_RTT_WINDOW: Duration = Duration::from_secs(10);
/// Banda del video: limiti.
const MIN_BITRATE: u32 = 100_000;
const MAX_BITRATE: u32 = 25_000_000;
/// Schermo in viaggio al massimo su datagrammi: il buffer di QUIC è il doppio.
const MAX_DATAGRAMMI: usize = 1024 * 1024;

/// Stato visibile del flusso.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FlowStats {
    /// Byte che la rete può tenere in volo.
    pub window: usize,
    /// Byte in volo adesso.
    pub inflight: usize,
    /// Ritardo minimo di andata e ritorno visto (ms).
    pub min_rtt_ms: u64,
    /// Ultimo ritardo misurato (ms).
    pub last_rtt_ms: u64,
    /// Banda consegnata, media recente (bit/s).
    pub delivered_bps: u64,
    /// Banda suggerita al video (bit/s).
    pub bitrate: u32,
}

#[derive(Debug)]
struct State {
    window: usize,
    inflight: usize,
    sent: VecDeque<(usize, Instant)>,
    acked: u64,
    rtts: VecDeque<(Instant, Duration)>,
    last_rtt: Duration,
    last_cut: Option<Instant>,
    rate_bytes: usize,
    rate_since: Instant,
    delivered_bps: f64,
    screen_queued: usize,
    file_queued: usize,
    closed: bool,
    /// Schermo su datagrammi: non si aspetta la conferma di ogni immagine.
    unpaced_screen: bool,
    /// Byte di schermo partiti su datagrammi e non ancora confermati.
    dgram_sent: VecDeque<(usize, Instant)>,
}

/// Maniglia condivisa del flusso di una sessione.
#[derive(Debug, Clone)]
pub struct Flow(Arc<Mutex<State>>);

impl Default for Flow {
    fn default() -> Self {
        Self::new()
    }
}

impl Flow {
    /// Nuovo flusso per una sessione.
    pub fn new() -> Self {
        Flow(Arc::new(Mutex::new(State {
            window: INITIAL_WINDOW,
            inflight: 0,
            sent: VecDeque::new(),
            acked: 0,
            rtts: VecDeque::new(),
            last_rtt: Duration::ZERO,
            last_cut: None,
            rate_bytes: 0,
            rate_since: Instant::now(),
            delivered_bps: 0.0,
            screen_queued: 0,
            file_queued: 0,
            closed: false,
            unpaced_screen: false,
            dgram_sent: VecDeque::new(),
        })))
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        // Un panico altrove non deve fermare la sessione: si usa lo stato com'è.
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// C'è spazio per una nuova immagine dello schermo?
    pub fn screen_ready(&self) -> bool {
        let s = self.lock();
        !s.closed && posto(&s) >= s.window / 4
    }

    /// Byte di schermo che possono partire adesso senza fare coda.
    pub fn spazio(&self) -> usize {
        posto(&self.lock())
    }

    /// Un canale nuovo sulla stessa sessione: l'altro capo riparte a contare
    /// le conferme da uno e quel che era in volo o in coda è perso. Senza
    /// azzerare, dopo una riconnessione le conferme non tornano più e l'invio
    /// si ferma per sempre.
    pub(crate) fn start_channel(&self, unpaced_screen: bool) {
        let mut s = self.lock();
        s.window = INITIAL_WINDOW;
        s.inflight = 0;
        s.sent.clear();
        s.acked = 0;
        s.rtts.clear();
        s.last_cut = None;
        s.rate_bytes = 0;
        s.rate_since = Instant::now();
        s.delivered_bps = 0.0;
        s.screen_queued = 0;
        s.file_queued = 0;
        s.unpaced_screen = unpaced_screen;
        s.dgram_sent.clear();
    }

    /// Schermo su datagrammi: la cattura non aspetta le conferme del flusso.
    pub fn set_unpaced_screen(&self, on: bool) {
        self.lock().unpaced_screen = on;
    }

    /// Chi cattura lo schermo segnala subito un'immagine consegnata alla
    /// sessione, così non ne cattura un'altra prima che parta.
    pub fn screen_submitted(&self, bytes: usize) {
        self.lock().screen_queued += bytes.max(1);
    }

    /// Un'immagine segnalata con [`Flow::screen_submitted`] non partirà più.
    pub fn screen_withdrawn(&self, bytes: usize) {
        let mut s = self.lock();
        s.screen_queued = s.screen_queued.saturating_sub(bytes.max(1));
    }

    /// Attende spazio per un altro pezzo di file. `false` se la sessione è chiusa.
    pub fn wait_file_room(&self) -> bool {
        loop {
            {
                let s = self.lock();
                if s.closed {
                    return false;
                }
                if s.file_queued < FILE_QUEUE {
                    return true;
                }
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// C'è posto adesso per un altro pezzo di file?
    pub fn file_room(&self) -> bool {
        let s = self.lock();
        !s.closed && s.file_queued < FILE_QUEUE
    }

    /// Sessione chiusa?
    pub fn is_closed(&self) -> bool {
        self.lock().closed
    }

    /// Banda suggerita al video (bit/s).
    pub fn bitrate(&self) -> u32 {
        bitrate(&self.lock())
    }

    /// Stato attuale.
    pub fn stats(&self) -> FlowStats {
        let s = self.lock();
        FlowStats {
            window: s.window,
            inflight: s.inflight,
            min_rtt_ms: min_rtt(&s).map_or(0, |d| d.as_millis() as u64),
            last_rtt_ms: s.last_rtt.as_millis() as u64,
            delivered_bps: s.delivered_bps as u64,
            bitrate: bitrate(&s),
        }
    }

    pub(crate) fn can_send(&self) -> bool {
        let s = self.lock();
        // Lo schermo su datagrammi passa prima: qui va solo ciò che avanza.
        s.inflight + in_viaggio(&s) < s.window || s.inflight == 0
    }

    pub(crate) fn on_send(&self, bytes: usize) {
        let mut s = self.lock();
        s.inflight += bytes;
        s.sent.push_back((bytes, Instant::now()));
    }

    /// Un'immagine di schermo è partita su datagrammi. Non entra nella
    /// finestra del flusso: serve solo a misurare banda e ritardo.
    pub(crate) fn on_datagram_sent(&self, bytes: usize) {
        let mut s = self.lock();
        while s
            .dgram_sent
            .front()
            .is_some_and(|(_, t)| t.elapsed() >= CONFERMA_MAX)
        {
            s.dgram_sent.pop_front();
        }
        s.screen_queued = s.screen_queued.saturating_sub(bytes.max(1));
        s.dgram_sent.push_back((bytes.max(1), Instant::now()));
    }

    /// L'altro capo ha ricevuto `bytes` di schermo dai datagrammi.
    pub(crate) fn on_datagram_rx(&self, mut bytes: usize) {
        if bytes == 0 {
            return;
        }
        let now = Instant::now();
        let mut s = self.lock();
        // Usata per metà: si sta davvero provando quanto porta la linea.
        let was_full = in_viaggio(&s) * 2 >= s.window;
        let mut acked_bytes = 0;
        let mut sample = None;
        while bytes > 0 {
            let Some((b, t)) = s.dgram_sent.pop_front() else {
                break;
            };
            bytes = bytes.saturating_sub(b);
            acked_bytes += b;
            sample = Some(now.saturating_duration_since(t));
        }
        if acked_bytes == 0 {
            return;
        }
        note_delivery(&mut s, now, acked_bytes, sample);
        if let Some(rtt) = sample {
            regola(&mut s, now, acked_bytes, rtt, was_full, MAX_DATAGRAMMI);
        }
    }

    pub(crate) fn set_queued(&self, screen: usize, file: usize) {
        let mut s = self.lock();
        // Su datagrammi non c'è una coda qui: conta ciò che è stato consegnato
        // e non è ancora partito.
        if !s.unpaced_screen {
            s.screen_queued = screen;
        }
        s.file_queued = file;
    }

    /// Chiude il flusso (fine sessione).
    pub fn close(&self) {
        self.lock().closed = true;
    }

    /// Dopo una caduta di rete: la stessa sessione può riprendere.
    pub fn resume(&self) {
        self.start_channel(false);
        self.lock().closed = false;
    }

    /// L'altro capo ha ricevuto `count` pezzi in tutto.
    pub(crate) fn on_ack(&self, count: u64) {
        let now = Instant::now();
        let mut s = self.lock();
        let was_full = s.inflight * 2 >= s.window;
        let mut acked_bytes = 0;
        let mut sample = None;
        while s.acked < count {
            let Some((b, t)) = s.sent.pop_front() else {
                break;
            };
            s.acked += 1;
            acked_bytes += b;
            sample = Some(now.saturating_duration_since(t));
        }
        if acked_bytes == 0 {
            return;
        }
        s.inflight = s.inflight.saturating_sub(acked_bytes);
        note_delivery(&mut s, now, acked_bytes, sample);
        let Some(rtt) = sample else { return };
        regola(&mut s, now, acked_bytes, rtt, was_full, MAX_WINDOW);
    }
}

/// Allarga la finestra se la linea non fa coda, la stringe se la fa.
fn regola(
    s: &mut State,
    now: Instant,
    acked_bytes: usize,
    rtt: Duration,
    was_full: bool,
    massima: usize,
) {
    let base = min_rtt(s).unwrap_or(rtt);
    if rtt <= base + target(base) {
        // Nessuna coda: si cresce, ma solo se la finestra era davvero usata.
        if was_full {
            s.window = (s.window + acked_bytes).min(massima);
        }
    } else if s
        .last_cut
        .is_none_or(|t| now.duration_since(t) >= base.max(Duration::from_millis(20)))
    {
        // Coda: si riduce, al massimo una volta per giro.
        s.window = (s.window * 4 / 5).max(MIN_WINDOW);
        s.last_cut = Some(now);
    }
}

/// Un'immagine non confermata da così tanto è persa e non conta più.
const CONFERMA_MAX: Duration = Duration::from_secs(3);

/// Schermo partito su datagrammi e non ancora confermato.
fn in_viaggio(s: &State) -> usize {
    s.dgram_sent
        .iter()
        .filter(|(_, t)| t.elapsed() < CONFERMA_MAX)
        .map(|(b, _)| *b)
        .sum()
}

/// Quanto schermo può ancora partire. Oltre si allunga solo la coda e il
/// tecnico vede il passato.
fn posto(s: &State) -> usize {
    let volo = if s.unpaced_screen {
        in_viaggio(s) + s.screen_queued
    } else if s.screen_queued > 0 {
        return 0;
    } else {
        s.inflight
    };
    if volo == 0 {
        s.window
    } else {
        s.window.saturating_sub(volo)
    }
}

/// Ritardo in più tollerato prima di considerarlo coda.
fn target(base: Duration) -> Duration {
    Duration::from_millis(40) + base / 4
}

fn min_rtt(s: &State) -> Option<Duration> {
    s.rtts.iter().map(|(_, r)| *r).min()
}

/// Banda di partenza, prima di ogni misura: bassa, perché la prima immagine
/// arrivi presto anche su una rete lenta; sale da sola in pochi secondi.
const START_BITRATE: u32 = 300_000;

fn bitrate(s: &State) -> u32 {
    let Some(base) = min_rtt(s) else {
        return START_BITRATE;
    };
    let capacity = s.window as f64 * 8.0 / (base + target(base)).as_secs_f64();
    // La finestra cresce solo quando è stata riempita senza fare coda, quindi è
    // banda provata. Non conta quanto è passato di recente: uno schermo fermo
    // non manda nulla, e la linea non per questo è peggiorata.
    ((capacity * 0.75) as u32).clamp(MIN_BITRATE, MAX_BITRATE)
}

/// Aggiorna banda consegnata e ritardo dopo byte arrivati all'altro capo.
fn note_delivery(s: &mut State, now: Instant, acked_bytes: usize, sample: Option<Duration>) {
    s.rate_bytes += acked_bytes;
    let el = now.saturating_duration_since(s.rate_since);
    if el >= Duration::from_millis(250) {
        let r = s.rate_bytes as f64 * 8.0 / el.as_secs_f64();
        s.delivered_bps = if s.delivered_bps == 0.0 {
            r
        } else {
            0.7 * s.delivered_bps + 0.3 * r
        };
        s.rate_bytes = 0;
        s.rate_since = now;
    }
    let Some(rtt) = sample else { return };
    s.last_rtt = rtt;
    s.rtts.push_back((now, rtt));
    while s
        .rtts
        .front()
        .is_some_and(|(t, _)| now.duration_since(*t) > MIN_RTT_WINDOW)
        && s.rtts.len() > 1
    {
        s.rtts.pop_front();
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn finestra_cresce_senza_coda_e_cala_con_la_coda() {
        let f = Flow::new();
        // Riempie la finestra, conferme rapide: cresce.
        let mut n = 0;
        for _ in 0..20 {
            while f.can_send() {
                f.on_send(FRAGMENT);
                n += 1;
            }
            std::thread::sleep(Duration::from_millis(2));
            f.on_ack(n);
        }
        let grande = f.stats().window;
        assert!(grande > INITIAL_WINDOW, "{grande}");
        // Conferme lente (coda): cala.
        for _ in 0..10 {
            while f.can_send() {
                f.on_send(FRAGMENT);
                n += 1;
            }
            std::thread::sleep(Duration::from_millis(80));
            f.on_ack(n);
        }
        assert!(f.stats().window < grande);
        assert!(f.stats().window >= MIN_WINDOW);
    }

    #[test]
    fn schermo_aspetta_la_finestra() {
        let f = Flow::new();
        assert!(f.screen_ready());
        f.on_send(INITIAL_WINDOW);
        assert!(!f.screen_ready());
        f.on_ack(1);
        assert!(f.screen_ready());
        f.set_queued(10, 0);
        assert!(!f.screen_ready());
        f.close();
        assert!(!f.wait_file_room());
    }

    #[test]
    fn schermo_su_datagrammi_aspetta_se_la_linea_e_piena() {
        let f = Flow::new();
        f.set_unpaced_screen(true);
        assert!(f.screen_ready());
        f.on_datagram_sent(400_000);
        assert!(!f.screen_ready());
        f.on_datagram_rx(400_000);
        assert!(f.screen_ready());
    }

    /// Il difetto visto da Dima: schermo fermo, poi un movimento. La banda
    /// provata deve restare, non ripartire da quella minima.
    #[test]
    fn lo_schermo_fermo_non_fa_calare_la_banda() {
        let f = Flow::new();
        f.set_unpaced_screen(true);
        while f.spazio() < 500_000 {
            let n = f.spazio();
            f.screen_submitted(n);
            assert!(f.spazio() < n);
            f.on_datagram_sent(n);
            std::thread::sleep(Duration::from_millis(3));
            f.on_datagram_rx(n);
        }
        let (banda, spazio) = (f.bitrate(), f.spazio());
        // Solo il puntatore: pochi byte per molto tempo.
        for _ in 0..80 {
            f.on_datagram_sent(30);
            std::thread::sleep(Duration::from_millis(5));
            f.on_datagram_rx(30);
        }
        assert!(f.spazio() >= spazio, "{} contro {spazio}", f.spazio());
        assert!(f.bitrate() >= banda / 2, "{} contro {banda}", f.bitrate());
        // Un'immagine mai partita non occupa posto per sempre.
        f.screen_submitted(10_000);
        f.screen_withdrawn(10_000);
        assert!(f.spazio() >= spazio);
    }

    #[test]
    fn datagrammi_fanno_salire_la_banda_del_video() {
        let f = Flow::new();
        f.set_unpaced_screen(true);
        assert_eq!(f.bitrate(), START_BITRATE);
        // Abbastanza byte e tempo perché la media superi i 250 ms.
        for _ in 0..8 {
            f.on_datagram_sent(40_000);
            std::thread::sleep(Duration::from_millis(40));
            f.on_datagram_rx(40_000);
        }
        let b = f.bitrate();
        assert!(b > START_BITRATE, "banda ferma a {b}");
        assert!(f.stats().delivered_bps > u64::from(START_BITRATE));
    }
}
