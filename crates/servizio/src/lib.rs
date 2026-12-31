//! Servizio Windows TERS Industry: SYSTEM, sessione 0, nessuna rete.
//!
//! Senza servizio installato il programma del cliente resta quello del blocco 1.
#![forbid(unsafe_code)]

mod biglietto;
mod consenso;
mod stato;
mod stop;
#[cfg(windows)]
pub mod tubi;
mod vivo;
pub use biglietto::{
    Biglietto, BigliettoErrore, RIPRESA_SECS, annulla, cifra, consuma, crea, da_riprendere,
    decifra, gia_usato, percorso, verifica,
};
pub use consenso::{Consenti, accetta_consenti};
pub use stato::{
    Esito, Fase, Richiesta, consenti_ammesso, rete_schermo_accesa, rete_verifica_ammessa, valuta,
};
pub use stop::{MotivoStop, applica_stop, dopo_stop_sas_negato};
pub use vivo::{
    aiuto_pid, applica_stop_vivo, avvio_chiesto, avvio_preso, chiedi_avvio, chiedi_stop, concedi,
    consenti_pid, fase, ferma_aiuto_pid, giro, lascia_consenti, prendi_consenti, riarmo,
    set_aiuto_pid, set_consenti_pid, set_fase, set_winlogon_pid, stop_chiesto, winlogon_pid,
};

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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ServizioVuoto {
    /// Sempre falso: questo processo non apre rete.
    pub rete: bool,
    /// Sempre falso: questo processo non cattura lo schermo.
    pub cattura: bool,
}

impl ServizioVuoto {
    /// Un servizio appena partito è vuoto.
    pub fn nuovo() -> Self {
        Self::default()
    }
}

pub use ters_industry_sessione_nt::{ComandoTubo, Identita, accetta_comando};

/// Un comando sul tubo comandi/schermo è accettato solo da rete o SYSTEM.
pub fn comando_schermo_ammesso(chi: Identita) -> bool {
    accetta_comando(chi, ComandoTubo::Altro)
}

/// «Avvia» e «Ferma» dal programma del cliente sono i soli comandi che il servizio gli prende.
pub fn ferma_dal_cliente_ammesso(chi: Identita) -> bool {
    accetta_comando(chi, ComandoTubo::Ferma)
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

    #[test]
    fn cliente_e_network_service_rifiutati_sui_comandi() {
        assert!(!comando_schermo_ammesso(Identita::Cliente));
        assert!(!comando_schermo_ammesso(Identita::Sconosciuto));
        assert!(comando_schermo_ammesso(Identita::Rete));
        assert!(ferma_dal_cliente_ammesso(Identita::Cliente));
        assert!(!ferma_dal_cliente_ammesso(Identita::Sconosciuto));
    }
}
