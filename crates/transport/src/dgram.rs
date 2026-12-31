//! Schermo su datagrammi QUIC, cifrati da capo a capo.
//!
//! Il relay inoltra i datagrammi senza aprirli. Ogni datagramma è AES-256-GCM
//! con una chiave ricavata dall'exporter TLS della sessione: un pacchetto perso
//! non blocca i successivi.

use crate::TransportError;
use aes_gcm::aead::{Aead, Payload};
use aes_gcm::{Aes256Gcm, KeyInit, Nonce};
use std::collections::{BTreeMap, VecDeque};
use std::time::Duration;
use tokio::time::Instant;

/// Etichetta dell'exporter TLS per la chiave dei datagrammi.
pub const DATAGRAM_LABEL: &[u8] = b"EXPORTER-TERS-INDUSTRY-datagram";
const NONCE_LEN: usize = 12;
const HDR: usize = 8;
const MAX_FRAGS: u16 = 4096;
const MAX_MSG: usize = 4 << 20;

/// Cifra e spezza un messaggio di schermo in datagrammi.
pub fn seal_screen(
    key: &[u8; 32],
    dir: u8,
    counter: &mut u64,
    seq: u32,
    msg: &[u8],
    max_datagram: usize,
) -> Result<Vec<Vec<u8>>, TransportError> {
    if msg.len() > MAX_MSG {
        return Err(TransportError::Protocol("screen too large".into()));
    }
    let room = max_datagram
        .checked_sub(NONCE_LEN + 16 + HDR)
        .filter(|n| *n > 0)
        .ok_or_else(|| TransportError::Protocol("datagram too small".into()))?;
    let nfrag = u16::try_from(msg.len().div_ceil(room).max(1))
        .map_err(|_| TransportError::Protocol("too many pieces".into()))?;
    if nfrag > MAX_FRAGS {
        return Err(TransportError::Protocol("too many pieces".into()));
    }
    let cipher = Aes256Gcm::new_from_slice(key)
        .map_err(|_| TransportError::Protocol("datagram key".into()))?;
    let mut out = Vec::with_capacity(nfrag as usize);
    let empty = [0u8; 0];
    let chunks: Vec<&[u8]> = if msg.is_empty() {
        vec![&empty]
    } else {
        msg.chunks(room).collect()
    };
    for (i, part) in chunks.iter().enumerate() {
        *counter = counter.saturating_add(1);
        let mut nonce = [0u8; NONCE_LEN];
        nonce[0] = dir;
        nonce[4..].copy_from_slice(&counter.to_be_bytes());
        let mut plain = Vec::with_capacity(HDR + part.len());
        plain.extend_from_slice(&seq.to_be_bytes());
        plain.extend_from_slice(&(i as u16).to_be_bytes());
        plain.extend_from_slice(&nfrag.to_be_bytes());
        plain.extend_from_slice(part);
        let nonce = Nonce::try_from(&nonce[..])
            .map_err(|_| TransportError::Protocol("datagram nonce".into()))?;
        let ct = cipher
            .encrypt(
                &nonce,
                Payload {
                    msg: &plain,
                    aad: b"ters-industry-dgram",
                },
            )
            .map_err(|_| TransportError::Protocol("datagram encryption".into()))?;
        let mut d = Vec::with_capacity(NONCE_LEN + ct.len());
        d.extend_from_slice(&nonce);
        d.extend_from_slice(&ct);
        out.push(d);
    }
    Ok(out)
}

/// Apre un datagramma. `None` se non è per noi o è alterato.
pub fn open_datagram(
    key: &[u8; 32],
    expect_dir: u8,
    data: &[u8],
) -> Option<(u32, u16, u16, Vec<u8>)> {
    if data.len() < NONCE_LEN + 16 + HDR {
        return None;
    }
    if data[0] != expect_dir {
        return None;
    }
    let cipher = Aes256Gcm::new_from_slice(key).ok()?;
    let nonce = Nonce::try_from(&data[..NONCE_LEN]).ok()?;
    let plain = cipher
        .decrypt(
            &nonce,
            Payload {
                msg: &data[NONCE_LEN..],
                aad: b"ters-industry-dgram",
            },
        )
        .ok()?;
    if plain.len() < HDR {
        return None;
    }
    let seq = u32::from_be_bytes(plain[0..4].try_into().ok()?);
    let frag = u16::from_be_bytes(plain[4..6].try_into().ok()?);
    let nfrag = u16::from_be_bytes(plain[6..8].try_into().ok()?);
    if nfrag == 0 || nfrag > MAX_FRAGS || frag >= nfrag {
        return None;
    }
    Some((seq, frag, nfrag, plain[HDR..].to_vec()))
}

