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

/// Comandi di sessione chiesti dal tecnico, senza chiudere il collegamento.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionWant {
    /// Inviare lo schermo al tecnico.
    pub video: bool,
    /// Schermo nero sul PC del cliente.
    pub privacy: bool,
    /// Mouse e touch locali bloccati sul PC del cliente.
    pub local_lock: bool,
    /// Trasferimento file, solo se il cliente li ha concessi.
    pub files: bool,
}

impl Default for SessionWant {
    fn default() -> Self {
        SessionWant {
            video: true,
            privacy: false,
            local_lock: false,
            files: false,
        }
    }
}

impl SessionWant {
    /// Stato iniziale: video acceso, file solo se concessi.
    pub fn start(files: bool) -> Self {
        SessionWant {
            files,
            ..Self::default()
        }
    }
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
    /// Il tecnico chiede pausa video, privacy, blocco locale o file.
    Session(SessionWant),
    /// La macchina conferma lo stato applicato.
    SessionState(SessionWant),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comandi_di_sessione_andata_e_ritorno() {
        let want = SessionWant {
            video: false,
            privacy: true,
            local_lock: true,
            files: false,
        };
        let bytes = ScreenCtrl::Session(want).to_bytes();
        assert_eq!(
            ScreenCtrl::from_bytes(&bytes),
            Some(ScreenCtrl::Session(want))
        );
        let state = ScreenCtrl::SessionState(want).to_bytes();
        assert_eq!(
            ScreenCtrl::from_bytes(&state),
            Some(ScreenCtrl::SessionState(want))
        );
        assert!(SessionWant::start(true).files);
        assert!(SessionWant::default().video);
    }
}
