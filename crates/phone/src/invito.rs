//! Invito per il cellulare: ciò che c'è nel QR e come il tecnico riconosce il
//! telefono giusto anche se il centralino fosse ostile.
//!
//! Il QR contiene `https://<centralino>/t#<invito>`. La parte dopo `#` non
//! viene mai inviata al server dal browser: resta tra il programma del tecnico,
//! il PC del cliente (che mostra il QR) e il telefono.
//!
//! - `id` (16 byte): serve al centralino per instradare offerta e risposta.
//! - `segreto` (32 byte): il telefono firma con HMAC-SHA256 l'impronta del
//!   proprio certificato DTLS; il tecnico accetta solo quell'impronta.
//! - `impronta` (32 byte): SHA-256 del certificato DTLS del tecnico; il
//!   telefono accetta la risposta solo se contiene questa impronta.
//!
//! Così il centralino non può né sostituirsi al telefono né al tecnico: vede
//! solo pacchetti cifrati DTLS-SRTP.

use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;

use crate::PhoneError;

/// Versione del formato dell'invito.
pub const VERSIONE: &str = "1";
/// Prefisso del messaggio firmato dal telefono (separazione dei domini).
pub const DOMINIO_MAC: &[u8] = b"TERS-INDUSTRY-telefono-offerta-1";
/// Durata di un invito non usato (secondi).
pub const DURATA_SECONDI: u64 = 120;

/// Invito al collegamento del cellulare.
#[derive(Clone, PartialEq, Eq)]
pub struct Invito {
    /// Identificativo per il centralino.
    pub id: [u8; 16],
    /// Segreto condiviso con il telefono (mai inviato al centralino).
    pub segreto: [u8; 32],
    /// Impronta SHA-256 del certificato DTLS del tecnico.
    pub impronta: [u8; 32],
}

impl std::fmt::Debug for Invito {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Invito")
            .field("id", &base64url(&self.id))
            .finish_non_exhaustive()
    }
}

impl Invito {
    /// Nuovo invito con id e segreto casuali.
    pub fn nuovo(impronta: [u8; 32]) -> Result<Self, PhoneError> {
        let mut id = [0u8; 16];
        let mut segreto = [0u8; 32];
        getrandom::fill(&mut id).map_err(|_| PhoneError::Crypto("random"))?;
        getrandom::fill(&mut segreto).map_err(|_| PhoneError::Crypto("random"))?;
        Ok(Invito {
            id,
            segreto,
            impronta,
        })
    }

    /// Testo dopo `#` nell'indirizzo: `1.<id>.<segreto>.<impronta>` in base64url.
    pub fn frammento(&self) -> String {
        format!(
            "{VERSIONE}.{}.{}.{}",
            base64url(&self.id),
            base64url(&self.segreto),
            base64url(&self.impronta)
        )
    }

    /// Indirizzo completo da mettere nel QR.
    pub fn indirizzo(&self, base: &str) -> String {
        format!("{}/t#{}", base.trim_end_matches('/'), self.frammento())
    }

    /// Legge un frammento (prove e programma del cliente).
    pub fn da_frammento(s: &str) -> Result<Self, PhoneError> {
        let mut p = s.trim().trim_start_matches('#').split('.');
        let (Some(v), Some(a), Some(b), Some(c), None) =
            (p.next(), p.next(), p.next(), p.next(), p.next())
        else {
            return Err(PhoneError::Invito("formato"));
        };
        if v != VERSIONE {
            return Err(PhoneError::Invito("versione"));
        }
        Ok(Invito {
            id: fisso(a)?,
            segreto: fisso(b)?,
            impronta: fisso(c)?,
        })
    }

    /// Id in base64url (come lo vede il centralino).
    pub fn id_testo(&self) -> String {
        base64url(&self.id)
    }

    /// Firma attesa per l'impronta del telefono.
    pub fn mac(&self, impronta_telefono: &[u8; 32]) -> [u8; 32] {
        // HMAC accetta chiavi di ogni lunghezza: l'errore non può capitare.
        let Ok(mut m) = <Hmac<Sha256> as KeyInit>::new_from_slice(&self.segreto) else {
            return [0; 32];
        };
        m.update(DOMINIO_MAC);
        m.update(&self.id);
        m.update(impronta_telefono);
        m.finalize().into_bytes().into()
    }

    /// Controlla la firma del telefono in tempo costante.
    pub fn verifica_mac(&self, impronta_telefono: &[u8; 32], mac: &[u8]) -> bool {
        let Ok(mut m) = <Hmac<Sha256> as KeyInit>::new_from_slice(&self.segreto) else {
            return false;
        };
        m.update(DOMINIO_MAC);
        m.update(&self.id);
        m.update(impronta_telefono);
        m.verify_slice(mac).is_ok()
    }
}

