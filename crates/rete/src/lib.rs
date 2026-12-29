//! Processo di rete: account `NT SERVICE\ters-industry-rete`, sessione 0.
//! Parte prima del consenso per verificare il tecnico. Schermo e comandi partono solo dopo il Consenti completo, tramite l'aiuto.
#![forbid(unsafe_code)]

#[cfg(all(feature = "sim-usb", not(debug_assertions)))]
compile_error!(
    "La feature `sim-usb` è vietata nei rilasci: le chiavi simulate non danno nessuna protezione."
);

mod collega;
mod tecnico;
pub use collega::{ConfigRete, LiveCrl, Net, attendi_e_collega, verifica_tecnico};

/// Codice creato dalla rete, visibile al cliente.
pub fn pubblica_codice(code: &str) {
    collega::pubblica_codice(code);
}

/// Nome verificato del tecnico, visibile al cliente.
pub fn pubblica_nome(nome: &str) {
    collega::pubblica_nome(nome);
}

/// A fine assistenza: codice e nome non restano sul tubo.
pub fn cancella_pubblicazioni() {
    collega::cancella_pubblicazioni();
}
pub use tecnico::{AttesiTecnico, NonceUsati, RichiestaTecnico, nome_da_certificato};

use ters_industry_servizio::{Fase, rete_schermo_accesa, rete_verifica_ammessa};
use ters_industry_sessione_nt::{ACCOUNT_RETE, frame_chat_ok};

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

/// Un frame sul tubo chat: solo testo. Un comando sul tubo chat si nega.
pub fn chat_verso_cliente(bytes: &[u8]) -> Result<(), &'static str> {
    if frame_chat_ok(bytes) {
        Ok(())
    } else {
        Err("tubo chat: comando o testo non valido")
    }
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

    #[test]
    fn tubo_chat_rifiuta_comandi() {
        assert!(chat_verso_cliente(b"ciao dal tecnico").is_ok());
        assert!(chat_verso_cliente(b"CMD:sas").is_err());
        assert!(chat_verso_cliente(b"SAS").is_err());
        assert!(chat_verso_cliente(&[0, 1]).is_err());
    }
}
