//! Registro dei numeri casuali già usati (anti-riuso dei QR).

use std::collections::HashMap;

/// Ricorda ogni numero casuale fino alla scadenza del suo QR.
/// In fase 0 è in memoria; il server lo renderà persistente.
#[derive(Debug, Default)]
pub struct NonceStore {
    seen: HashMap<[u8; 16], u64>,
}

impl NonceStore {
    /// Registro vuoto.
    pub fn new() -> Self {
        Self::default()
    }

    /// Registra il numero. Restituisce `false` se era già stato usato.
    pub fn insert(&mut self, nonce: [u8; 16], expires_at: u64, now: u64) -> bool {
        self.seen.retain(|_, exp| *exp >= now);
        if self.seen.contains_key(&nonce) {
            return false;
        }
        self.seen.insert(nonce, expires_at);
        true
    }

    /// Numeri ancora ricordati.
    pub fn len(&self) -> usize {
        self.seen.len()
    }

    /// Vero se il registro è vuoto.
    pub fn is_empty(&self) -> bool {
        self.seen.is_empty()
    }
}