/// Impronta `sha-256` del certificato DTLS dichiarata in un SDP.
///
/// Tutte le righe `a=fingerprint:sha-256` devono avere lo stesso valore; senza
/// riga o con valori diversi l'offerta è rifiutata.
pub fn impronta_sdp(sdp: &str) -> Result<[u8; 32], PhoneError> {
    let mut trovata: Option<[u8; 32]> = None;
    for riga in sdp.lines() {
        let Some(r) = riga.trim().strip_prefix("a=fingerprint:") else {
            continue;
        };
        let mut parti = r.split_whitespace();
        let (Some(alg), Some(hex), None) = (parti.next(), parti.next(), parti.next()) else {
            return Err(PhoneError::Sdp("impronta"));
        };
        if !alg.eq_ignore_ascii_case("sha-256") {
            return Err(PhoneError::Sdp("fingerprint is not sha-256"));
        }
        let mut v = [0u8; 32];
        let mut n = 0;
        for byte in hex.split(':') {
            let b = u8::from_str_radix(byte, 16).map_err(|_| PhoneError::Sdp("impronta"))?;
            if byte.len() != 2 || n >= 32 {
                return Err(PhoneError::Sdp("impronta"));
            }
            v[n] = b;
            n += 1;
        }
        if n != 32 {
            return Err(PhoneError::Sdp("impronta"));
        }
        match trovata {
            Some(t) if t != v => return Err(PhoneError::Sdp("fingerprints differ")),
            _ => trovata = Some(v),
        }
    }
    trovata.ok_or(PhoneError::Sdp("fingerprint missing"))
}

const ALFABETO: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// base64url senza `=` finali.
pub fn base64url(dati: &[u8]) -> String {
    let mut s = String::with_capacity(dati.len().div_ceil(3) * 4);
    for c in dati.chunks(3) {
        let n = (c[0] as u32) << 16
            | (*c.get(1).unwrap_or(&0) as u32) << 8
            | *c.get(2).unwrap_or(&0) as u32;
        let k = c.len() + 1;
        for i in 0..k {
            s.push(ALFABETO[(n >> (18 - 6 * i) & 63) as usize] as char);
        }
    }
    s
}

/// Decodifica base64url senza `=`.
pub fn da_base64url(s: &str) -> Result<Vec<u8>, PhoneError> {
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let mut acc = 0u32;
    let mut bit = 0;
    for ch in s.bytes() {
        let v = ALFABETO
            .iter()
            .position(|&a| a == ch)
            .ok_or(PhoneError::Invito("base64"))? as u32;
        acc = acc << 6 | v;
        bit += 6;
        if bit >= 8 {
            bit -= 8;
            out.push((acc >> bit) as u8);
            acc &= (1 << bit) - 1;
        }
    }
    // Bit avanzati diversi da zero o lunghezza impossibile: testo non canonico.
    if acc != 0 || s.len() % 4 == 1 {
        return Err(PhoneError::Invito("base64"));
    }
    Ok(out)
}

fn fisso<const N: usize>(s: &str) -> Result<[u8; N], PhoneError> {
    da_base64url(s)?
        .try_into()
        .map_err(|_| PhoneError::Invito("lunghezza"))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn invito_vale_due_minuti() {
        assert_eq!(DURATA_SECONDI, 120);
    }

    #[test]
    fn frammento_andata_e_ritorno() {
        let i = Invito::nuovo([7; 32]).unwrap();
        let f = i.frammento();
        assert_eq!(Invito::da_frammento(&f).unwrap(), i);
        assert_eq!(Invito::da_frammento(&format!("#{f}")).unwrap(), i);
        assert!(Invito::da_frammento(&f.replacen('1', "2", 1)).is_err());
        assert!(Invito::da_frammento(&format!("{f}.x")).is_err());
        assert!(
            i.indirizzo("https://ters-industry.example/")
                .starts_with("https://ters-industry.example/t#1.")
        );
    }

    #[test]
    fn base64_come_lo_standard() {
        assert_eq!(base64url(b""), "");
        assert_eq!(base64url(b"f"), "Zg");
        assert_eq!(base64url(b"fo"), "Zm8");
        assert_eq!(base64url(b"foo"), "Zm9v");
        assert_eq!(base64url(&[0xfb, 0xff]), "-_8");
        for n in 0..40u8 {
            let d: Vec<u8> = (0..n).map(|x| x.wrapping_mul(37)).collect();
            assert_eq!(da_base64url(&base64url(&d)).unwrap(), d);
        }
        assert!(da_base64url("Zh").is_err()); // bit avanzati non nulli
        assert!(da_base64url("Z").is_err());
        assert!(da_base64url("Zm9v=").is_err());
    }

    #[test]
    fn firma_del_telefono() {
        let i = Invito::nuovo([1; 32]).unwrap();
        let fp = [9u8; 32];
        let mac = i.mac(&fp);
        assert!(i.verifica_mac(&fp, &mac));
        assert!(!i.verifica_mac(&[8; 32], &mac));
        let altro = Invito::nuovo([1; 32]).unwrap();
        assert!(!altro.verifica_mac(&fp, &mac));
        assert!(!i.verifica_mac(&fp, &mac[..31]));
    }

    #[test]
    fn impronta_da_sdp() {
        let hex: Vec<String> = (0..32).map(|b| format!("{b:02X}")).collect();
        let riga = format!("a=fingerprint:sha-256 {}", hex.join(":"));
        let sdp = format!("v=0\r\n{riga}\r\nm=audio\r\n{riga}\r\n");
        let fp = impronta_sdp(&sdp).unwrap();
        assert_eq!(fp[31], 31);
        let diverso = sdp.replacen(":1F", ":1E", 1);
        assert!(impronta_sdp(&format!("{diverso}{riga}\r\n")).is_err());
        assert!(impronta_sdp("v=0\r\n").is_err());
        assert!(impronta_sdp(&sdp.replace("sha-256", "sha-1")).is_err());
    }
}
