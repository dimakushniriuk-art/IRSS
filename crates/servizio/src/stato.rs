//! Macchina a stati del servizio: inerte finché il Consenti completo non vale.

use ters_industry_sessione_nt::{ComandoTubo, Identita, accetta_comando};

/// Cosa il servizio può fare ora.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Fase {
    /// Senza consenso: niente schermo, niente aiuti, niente SAS.
    #[default]
    Inerte,
    /// Processo di rete acceso solo per verificare il tecnico.
    VerificaTecnico,
    /// Il cliente ha concesso solo di vedere: schermo sì, comandi e SAS no.
    SoloVista,
    /// Consenti completo valido: schermo, comandi, aiuti.
    ConsensoCompleto,
}

/// Richiesta che arriva su un tubo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Richiesta {
    /// Accendi gli aiuti e lo schermo.
    Schermo,
    /// Mouse o tastiera del tecnico.
    Comando,
    /// Ctrl+Alt+Canc remoto.
    Sas,
    /// Stop.
    Ferma,
}

/// Esito: si nega se identità, fase o firma non tornano.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Esito {
    /// Eseguito.
    Ok,
    /// Nega: inerte, identità sbagliata, o consenso assente.
    Negato,
}

/// Decide se una richiesta passa. Senza consenso completo, schermo/comandi/SAS sono negati.
pub fn valuta(fase: Fase, chi: Identita, req: Richiesta) -> Esito {
    match req {
        Richiesta::Ferma => {
            if accetta_comando(chi, ComandoTubo::Ferma) {
                Esito::Ok
            } else {
                Esito::Negato
            }
        }
        Richiesta::Schermo | Richiesta::Comando | Richiesta::Sas => {
            let vista = fase == Fase::SoloVista && req == Richiesta::Schermo;
            if fase != Fase::ConsensoCompleto && !vista {
                return Esito::Negato;
            }
            if accetta_comando(chi, ComandoTubo::Altro) {
                Esito::Ok
            } else {
                Esito::Negato
            }
        }
    }
}

/// Inerte: rete per schermo e aiuti restano spenti.
pub fn rete_schermo_accesa(fase: Fase) -> bool {
    matches!(fase, Fase::SoloVista | Fase::ConsensoCompleto)
}

/// Il processo di rete per la sola verifica del tecnico può essere acceso prima.
pub fn rete_verifica_ammessa(fase: Fase) -> bool {
    fase != Fase::Inerte
}

/// Consenti vale solo mentre si verifica il tecnico.
pub fn consenti_ammesso(fase: Fase) -> bool {
    fase == Fase::VerificaTecnico
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inerte_rifiuta_schermo_comandi_sas() {
        let f = Fase::Inerte;
        assert_eq!(valuta(f, Identita::Rete, Richiesta::Schermo), Esito::Negato);
        assert_eq!(valuta(f, Identita::Rete, Richiesta::Comando), Esito::Negato);
        assert_eq!(valuta(f, Identita::Rete, Richiesta::Sas), Esito::Negato);
        assert_eq!(valuta(f, Identita::Cliente, Richiesta::Sas), Esito::Negato);
        assert_eq!(
            valuta(Fase::ConsensoCompleto, Identita::Rete, Richiesta::Sas),
            Esito::Ok
        );
        assert_eq!(
            valuta(Fase::ConsensoCompleto, Identita::Cliente, Richiesta::Sas),
            Esito::Negato
        );
        assert!(!rete_schermo_accesa(f));
        assert!(!rete_verifica_ammessa(f));
    }

    #[test]
    fn solo_vista_mostra_e_non_comanda() {
        let f = Fase::SoloVista;
        assert!(rete_schermo_accesa(f) && rete_verifica_ammessa(f));
        assert_eq!(valuta(f, Identita::Rete, Richiesta::Schermo), Esito::Ok);
        assert_eq!(valuta(f, Identita::Rete, Richiesta::Comando), Esito::Negato);
        assert_eq!(valuta(f, Identita::Rete, Richiesta::Sas), Esito::Negato);
        assert!(!consenti_ammesso(f));
    }

    #[test]
    fn inerte_accetta_ferma_dal_cliente() {
        assert_eq!(
            valuta(Fase::Inerte, Identita::Cliente, Richiesta::Ferma),
            Esito::Ok
        );
    }

    #[test]
    fn verifica_tecnico_niente_schermo() {
        let f = Fase::VerificaTecnico;
        assert!(rete_verifica_ammessa(f));
        assert!(!rete_schermo_accesa(f));
        assert_eq!(valuta(f, Identita::Rete, Richiesta::Schermo), Esito::Negato);
        assert!(consenti_ammesso(f));
        assert!(!consenti_ammesso(Fase::Inerte));
        assert!(!consenti_ammesso(Fase::ConsensoCompleto));
    }
}
