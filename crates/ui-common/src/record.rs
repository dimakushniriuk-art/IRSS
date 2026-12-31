//! Registro della sessione su questo PC: raccoglie gli eventi mostrati
//! (messaggi della chat con il loro testo, istruzioni critiche, conferme,
//! file con dimensione e impronta, permessi, avvisi), con l'ora di ciascuno.
//! Il testo della chat c'è per scelta di Dima (22/12): serve nei controlli.
//! A fine sessione il registro viene firmato con la chiave di questo capo e
//! cifrato per la chiave dei registri, poi consegnato al centralino.

use crate::{Line, Show};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use ters_industry_core_crypto::{PublicKey, Signer, hex};
use ters_industry_proto::{Certificate, SealedLog, SessionLog};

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
/// sotto `ters_industry_proto::session_log::MAX_SEALED` (8 MiB).
const TEXT_BUDGET: usize = 6 << 20;

impl State {
    fn push(&mut self, at: u64, text: &str) {
        if self.full {
            return;
        }
        if self.bytes + text.len() > TEXT_BUDGET
            || self.log.events.len() + 2 >= ters_industry_proto::session_log::MAX_EVENTS
        {
            self.full = true;
            self.log.push(at, "log full: later events not recorded");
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
                s.push(t, &format!("message from {me}: {x}"));
            }
            Line::Peer(x) => {
                s.received += 1;
                s.push(t, &format!("message from {peer}: {x}"));
            }
            Line::Guest { name, text } => {
                s.received += 1;
                s.push(t, &format!("message from {name} (invited): {text}"));
            }
            Line::Note(x) => s.push(t, &format!("  note: {x}")),
            Line::Critical {
                id,
                text,
                mine,
                safety,
            } => {
                let k = if *safety {
                    "safety text"
                } else {
                    "critical instruction"
                };
                let d = match (*mine, *safety) {
                    (true, true) => "sent",
                    (false, true) => "received",
                    (true, false) => "sent",
                    (false, false) => "received",
                };
                s.push(t, &format!("{k} no.{id} {d}: {text}"));
            }
            Line::Confirmed(id) => {
                s.push(t, &format!("instruction no.{id} confirmed by the customer"));
            }
            Line::FileIn(p) => {
                s.files_in += 1;
                s.push(t, &format!("file received: {}", p.display()));
            }
            Line::FileOut(p) => {
                s.files_out += 1;
                s.push(t, &format!("file sent: {}", p.display()));
            }
            Line::Control(true) => {
                s.push(t, "technician's mouse and keyboard enabled by the customer")
            }
            Line::Control(false) => {
                s.push(t, "technician's mouse and keyboard blocked by the customer")
            }
            Line::ControlRequest => s.push(t, "the technician asks for mouse and keyboard"),
            // L'indirizzo del cellulare contiene il segreto: si registra solo il fatto.
            Line::Phone(p) => s.push(
                t,
                match p {
                    crate::PhoneLine::Ask => "the customer asks to connect the phone",
                    crate::PhoneLine::Invite(_) => "phone code created",
                    crate::PhoneLine::State(true) => "customer's phone connected",
                    crate::PhoneLine::State(false) => "customer's phone disconnected",
                    crate::PhoneLine::Stop => "the customer disconnected the phone",
                    crate::PhoneLine::Revoke => "the customer revoked the phone code",
                },
            ),
            Line::Lang { mine: true, code } => {
                s.push(t, &format!("chat language chosen on this side: {code}"))
            }
            Line::Lang { mine: false, code } => {
                s.push(t, &format!("the other side writes in: {code}"));
            }
            Line::Passi(p) => s.push(t, &format!("steps list: {} steps", p.len())),
            Line::PassoFatto(n, true) => s.push(t, &format!("step {} done by the customer", n + 1)),
            Line::PassoFatto(n, false) => {
                s.push(t, &format!("step {} marked as not done", n + 1));
            }
            Line::Movimento(p) => s.push(
                t,
                &format!(
                    "confirmation asked before moving: {}",
                    crate::nome_parte(*p)
                ),
            ),
            Line::MovimentoAnnullato => s.push(t, "movement request withdrawn"),
            Line::EsitoMovimento(true) => {
                s.push(
                    t,
                    "movement confirmed by the customer, who checked in person",
                );
            }
            Line::EsitoMovimento(false) => s.push(t, "movement refused by the customer"),
            // I segni cambiano a ogni tratto: nel registro non aggiungono nulla.
            Line::Segni(..) => {}
            Line::Riservato {
                nome, testo, mio, ..
            } => {
                let chi = if *mio { me.as_str() } else { nome.as_str() };
                if *mio {
                    s.sent += 1;
                } else {
                    s.received += 1;
                }
                s.push(t, &format!("private message from {chi}: {testo}"));
            }
            Line::System(x) if !x.ends_with('%') => s.push(t, x),
            Line::System(_) => {}
        }
    }

    /// Il registro com'è adesso, con il riepilogo. Serve per salvarne una copia
    /// firmata mentre la chiave c'è ancora: tolta la chiave non si firma più.
    pub fn snapshot(&self, reason: &str) -> Option<SessionLog> {
        let s = self.0.lock().ok()?;
        // Con l'orologio spostato indietro il registro non si potrebbe firmare.
        let t = now().max(s.log.started);
        let mut log = s.log.clone();
        // Il riepilogo entra sempre, anche a registro pieno.
        let summary = format!(
            "summary: duration {}, messages {} sent and {} received, files {} sent and {} received",
            duration_text(t - log.started),
            s.sent,
            s.received,
            s.files_out,
            s.files_in
        );
        log.push(t, &summary);
        log.ended = t;
        log.reason = reason.into();
        Some(log)
    }

    /// Eventi raccolti finora.
    pub fn len(&self) -> usize {
        self.0.lock().map_or(0, |s| s.log.events.len())
    }

    /// Vero se non c'è ancora nessun evento.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Chiude il registro.
    pub fn finish(&self, reason: &str) -> Option<SessionLog> {
        let log = self.snapshot(reason)?;
        self.0.lock().ok()?.log = log.clone();
        Some(log)
    }
}

