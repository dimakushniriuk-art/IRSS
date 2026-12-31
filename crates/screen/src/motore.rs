//! Motore dello schermo: il tecnico vede gli stessi pixel del cliente.
//!
//! Regole:
//! 1. una zona che non cambia non si tocca mai: muovere il mouse o aprire un
//!    menu non può sporcare il resto;
//! 2. il puntatore viaggia come posizione, non come pixel;
//! 3. ciò che scorre si sposta, non si rispedisce;
//! 4. ciò che cambia parte esatto, finché la linea lo porta senza fare coda;
//! 5. solo se non ci sta (filmati, linee lente) quella zona passa in video VP8,
//!    e torna esatta appena si ferma, anche se il resto si muove ancora.
//!
//! La macchina tiene una copia di ciò che vede il tecnico (`specchio`): ogni
//! differenza con lo schermo vero è lavoro ancora da mandare.

use crate::riquadri::{comprimi, espandi};
use crate::video::{self, VideoDecoder, VideoState};
use crate::{Frame, MAX_MESSAGE, ScreenError, TILE, check_size, pointer};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Byte per immagine prima di sapere quanto porta la linea.
const SPAZIO_INIZIALE: usize = 64 * 1024;
/// Mai meno di così, o su una linea lenta non si avanza.
const SPAZIO_MINIMO: usize = 4 * 1024;
/// Immagini senza cambiamenti prima di rifinire un riquadro mandato in video.
const FERMO_DOPO: u8 = 2;
/// Calore oltre il quale un riquadro è un filmato.
const FILMATO: u8 = 12;
const CALORE_MAX: u8 = 24;
/// Un riquadro che cambia di continuo e costa meno di così resta esatto.
const COSTO_LEGGERO: u32 = 1500;
/// Riquadri compressi prima di guardare quanto spazio resta.
const GRUPPO: usize = 48;
/// Spostamenti in un'immagine.
const MAX_COPIE: usize = 128;
/// Righe uguali di seguito perché uno spostamento convenga.
const RIGHE_COPIA: u32 = 16;

/// Riquadro esatto. Può essere più piccolo di [`TILE`]: solo la parte cambiata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Riquadro {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    pub tipo: u8,
    #[serde(with = "serde_bytes")]
    pub dati: Vec<u8>,
}

/// Le righe `y..y+h` prendono i pixel che ora stanno `dy` righe più sotto.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Copia {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    pub dy: i32,
}

/// Zona in video. `mappa`: un bit per riquadro della zona, acceso dove
/// l'immagine del video si vede. Gli altri restano com'erano, esatti.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Zona {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    #[serde(with = "serde_bytes")]
    pub mappa: Vec<u8>,
    #[serde(with = "serde_bytes")]
    pub dati: Vec<u8>,
}

/// Un aggiornamento dello schermo: si applica tutto insieme.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Quadro {
    pub width: u32,
    pub height: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub copie: Vec<Copia>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub video: Option<Zona>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub riquadri: Vec<Riquadro>,
    /// Posizione nuova del puntatore; vuota se è fuori dallo schermo.
    /// Assente: non si è mosso.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub puntatore: Option<Vec<u32>>,
}

/// Rettangolo in pixel: x, y, larghezza, altezza.
pub type Rettangolo = (u32, u32, u32, u32);

fn unisci(a: Option<Rettangolo>, b: Rettangolo) -> Option<Rettangolo> {
    let Some(a) = a else { return Some(b) };
    let (x, y) = (a.0.min(b.0), a.1.min(b.1));
    let (dx, dy) = ((a.0 + a.2).max(b.0 + b.2), (a.1 + a.3).max(b.1 + b.3));
    Some((x, y, dx - x, dy - y))
}

fn colonne(w: u32) -> u32 {
    w.div_ceil(TILE)
}

struct ZonaVideo {
    r: Rettangolo,
    stato: VideoState,
    /// Copia del decoder del tecnico.
    dec: VideoDecoder,
    piccola: Option<Frame>,
    creata: Instant,
    usata: Instant,
}

