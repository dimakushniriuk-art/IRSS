//! Registro della sessione su questo PC: raccoglie gli eventi mostrati
//! (messaggi della chat con il loro testo, istruzioni critiche, conferme,
//! file con dimensione e impronta, permessi, avvisi), con l'ora di ciascuno.
//! Il testo della chat c'è per scelta di Dima (22/12): serve nei controlli.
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
    files_in: u64,
    files_out: u64,
    /// Byte di testo registrati: oltre [`TEXT_BUDGET`] il registro è pieno.
    bytes: usize,
    full: bool,
}

/// Testo massimo nel registro: il registro firmato e cifrato deve restare
/// sotto `irss_proto::session_log::MAX_SEALED` (8 MiB).
const TEXT_BUDGET: usize = 6 << 20;

impl State {
    fn push(&mut self, at: u64, text: &str) {
        if self.full {
            return;
        }
        if self.bytes + text.len() > TEXT_BUDGET
            || self.log.events.len() + 2 >= irss_proto::session_log::MAX_EVENTS
        {
            self.full = true;
            self.log
                .push(at, "registro pieno: eventi successivi non registrati");
            return;
        }
        self.bytes += text.len() + 16;
        self.log.push(at, text);
    }
}

fn duration_text(secs: u64) -> String {
    format!("{}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60)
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
            files_in: 0,
            files_out: 0,
            bytes: 0,
            full: false,
        })))
    }

    /// Aggiunge un evento.
    pub fn event(&self, text: &str) {
        if let Ok(mut s) = self.0.lock() {
            s.push(now(), text);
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
        let (me, peer) = (s.log.subject.clone(), s.log.peer.clone());
        match l {
            Line::Me(x) => {
                s.sent += 1;
                s.push(t, &format!("messaggio di {me}: {x}"));
            }
            Line::Peer(x) => {
                s.received += 1;
                s.push(t, &format!("messaggio di {peer}: {x}"));
            }
            Line::Note(x) => s.push(t, &format!("  nota: {x}")),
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
                s.push(t, &format!("{k} n.{id} {d}: {text}"));
            }
            Line::Confirmed(id) => {
                s.push(t, &format!("istruzione n.{id} confermata dal cliente"));
            }
            Line::FileIn(p) => {
                s.files_in += 1;
                s.push(t, &format!("file ricevuto: {}", p.display()));
            }
            Line::FileOut(p) => {
                s.files_out += 1;
                s.push(t, &format!("file inviato: {}", p.display()));
            }
            Line::Control(true) => s.push(t, "mouse e tastiera del tecnico abilitati dal cliente"),
            Line::Control(false) => s.push(t, "mouse e tastiera del tecnico bloccati dal cliente"),
            Line::ControlRequest => s.push(t, "il tecnico chiede mouse e tastiera"),
            // L'indirizzo del cellulare contiene il segreto: si registra solo il fatto.
            Line::Phone(p) => s.push(
                t,
                match p {
                    crate::PhoneLine::Ask => "il cliente chiede di collegare il cellulare",
                    crate::PhoneLine::Invite(_) => "codice del cellulare creato",
                    crate::PhoneLine::State(true) => "cellulare del cliente collegato",
                    crate::PhoneLine::State(false) => "cellulare del cliente staccato",
                    crate::PhoneLine::Stop => "il cliente ha staccato il cellulare",
                },
            ),
            Line::Lang { mine: true, code } => s.push(
                t,
                &format!("lingua della chat scelta su questo capo: {code}"),
            ),
            Line::Lang { mine: false, code } => {
                s.push(t, &format!("l'altro capo scrive in: {code}"));
            }
            Line::System(x) if !x.ends_with('%') => s.push(t, x),
            Line::System(_) => {}
        }
    }

    /// Chiude il registro.
    pub fn finish(&self, reason: &str) -> Option<SessionLog> {
        let mut s = self.0.lock().ok()?;
        let t = now();
        // Il riepilogo entra sempre, anche a registro pieno.
        let summary = format!(
            "riepilogo: durata {}, messaggi {} inviati e {} ricevuti, file {} inviati e {} ricevuti",
            duration_text(t.saturating_sub(s.log.started)),
            s.sent,
            s.received,
            s.files_out,
            s.files_in
        );
        s.log.push(t, &summary);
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
    fn registra_chat_file_permessi_e_riepilogo() {
        let r = Recorder::new([3; 16], "cliente", "MAC-0001", "Mario Rossi");
        let seen: Arc<Mutex<usize>> = Arc::default();
        let s2 = seen.clone();
        let show = r.wrap(Arc::new(move |_| *s2.lock().unwrap() += 1));
        show(Line::Peer("Apri il quadro 3".into()));
        show(Line::Note("originale: Open panel 3".into()));
        show(Line::Me("fatto".into()));
        show(Line::Critical {
            id: 1,
            text: "Fermare la macchina".into(),
            mine: false,
            safety: true,
        });
        show(Line::Confirmed(1));
        show(Line::System("x.bin: ricevuto 50%".into()));
        show(Line::FileIn("a/b.txt".into()));
        show(Line::FileOut("c/d.pdf".into()));
        show(Line::Control(true));
        show(Line::Control(false));
        let log = r.finish("terminata").unwrap();
        assert_eq!(*seen.lock().unwrap(), 10);
        let all: Vec<&str> = log.events.iter().map(|e| e.text.as_str()).collect();
        assert!(all.contains(&"messaggio di Mario Rossi: Apri il quadro 3"));
        assert!(all.contains(&"  nota: originale: Open panel 3"));
        assert!(all.contains(&"messaggio di MAC-0001: fatto"));
        assert!(
            all.iter()
                .any(|t| t.contains("testo di sicurezza n.1 ricevuto"))
        );
        assert!(all.iter().any(|t| t.contains("confermata")));
        assert!(all.iter().any(|t| t.contains("file ricevuto: a/b.txt")));
        assert!(all.iter().any(|t| t.contains("file inviato: c/d.pdf")));
        assert!(
            all.iter()
                .any(|t| t.contains("tastiera del tecnico abilitati"))
        );
        assert!(!all.iter().any(|t| t.contains("50%")));
        let last = all.last().unwrap();
        assert!(last.starts_with("riepilogo: durata 0:00:0"), "{last}");
        assert!(last.contains("messaggi 1 inviati e 1 ricevuti, file 1 inviati e 1 ricevuti"));
        assert_eq!(log.reason, "terminata");
    }

    #[test]
    fn registro_pieno_ma_riepilogo_sempre_presente() {
        let r = Recorder::new([4; 16], "tecnico", "Mario Rossi", "MAC-0001");
        let show = r.wrap(Arc::new(|_| {}));
        let long = "x".repeat(10_000);
        for _ in 0..700 {
            show(Line::Me(long.clone()));
        }
        let log = r.finish("terminata").unwrap();
        let all: Vec<&str> = log.events.iter().map(|e| e.text.as_str()).collect();
        assert!(all.iter().any(|t| t.starts_with("registro pieno")));
        assert!(all.last().unwrap().contains("messaggi 700 inviati"));
        // Sta nel limite del registro firmato e cifrato.
        let k = irss_core_crypto::SoftKey::generate().unwrap();
        let ca = irss_core_crypto::SoftKey::generate().unwrap();
        let cert = test_cert(&ca, &k);
        let audit = irss_core_crypto::SoftKey::generate().unwrap();
        let sealed = SealedLog::seal(&log, &k, &cert, &audit.public_key()).unwrap();
        assert!(sealed.to_bytes().unwrap().len() <= irss_proto::session_log::MAX_SEALED);
    }

    fn test_cert(ca: &irss_core_crypto::SoftKey, k: &irss_core_crypto::SoftKey) -> Certificate {
        use irss_proto::{CertBody, CertKind, Env, FORMAT_VERSION};
        Certificate::issue(
            CertBody {
                v: FORMAT_VERSION,
                env: Env::Dev,
                kind: CertKind::Technician,
                serial: [1; 16],
                subject: "Mario Rossi".into(),
                organization: "IRSS".into(),
                customers: vec![],
                key_serial: "SIM".into(),
                public_key: k.public_key().to_sec1(),
                not_before: 0,
                not_after: u64::MAX / 2,
                issuer: [0; 8],
            },
            ca,
        )
        .unwrap()
    }
}
