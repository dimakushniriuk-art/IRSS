//! Terminale (fase 0): lettura delle righe digitate.

use tokio::sync::mpsc;

/// Legge le righe del terminale in un thread e le passa al programma.
/// A fine input (Ctrl+Z / Ctrl+D) invia `/fine`.
pub fn console_lines(tx: mpsc::Sender<String>) {
    std::thread::spawn(move || {
        let mut line = String::new();
        loop {
            line.clear();
            match std::io::stdin().read_line(&mut line) {
                Ok(0) | Err(_) => {
                    let _ = tx.blocking_send("/fine".into());
                    break;
                }
                Ok(_) => {
                    let t = line.trim().to_owned();
                    let end = t == "/fine";
                    if tx.blocking_send(t).is_err() || end {
                        break;
                    }
                }
            }
        }
    });
}

/// Legge un ID di sessione di 32 cifre esadecimali.
pub fn parse_session_id(s: &str) -> Option<[u8; 16]> {
    if s.len() != 32 {
        return None;
    }
    let mut id = [0u8; 16];
    for (i, b) in id.iter_mut().enumerate() {
        *b = u8::from_str_radix(s.get(2 * i..2 * i + 2)?, 16).ok()?;
    }
    Some(id)
}
