//! Schermo su datagrammi QUIC, cifrati da capo a capo.
//!
//! Il relay inoltra i datagrammi senza aprirli. Ogni datagramma è AES-256-GCM
//! con una chiave ricavata dall'exporter TLS della sessione: un pacchetto perso
//! non blocca i successivi.

use crate::TransportError;
use aes_gcm::aead::{Aead, Payload};
use aes_gcm::{Aes256Gcm, KeyInit, Nonce};

/// Etichetta dell'exporter TLS per la chiave dei datagrammi.
pub const DATAGRAM_LABEL: &[u8] = b"EXPORTER-IRSS-datagram";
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
                    aad: b"irss-dgram",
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
                aad: b"irss-dgram",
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

/// Ricompone i pezzi. Un buco (pezzo perso) scarta il messaggio incompleto.
/// Un messaggio più vecchio dell'ultimo consegnato si ignora: i datagrammi
/// possono arrivare fuori ordine, e un delta VP8 vecchio rovina il flusso nuovo.
#[derive(Default)]
pub struct ScreenAssemble {
    cur: Option<(u32, Partial)>,
    last_done: Option<u32>,
}

impl ScreenAssemble {
    /// Aggiunge un pezzo. `Some(msg)` se il messaggio è completo.
    /// `Err(())` se manca un pezzo o un numero di sequenza: serve un'immagine intera.
    pub fn push(
        &mut self,
        seq: u32,
        frag: u16,
        nfrag: u16,
        data: Vec<u8>,
    ) -> Result<Option<Vec<u8>>, ()> {
        if let Some(done) = self.last_done
            && !seq_newer(seq, done)
        {
            return Ok(None);
        }
        if self.cur.is_none()
            && let Some(done) = self.last_done
            && seq != done.wrapping_add(1)
        {
            // Salto di sequenza: questo messaggio non si applica.
            self.last_done = Some(seq);
            return Err(());
        }
        let mut lost = false;
        match &self.cur {
            Some((s, _)) if *s != seq => {
                if !seq_newer(seq, *s) {
                    return Ok(None);
                }
                lost = true;
                self.cur = None;
            }
            _ => {}
        }
        let slot = self.cur.get_or_insert_with(|| {
            (
                seq,
                Partial {
                    nfrag,
                    parts: vec![None; nfrag as usize],
                    got: 0,
                    bytes: 0,
                },
            )
        });
        if slot.1.nfrag != nfrag {
            self.cur = None;
            return Err(());
        }
        let p = &mut slot.1;
        let i = frag as usize;
        if p.parts[i].is_none() {
            p.bytes = p.bytes.saturating_add(data.len());
            if p.bytes > MAX_MSG {
                self.cur = None;
                return Err(());
            }
            p.parts[i] = Some(data);
            p.got += 1;
        }
        if p.got == p.nfrag {
            let mut msg = Vec::with_capacity(p.bytes);
            for part in p.parts.drain(..) {
                msg.extend(part.unwrap_or_default());
            }
            self.last_done = Some(seq);
            self.cur = None;
            if lost {
                return Err(());
            }
            return Ok(Some(msg));
        }
        if lost { Err(()) } else { Ok(None) }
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
            if let Some(m) = asm.push(seq, frag, nfrag, part).unwrap() {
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
    fn pezzo_perso_chiede_immagine_intera() {
        let mut asm = ScreenAssemble::default();
        assert!(asm.push(1, 0, 2, b"aa".to_vec()).unwrap().is_none());
        assert!(asm.push(2, 0, 1, b"bb".to_vec()).is_err());
    }

    #[test]
    fn messaggio_in_ritardo_ignorato() {
        let mut asm = ScreenAssemble::default();
        assert_eq!(asm.push(1, 0, 1, b"uno".to_vec()).unwrap().unwrap(), b"uno");
        assert_eq!(asm.push(2, 0, 1, b"due".to_vec()).unwrap().unwrap(), b"due");
        // Il primo messaggio, arrivato dopo, non deve tornare in coda.
        assert!(asm.push(1, 0, 1, b"uno".to_vec()).unwrap().is_none());
        assert_eq!(asm.push(3, 0, 1, b"tre".to_vec()).unwrap().unwrap(), b"tre");
    }

    #[test]
    fn salto_di_sequenza_chiede_immagine_intera() {
        let mut asm = ScreenAssemble::default();
        assert_eq!(asm.push(1, 0, 1, b"uno".to_vec()).unwrap().unwrap(), b"uno");
        assert!(asm.push(3, 0, 1, b"tre".to_vec()).is_err());
        assert_eq!(asm.push(4, 0, 1, b"qua".to_vec()).unwrap().unwrap(), b"qua");
    }
}