/// Lato macchina: trasforma ogni immagine catturata nei messaggi da inviare.
pub struct Encoder {
    /// Nessun limite: sempre esatto, anche su linee lente.
    solo_esatto: bool,
    fps: u32,
    bitrate: u32,
    spazio: usize,
    prima: Option<Frame>,
    /// L'ultima volta c'erano ancora differenze.
    incompleto: bool,
    specchio: Option<Frame>,
    calore: Vec<u8>,
    ferme: Vec<u8>,
    costo: Vec<u32>,
    zona: Option<ZonaVideo>,
    puntatore: Option<(u32, u32)>,
    puntatore_mandato: Option<Option<(u32, u32)>>,
}

impl Default for Encoder {
    fn default() -> Self {
        Encoder {
            solo_esatto: true,
            fps: 30,
            bitrate: video::DEFAULT_BITRATE,
            spazio: SPAZIO_INIZIALE,
            prima: None,
            incompleto: false,
            specchio: None,
            calore: Vec::new(),
            ferme: Vec::new(),
            costo: Vec::new(),
            zona: None,
            puntatore: None,
            puntatore_mandato: None,
        }
    }
}

impl std::fmt::Debug for Encoder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Encoder")
            .field("solo_esatto", &self.solo_esatto)
            .field("bitrate", &self.bitrate)
            .field("spazio", &self.spazio)
            .finish_non_exhaustive()
    }
}

/// Un riquadro della griglia diverso da ciò che vede il tecnico.
struct Diverso {
    indice: usize,
    r: Rettangolo,
    cambiato: bool,
}

impl Encoder {
    /// Codificatore che manda sempre pixel esatti, quanto costi costi.
    pub fn new() -> Self {
        Self::default()
    }

    /// Codificatore che segue la linea: esatto finché ci sta, video dove serve.
    /// `fps`: immagini al secondo previste; `bitrate`: bit al secondo del video.
    pub fn video(fps: u32, bitrate: u32) -> Self {
        Encoder {
            solo_esatto: false,
            fps: fps.max(1),
            bitrate,
            ..Self::default()
        }
    }

    /// Banda del video in bit al secondo (dal controllo del flusso).
    pub fn set_bitrate(&mut self, bitrate: u32) {
        self.bitrate = bitrate;
        if let Some(z) = &mut self.zona {
            z.stato.set_bitrate(bitrate);
        }
    }

    /// Byte che la linea porta adesso senza fare coda.
    pub fn set_spazio(&mut self, byte: usize) {
        self.spazio = byte.clamp(SPAZIO_MINIMO, 2 * MAX_MESSAGE);
    }

    /// Posizione del puntatore nella prossima immagine.
    pub fn set_puntatore(&mut self, p: Option<(u32, u32)>) {
        self.puntatore = p;
    }

    /// Dopo un cambio di schermo o una riconnessione: la prossima immagine
    /// parte di nuovo per intero.
    pub fn reset(&mut self) {
        *self = Encoder {
            solo_esatto: self.solo_esatto,
            fps: self.fps,
            bitrate: self.bitrate,
            spazio: self.spazio,
            puntatore: self.puntatore,
            ..Self::default()
        };
    }

    /// Restituisce i messaggi da inviare (vuoto se nulla è cambiato).
    pub fn encode(&mut self, mut frame: Frame) -> Result<Vec<Vec<u8>>, ScreenError> {
        check_size(frame.width, frame.height)?;
        let (w, h) = (frame.width, frame.height);
        if frame.rgba.len() != w as usize * h as usize * 4 {
            return Err(ScreenError::Invalid("data size"));
        }
        // Certe catture lasciano la trasparenza a caso: non si vede e non conta.
        for p in frame.rgba.chunks_exact_mut(4) {
            p[3] = 255;
        }
        let stessa = |f: &Option<Frame>| f.as_ref().is_some_and(|p| p.width == w && p.height == h);
        if !stessa(&self.specchio) {
            // Il tecnico parte dal nero: è diverso da tutto ciò che non è nero.
            self.prima = None;
            self.specchio = Some(Frame::black(w, h));
            self.zona = None;
            self.puntatore_mandato = None;
            let n = (colonne(w) * h.div_ceil(TILE)) as usize;
            self.calore = vec![0; n];
            self.ferme = vec![0; n];
            self.costo = vec![0; n];
        }
        let nuovo = self.prima.is_none();
        let fermo = self.prima.as_ref().is_some_and(|p| p.rgba == frame.rgba);
        self.passo(frame, fermo, nuovo)
    }

