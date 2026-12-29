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

/// Accesso completo dal programma del cliente solo senza servizio (blocco 1).
/// Con servizio verificato il completo passa solo dalla finestra alta.
pub fn completo_ammesso() -> bool {
    matches!(uso(), UsoServizio::Assente)
}

/// Con servizio verificato il cliente legge codice e chat dal tubo, senza Consenti proprio.
pub fn percorso_servizio() -> bool {
    matches!(uso(), UsoServizio::Pronto)
}

/// «Ferma» al servizio solo se è verificato.
pub fn ferma_se_pronto() {
    #[cfg(windows)]
    if matches!(uso(), UsoServizio::Pronto)
        && let Err(e) = ters_industry_sessione_nt::manda_ferma()
    {
        eprintln!("ferma: {e}");
    }
}

/// Codice e chat dal tubo della rete. Nessun Consenti completo da questa finestra.
#[cfg(windows)]
pub fn attendi_codice_e_chat(
    stop: &std::sync::atomic::AtomicBool,
    send: &dyn Fn(crate::collega::WindowUpdate),
) -> Result<crate::rete::Started, String> {
    use std::sync::atomic::Ordering;
    use std::time::Duration;
    use ters_industry_sessione_nt::{TUBO_CHAT, connetti_tubo};
    send(crate::collega::WindowUpdate::Online);
    let mut tubo = None;
    for _ in 0..150 {
        if stop.load(Ordering::Relaxed) {
            return Err("stopped".into());
        }
        match connetti_tubo(TUBO_CHAT) {
            Ok(t) => {
                tubo = Some(t);
                break;
            }
            Err(_) => std::thread::sleep(Duration::from_millis(200)),
        }
    }
    let tubo = tubo.ok_or_else(|| "rete: tubo chat assente".to_string())?;
    let mut visto_codice = false;
    loop {
        if stop.load(Ordering::Relaxed) {
            return Err("stopped".into());
        }
        match tubo.disponibili() {
            Ok(0) => std::thread::sleep(Duration::from_millis(50)),
            Ok(_) => {
                let mut buf = [0u8; 4096];
                let n = tubo.leggi(&mut buf).map_err(|e| e.to_string())?;
                if n == 0 {
                    return Err("tubo chat chiuso".into());
                }
                let testo = String::from_utf8_lossy(&buf[..n]);
                if let Some(code) = testo.strip_prefix("CODICE ") {
                    let shown = code.trim().to_string();
                    send(crate::collega::WindowUpdate::Code { shown, left: 300 });
                    visto_codice = true;
                } else if visto_codice {
                    send(crate::collega::WindowUpdate::Closed(format!(
                        "Chat: {}",
                        testo.trim()
                    )));
                }
            }
            Err(e) => return Err(e.to_string()),
        }
    }
}

/// Fuori da Windows il servizio non c'è.
#[cfg(not(windows))]
pub fn attendi_codice_e_chat(
    _stop: &std::sync::atomic::AtomicBool,
    _send: &dyn Fn(crate::collega::WindowUpdate),
) -> Result<crate::rete::Started, String> {
    Err("servizio solo su Windows".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn senza_servizio_resta_il_blocco_1() {
        if !cfg!(windows) || !ters_industry_sessione_nt::servizio_installato() {
            assert_eq!(uso(), UsoServizio::Assente);
            assert!(completo_ammesso());
            assert!(!percorso_servizio());
        }
    }
}
