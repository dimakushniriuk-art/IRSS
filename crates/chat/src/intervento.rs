//! Ciò che accompagna l'intervento oltre alla chat: passi da fare, conferma
//! prima di un movimento della macchina e segni sullo schermo del cliente.
//! Tutto arriva dal tecnico e si controlla qui prima di mostrarlo.

use serde::{Deserialize, Serialize};

use crate::{ChatError, is_bidi_control};

/// Passi al massimo in una lista.
pub const MAX_PASSI: usize = 30;
/// Caratteri al massimo in un passo.
pub const MAX_TESTO_PASSO: usize = 200;
/// Segni al massimo sullo schermo.
pub const MAX_SEGNI: usize = 60;
/// Punti al massimo in tutti i segni insieme.
pub const MAX_PUNTI: usize = 4_000;
/// Caratteri al massimo nel testo di un segno.
pub const MAX_TESTO_SEGNO: usize = 120;

fn riga(t: &str, max: usize) -> Result<String, ChatError> {
    let t: String = t
        .trim()
        .chars()
        .filter(|c| !(c.is_control() || is_bidi_control(*c)))
        .collect();
    if t.is_empty() || t.chars().count() > max {
        return Err(ChatError::BadText);
    }
    Ok(t)
}

/// Un passo da fare, scritto dal tecnico.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Passo {
    /// Testo originale.
    pub testo: String,
    /// Traduzione per il cliente, se il PC del tecnico l'ha fatta.
    #[serde(default)]
    pub tradotto: Option<String>,
    /// Già fatto.
    pub fatto: bool,
}

impl Passo {
    /// Passo nuovo, ancora da fare.
    pub fn nuovo(testo: &str) -> Result<Self, ChatError> {
        Ok(Passo {
            testo: riga(testo, MAX_TESTO_PASSO)?,
            tradotto: None,
            fatto: false,
        })
    }

    /// Testo per il cliente: tradotto se c'è, altrimenti l'originale.
    pub fn per_il_cliente(&self) -> &str {
        self.tradotto.as_deref().unwrap_or(&self.testo)
    }
}

/// Controlla una lista di passi ricevuta o da inviare.
pub fn passi_validi(passi: Vec<Passo>) -> Result<Vec<Passo>, ChatError> {
    if passi.len() > MAX_PASSI {
        return Err(ChatError::Invalid);
    }
    passi
        .into_iter()
        .map(|p| {
            Ok(Passo {
                testo: riga(&p.testo, MAX_TESTO_PASSO)?,
                // Una traduzione guasta non fa perdere l'originale.
                tradotto: p.tradotto.and_then(|t| riga(&t, MAX_TESTO_PASSO * 2).ok()),
                fatto: p.fatto,
            })
        })
        .collect()
}

/// Che cosa sta per muoversi. Elenco chiuso: il cliente legge sempre un testo
/// scritto da noi nella sua lingua, mai una frase libera.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Parte {
    /// Un asse della macchina.
    Asse,
    /// Il mandrino.
    Mandrino,
    /// Tutta la macchina, in ciclo.
    Ciclo,
}

/// Forma di un segno.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Forma {
    /// I due archi del marchio attorno a un punto.
    Archi,
    /// Freccia dal primo all'ultimo punto.
    Freccia,
    /// Rettangolo.
    Riquadro,
    /// Ovale.
    Ovale,
    /// Tratto a mano libera.
    Penna,
    /// Testo.
    Testo,
    /// Passo numerato.
    Numero,
}

/// Un segno sullo schermo. I punti vanno da 0 a 65535 sul lato dello schermo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Segno {
    /// Forma.
    pub forma: Forma,
    /// Colore, indice della tavolozza.
    pub colore: u8,
    /// Punti.
    pub punti: Vec<[u16; 2]>,
    /// Testo o numero, se la forma lo vuole.
    #[serde(default)]
    pub testo: String,
}

impl Segno {
    fn valido(mut self) -> Result<Self, ChatError> {
        let (min, max) = match self.forma {
            Forma::Penna => (2, MAX_PUNTI),
            Forma::Testo | Forma::Numero => (1, 1),
            _ => (2, 2),
        };
        if self.punti.len() < min || self.punti.len() > max {
            return Err(ChatError::Invalid);
        }
        self.testo = match self.forma {
            Forma::Testo => riga(&self.testo, MAX_TESTO_SEGNO)?,
            Forma::Numero => {
                let n = riga(&self.testo, 2)?;
                if !n.bytes().all(|b| b.is_ascii_digit()) {
                    return Err(ChatError::Invalid);
                }
                n
            }
            _ => String::new(),
        };
        Ok(self)
    }
}

/// Schermo su cui stanno i segni, in pixel del PC del cliente.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Area {
    /// Sinistra.
    pub x: i32,
    /// Alto.
    pub y: i32,
    /// Larghezza.
    pub w: u32,
    /// Altezza.
    pub h: u32,
}

impl Area {
    fn valida(self) -> Result<Self, ChatError> {
        let lato = 1..=16_384;
        let dove = -65_536..=65_536;
        if lato.contains(&self.w)
            && lato.contains(&self.h)
            && dove.contains(&self.x)
            && dove.contains(&self.y)
        {
            Ok(self)
        } else {
            Err(ChatError::Invalid)
        }
    }
}

/// Controlla i segni ricevuti o da inviare. Una lista vuota li toglie tutti.
pub fn segni_validi(area: Area, segni: Vec<Segno>) -> Result<(Area, Vec<Segno>), ChatError> {
    let punti: usize = segni.iter().map(|s| s.punti.len()).sum();
    if segni.len() > MAX_SEGNI || punti > MAX_PUNTI {
        return Err(ChatError::Invalid);
    }
    Ok((
        area.valida()?,
        segni
            .into_iter()
            .map(Segno::valido)
            .collect::<Result<_, _>>()?,
    ))
}