    /// Lo schermo non è cambiato: manda il puntatore e ciò che resta da rendere
    /// esatto, senza una nuova cattura.
    pub fn continua(&mut self) -> Result<Vec<Vec<u8>>, ScreenError> {
        match self.prima.take() {
            Some(f) => self.passo(f, true, false),
            None => Ok(Vec::new()),
        }
    }

    fn passo(
        &mut self,
        frame: Frame,
        fermo: bool,
        nuovo: bool,
    ) -> Result<Vec<Vec<u8>>, ScreenError> {
        let (w, h) = (frame.width, frame.height);
        let mut q = Quadro {
            width: w,
            height: h,
            copie: Vec::new(),
            video: None,
            riquadri: Vec::new(),
            puntatore: None,
        };
        let mut diversi = if fermo && !self.incompleto {
            Vec::new()
        } else {
            self.diversi(&frame, fermo)
        };
        if !fermo
            && diversi.iter().filter(|d| d.cambiato).count() >= 8
            && let (Some(prima), Some(specchio)) = (&self.prima, &mut self.specchio)
        {
            q.copie = scorrimenti(prima, &frame);
            if !q.copie.is_empty() {
                for c in &q.copie {
                    copia(specchio, *c);
                }
                diversi = self.diversi(&frame, false);
            }
        }
        self.aggiorna_calore(&diversi);
        self.incompleto = !diversi.is_empty();
        let mut messaggi = Vec::new();
        if self.solo_esatto {
            for gruppo in diversi.chunks(GRUPPO * 4) {
                let mut byte = 0;
                for (d, tipo, dati) in comprimi_tutti(&frame, gruppo.iter()) {
                    byte += dati.len();
                    q.riquadri.push(riquadro(d.r, tipo, dati));
                    self.segna(&frame, d.r);
                    if byte >= MAX_MESSAGE {
                        byte = 0;
                        messaggi.push(chiudi(&mut q)?);
                    }
                }
            }
        } else {
            self.riempi(&frame, &diversi, &mut q)?;
        }
        if self.puntatore_mandato != Some(self.puntatore) {
            self.puntatore_mandato = Some(self.puntatore);
            q.puntatore = Some(self.puntatore.map_or_else(Vec::new, |(x, y)| vec![x, y]));
        }
        self.prima = Some(frame);
        if !q.copie.is_empty()
            || !q.riquadri.is_empty()
            || q.video.is_some()
            || q.puntatore.is_some()
            || (nuovo && messaggi.is_empty())
        {
            messaggi.push(chiudi(&mut q)?);
        }
        Ok(messaggi)
    }

    /// Resta qualcosa di non ancora esatto sullo schermo del tecnico?
    pub fn da_rifinire(&self) -> bool {
        self.incompleto
    }

    /// Riquadri in cui il tecnico vede altro, stretti sui pixel diversi.
    fn diversi(&self, frame: &Frame, fermo: bool) -> Vec<Diverso> {
        let Some(specchio) = &self.specchio else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let cols = colonne(frame.width);
        for ty in 0..frame.height.div_ceil(TILE) {
            for tx in 0..cols {
                let (x, y, w, h) = frame.tile_rect(tx, ty);
                let Some(r) = stretto(frame, specchio, (x, y, w, h)) else {
                    continue;
                };
                let cambiato = !fermo
                    && self
                        .prima
                        .as_ref()
                        .is_none_or(|p| frame.tile_differs(p, x, y, w, h));
                out.push(Diverso {
                    indice: (ty * cols + tx) as usize,
                    r,
                    cambiato,
                });
            }
        }
        out
    }

    fn aggiorna_calore(&mut self, diversi: &[Diverso]) {
        for (c, f) in self.calore.iter_mut().zip(&mut self.ferme) {
            *c = c.saturating_sub(1);
            *f = f.saturating_add(1);
        }
        for d in diversi.iter().filter(|d| d.cambiato) {
            self.calore[d.indice] = (self.calore[d.indice] + 3).min(CALORE_MAX);
            self.ferme[d.indice] = 0;
        }
    }

    /// Il tecnico ora vede questa parte esatta.
    fn segna(&mut self, frame: &Frame, (x, y, w, h): Rettangolo) {
        if let Some(s) = &mut self.specchio {
            s.incolla(frame, x, y, w, h);
        }
    }