struct Partial {
    nfrag: u16,
    parts: Vec<Option<Vec<u8>>>,
    got: u16,
    bytes: usize,
}

/// `seq` è più recente di `last`, con il contatore che riparte da zero.
fn seq_newer(seq: u32, last: u32) -> bool {
    seq != last && seq.wrapping_sub(last) < 1 << 31
}

/// Quanti numeri di sequenza si tengono da parte se un pezzo arriva prima
/// del messaggio precedente. I datagrammi QUIC non sono ordinati: un salto
/// breve è un riordino, non una perdita.
///
/// Deve bastare per farsi rimandare un pezzo perso anche su linee lente: a 30
/// immagini al secondo sono 3 secondi. Rinunciare costa tutto lo schermo.
const REORDER_WINDOW: u32 = 90;
/// Byte tenuti da parte in tutto, in attesa di un pezzo che manca.
const MAX_ATTESA: usize = 16 << 20;
/// Un pezzo che manca da così poco può essere solo in ritardo.
const RITARDO: Duration = Duration::from_millis(25);
/// Attesa dopo la prima richiesta. Raddoppia a ogni richiesta successiva.
const ATTESA_RIPETI: Duration = Duration::from_millis(150);
/// Richieste per lo stesso messaggio, poi si chiede un'immagine intera.
const MAX_RICHIESTE: u32 = 4;
/// Pezzi chiesti al massimo in una volta.
const MAX_PEZZI: usize = 512;
/// Messaggi e byte tenuti da chi invia per poterli rimandare.
const STORIA_MESSAGGI: usize = 120;
const STORIA_BYTE: usize = 4 << 20;
/// Volte che lo stesso messaggio si può rimandare.
const MAX_RINVII: u8 = 4;

/// Pezzi da rimandare di un messaggio. Elenco vuoto = tutto il messaggio.
pub type Richiesta = (u32, Vec<u16>);

/// Scrive le richieste: numero, quanti pezzi, pezzi.
pub fn scrivi_richieste(r: &[Richiesta]) -> Vec<u8> {
    let mut out = Vec::new();
    for (seq, pezzi) in r {
        out.extend_from_slice(&seq.to_be_bytes());
        out.extend_from_slice(&(pezzi.len() as u16).to_be_bytes());
        for p in pezzi {
            out.extend_from_slice(&p.to_be_bytes());
        }
    }
    out
}

/// Legge le richieste. `None` se il messaggio non è intero.
pub fn leggi_richieste(mut b: &[u8]) -> Option<Vec<Richiesta>> {
    let mut out = Vec::new();
    while !b.is_empty() {
        let (testa, resto) = b.split_at_checked(6)?;
        let seq = u32::from_be_bytes(testa[..4].try_into().ok()?);
        let n = u16::from_be_bytes(testa[4..].try_into().ok()?) as usize;
        let (pezzi, resto) = resto.split_at_checked(n * 2)?;
        out.push((
            seq,
            pezzi
                .chunks_exact(2)
                .map(|c| u16::from_be_bytes([c[0], c[1]]))
                .collect(),
        ));
        b = resto;
    }
    Some(out)
}

/// Ultimi messaggi partiti, già cifrati: un pezzo perso si rimanda uguale.
#[derive(Default)]
pub struct Storia {
    messaggi: VecDeque<(u32, Vec<Vec<u8>>, u8)>,
    byte: usize,
}

impl Storia {
    /// Ricorda un messaggio partito.
    pub fn ricorda(&mut self, seq: u32, pezzi: Vec<Vec<u8>>) {
        self.byte += pezzi.iter().map(Vec::len).sum::<usize>();
        self.messaggi.push_back((seq, pezzi, 0));
        while self.messaggi.len() > STORIA_MESSAGGI || self.byte > STORIA_BYTE {
            let Some((_, vecchi, _)) = self.messaggi.pop_front() else {
                break;
            };
            self.byte -= vecchi.iter().map(Vec::len).sum::<usize>();
        }
    }

