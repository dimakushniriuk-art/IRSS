//! Blocco di mouse, touch e tastiera locali sul PC del cliente.
//!
//! Su Windows si usa `BlockInput`: l'input fisico si ferma, quello inviato
//! dal tecnico (`SendInput`) continua. Fuori da Windows non c'è un desktop
//! da bloccare: la funzione registra solo la richiesta.

/// Blocca o sblocca mouse, touch e tastiera locali.
///
/// Va chiamata sempre dallo stesso thread: Windows sblocca solo dal thread
/// che ha bloccato. A fine sessione si richiama con `false`.
pub fn set_local_blocked(blocked: bool) -> Result<(), crate::InputError> {
    #[cfg(windows)]
    {
        if winsafe::BlockInput(blocked) {
            Ok(())
        } else {
            Err(crate::InputError::Inject(
                "could not change local mouse and touch lock".into(),
            ))
        }
    }
    #[cfg(not(windows))]
    {
        let _ = blocked;
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn fuori_da_windows_il_blocco_locale_riesce() {
        set_local_blocked(true).unwrap();
        set_local_blocked(false).unwrap();
    }
}