    /// Riempie il messaggio con ciò che ci sta: prima ciò che cambia, vicino al
    /// puntatore, poi le parti da rendere esatte.
    fn riempi(
        &mut self,
        frame: &Frame,
        diversi: &[Diverso],
        q: &mut Quadro,
    ) -> Result<(), ScreenError> {
        let (px, py) = self
            .puntatore
            .unwrap_or((frame.width / 2, frame.height / 2));
        let lontano = |r: &Rettangolo| {
            u64::from((r.0 + r.2 / 2).abs_diff(px)).pow(2)
                + u64::from((r.1 + r.3 / 2).abs_diff(py)).pow(2)
        };
        let (mut cambiati, mut filmati): (Vec<&Diverso>, Vec<&Diverso>) = diversi
            .iter()
            .filter(|d| d.cambiato)
            .partition(|d| self.calore[d.indice] < FILMATO || self.costo[d.indice] < COSTO_LEGGERO);
        cambiati.sort_by_key(|d| lontano(&d.r));
        // Se tutto non ci sta, una parte resta al video.
        let per_video = (self.bitrate as usize / 8 / self.fps as usize * 2).min(self.spazio / 2);
        let mut resta = if filmati.is_empty() {
            self.spazio
        } else {
            self.spazio - per_video
        };
        let mut pronti = Vec::new();
        let mut totale = 0;
        for gruppo in cambiati.chunks(GRUPPO) {
            // Già oltre il doppio dello spazio: comprimere ancora è tempo perso.
            if totale > resta * 2 {
                filmati.extend(gruppo);
                continue;
            }
            for (d, tipo, dati) in comprimi_tutti(frame, gruppo.iter().copied()) {
                totale += dati.len();
                self.costo[d.indice] = dati.len() as u32;
                pronti.push((d, tipo, dati));
            }
        }
        if totale > resta || !filmati.is_empty() {
            resta = self.spazio - per_video;
            // I più leggeri sono testi e linee: sono quelli che devono restare nitidi.
            pronti.sort_by_key(|(_, _, dati)| dati.len());
        }
        for (d, tipo, dati) in pronti {
            if dati.len() > resta {
                filmati.push(d);
                continue;
            }
            resta -= dati.len();
            q.riquadri.push(riquadro(d.r, tipo, dati));
            self.segna(frame, d.r);
        }
        if !filmati.is_empty() {
            q.video = self.in_video(frame, &filmati)?;
        }
        // Rifinitura: ciò che era passato in video e ora è fermo.
        let mut fermi: Vec<&Diverso> = diversi
            .iter()
            .filter(|d| !d.cambiato && self.ferme[d.indice] >= FERMO_DOPO)
            .collect();
        if fermi.is_empty() {
            return Ok(());
        }
        fermi.sort_by_key(|d| lontano(&d.r));
        // Metà dello spazio: un movimento nuovo non deve trovare la linea piena.
        let mut resta = resta.min((self.spazio / 2).max(SPAZIO_MINIMO));
        for (n, gruppo) in fermi.chunks(GRUPPO / 2).enumerate() {
            for (k, (d, tipo, dati)) in comprimi_tutti(frame, gruppo.iter().copied())
                .into_iter()
                .enumerate()
            {
                // Il primo passa sempre: anche una linea lenta deve finire.
                if dati.len() > resta && (n, k) != (0, 0) {
                    return Ok(());
                }
                resta = resta.saturating_sub(dati.len());
                q.riquadri.push(riquadro(d.r, tipo, dati));
                self.segna(frame, d.r);
            }
        }
        Ok(())
    }