    /// Pezzi da rimandare. Lo stesso messaggio non si rimanda all'infinito.
    pub fn rimanda(&mut self, richieste: &[Richiesta]) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        for (seq, pezzi) in richieste {
            let Some((_, tutti, volte)) = self.messaggi.iter_mut().find(|(s, _, _)| s == seq)
            else {
                continue;
            };
            if *volte >= MAX_RINVII {
                continue;
            }
            *volte += 1;
            if pezzi.is_empty() {
                out.extend(tutti.iter().cloned());
            } else {
                out.extend(pezzi.iter().filter_map(|p| tutti.get(*p as usize)).cloned());
            }
        }
        out
    }
}

/// Da quando manca un messaggio e quante volte è già stato chiesto.
struct Manca {
    da: Instant,
    ultima: Instant,
    volte: u32,
    /// Pezzi arrivati fin qui: finché crescono il messaggio è in viaggio.
    arrivati: u16,
}

/// Ricompone i pezzi. I datagrammi possono arrivare fuori ordine: si
/// consegnano solo in sequenza. Un messaggio più vecchio dell'ultimo
/// consegnato si ignora. Un buco oltre la finestra di riordino chiede
/// un'immagine intera.
#[derive(Default)]
pub struct ScreenAssemble {
    pending: BTreeMap<u32, Partial>,
    complete: BTreeMap<u32, Vec<u8>>,
    last_done: Option<u32>,
    /// Prima sequenza ancora da consegnare, finché non ne è uscita nessuna.
    anchor: Option<u32>,
    manca: BTreeMap<u32, Manca>,
}

impl ScreenAssemble {
    /// Pezzi da farsi rimandare adesso. `fermo`: non arriva più niente da un
    /// po', quindi manca anche la coda dell'ultimo messaggio.
    pub fn da_ripetere(
        &mut self,
        announced: Option<u32>,
        fermo: bool,
        now: Instant,
    ) -> Vec<Richiesta> {
        let Some(primo) = self.expected() else {
            return Vec::new();
        };
        let visto = self
            .pending
            .keys()
            .chain(self.complete.keys())
            .copied()
            .reduce(|a, b| if seq_newer(b, a) { b } else { a });
        let ultimo = match (visto, announced.filter(|_| fermo)) {
            (Some(v), Some(a)) if seq_newer(a, v) => a,
            (Some(v), _) => v,
            (None, Some(a)) if a == primo || seq_newer(a, primo) => a,
            (None, _) => {
                self.manca.clear();
                return Vec::new();
            }
        };
        let quanti = ultimo.wrapping_sub(primo).min(REORDER_WINDOW);
        self.manca
            .retain(|s, _| *s == primo || seq_newer(*s, primo));
        let mut out = Vec::new();
        let mut totale = 0;
        for i in 0..=quanti {
            let seq = primo.wrapping_add(i);
            if self.complete.contains_key(&seq) {
                self.manca.remove(&seq);
                continue;
            }
            let buchi: Vec<u16> = match self.pending.get(&seq) {
                Some(p) => {
                    // Dell'ultimo messaggio in viaggio mancano solo i buchi in mezzo.
                    let fine = if Some(seq) == visto && !fermo {
                        p.parts.iter().rposition(Option::is_some).unwrap_or(0)
                    } else {
                        p.parts.len()
                    };
                    (0..fine)
                        .filter(|i| p.parts[*i].is_none())
                        .map(|i| i as u16)
                        .take(MAX_PEZZI)
                        .collect()
                }
                None => Vec::new(),
            };
            if buchi.is_empty() && self.pending.contains_key(&seq) {
                self.manca.remove(&seq);
                continue;
            }
            let m = self.manca.entry(seq).or_insert(Manca {
                da: now,
                ultima: now,
                volte: 0,
                arrivati: 0,
            });
            let arrivati = self.pending.get(&seq).map_or(0, |p| p.got);
            if arrivati > m.arrivati {
                m.arrivati = arrivati;
                if m.volte > 0 {
                    m.ultima = now;
                    m.volte = m.volte.min(MAX_RICHIESTE - 1);
                }
            }
            let pronto = if m.volte == 0 {
                now.duration_since(m.da) >= RITARDO
            } else {
                m.volte < MAX_RICHIESTE
                    && now.duration_since(m.ultima) >= ATTESA_RIPETI * (1 << (m.volte - 1))
            };
            if pronto && totale < MAX_PEZZI {
                m.volte += 1;
                m.ultima = now;
                totale += buchi.len().max(1);
                out.push((seq, buchi));
            }
        }
        out
    }

