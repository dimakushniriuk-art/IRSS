//! Audio Opus a 48 kHz, 20 ms, mono. Il resto del telefono resta a 8 kHz:
//! qui si ricampiona in modo lineare.

use opus_rs::{Application, OpusDecoder, OpusEncoder};

/// Campioni Opus in 20 ms a 48 kHz.
pub const CAMPIONI_20MS: usize = 960;
/// Frequenza Opus.
pub const FREQUENZA: u32 = 48_000;

/// Codificatore.
pub struct Encoder {
    inner: OpusEncoder,
}

/// Decodificatore.
pub struct Decoder {
    inner: OpusDecoder,
}

impl Encoder {
    /// Voce, 24 kbit/s.
    pub fn new() -> Result<Self, String> {
        let mut inner =
            OpusEncoder::new(48_000, 1, Application::Voip).map_err(|e| e.to_string())?;
        inner.bitrate_bps = 24_000;
        inner.use_cbr = true;
        Ok(Self { inner })
    }

    /// Codifica 20 ms.
    pub fn encode(&mut self, pcm: &[i16]) -> Result<Vec<u8>, String> {
        if pcm.len() != CAMPIONI_20MS {
            return Err("frame Opus must be 20 ms".into());
        }
        let mut out = vec![0u8; 400];
        let n = self
            .inner
            .encode_i16(pcm, CAMPIONI_20MS, &mut out)
            .map_err(|e| e.to_string())?;
        out.truncate(n);
        Ok(out)
    }
}

impl Decoder {
    /// Nuovo decodificatore.
    pub fn new() -> Result<Self, String> {
        let inner = OpusDecoder::new(48_000, 1).map_err(|e| e.to_string())?;
        Ok(Self { inner })
    }

    /// Decodifica un pacchetto. Dati casuali: errore, mai panico.
    pub fn decode(&mut self, packet: &[u8]) -> Result<Vec<i16>, String> {
        let mut pcm = vec![0.0f32; CAMPIONI_20MS];
        let n = self
            .inner
            .decode(packet, CAMPIONI_20MS, &mut pcm)
            .map_err(|e| e.to_string())?;
        Ok(pcm[..n]
            .iter()
            .map(|s| (s.clamp(-1.0, 1.0) * 32767.0) as i16)
            .collect())
    }
}

/// 8 kHz → 48 kHz, interpolazione lineare.
pub fn upsample_8k_to_48k(pcm: &[i16]) -> Vec<i16> {
    let mut out = Vec::with_capacity(pcm.len() * 6);
    for i in 0..pcm.len() {
        let a = pcm[i] as i32;
        let b = pcm.get(i + 1).copied().unwrap_or(pcm[i]) as i32;
        for k in 0..6 {
            out.push((a + (b - a) * k / 6) as i16);
        }
    }
    out
}

/// 48 kHz → 8 kHz, media di 6 campioni.
pub fn downsample_48k_to_8k(pcm: &[i16]) -> Vec<i16> {
    pcm.chunks(6)
        .map(|c| (c.iter().map(|&s| s as i32).sum::<i32>() / c.len() as i32) as i16)
        .collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn andata_e_ritorno_di_un_tono() {
        let mut enc = Encoder::new().unwrap();
        let mut dec = Decoder::new().unwrap();
        let pcm: Vec<i16> = (0..CAMPIONI_20MS)
            .map(|i| {
                ((i as f32 * 440.0 * 2.0 * std::f32::consts::PI / 48_000.0).sin() * 8000.0) as i16
            })
            .collect();
        let packet = enc.encode(&pcm).unwrap();
        assert!(!packet.is_empty());
        let back = dec.decode(&packet).unwrap();
        assert_eq!(back.len(), CAMPIONI_20MS);
        let energy: i64 = back.iter().map(|&s| (s as i64) * (s as i64)).sum();
        assert!(energy > 0, "il tono deve restare udibile");
    }

    #[test]
    fn dati_casuali_non_fermano_il_decoder() {
        let mut dec = Decoder::new().unwrap();
        let mut seed = 1u32;
        for n in 0..200 {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let len = (seed % 80) as usize;
            let packet: Vec<u8> = (0..len)
                .map(|i| seed.wrapping_add(i as u32) as u8)
                .collect();
            let _ = dec.decode(&packet);
            let _ = n;
        }
    }

    #[test]
    fn ricampionamento_andata_e_ritorno() {
        let pcm: Vec<i16> = (0..160).map(|i| (i * 20) as i16).collect();
        let up = upsample_8k_to_48k(&pcm);
        assert_eq!(up.len(), 960);
        let down = downsample_48k_to_8k(&up);
        assert_eq!(down.len(), 160);
    }
}