    /// Codifica in video la zona che contiene `filmati` e la mostra solo lì.
    fn in_video(
        &mut self,
        frame: &Frame,
        filmati: &[&Diverso],
    ) -> Result<Option<Zona>, ScreenError> {
        let cols = colonne(frame.width);
        let mut serve = None;
        for d in filmati {
            let i = d.indice as u32;
            serve = unisci(serve, frame.tile_rect(i % cols, i / cols));
        }
        let Some(serve) = serve else { return Ok(None) };
        let area = |r: Rettangolo| u64::from(r.2) * u64::from(r.3);
        let spazio = self.spazio as u64;
        // La prima immagine di una zona è la più pesante, circa un quinto di byte
        // per pixel sui testi: deve stare in un giro di linea.
        let scala = |r: Rettangolo, spazio: u64| {
            let chiave = (1..video::MAX_SCALE)
                .find(|s| area(r) / u64::from(s * s) / 5 <= spazio)
                .unwrap_or(video::MAX_SCALE);
            video::scale_for(self.bitrate, r.2, r.3).max(chiave)
        };
        let adatta = self.zona.as_ref().is_some_and(|z| {
            let dentro = unisci(Some(z.r), serve) == Some(z.r);
            let viva = z.usata.elapsed() < Duration::from_secs(1);
            // Più nitido solo con spazio in abbondanza: ogni cambio pesa.
            let misura = z.creata.elapsed() < Duration::from_secs(3)
                || (scala(z.r, spazio) <= z.stato.scale
                    && scala(z.r, spazio * 2 / 3) >= z.stato.scale);
            dentro && misura && (viva || area(z.r) <= area(serve) * 3)
        });
        if !adatta {
            // Una zona nuova costa un'immagine chiave: se una c'era già, si tiene
            // dentro anche quella, così due filmati vicini non la rifanno sempre.
            let recente = self
                .zona
                .as_ref()
                .filter(|z| z.usata.elapsed() < Duration::from_millis(500))
                .and_then(|z| unisci(Some(z.r), serve))
                .filter(|r| area(*r) <= area(serve) * 3);
            let r = recente.unwrap_or(serve);
            if area(r) > video::MAX_VIDEO_PIXELS {
                return Ok(None);
            }
            self.zona = Some(ZonaVideo {
                r,
                stato: VideoState::new(r.2, r.3, scala(r, spazio), self.fps, self.bitrate)?,
                dec: VideoDecoder::default(),
                piccola: None,
                creata: Instant::now(),
                usata: Instant::now(),
            });
        }
        let (Some(z), Some(specchio)) = (&mut self.zona, &mut self.specchio) else {
            return Ok(None);
        };
        z.usata = Instant::now();
        let (x, y, w, h) = z.r;
        let ritaglio = Frame {
            width: w,
            height: h,
            rgba: frame.tile_bytes(x, y, w, h),
        };
        let Some(dati) = z.stato.encode(&ritaglio)? else {
            // Saltata per la banda: quei riquadri restano da mandare.
            return Ok(None);
        };
        let zc = w.div_ceil(TILE);
        let mut mappa = vec![0u8; (zc * h.div_ceil(TILE)).div_ceil(8) as usize];
        for d in filmati {
            let i = d.indice as u32;
            let k = (i / cols - y / TILE) * zc + (i % cols - x / TILE);
            mappa[(k / 8) as usize] |= 1 << (k % 8);
        }
        let zona = Zona {
            x,
            y,
            w,
            h,
            mappa,
            dati,
        };
        mostra_video(specchio, &zona, &mut z.dec, &mut z.piccola)?;
        Ok(Some(zona))
    }
}

fn riquadro((x, y, w, h): Rettangolo, tipo: u8, dati: Vec<u8>) -> Riquadro {
    Riquadro {
        x,
        y,
        w,
        h,
        tipo,
        dati,
    }
}

/// Scrive il messaggio e lo lascia vuoto per il prossimo.
fn chiudi(q: &mut Quadro) -> Result<Vec<u8>, ScreenError> {
    let mut out = Vec::new();
    ciborium::into_writer(q, &mut out).map_err(|_| ScreenError::Invalid("encoding"))?;
    q.copie.clear();
    q.riquadri.clear();
    q.video = None;
    q.puntatore = None;
    Ok(out)
}

/// Il più piccolo rettangolo dentro `r` che contiene tutti i pixel diversi.
fn stretto(a: &Frame, b: &Frame, r: Rettangolo) -> Option<Rettangolo> {
    let (x, y, w, h) = r;
    let passo = a.width as usize * 4;
    let (mut su, mut giu) = (None, 0);
    let (mut sx, mut dx) = (w as usize * 4, 0);
    for row in y..y + h {
        let i = row as usize * passo + x as usize * 4;
        let (ra, rb) = (
            &a.rgba[i..i + w as usize * 4],
            &b.rgba[i..i + w as usize * 4],
        );
        if ra == rb {
            continue;
        }
        su.get_or_insert(row);
        giu = row;
        let primo = ra.iter().zip(rb).position(|(p, q)| p != q).unwrap_or(0);
        let ultimo = ra.iter().zip(rb).rposition(|(p, q)| p != q).unwrap_or(0);
        sx = sx.min(primo);
        dx = dx.max(ultimo);
    }
    let su = su?;
    let (sx, dx) = ((sx / 4) as u32, (dx / 4) as u32);
    Some((x + sx, su, dx - sx + 1, giu - su + 1))
}

