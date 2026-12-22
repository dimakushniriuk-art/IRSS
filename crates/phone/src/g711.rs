//! Audio G.711 legge µ (PCMU), 8 kHz: codifica e decodifica scritte qui dalla
//! norma ITU-T G.711. Tutti i browser lo supportano in WebRTC.
//! È la qualità del telefono fisso; resta come ripiego se il telefono non offre Opus.

/// Campioni al secondo.
pub const FREQUENZA: u32 = 8000;
/// Campioni in un pacchetto da 20 ms.
pub const CAMPIONI_20MS: usize = 160;

const BIAS: i32 = 0x84;
const CLIP: i32 = 32635;

/// Un campione lineare a 16 bit → un byte µ-law.
pub fn codifica(campione: i16) -> u8 {
    let mut s = campione as i32;
    let segno = if s < 0 {
        s = -s;
        0x80
    } else {
        0
    };
    s = s.min(CLIP) + BIAS;
    // Esponente = posizione del bit più alto sopra il bit 7.
    let mut esp = 7;
    let mut maschera = 0x4000;
    while esp > 0 && s & maschera == 0 {
        esp -= 1;
        maschera >>= 1;
    }
    let mantissa = (s >> (esp + 3)) & 0x0f;
    !(segno | (esp << 4) as u8 | mantissa as u8)
}

/// Un byte µ-law → un campione lineare a 16 bit.
pub fn decodifica(byte: u8) -> i16 {
    let u = !byte;
    let esp = ((u >> 4) & 0x07) as i32;
    let mantissa = (u & 0x0f) as i32;
    let s = (((mantissa << 3) + BIAS) << esp) - BIAS;
    if u & 0x80 != 0 { -s as i16 } else { s as i16 }
}

/// Codifica un blocco.
pub fn codifica_blocco(pcm: &[i16]) -> Vec<u8> {
    pcm.iter().map(|&c| codifica(c)).collect()
}

/// Decodifica un blocco.
pub fn decodifica_blocco(dati: &[u8]) -> Vec<i16> {
    dati.iter().map(|&b| decodifica(b)).collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn valori_noti() {
        // Silenzio e estremi secondo la tabella della norma.
        assert_eq!(codifica(0), 0xff);
        assert_eq!(decodifica(0xff), 0);
        assert_eq!(decodifica(0x7f), 0);
        assert_eq!(decodifica(0x00), -32124);
        assert_eq!(decodifica(0x80), 32124);
        assert_eq!(codifica(i16::MAX), 0x80);
        assert_eq!(codifica(i16::MIN), 0x00);
    }

    #[test]
    fn andata_e_ritorno() {
        // Ogni byte decodificato e ricodificato torna uguale (tranne lo zero negativo).
        for b in 0..=255u8 {
            let c = decodifica(b);
            let r = codifica(c);
            assert_eq!(decodifica(r), c, "byte {b:#x}");
        }
        // L'errore resta entro il passo del segmento (circa 3%).
        for c in (-32000i32..32000).step_by(37) {
            let d = decodifica(codifica(c as i16)) as i32;
            assert!((d - c).abs() <= (c.abs() / 16).max(8), "{c} → {d}");
        }
    }
}