    /// Il messaggio atteso è stato chiesto più volte e non arriva.
    pub fn perso(&self, now: Instant) -> bool {
        self.expected()
            .and_then(|s| self.manca.get(&s))
            .is_some_and(|m| {
                m.volte >= MAX_RICHIESTE
                    && now.duration_since(m.ultima) >= ATTESA_RIPETI * (1 << (m.volte - 1))
            })
    }

    /// Aggiunge un pezzo. I messaggi completi escono in ordine.
    /// `Err(())` se un pezzo manca oltre la finestra di riordino: serve un'immagine intera.
    pub fn push(
        &mut self,
        seq: u32,
        frag: u16,
        nfrag: u16,
        data: Vec<u8>,
    ) -> Result<Vec<Vec<u8>>, ()> {
        if let Some(done) = self.last_done
            && !seq_newer(seq, done)
        {
            return Ok(Vec::new());
        }
        self.note_seq(seq);
        if self.too_far(seq) || self.in_attesa() > MAX_ATTESA {
            self.manca.clear();
            self.pending.clear();
            self.complete.clear();
            self.last_done = Some(seq);
            self.anchor = None;
            return Err(());
        }
        if self.complete.contains_key(&seq) {
            return Ok(self.take_ready());
        }
        let finished = {
            let slot = self.pending.entry(seq).or_insert_with(|| Partial {
                nfrag,
                parts: vec![None; nfrag as usize],
                got: 0,
                bytes: 0,
            });
            if slot.nfrag != nfrag {
                None
            } else {
                let i = frag as usize;
                if slot.parts[i].is_none() {
                    slot.bytes = slot.bytes.saturating_add(data.len());
                    if slot.bytes > MAX_MSG {
                        None
                    } else {
                        slot.parts[i] = Some(data);
                        slot.got += 1;
                        Some(slot.got == slot.nfrag)
                    }
                } else {
                    Some(slot.got == slot.nfrag)
                }
            }
        };
        let Some(done) = finished else {
            self.pending.clear();
            self.complete.clear();
            return Err(());
        };
        if done {
            let mut partial = self.pending.remove(&seq).ok_or(())?;
            let mut msg = Vec::with_capacity(partial.bytes);
            for part in partial.parts.drain(..) {
                msg.extend(part.unwrap_or_default());
            }
            self.complete.insert(seq, msg);
        }
        Ok(self.take_ready())
    }

    /// Vero se manca qualcosa: un messaggio a metà, uno arrivato prima del
    /// precedente, o l'ultimo annunciato da chi invia e mai arrivato.
    pub fn behind(&self, announced: Option<u32>) -> bool {
        !self.pending.is_empty()
            || !self.complete.is_empty()
            || announced.is_some_and(|a| self.last_done.is_none_or(|d| seq_newer(a, d)))
    }

    /// Rinuncia a ciò che manca: si riparte dal messaggio successivo, che sarà
    /// un'immagine intera.
    pub fn give_up(&mut self, announced: Option<u32>) {
        let seen = self
            .pending
            .keys()
            .chain(self.complete.keys())
            .copied()
            .chain(announced)
            .chain(self.last_done)
            .reduce(|a, b| if seq_newer(b, a) { b } else { a });
        self.manca.clear();
        self.pending.clear();
        self.complete.clear();
        self.last_done = seen;
        self.anchor = None;
    }

    fn note_seq(&mut self, seq: u32) {
        if self.last_done.is_some() {
            return;
        }
        match self.anchor {
            None => self.anchor = Some(seq),
            Some(anchor) if seq_newer(anchor, seq) => self.anchor = Some(seq),
            _ => {}
        }
    }

    fn expected(&self) -> Option<u32> {
        self.last_done
            .map(|done| done.wrapping_add(1))
            .or(self.anchor)
    }

    fn in_attesa(&self) -> usize {
        self.pending.values().map(|p| p.bytes).sum::<usize>()
            + self.complete.values().map(Vec::len).sum::<usize>()
    }

    fn too_far(&self, seq: u32) -> bool {
        let Some(expected) = self.expected() else {
            return false;
        };
        seq_newer(seq, expected) && seq.wrapping_sub(expected) > REORDER_WINDOW
    }

