//! Elenco degli schermi della macchina e scelta di quello da inviare.

use serde::{Deserialize, Serialize};

/// Uno schermo della macchina, come lo vede il tecnico.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MonitorInfo {
    /// Indice stabile per questa sessione (0 = principale se presente).
    pub id: u32,
    /// Nome breve.
    pub name: String,
    /// Larghezza in pixel.
    pub width: u32,
    /// Altezza in pixel.
    pub height: u32,
    /// Origine X nel desktop virtuale.
    pub x: i32,
    /// Origine Y nel desktop virtuale.
    pub y: i32,
    /// Schermo principale.
    pub primary: bool,
}

/// Messaggi di controllo dello schermo (monitor e puntatore).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScreenCtrl {
    /// Elenco aggiornato degli schermi (macchina → tecnico).
    Monitors(Vec<MonitorInfo>),
    /// Il tecnico sceglie uno schermo.
    Select(u32),
    /// Posizione del puntatore sullo schermo inviato, 0..=65535.
    Cursor {
        /// Orizzontale.
        x: u16,
        /// Verticale.
        y: u16,
    },
    /// Un pezzo di schermo è andato perso: rimandare un'immagine intera.
    NeedFull,
}

impl ScreenCtrl {
    /// Codifica per il canale.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        let _ = ciborium::into_writer(self, &mut out);
        out
    }

    /// Decodifica dal canale.
    pub fn from_bytes(b: &[u8]) -> Option<Self> {
        if b.len() > 16 * 1024 {
            return None;
        }
        ciborium::from_reader(b).ok()
    }
}

/// Elenco di prova: due schermi sintetici.
pub fn synthetic_monitors() -> Vec<MonitorInfo> {
    vec![
        MonitorInfo {
            id: 0,
            name: "Screen 1".into(),
            width: 1280,
            height: 720,
            x: 0,
            y: 0,
            primary: true,
        },
        MonitorInfo {
            id: 1,
            name: "Screen 2".into(),
            width: 1024,
            height: 768,
            x: 1280,
            y: 0,
            primary: false,
        },
    ]
}
