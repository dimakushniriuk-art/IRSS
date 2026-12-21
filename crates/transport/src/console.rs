//! Sessione da terminale (fase 0): righe digitate → chat, `/fine` → «Termina».

use crate::{CloseReason, Event, Outgoing, SecureChannel, run_session};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::mpsc;

/// Fa girare una sessione nel terminale finché si chiude.
pub async fn console_session<S>(
    channel: SecureChannel<S>,
    presence: Option<Box<dyn FnMut() -> bool + Send>>,
    peer_label: &str,
) -> CloseReason
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let (out_tx, out_rx) = mpsc::channel(32);
    let (ev_tx, mut ev_rx) = mpsc::channel(32);
    console_input(out_tx);
    let label = peer_label.to_owned();
    let printer = tokio::spawn(async move {
        while let Some(ev) = ev_rx.recv().await {
            if let Event::Text(t) = ev {
                println!("[{label}] {t}");
            }
        }
    });
    let reason = run_session(channel, presence, out_rx, ev_tx).await;
    printer.abort();
    reason
}

/// Legge le righe del terminale: testo → chat, `/fine` o fine input → «Termina».
pub fn console_input(out_tx: mpsc::Sender<Outgoing>) {
    std::thread::spawn(move || {
        let mut line = String::new();
        loop {
            line.clear();
            match std::io::stdin().read_line(&mut line) {
                Ok(0) | Err(_) => {
                    let _ = out_tx.blocking_send(Outgoing::End);
                    break;
                }
                Ok(_) => {
                    let t = line.trim().to_owned();
                    let cmd = if t == "/fine" {
                        Outgoing::End
                    } else {
                        Outgoing::Text(t)
                    };
                    let end = cmd == Outgoing::End;
                    if out_tx.blocking_send(cmd).is_err() || end {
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
