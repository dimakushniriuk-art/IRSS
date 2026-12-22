//! Motore Marian (OPUS-MT) su CPU con `candle`: decodifica «greedy».

use crate::{Engine, TranslateError, Vocab};
use candle_core::{DType, Device, Tensor};
use candle_nn::VarBuilder;
use candle_transformers::models::marian::{Config, MTModel};
use std::path::Path;

/// Massimo numero di pezzi in ingresso per frase.
pub const MAX_INPUT: usize = 400;

/// Modello caricato per una coppia di lingue.
pub struct MarianEngine {
    model: MTModel,
    cfg: Config,
    vocab: Vocab,
    device: Device,
}

impl std::fmt::Debug for MarianEngine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("MarianEngine")
    }
}

fn eng(e: impl std::fmt::Display) -> TranslateError {
    TranslateError::Engine(e.to_string())
}

impl MarianEngine {
    /// Carica dalla cartella (già verificata con il manifesto).
    pub fn load(dir: &Path) -> Result<Self, TranslateError> {
        let bad = |m: String| TranslateError::BadModel(dir.display().to_string(), m);
        let cfg: Config = serde_json::from_slice(
            &std::fs::read(dir.join("config.json")).map_err(|e| bad(e.to_string()))?,
        )
        .map_err(|e| bad(format!("config.json: {e}")))?;
        let vocab = Vocab::from_json(
            &std::fs::read(dir.join("vocab.irss.json")).map_err(|e| bad(e.to_string()))?,
        )?;
        let weights =
            std::fs::read(dir.join("model.safetensors")).map_err(|e| bad(e.to_string()))?;
        Self::from_parts(cfg, vocab, weights)
    }

    /// Crea il motore da configurazione, vocabolario e pesi (safetensors).
    pub fn from_parts(cfg: Config, vocab: Vocab, weights: Vec<u8>) -> Result<Self, TranslateError> {
        let device = Device::Cpu;
        // Lettura dalla memoria (niente mmap: nessun `unsafe`).
        let vb =
            VarBuilder::from_buffered_safetensors(weights, DType::F32, &device).map_err(eng)?;
        let model = MTModel::new(&cfg, vb).map_err(eng)?;
        Ok(MarianEngine {
            model,
            cfg,
            vocab,
            device,
        })
    }

    fn run(&mut self, ids: &[u32]) -> candle_core::Result<Vec<u32>> {
        self.model.reset_kv_cache();
        let tokens = Tensor::new(ids, &self.device)?.unsqueeze(0)?;
        let enc = self.model.encoder().forward(&tokens, 0)?;
        let max_out = ids.len() * 2 + 16;
        let mut out = vec![self.cfg.decoder_start_token_id];
        for i in 0..max_out {
            let ctx = if i >= 1 { 1 } else { out.len() };
            let start = out.len().saturating_sub(ctx);
            let input = Tensor::new(&out[start..], &self.device)?.unsqueeze(0)?;
            let logits = self.model.decode(&input, &enc, start)?.squeeze(0)?;
            let last = logits.get(logits.dim(0)? - 1)?;
            let mut v: Vec<f32> = last.to_dtype(DType::F32)?.to_vec1()?;
            // Il segnaposto di riempimento non va mai generato.
            if let Some(p) = v.get_mut(self.cfg.pad_token_id as usize) {
                *p = f32::NEG_INFINITY;
            }
            let next = v
                .iter()
                .enumerate()
                .max_by(|a, b| a.1.total_cmp(b.1))
                .map_or(self.cfg.eos_token_id, |(i, _)| i as u32);
            if next == self.cfg.eos_token_id || next == self.cfg.forced_eos_token_id {
                break;
            }
            out.push(next);
        }
        Ok(out[1..].to_vec())
    }
}

impl Engine for MarianEngine {
    fn translate(&mut self, sentence: &str) -> Result<String, TranslateError> {
        let mut ids = self.vocab.encode(sentence);
        if ids.is_empty() {
            return Ok(String::new());
        }
        if ids.len() > MAX_INPUT {
            return Err(TranslateError::TooLong);
        }
        ids.push(self.vocab.eos);
        if let Some(p) = self.vocab.prefix {
            ids.insert(0, p);
        }
        let out = self.run(&ids).map_err(eng)?;
        Ok(self.vocab.decode(&out))
    }
}