/// Un «a capo» dentro un messaggio non deve sembrare un'altra riga del registro.
fn one_line(s: &str) -> String {
    s.replace('\r', "").replace('\n', " ⏎ ")
}

/// Salva il registro chiuso in `dir`:
/// - con la chiave dei registri: firmato e cifrato (`.terslog`), pronto da consegnare;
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
            let p = dir.join(format!("{base}.terslog"));
            // Accanto e poi al suo posto: la copia precedente resta intera.
            let tmp = p.with_extension("tmp");
            std::fs::write(&tmp, sealed.to_bytes().map_err(|e| e.to_string())?)
                .and_then(|()| std::fs::rename(&tmp, &p))
                .map_err(|e| e.to_string())?;
            Ok((p, "Session log signed and encrypted.".into()))
        }
        None => {
            let mut text = format!(
                "Session {} ({}) {} with {}\n",
                hex(&log.session),
                log.role,
                log.subject,
                log.peer
            );
            for e in &log.events {
                text.push_str(&format!("{}\t{}\n", e.at, one_line(&e.text)));
            }
            text.push_str(&format!(
                "{}\tclosed: {}\n",
                log.ended,
                one_line(&log.reason)
            ));
            let p = dir.join(format!("{base}.txt"));
            std::fs::write(&p, text).map_err(|e| e.to_string())?;
            Ok((
                p,
                "No log key configured: log saved only on this PC.".into(),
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
        assert!(all.contains(&"message from Mario Rossi: Apri il quadro 3"));
        assert!(all.contains(&"  note: originale: Open panel 3"));
        assert!(all.contains(&"message from MAC-0001: fatto"));
        assert!(all.iter().any(|t| t.contains("safety text no.1 received")));
        assert!(all.iter().any(|t| t.contains("confirmed")));
        assert!(all.iter().any(|t| t.contains("file received: a/b.txt")));
        assert!(all.iter().any(|t| t.contains("file sent: c/d.pdf")));
        assert!(all.iter().any(|t| t.contains("keyboard enabled")));
        assert!(!all.iter().any(|t| t.contains("50%")));
        let last = all.last().unwrap();
        assert!(last.starts_with("summary: duration 0:00:0"), "{last}");
        assert!(last.contains("messages 1 sent and 1 received, files 1 sent and 1 received"));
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
        assert!(all.iter().any(|t| t.starts_with("log full")));
        assert!(all.last().unwrap().contains("messages 700 sent"));
        // Sta nel limite del registro firmato e cifrato.
        let k = ters_industry_core_crypto::SoftKey::generate().unwrap();
        let ca = ters_industry_core_crypto::SoftKey::generate().unwrap();
        let cert = test_cert(&ca, &k);
        let audit = ters_industry_core_crypto::SoftKey::generate().unwrap();
        let sealed = SealedLog::seal(&log, &k, &cert, &audit.public_key()).unwrap();
        assert!(sealed.to_bytes().unwrap().len() <= ters_industry_proto::session_log::MAX_SEALED);
    }

    fn test_cert(
        ca: &ters_industry_core_crypto::SoftKey,
        k: &ters_industry_core_crypto::SoftKey,
    ) -> Certificate {
        use ters_industry_proto::{CertBody, CertKind, Env, FORMAT_VERSION};
        Certificate::issue(
            CertBody {
                v: FORMAT_VERSION,
                env: Env::Dev,
                kind: CertKind::Technician,
                serial: [1; 16],
                subject: "Mario Rossi".into(),
                person_id: "prs-mario-rossi".into(),
                organization: "TERS Industry".into(),
                company: String::new(),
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
