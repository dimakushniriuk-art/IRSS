//! Compressione esatta dei riquadri. Le schermate hanno pochi colori: ogni
//! riquadro diventa una tavolozza con indici da 1, 2, 4 o 8 bit, molto più
//! piccola dei pixel. I riquadri con tanti colori (foto) usano un filtro per
//! riga, come i PNG. Niente si perde mai.

use crate::ScreenError;

/// Tavolozza con indici impacchettati.
pub(crate) const TAVOLOZZA: u8 = 1;
/// Tre canali con filtro per riga.
pub(crate) const COLORI: u8 = 2;

/// Livello di deflate: oltre si guadagna poco e si perde fluidità.
const LIVELLO: u8 = 3;

const CASELLE: usize = 1024;

/// Colori del riquadro e indice di ogni pixel. `None` oltre 256 colori.
fn tavolozza(px: &[u8]) -> Option<(Vec<u32>, Vec<u8>)> {
    let mut colori: Vec<u32> = Vec::with_capacity(16);
    let mut posto = [u16::MAX; CASELLE];
    let mut indici = Vec::with_capacity(px.len() / 4);
    let (mut ultimo, mut suo) = (u32::MAX, 0u8);
    for p in px.chunks_exact(4) {
        let c = u32::from_le_bytes([p[0], p[1], p[2], 0]);
        if c != ultimo {
            let mut i = (c.wrapping_mul(0x9E37_79B1) >> 22) as usize;
            loop {
                match posto[i] {
                    u16::MAX => {
                        if colori.len() == 256 {
                            return None;
                        }
                        posto[i] = colori.len() as u16;
                        suo = colori.len() as u8;
                        colori.push(c);
                        break;
                    }
                    k if colori[usize::from(k)] == c => {
                        suo = k as u8;
                        break;
                    }
                    _ => i = (i + 1) % CASELLE,
                }
            }
            ultimo = c;
        }
        indici.push(suo);
    }
    Some((colori, indici))
}

fn bit_per(colori: usize) -> usize {
    match colori {
        0..=1 => 0,
        2 => 1,
        3..=4 => 2,
        5..=16 => 4,
        _ => 8,
    }
}

/// Comprime `px` (RGBA, righe di `w` pixel).
pub(crate) fn comprimi(px: &[u8], w: u32) -> (u8, Vec<u8>) {
    let w = w as usize;
    if let Some((colori, indici)) = tavolozza(px) {
        let bit = bit_per(colori.len());
        let mut grezzo = Vec::with_capacity(1 + colori.len() * 3 + indici.len() * bit / 8 + 64);
        grezzo.push((colori.len() - 1) as u8);
        for c in &colori {
            grezzo.extend_from_slice(&c.to_le_bytes()[..3]);
        }
        if let Some(per_byte) = 8usize.checked_div(bit) {
            for riga in indici.chunks_exact(w) {
                for gruppo in riga.chunks(per_byte) {
                    let mut b = 0u8;
                    for (k, i) in gruppo.iter().enumerate() {
                        b |= i << (k * bit);
                    }
                    grezzo.push(b);
                }
            }
        }
        return (
            TAVOLOZZA,
            miniz_oxide::deflate::compress_to_vec(&grezzo, LIVELLO),
        );
    }
    (
        COLORI,
        miniz_oxide::deflate::compress_to_vec(&filtra(px, w), LIVELLO),
    )
}

/// Ogni riga: un byte di filtro (0 sinistra, 1 sopra), poi le differenze.
fn filtra(px: &[u8], w: usize) -> Vec<u8> {
    let passo = w * 4;
    let mut out = Vec::with_capacity(px.len() / 4 * 3 + px.len() / passo.max(1));
    let vuota = vec![0u8; passo];
    let mut sopra: &[u8] = &vuota;
    for riga in px.chunks_exact(passo) {
        let costo = |d: u8| u32::from((d as i8).unsigned_abs());
        let (mut s, mut u) = (0u32, 0u32);
        for i in (0..passo).filter(|i| i % 4 < 3) {
            let sx = if i >= 4 { riga[i - 4] } else { 0 };
            s += costo(riga[i].wrapping_sub(sx));
            u += costo(riga[i].wrapping_sub(sopra[i]));
        }
        let su = u < s;
        out.push(u8::from(su));
        for i in (0..passo).filter(|i| i % 4 < 3) {
            let prima = if su {
                sopra[i]
            } else if i >= 4 {
                riga[i - 4]
            } else {
                0
            };
            out.push(riga[i].wrapping_sub(prima));
        }
        sopra = riga;
    }
    out
}

