//! Schermo su datagrammi QUIC, cifrati da capo a capo.
//!
//! Il relay inoltra i datagrammi senza aprirli. Ogni datagramma è AES-256-GCM
//! con una chiave ricavata dall'exporter TLS della sessione: un pacchetto perso
//! non blocca i successivi.

use crate::TransportError;
use aes_gcm::aead::{Aead, Payload};
use aes_gcm::{Aes256Gcm, KeyInit, Nonce};
use std::collections::BTreeMap;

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
const REORDER_WINDOW: u32 = 8;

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
}

impl ScreenAssemble {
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
        if self.too_far(seq) {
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
}