/// Comprime i riquadri su più processori, nell'ordine dato.
fn comprimi_tutti<'a>(
    frame: &Frame,
    lista: impl Iterator<Item = &'a Diverso>,
) -> Vec<(&'a Diverso, u8, Vec<u8>)> {
    let lista: Vec<&Diverso> = lista.collect();
    let uno = |d: &'a Diverso| {
        let (x, y, w, h) = d.r;
        let (tipo, dati) = comprimi(&frame.tile_bytes(x, y, w, h), w);
        (d, tipo, dati)
    };
    let fili = std::thread::available_parallelism().map_or(1, |n| n.get().min(4));
    if fili < 2 || lista.len() < 12 {
        return lista.into_iter().map(uno).collect();
    }
    std::thread::scope(|s| {
        let uno = &uno;
        let lavori: Vec<_> = lista
            .chunks(lista.len().div_ceil(fili))
            .map(|c| {
                let c = c.to_vec();
                (
                    c.clone(),
                    s.spawn(move || c.into_iter().map(uno).collect::<Vec<_>>()),
                )
            })
            .collect();
        lavori
            .into_iter()
            .flat_map(|(c, l)| {
                l.join()
                    .unwrap_or_else(|_| c.into_iter().map(uno).collect())
            })
            .collect()
    })
}