    fn take_ready(&mut self) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        while let Some(expected) = self.expected() {
            let Some(msg) = self.complete.remove(&expected) else {
                break;
            };
            out.push(msg);
            self.last_done = Some(expected);
            self.anchor = None;
        }
        out
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn datagramma_andata_e_ritorno() {
        let key = [7u8; 32];
        let mut c = 0u64;
        let msg = vec![9u8; 2500];
        let sealed = seal_screen(&key, 1, &mut c, 3, &msg, 1200).unwrap();
        assert!(sealed.len() > 1);
        let mut asm = ScreenAssemble::default();
        let mut got = None;
        for d in sealed {
            let (seq, frag, nfrag, part) = open_datagram(&key, 1, &d).unwrap();
            for m in asm.push(seq, frag, nfrag, part).unwrap() {
                got = Some(m);
            }
        }
        assert_eq!(got.unwrap(), msg);
        assert!(
            open_datagram(
                &key,
                2,
                &seal_screen(&key, 1, &mut c, 4, b"x", 1200).unwrap()[0]
            )
            .is_none()
        );
    }

    #[test]
    fn pezzo_in_ritardo_si_ricompone() {
        let mut asm = ScreenAssemble::default();
        assert!(asm.push(1, 0, 2, b"aa".to_vec()).unwrap().is_empty());
        // Il messaggio successivo può arrivare prima dell'ultimo pezzo.
        assert!(asm.push(2, 0, 1, b"bb".to_vec()).unwrap().is_empty());
        let got = asm.push(1, 1, 2, b"cc".to_vec()).unwrap();
        assert_eq!(got, vec![b"aacc".to_vec(), b"bb".to_vec()]);
    }

    #[test]
    fn messaggio_in_ritardo_ignorato() {
        let mut asm = ScreenAssemble::default();
        assert_eq!(
            asm.push(1, 0, 1, b"uno".to_vec()).unwrap(),
            vec![b"uno".to_vec()]
        );
        assert_eq!(
            asm.push(2, 0, 1, b"due".to_vec()).unwrap(),
            vec![b"due".to_vec()]
        );
        // Il primo messaggio, arrivato dopo, non deve tornare in coda.
        assert!(asm.push(1, 0, 1, b"uno".to_vec()).unwrap().is_empty());
        assert_eq!(
            asm.push(3, 0, 1, b"tre".to_vec()).unwrap(),
            vec![b"tre".to_vec()]
        );
    }

    #[test]
    fn la_memoria_in_attesa_ha_un_tetto() {
        let mut asm = ScreenAssemble::default();
        asm.push(1, 0, 1, b"uno".to_vec()).unwrap();
        // Il 2 non arriva mai; dopo arrivano messaggi enormi.
        let rotto = (3..20).any(|n| asm.push(n, 0, 1, vec![0; 3 << 20]).is_err());
        assert!(rotto && asm.in_attesa() <= MAX_ATTESA + (3 << 20));
    }

    #[test]
    fn messaggi_fuori_ordine_escono_in_sequenza() {
        let mut asm = ScreenAssemble::default();
        assert_eq!(
            asm.push(1, 0, 1, b"uno".to_vec()).unwrap(),
            vec![b"uno".to_vec()]
        );
        assert!(asm.push(3, 0, 1, b"tre".to_vec()).unwrap().is_empty());
        assert_eq!(
            asm.push(2, 0, 1, b"due".to_vec()).unwrap(),
            vec![b"due".to_vec(), b"tre".to_vec()]
        );
    }

    #[test]
    fn salto_oltre_la_finestra_chiede_immagine_intera() {
        let mut asm = ScreenAssemble::default();
        assert_eq!(
            asm.push(1, 0, 1, b"uno".to_vec()).unwrap(),
            vec![b"uno".to_vec()]
        );
        assert!(asm.push(3, 0, 1, b"tre".to_vec()).unwrap().is_empty());
        // 2 manca ancora; 2 + finestra + 1 è troppo avanti: il buco è una perdita.
        let far = 2 + REORDER_WINDOW + 1;
        assert!(asm.push(far, 0, 1, b"oltre".to_vec()).is_err());
        assert_eq!(
            asm.push(far + 1, 0, 1, b"dopo".to_vec()).unwrap(),
            vec![b"dopo".to_vec()]
        );
    }

    /// Divide un messaggio in pezzi da un byte già aperti.
    fn pezzi(asm: &mut ScreenAssemble, seq: u32, msg: &[u8], salta: &[u16]) -> usize {
        (0..msg.len())
            .filter(|i| !salta.contains(&(*i as u16)))
            .map(|i| {
                asm.push(seq, i as u16, msg.len() as u16, vec![msg[i]])
                    .unwrap()
                    .len()
            })
            .sum()
    }

