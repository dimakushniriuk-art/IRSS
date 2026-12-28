//! Servizio Windows TERS Industry: SYSTEM, sessione 0, nessuna rete.
//!
//! Senza servizio installato il programma del cliente resta quello del blocco 1.
#![forbid(unsafe_code)]

/// Nome del servizio Windows (senza spazi).
pub const NOME_SERVIZIO: &str = "ters-industry-servizio";
/// Nome visibile in `services.msc`.
pub const NOME_VISIBILE: &str = "TERS Industry Servizio";

/// Stato del servizio rispetto a Windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Installazione {
    /// Non presente nel gestore servizi.
    NonInstallato,
    /// Presente, fermo.
    Fermo,
    /// Presente, in esecuzione.
    InEsecuzione,
    /// Presente, altro stato.
    Altro,
}

/// Il passo 1 è un servizio vuoto: niente socket, niente cattura, niente tubi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServizioVuoto {
    /// Sempre falso: questo processo non apre rete.
    pub rete: bool,
    /// Sempre falso: questo processo non cattura lo schermo.
    pub cattura: bool,
}

impl Default for ServizioVuoto {
    fn default() -> Self {
        Self {
            rete: false,
            cattura: false,
        }
    }
}

impl ServizioVuoto {
    /// Un servizio appena partito è vuoto.
    pub fn nuovo() -> Self {
        Self::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vuoto_senza_rete_ne_cattura() {
        let s = ServizioVuoto::nuovo();
        assert!(!s.rete);
        assert!(!s.cattura);
        assert_eq!(NOME_SERVIZIO, "ters-industry-servizio");
    }
}
