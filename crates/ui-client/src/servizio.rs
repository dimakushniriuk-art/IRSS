//! Uso del servizio Windows: solo se installato e verificato.

/// Come il cliente vede il servizio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsoServizio {
    /// Non installato: resta il blocco 1.
    Assente,
    /// Installato e il tubo risponde.
    Pronto,
    /// Installato ma muto: niente accesso completo.
    Muto,
}

/// Stato attuale. Fuori da Windows il servizio non c'è.
pub fn uso() -> UsoServizio {
    #[cfg(windows)]
    {
        if !ters_industry_sessione_nt::servizio_installato() {
            return UsoServizio::Assente;
        }
        if ters_industry_sessione_nt::servizio_verificato() {
            UsoServizio::Pronto
        } else {
            UsoServizio::Muto
        }
    }
    #[cfg(not(windows))]
    {
        UsoServizio::Assente
    }
}

/// Accesso completo solo senza servizio, o con servizio verificato.
pub fn completo_ammesso() -> bool {
    !matches!(uso(), UsoServizio::Muto)
}

/// «Ferma» al servizio solo se è verificato.
pub fn ferma_se_pronto() {
    #[cfg(windows)]
    if matches!(uso(), UsoServizio::Pronto) {
        let _ = ters_industry_sessione_nt::manda_ferma();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn senza_servizio_resta_il_blocco_1() {
        if !cfg!(windows) || !ters_industry_sessione_nt::servizio_installato() {
            assert_eq!(uso(), UsoServizio::Assente);
            assert!(completo_ammesso());
        }
    }
}
