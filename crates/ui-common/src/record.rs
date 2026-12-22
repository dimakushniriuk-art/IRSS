//! Registro della sessione su questo PC: raccoglie gli eventi mostrati
//! (istruzioni critiche, conferme, file, avvisi) e il numero di messaggi.
//! A fine sessione il registro viene firmato con la chiave di questo capo e
//! cifrato per la chiave dei registri, poi consegnato al centralino.

use crate::{Line, Show};
use irss_core_crypto::{PublicKey, Signer, hex};
use irss_proto::{Certificate, SealedLog, SessionLog};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

#[derive(Debug)]
struct State {
    log: SessionLog,
    sent: u64,
    received: u64,
}

/// Raccoglitore degli eventi della sessione.
#[derive(Debug, Clone)]
pub struct Recorder(Arc<Mutex<State>>);

impl Recorder {
    /// Nuovo registro. `role` è `tecnico` o `cliente`.
    pub fn new(session: [u8; 16], role: &str, subject: &str, peer: &str) -> Self {
        Recorder(Arc::new(Mutex::new(State {
            log: SessionLog::new(session, role, subject, peer, now()),
            sent: 0,
            received: 0,
        })))
    }

    /// Aggiunge un evento.
    pub fn event(&self, text: &str) {
        if let Ok(mut s) = self.0.lock() {
            s.log.push(now(), text);
        }
    }

    /// Avvolge la funzione che mostra le righe: ogni riga passa anche dal registro.
    pub fn wrap(&self, show: Show) -> Show {
        let me = self.clone();
        Arc::new(move |l: Line| {
            me.line(&l);
            show(l);
        })
    }

    fn line(&self, l: &Line) {
        let Ok(mut s) = self.0.lock() else {
            return;
        };
        let t = now();
        match l {
            Line::Me(_) => s.sent += 1,
            Line::Peer(_) => s.received += 1,
            Line::Critical {
                id,
                text,
                mine,
                safety,
            } => {
                let k = if *safety {
                    "testo di sicurezza"
                } else {
                    "istruzione critica"
                };
                let d = match (*mine, *safety) {
                    (true, true) => "inviato",
                    (false, true) => "ricevuto",
                    (true, false) => "inviata",
                    (false, false) => "ricevuta",
                };
                s.log.push(t, &format!("{k} n.{id} {d}: {text}"));
            }
            Line::Confirmed(id) => s
                .log
                .push(t, &format!("istruzione n.{id} confermata dal cliente")),
            Line::FileIn(p) => s.log.push(t, &format!("file ricevuto: {}", p.display())),
            Line::FileOut(p) => s.log.push(t, &format!("file inviato: {}", p.display())),
            Line::Control(true) => s
                .log
                .push(t, "mouse e tastiera del tecnico abilitati dal cliente"),
            Line::Control(false) => s
                .log
                .push(t, "mouse e tastiera del tecnico bloccati dal cliente"),
            Line::ControlRequest => s.log.push(t, "il tecnico chiede mouse e tastiera"),
            // L'indirizzo del cellulare contiene il segreto: si registra solo il fatto.
            Line::Phone(p) => s.log.push(
                t,
                match p {
                    crate::PhoneLine::Ask => "il cliente chiede di collegare il cellulare",
                    crate::PhoneLine::Invite(_) => "codice del cellulare creato",
                    crate::PhoneLine::State(true) => "cellulare del cliente collegato",
                    crate::PhoneLine::State(false) => "cellulare del cliente staccato",
                    crate::PhoneLine::Stop => "il cliente ha staccato il cellulare",
                },
            ),
            Line::Lang { mine: true, code } => s.log.push(
                t,
                &format!("lingua della chat scelta su questo capo: {code}"),
            ),
            Line::Lang { mine: false, code } => {
                s.log.push(t, &format!("l'altro capo scrive in: {code}"))
            }
            Line::System(x) if !x.ends_with('%') => s.log.push(t, x),
            Line::System(_) | Line::Note(_) => {}
        }
    }

    /// Chiude il registro.
    pub fn finish(&self, reason: &str) -> Option<SessionLog> {
        let mut s = self.0.lock().ok()?;
        let (sent, received) = (s.sent, s.received);
        let t = now();
        s.log.push(
            t,
            &format!(
                "messaggi di chat: {sent} inviati, {received} ricevuti (testo non registrato)"
            ),
        );
        s.log.ended = t;
        s.log.reason = reason.into();
        Some(s.log.clone())
    }
}

/// Salva il registro chiuso in `dir`:
/// - con la chiave dei registri: firmato e cifrato (`.irsslog`), pronto da consegnare;
/// - senza: solo una copia leggibile su questo PC (`.txt`).
///
/// Restituisce il messaggio per l'utente.
pub fn save_log(
    log: &SessionLog,
    signer: &dyn Signer,
    cert: &Certificate,
    audit: Option<&PublicKey>,
    dir: &Path,
) -> Result<(PathBuf, String), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let base = format!("{}-{}", hex(&log.session), log.role);
    match audit {
        Some(k) => {
            let sealed = SealedLog::seal(log, signer, cert, k).map_err(|e| e.to_string())?;
            let p = dir.join(format!("{base}.irsslog"));
            std::fs::write(&p, sealed.to_bytes().map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
            Ok((p, "Registro di sessione firmato e cifrato.".into()))
        }
        None => {
            let mut text = format!(
                "Sessione {} ({}) {} con {}\n",
                hex(&log.session),
                log.role,
                log.subject,
                log.peer
            );
            for e in &log.events {
                text.push_str(&format!("{}\t{}\n", e.at, e.text));
            }
            text.push_str(&format!("{}\tchiusa: {}\n", log.ended, log.reason));
            let p = dir.join(format!("{base}.txt"));
            std::fs::write(&p, text).map_err(|e| e.to_string())?;
            Ok((
                p,
                "Chiave dei registri non indicata: registro salvato solo su questo PC.".into(),
            ))
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn registra_eventi_non_il_testo_della_chat() {
        let r = Recorder::new([3; 16], "cliente", "MAC-0001", "Mario Rossi");
        let seen: Arc<Mutex<usize>> = Arc::default();
        let s2 = seen.clone();
        let show = r.wrap(Arc::new(move |_| *s2.lock().unwrap() += 1));
        show(Line::Peer("segreto".into()));
        show(Line::Me("altro".into()));
        show(Line::Critical {
            id: 1,
            text: "Fermare la macchina".into(),
            mine: false,
            safety: true,
        });
        show(Line::Confirmed(1));
        show(Line::System("x.bin: ricevuto 50%".into()));
        show(Line::FileIn("a/b.txt".into()));
        show(Line::Control(true));
        show(Line::Control(false));
        let log = r.finish("terminata").unwrap();
        assert_eq!(*seen.lock().unwrap(), 8);
        let all: Vec<&str> = log.events.iter().map(|e| e.text.as_str()).collect();
        assert!(
            all.iter()
                .any(|t| t.contains("testo di sicurezza n.1 ricevuto"))
        );
        assert!(all.iter().any(|t| t.contains("confermata")));
        assert!(
            all.iter()
                .any(|t| t.contains("tastiera del tecnico abilitati"))
        );
        assert!(
            all.iter()
                .any(|t| t.contains("tastiera del tecnico bloccati"))
        );
        assert!(all.iter().any(|t| t.contains("1 inviati, 1 ricevuti")));
        assert!(
            !all.iter()
                .any(|t| t.contains("segreto") || t.contains("50%"))
        );
        assert_eq!(log.reason, "terminata");
    }
}