/// Impronta di una riga di pixel.
fn impronta(b: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325_u64;
    for c in b.chunks_exact(8) {
        let mut v = [0u8; 8];
        v.copy_from_slice(c);
        h = (h.rotate_left(5) ^ u64::from_le_bytes(v)).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
    for c in b.chunks_exact(8).remainder() {
        h = (h.rotate_left(5) ^ u64::from(*c)).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
    h ^ (h >> 29)
}

/// Scorrimento verticale: per ogni colonna di riquadri cerca le righe che erano
/// più sopra o più sotto. Vale lo spostamento più votato.
fn scorrimenti(prima: &Frame, ora: &Frame) -> Vec<Copia> {
    let (w, h) = (ora.width, ora.height);
    let passo = w as usize * 4;
    let mut voti: HashMap<i32, u32> = HashMap::new();
    let mut righe = Vec::new();
    for tx in 0..colonne(w) {
        let (x, _, cw, _) = ora.tile_rect(tx, 0);
        let taglia = |f: &Frame, y: u32| {
            let i = y as usize * passo + x as usize * 4;
            impronta(&f.rgba[i..i + cw as usize * 4])
        };
        let a: Vec<u64> = (0..h).map(|y| taglia(prima, y)).collect();
        let b: Vec<u64> = (0..h).map(|y| taglia(ora, y)).collect();
        if a != b {
            // Una riga che compare più volte (sfondo) non dice dove è andata.
            let mut dove: HashMap<u64, Option<u32>> = HashMap::with_capacity(a.len());
            for (y, k) in a.iter().enumerate() {
                dove.entry(*k)
                    .and_modify(|v| *v = None)
                    .or_insert(Some(y as u32));
            }
            for (y, k) in b.iter().enumerate() {
                if a[y] != *k
                    && let Some(Some(da)) = dove.get(k)
                {
                    *voti.entry(*da as i32 - y as i32).or_default() += 1;
                }
            }
        }
        righe.push((x, cw, a, b));
    }
    let Some((dy, _)) = voti
        .into_iter()
        .filter(|(_, n)| *n >= 48)
        .max_by_key(|(dy, n)| (*n, -dy.abs()))
    else {
        return Vec::new();
    };
    let mut out: Vec<Copia> = Vec::new();
    for (x, cw, a, b) in righe {
        let uguale = |y: u32| {
            y.checked_add_signed(dy)
                .and_then(|s| a.get(s as usize))
                .is_some_and(|k| *k == b[y as usize])
        };
        let mut y = 0;
        while y < h {
            if !uguale(y) {
                y += 1;
                continue;
            }
            let da = y;
            while y < h && uguale(y) {
                y += 1;
            }
            let serve = (da..y).any(|r| a[r as usize] != b[r as usize]);
            if y - da < RIGHE_COPIA || !serve {
                continue;
            }
            match out
                .iter_mut()
                .find(|c| c.y == da && c.h == y - da && c.x + c.w == x)
            {
                Some(c) => c.w += cw,
                None => out.push(Copia {
                    x,
                    y: da,
                    w: cw,
                    h: y - da,
                    dy,
                }),
            }
        }
    }
    // Chi sale va copiato dall'alto, chi scende dal basso: nessuna copia legge
    // righe già riscritte.
    out.sort_by_key(|c| {
        if dy > 0 {
            i64::from(c.y)
        } else {
            -i64::from(c.y)
        }
    });
    out.truncate(MAX_COPIE);
    out
}

/// Sposta le righe. I limiti sono già controllati.
fn copia(f: &mut Frame, c: Copia) {
    let passo = f.width as usize * 4;
    let (x, n) = (c.x as usize * 4, c.w as usize * 4);
    let mut riga = |y: u32| {
        let Some(s) = y.checked_add_signed(c.dy) else {
            return;
        };
        let da = s as usize * passo + x;
        f.rgba.copy_within(da..da + n, y as usize * passo + x);
    };
    if c.dy > 0 {
        (c.y..c.y + c.h).for_each(&mut riga);
    } else {
        (c.y..c.y + c.h).rev().for_each(&mut riga);
    }
}

/// Decodifica il video della zona e lo mostra nei riquadri accesi della mappa.
/// Falso se il decoder aspetta ancora un'immagine chiave.
fn mostra_video(
    schermo: &mut Frame,
    z: &Zona,
    dec: &mut VideoDecoder,
    appoggio: &mut Option<Frame>,
) -> Result<bool, ScreenError> {
    if !dec.apply(z.w, z.h, &z.dati, appoggio)? {
        return Ok(false);
    }
    let Some(img) = appoggio else {
        return Ok(false);
    };
    let zc = z.w.div_ceil(TILE);
    for k in 0..zc * z.h.div_ceil(TILE) {
        if z.mappa[(k / 8) as usize] >> (k % 8) & 1 == 0 {
            continue;
        }
        let (x, y, w, h) = img.tile_rect(k % zc, k / zc);
        let px = img.tile_bytes(x, y, w, h);
        schermo.scrivi(z.x + x, z.y + y, w, &px);
    }
    Ok(true)
}

/// Lato tecnico: ricostruisce lo schermo applicando gli aggiornamenti.
///
/// Ogni messaggio viene controllato per intero prima di toccare l'immagine:
/// parti fuori dallo schermo o dati di lunghezza sbagliata si rifiutano.
#[derive(Debug, Default)]
pub struct Decoder {
    frame: Option<Frame>,
    video: VideoDecoder,
    zona: Option<Rettangolo>,
    appoggio: Option<Frame>,
    puntatore: Option<(u32, u32)>,
    /// Pixel coperti dal puntatore disegnato, da rimettere prima di ogni modifica.
    coperto: Option<(Rettangolo, Vec<u8>)>,
    sporco: Option<Rettangolo>,
}

impl Decoder {
    /// Nuovo decodificatore, ancora senza immagine.
    pub fn new() -> Self {
        Self::default()
    }

    /// Immagine attuale con il puntatore, se ne è arrivata almeno una.
    pub fn frame(&self) -> Option<&Frame> {
        self.frame.as_ref()
    }

    /// Puntatore del cliente, se è dentro lo schermo.
    pub fn puntatore(&self) -> Option<(u32, u32)> {
        self.puntatore
    }

    /// Parte cambiata dall'ultima volta che è stata chiesta.
    pub fn prendi_sporco(&mut self) -> Option<Rettangolo> {
        self.sporco.take()
    }

    /// Segna tutta l'immagine come cambiata.
    pub fn tutto_sporco(&mut self) {
        self.sporco = self.frame.as_ref().map(|f| (0, 0, f.width, f.height));
    }

    /// Dopo un pezzo perso o un cambio di schermo: si riparte da zero.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Applica un messaggio. Restituisce `true` se l'immagine è cambiata.
    pub fn apply(&mut self, msg: &[u8]) -> Result<bool, ScreenError> {
        if msg.len() > 4 * MAX_MESSAGE {
            return Err(ScreenError::Invalid("message too large"));
        }
        let q: Quadro = ciborium::from_reader(msg).map_err(|_| ScreenError::Invalid("format"))?;
        let pezzi = controlla(&q)?;
        let mut cambiato = false;
        let nuova = self
            .frame
            .as_ref()
            .is_none_or(|f| f.width != q.width || f.height != q.height);
        let mut frame = match self.frame.take() {
            Some(f) if !nuova => f,
            _ => {
                self.coperto = None;
                self.puntatore = None;
                self.zona = None;
                self.video = VideoDecoder::default();
                self.sporco = Some((0, 0, q.width, q.height));
                cambiato = true;
                Frame::black(q.width, q.height)
            }
        };
        if let Some(((x, y, w, h), px)) = self.coperto.take() {
            frame.scrivi(x, y, w, &px);
            self.sporco = unisci(self.sporco, (x, y, w, h));
        }
        for c in &q.copie {
            copia(&mut frame, *c);
            self.sporco = unisci(self.sporco, (c.x, c.y, c.w, c.h));
            cambiato = true;
        }
        let mut esito = Ok(());
        if let Some(z) = &q.video {
            let r = (z.x, z.y, z.w, z.h);
            if self.zona != Some(r) {
                self.zona = Some(r);
                self.video = VideoDecoder::default();
                self.appoggio = None;
            }
            match mostra_video(&mut frame, z, &mut self.video, &mut self.appoggio) {
                Ok(true) => {
                    self.sporco = unisci(self.sporco, r);
                    cambiato = true;
                }
                Ok(false) => {}
                Err(e) => {
                    self.video = VideoDecoder::default();
                    esito = Err(e);
                }
            }
        }
        for (r, px) in q.riquadri.iter().zip(&pezzi) {
            frame.scrivi(r.x, r.y, r.w, px);
            self.sporco = unisci(self.sporco, (r.x, r.y, r.w, r.h));
            cambiato = true;
        }
        if let Some(p) = &q.puntatore {
            self.puntatore = match p[..] {
                [x, y] => Some((x, y)),
                _ => None,
            };
            cambiato = true;
        }
        if let Some((x, y)) = self.puntatore
            && x < q.width
            && y < q.height
        {
            let (lx, ly) = pointer::MISURA;
            let r = (x, y, lx.min(q.width - x), ly.min(q.height - y));
            self.coperto = Some((r, frame.tile_bytes(r.0, r.1, r.2, r.3)));
            pointer::draw_pointer(&mut frame, x, y);
            self.sporco = unisci(self.sporco, r);
        }
        self.frame = Some(frame);
        esito.map(|()| cambiato)
    }
}

/// Controlla tutto il messaggio e restituisce i riquadri già espansi.
fn controlla(q: &Quadro) -> Result<Vec<Vec<u8>>, ScreenError> {
    let no = |m| Err(ScreenError::Invalid(m));
    check_size(q.width, q.height)?;
    let dentro = |x: u32, y: u32, w: u32, h: u32| {
        w > 0
            && h > 0
            && x.checked_add(w).is_some_and(|e| e <= q.width)
            && y.checked_add(h).is_some_and(|e| e <= q.height)
    };
    // Ogni riquadro della griglia compare al più una volta: di più servirebbero
    // solo a riempire la memoria.
    if q.riquadri.len() as u64 > u64::from(colonne(q.width)) * u64::from(q.height.div_ceil(TILE)) {
        return no("too many tiles");
    }
    if q.copie.len() > MAX_COPIE {
        return no("too many moves");
    }
    for c in &q.copie {
        let sorgente = c.y.checked_add_signed(c.dy);
        if !dentro(c.x, c.y, c.w, c.h) || !sorgente.is_some_and(|s| dentro(c.x, s, c.w, c.h)) {
            return no("move outside the screen");
        }
    }
    if let Some(z) = &q.video {
        let n = u64::from(z.w.div_ceil(TILE)) * u64::from(z.h.div_ceil(TILE));
        if !dentro(z.x, z.y, z.w, z.h) || z.mappa.len() as u64 != n.div_ceil(8) {
            return no("video area");
        }
    }
    if q.puntatore
        .as_ref()
        .is_some_and(|p| !matches!(p.len(), 0 | 2))
    {
        return no("pointer");
    }
    q.riquadri
        .iter()
        .map(|r| {
            if r.w > TILE || r.h > TILE || !dentro(r.x, r.y, r.w, r.h) {
                return Err(ScreenError::Invalid("tile outside the screen"));
            }
            espandi(r.tipo, &r.dati, r.w, r.h)
        })
        .collect()
}