const ERRORE: ScreenError = ScreenError::Invalid("tile length");

/// Ricostruisce un riquadro `w`×`h` in RGBA. I dati arrivano dalla rete: ogni
/// lunghezza è controllata e non si espande mai oltre il necessario.
pub(crate) fn espandi(tipo: u8, dati: &[u8], w: u32, h: u32) -> Result<Vec<u8>, ScreenError> {
    let (w, h) = (w as usize, h as usize);
    let massimo = match tipo {
        TAVOLOZZA => 1 + 256 * 3 + w * h,
        COLORI => (1 + w * 3) * h,
        _ => return Err(ScreenError::Invalid("unknown compression")),
    };
    let grezzo = miniz_oxide::inflate::decompress_to_vec_with_limit(dati, massimo)
        .map_err(|_| ScreenError::Invalid("compression"))?;
    let mut px = Vec::with_capacity(w * h * 4);
    if tipo == TAVOLOZZA {
        let (n, resto) = grezzo.split_first().ok_or(ERRORE)?;
        let n = usize::from(*n) + 1;
        let (colori, indici) = resto.split_at_checked(n * 3).ok_or(ERRORE)?;
        let bit = bit_per(n);
        if bit == 0 {
            if !indici.is_empty() {
                return Err(ERRORE);
            }
            for _ in 0..w * h {
                px.extend_from_slice(&[colori[0], colori[1], colori[2], 255]);
            }
            return Ok(px);
        }
        let per_byte = 8 / bit;
        let passo = w.div_ceil(per_byte);
        if indici.len() != passo * h {
            return Err(ERRORE);
        }
        let maschera = (0xFFu16 >> (8 - bit)) as u8;
        for riga in indici.chunks_exact(passo) {
            for x in 0..w {
                let i = usize::from(riga[x / per_byte] >> (x % per_byte * bit) & maschera);
                let c = colori.get(i * 3..i * 3 + 3).ok_or(ERRORE)?;
                px.extend_from_slice(&[c[0], c[1], c[2], 255]);
            }
        }
        return Ok(px);
    }
    if grezzo.len() != massimo {
        return Err(ERRORE);
    }
    for (y, riga) in grezzo.chunks_exact(1 + w * 3).enumerate() {
        if riga[0] > 1 {
            return Err(ScreenError::Invalid("tile filter"));
        }
        for x in 0..w {
            for c in 0..3 {
                let qui = (y * w + x) * 4 + c;
                let prima = match (riga[0], x, y) {
                    (0, 0, _) | (1, _, 0) => 0,
                    (0, ..) => px[qui - 4],
                    _ => px[qui - w * 4],
                };
                px.push(riga[1 + x * 3 + c].wrapping_add(prima));
            }
            px.push(255);
        }
    }
    Ok(px)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn ogni_riquadro_torna_identico() {
        for colori in [1u32, 2, 3, 5, 16, 17, 256, 4000] {
            for (w, h) in [(64u32, 64u32), (63, 5), (1, 1), (7, 64)] {
                let px: Vec<u8> = (0..w * h)
                    .flat_map(|i| {
                        let c = i.wrapping_mul(2_654_435_761) >> 7;
                        let c = c % colori;
                        [c as u8, (c >> 8) as u8 ^ 7, (c * 3) as u8, 255]
                    })
                    .collect();
                let (t, z) = comprimi(&px, w);
                assert_eq!(espandi(t, &z, w, h).unwrap(), px, "{colori} {w}x{h}");
                // Tagliato o con altre misure si rifiuta.
                assert!(espandi(t, &z[..z.len() / 2], w, h).is_err());
                assert!(colori == 1 || w * h == 1 || espandi(t, &z, w, h + 1).is_err());
            }
        }
        assert!(espandi(9, &[], 4, 4).is_err());
    }

    #[test]
    fn una_bomba_non_si_espande() {
        let bomba = miniz_oxide::deflate::compress_to_vec(&vec![0u8; 50_000_000], 6);
        assert!(espandi(TAVOLOZZA, &bomba, 64, 64).is_err());
        assert!(espandi(COLORI, &bomba, 64, 64).is_err());
    }
}
