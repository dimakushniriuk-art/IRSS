//! Stop sul Default: chiave, combinazione, End, richiesta del cliente.

use crate::stato::{Esito, Fase, Richiesta, valuta};
use ters_industry_sessione_nt::Identita;

/// Motivo dello stop, tutti portano a inerte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MotivoStop {
    /// Chiavetta della macchina tolta.
    ChiaveTolta,
    /// Combinazione fisica sul Default.
    Combinazione,
    /// End sulla barra.
    End,
    /// Il programma del cliente ha chiesto «ferma».
    Cliente,
}

/// Applica lo stop: la fase diventa inerte. SAS e schermo dopo si negano.
pub fn applica_stop(_motivo: MotivoStop, fase: Fase) -> Fase {
    let _ = fase;
    Fase::Inerte
}

/// Dopo lo stop, rete/SAS/schermo restano negati.
pub fn dopo_stop_sas_negato() -> bool {
    valuta(Fase::Inerte, Identita::Rete, Richiesta::Sas) == Esito::Negato
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ogni_stop_porta_a_inerte() {
        for m in [
            MotivoStop::ChiaveTolta,
            MotivoStop::Combinazione,
            MotivoStop::End,
            MotivoStop::Cliente,
        ] {
            assert_eq!(applica_stop(m, Fase::ConsensoCompleto), Fase::Inerte);
            assert_eq!(applica_stop(m, Fase::VerificaTecnico), Fase::Inerte);
        }
        assert!(dopo_stop_sas_negato());
        assert_eq!(
            valuta(Fase::Inerte, Identita::Rete, Richiesta::Schermo),
            Esito::Negato
        );
    }

    #[test]
    fn cliente_puo_chiedere_ferma() {
        assert_eq!(
            valuta(Fase::ConsensoCompleto, Identita::Cliente, Richiesta::Ferma),
            Esito::Ok
        );
        assert_eq!(
            valuta(
                Fase::ConsensoCompleto,
                Identita::Sconosciuto,
                Richiesta::Ferma
            ),
            Esito::Negato
        );
    }
}