    #[test]
    fn un_pezzo_perso_si_chiede_e_sblocca_le_immagini_dopo() {
        let mut asm = ScreenAssemble::default();
        let t = Instant::now();
        assert_eq!(pezzi(&mut asm, 1, b"abc", &[]), 1);
        assert_eq!(pezzi(&mut asm, 2, b"defg", &[1]), 0);
        assert_eq!(pezzi(&mut asm, 3, b"h", &[]), 0);
        // Prima può essere solo un ritardo.
        assert!(asm.da_ripetere(None, false, t).is_empty());
        let dopo = t + RITARDO;
        assert_eq!(asm.da_ripetere(None, false, dopo), vec![(2, vec![1])]);
        // Non si richiede a ogni giro.
        assert!(asm.da_ripetere(None, false, dopo).is_empty());
        let fuori = asm.push(2, 1, 4, b"e".to_vec()).unwrap();
        assert_eq!(fuori, vec![b"defg".to_vec(), b"h".to_vec()]);
        assert!(
            asm.da_ripetere(None, false, t + ATTESA_RIPETI * 9)
                .is_empty()
        );
    }

    #[test]
    fn la_coda_in_viaggio_non_si_chiede_finche_arrivano_pezzi() {
        let mut asm = ScreenAssemble::default();
        let t = Instant::now();
        pezzi(&mut asm, 1, b"a", &[]);
        pezzi(&mut asm, 2, b"bcde", &[2, 3]);
        assert!(asm.da_ripetere(Some(2), false, t).is_empty());
        assert!(asm.da_ripetere(Some(2), false, t + RITARDO * 4).is_empty());
        // Non arriva più niente: mancano la coda e il messaggio annunciato.
        assert!(asm.da_ripetere(Some(3), true, t + RITARDO * 4).is_empty());
        assert_eq!(
            asm.da_ripetere(Some(3), true, t + RITARDO * 5),
            vec![(2, vec![2, 3]), (3, vec![])]
        );
    }

    #[test]
    fn dopo_piu_richieste_senza_risposta_e_perso() {
        let mut asm = ScreenAssemble::default();
        let mut t = Instant::now();
        pezzi(&mut asm, 1, b"a", &[]);
        pezzi(&mut asm, 3, b"c", &[]);
        let mut chieste = 0;
        for _ in 0..400 {
            chieste += asm.da_ripetere(None, false, t).len();
            if asm.perso(t) {
                break;
            }
            t += Duration::from_millis(20);
        }
        assert_eq!(chieste, MAX_RICHIESTE as usize);
        assert!(asm.perso(t));
        asm.give_up(None);
        assert!(!asm.perso(t));
    }

    #[test]
    fn la_storia_rimanda_uguale_con_un_limite() {
        let mut s = Storia::default();
        s.ricorda(5, vec![b"x".to_vec(), b"y".to_vec()]);
        assert_eq!(s.rimanda(&[(5, vec![1])]), vec![b"y".to_vec()]);
        assert_eq!(s.rimanda(&[(5, vec![]), (6, vec![])]).len(), 2);
        assert_eq!(s.rimanda(&[(5, vec![9])]).len(), 0);
        s.rimanda(&[(5, vec![0])]);
        assert!(s.rimanda(&[(5, vec![0])]).is_empty());
        for n in 0..100 {
            s.ricorda(100 + n, vec![vec![0; 100_000]]);
        }
        assert!(s.byte <= STORIA_BYTE && s.messaggi.len() <= STORIA_MESSAGGI);
    }

    #[test]
    fn richieste_rotte_si_rifiutano() {
        let r = vec![(7, vec![1, 2]), (9, vec![])];
        let b = scrivi_richieste(&r);
        assert_eq!(leggi_richieste(&b).unwrap(), r);
        for n in 1..b.len() {
            if let Some(v) = leggi_richieste(&b[..n]) {
                assert!(v.len() < r.len());
            }
        }
        assert!(leggi_richieste(&[0, 0, 0, 1, 255, 255]).is_none());
    }

    #[test]
    fn un_immagine_grande_su_linea_lenta_non_e_persa() {
        let mut asm = ScreenAssemble::default();
        let mut t = Instant::now();
        pezzi(&mut asm, 1, b"a", &[]);
        // Manca il primo pezzo; gli altri arrivano per quattro secondi.
        for f in 1..200u16 {
            asm.push(2, f, 201, vec![0]).unwrap();
            asm.da_ripetere(None, false, t);
            assert!(!asm.perso(t), "pezzo {f}");
            t += Duration::from_millis(20);
        }
    }
}
