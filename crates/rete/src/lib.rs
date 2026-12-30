//! Processo di rete: account `NT SERVICE\ters-industry-rete`, sessione 0.
//! Parte prima del consenso per verificare il tecnico. Schermo e comandi partono solo dopo il Consenti completo, tramite l'aiuto.
#![forbid(unsafe_code)]

#[cfg(all(feature = "sim-usb", not(debug_assertions)))]
compile_error!(
    "La feature `sim-usb` è vietata nei rilasci: le chiavi simulate non danno nessuna protezione."
);

mod collega;
#[cfg(windows)]
mod fili_win;
mod ponte;
mod schermo;
#[cfg(feature = "sim-usb")]
mod sessione;
mod tecnico;
pub use collega::{Collegamenti, ConfigRete, LiveCrl, Net, attendi_e_collega, verifica_tecnico};
#[cfg(windows)]
pub use fili_win::{Fili, avvia_fili};
pub use ponte::{Filo, Ponte, Richiesta};
pub use schermo::{Schermo, Tubo};
pub use tecnico::{AttesiTecnico, NonceUsati, RichiestaTecnico, nome_da_certificato};

use ters_industry_servizio::{Fase, rete_schermo_accesa, rete_verifica_ammessa};
use ters_industry_sessione_nt::ACCOUNT_RETE;

/// Nome del servizio di rete Windows.
pub use ters_industry_sessione_nt::NOME_SERVIZIO_RETE;

/// Nome visibile del servizio di rete.
pub const NOME_VISIBILE_RETE: &str = "TERS Industry Rete";

/// Il processo di rete è acceso solo per verifica, senza schermo.
pub fn avvio_prima_del_consenso() -> Fase {
    Fase::VerificaTecnico
}

/// Schermo e aiuti restano spenti durante la verifica.
pub fn schermo_durante_verifica() -> bool {
    rete_schermo_accesa(avvio_prima_del_consenso())
}

/// La verifica del tecnico è ammessa in questa fase.
pub fn verifica_ammessa() -> bool {
    rete_verifica_ammessa(avvio_prima_del_consenso())
}

/// Account virtuale dedicato, non NETWORK SERVICE.
pub fn account() -> &'static str {
    ACCOUNT_RETE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rete_prima_del_consenso_senza_schermo() {
        assert_eq!(account(), r"NT SERVICE\ters-industry-rete");
        assert_eq!(super::NOME_SERVIZIO_RETE, "ters-industry-rete");
        assert!(verifica_ammessa());
        assert!(!schermo_durante_verifica());
    }
}
