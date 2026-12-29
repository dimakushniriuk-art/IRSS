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

/// «Ferma» al servizio solo se è verificato. L'errore torna al chiamante.
pub fn ferma_se_pronto() -> Result<(), String> {
    #[cfg(windows)]
    if matches!(uso(), UsoServizio::Pronto) {
        return ters_industry_sessione_nt::manda_ferma().map_err(|e| e.to_string());
    }
    Ok(())
}

/// Codice e chat dal tubo della rete. Nessun Consenti completo da questa finestra.
#[cfg(windows)]
pub fn attendi_codice_e_chat(
    stop: &std::sync::atomic::AtomicBool,
    send: &dyn Fn(crate::collega::WindowUpdate),
    cmds: &mut tokio::sync::mpsc::Receiver<crate::session::UserCmd>,
) -> Result<(), String> {
    use crate::collega::WindowUpdate;
    use crate::session::UserCmd;
    use std::sync::atomic::Ordering;
    use std::time::Duration;
    use ters_industry_chat::ChatWire;
    use ters_industry_sessione_nt::{
        AssemblaTubo, MSG_CHAT, MSG_CODICE, MSG_NOME, TUBO_CHAT, connetti_tubo, incornicia_tubo,
    };
    use ters_industry_ui_common::ChatAction;

    send(WindowUpdate::Online);
    ters_industry_sessione_nt::manda_avvia().map_err(|e| e.to_string())?;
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
    let mut assembla = AssemblaTubo::default();
    let mut visto_codice = false;
    let mut in_sessione = false;
    let mut prossimo_id = 1u32;
    loop {
        if stop.load(Ordering::Relaxed) {
            return Err("stopped".into());
        }
        while let Ok(cmd) = cmds.try_recv() {
            match cmd {
                UserCmd::End => return Ok(()),
                UserCmd::Chat(ChatAction::Text { text, .. }) if in_sessione => {
                    let wire = ChatWire::Message {
                        id: prossimo_id,
                        text,
                        lang: "en".into(),
                        critical: false,
                        translation: None,
                    };
                    prossimo_id = prossimo_id.saturating_add(1);
                    let bytes = wire.to_bytes();
                    if let Ok(frame) = incornicia_tubo(MSG_CHAT, &bytes) {
                        tubo.scrivi(&frame).map_err(|e| e.to_string())?;
                    }
                }
                UserCmd::Chat(_) => {}
            }
        }
        match tubo.disponibili() {
            Ok(0) => std::thread::sleep(Duration::from_millis(50)),
            Ok(_) => {
                let mut buf = [0u8; 4096];
                let n = tubo.leggi(&mut buf).map_err(|e| e.to_string())?;
                if n == 0 {
                    return Err("tubo chat chiuso".into());
                }
                assembla.push(&buf[..n]);
                loop {
                    match assembla.prossimo() {
                        Ok(Some((MSG_CODICE, payload))) => {
                            let shown = String::from_utf8_lossy(&payload).trim().to_string();
                            if !shown.is_empty() {
                                send(WindowUpdate::Code { shown, left: 300 });
                                visto_codice = true;
                            }
                        }
                        Ok(Some((MSG_NOME, payload))) if visto_codice => {
                            let technician = String::from_utf8_lossy(&payload).trim().to_string();
                            if !technician.is_empty() {
                                send(WindowUpdate::Sessione { technician });
                                in_sessione = true;
                            }
                        }
                        Ok(Some((MSG_CHAT, payload))) if in_sessione => {
                            let testo = match ChatWire::from_bytes(&payload) {
                                Ok(ChatWire::Message { text, .. }) => text,
                                _ => String::from_utf8_lossy(&payload).into_owned(),
                            };
                            send(WindowUpdate::ChatLine(testo));
                        }
                        Ok(Some(_)) => {}
                        Ok(None) => break,
                        Err(e) => return Err(e.into()),
                    }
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
    _cmds: &mut tokio::sync::mpsc::Receiver<crate::session::UserCmd>,
) -> Result<(), String> {
    Err("servizio solo su Windows".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn senza_servizio_resta_il_blocco_1() {
        #[cfg(windows)]
        let senza = !ters_industry_sessione_nt::servizio_installato();
        #[cfg(not(windows))]
        let senza = true;
        if senza {
            assert_eq!(uso(), UsoServizio::Assente);
            assert!(completo_ammesso());
            assert!(!percorso_servizio());
        }
    }

    #[test]
    fn servizio_muto_completo_negato() {
        if std::env::var("TERS_CI_MUTO").ok().as_deref() != Some("1") {
            return;
        }
        assert_eq!(uso(), UsoServizio::Muto);
        assert!(!completo_ammesso());
        assert!(!percorso_servizio());
    }
}
