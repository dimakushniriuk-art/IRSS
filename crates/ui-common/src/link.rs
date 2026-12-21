//! Chat e file di una sessione, uguali per cliente e tecnico: trasforma le
//! azioni dell'utente in messaggi per il canale e i messaggi ricevuti in righe
//! da mostrare.

use crate::{ChatAction, Line};
use irss_chat::{Chat, ChatEvent, ChatWire, Side, safety_text};
use irss_files::{FileWorker, Notice, WorkerConfig};
use irss_transport::Outgoing;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use tokio::sync::mpsc;

/// Dove mostrare le righe (finestra o terminale).
pub type Show = Arc<dyn Fn(Line) + Send + Sync>;

/// Chat e file della sessione.
pub struct ChatLink {
    chat: Mutex<Chat>,
    files: FileWorker,
    sent_paths: Arc<Mutex<HashMap<String, PathBuf>>>,
    thread: Mutex<Option<JoinHandle<()>>>,
    show: Show,
}

impl std::fmt::Debug for ChatLink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ChatLink")
    }
}

impl ChatLink {
    /// Avvia chat e file. I file passano solo se `files_allowed`.
    pub fn start(
        side: Side,
        out: mpsc::Sender<Outgoing>,
        files_allowed: bool,
        dest: PathBuf,
        show: Show,
    ) -> Arc<Self> {
        let sent_paths: Arc<Mutex<HashMap<String, PathBuf>>> = Arc::default();
        let (files, thread) = {
            let show = show.clone();
            let sent_paths = sent_paths.clone();
            FileWorker::spawn(
                WorkerConfig {
                    log: Some(dest.join("registro-file.log")),
                    dest,
                    allowed: files_allowed,
                },
                Box::new(move |b| out.blocking_send(Outgoing::File(b)).is_ok()),
                Box::new(move |n| {
                    if let Some(l) = notice_line(n, &sent_paths) {
                        show(l);
                    }
                }),
            )
        };
        Arc::new(ChatLink {
            chat: Mutex::new(Chat::new(side, "it")),
            files,
            sent_paths,
            thread: Mutex::new(Some(thread)),
            show,
        })
    }

    /// Esegue un'azione dell'utente. Restituisce il messaggio da inviare.
    pub fn apply(&self, action: ChatAction) -> Option<Outgoing> {
        let Ok(mut chat) = self.chat.lock() else {
            return None;
        };
        let r = match action {
            ChatAction::File(p) => {
                if let Some(name) = p.file_name().and_then(|n| n.to_str())
                    && let Ok(mut m) = self.sent_paths.lock()
                {
                    m.insert(name.to_owned(), p.clone());
                }
                (self.show)(Line::System(format!("In invio: {}", p.display())));
                self.files.send_file(p);
                return None;
            }
            ChatAction::Text { text, critical } => chat.compose(&text, critical).map(|(id, w)| {
                let line = if critical {
                    Line::Critical {
                        id,
                        text: text.trim().to_owned(),
                        mine: true,
                        safety: false,
                    }
                } else {
                    Line::Me(text.trim().to_owned())
                };
                (line, w)
            }),
            ChatAction::Safety(code) => chat.compose_safety(&code).map(|(id, w)| {
                (
                    Line::Critical {
                        id,
                        text: safety_text(&code, "it").unwrap_or_default().to_owned(),
                        mine: true,
                        safety: true,
                    },
                    w,
                )
            }),
            ChatAction::Confirm(id) => chat.confirm(id).map(|w| (Line::Confirmed(id), w)),
        };
        match r {
            Ok((line, w)) => {
                (self.show)(line);
                Some(Outgoing::Chat(w.to_bytes()))
            }
            Err(e) => {
                (self.show)(Line::System(e.to_string()));
                None
            }
        }
    }

    /// Messaggio di chat ricevuto.
    pub fn chat_in(&self, bytes: &[u8]) {
        let r = ChatWire::from_bytes(bytes).and_then(|w| {
            self.chat
                .lock()
                .map_err(|_| irss_chat::ChatError::Invalid)?
                .receive(w)
        });
        let line = match r {
            Ok(ChatEvent::Message {
                id,
                text,
                critical: true,
                ..
            }) => Line::Critical {
                id,
                text,
                mine: false,
                safety: false,
            },
            Ok(ChatEvent::Message { text, .. }) => Line::Peer(text),
            Ok(ChatEvent::Safety { id, text, .. }) => Line::Critical {
                id,
                text,
                mine: false,
                safety: true,
            },
            Ok(ChatEvent::Confirmed { id }) => Line::Confirmed(id),
            Err(e) => Line::System(format!("Messaggio ignorato: {e}")),
        };
        (self.show)(line);
    }

    /// Messaggio di trasferimento file ricevuto.
    pub fn file_in(&self, bytes: Vec<u8>) {
        self.files.incoming(bytes);
    }

    /// A sessione chiusa: attende la fine del lavoratore dei file.
    pub fn finish(&self) {
        self.files.stop();
        let t = self.thread.lock().ok().and_then(|mut t| t.take());
        if let Some(t) = t {
            let _ = t.join();
        }
    }
}

fn notice_line(n: Notice, sent: &Mutex<HashMap<String, PathBuf>>) -> Option<Line> {
    Some(match n {
        Notice::Incoming {
            name,
            size,
            executable,
            resumed,
        } => {
            let r = if resumed { " (ripresa)" } else { "" };
            let w = if executable {
                " ATTENZIONE: è un programma eseguibile, aprilo solo se sei sicuro."
            } else {
                ""
            };
            Line::System(format!(
                "File in arrivo: {name} ({}){r}.{w}",
                size_text(size)
            ))
        }
        Notice::Progress {
            name,
            percent,
            outgoing,
        } => {
            if percent % 50 != 0 {
                return None;
            }
            let d = if outgoing { "inviato" } else { "ricevuto" };
            Line::System(format!("{name}: {d} {percent}%"))
        }
        Notice::Received { path, .. } => Line::FileIn(path),
        Notice::Sent(r) => {
            let p = sent
                .lock()
                .ok()
                .and_then(|mut m| m.remove(&r.name))
                .unwrap_or_else(|| PathBuf::from(&r.name));
            Line::FileOut(p)
        }
        Notice::Failed { name, reason } => {
            Line::System(format!("File non riuscito: {name}: {reason}"))
        }
    })
}

fn size_text(b: u64) -> String {
    match b {
        b if b >= 1 << 20 => format!("{:.1} MB", b as f64 / f64::from(1 << 20)),
        b if b >= 1 << 10 => format!("{:.0} KB", b as f64 / 1024.0),
        b => format!("{b} byte"),
    }
}

/// Converte una riga digitata nel terminale in un'azione.
/// Restituisce `None` per `/fine` (da gestire a parte) e righe vuote.
pub fn parse_console(line: &str) -> Result<Option<ChatAction>, String> {
    let line = line.trim();
    if line.is_empty() || line == "/fine" {
        return Ok(None);
    }
    if let Some(p) = line.strip_prefix("/invia ") {
        return Ok(Some(ChatAction::File(PathBuf::from(
            p.trim().trim_matches('"'),
        ))));
    }
    if let Some(n) = line.strip_prefix("/ok") {
        return n
            .trim()
            .parse()
            .map(|id| Some(ChatAction::Confirm(id)))
            .map_err(|_| "uso: /ok NUMERO".into());
    }
    if let Some(t) = line.strip_prefix("/critico ") {
        return Ok(Some(ChatAction::Text {
            text: t.into(),
            critical: true,
        }));
    }
    if let Some(c) = line.strip_prefix("/sicurezza ") {
        return Ok(Some(ChatAction::Safety(c.trim().to_ascii_uppercase())));
    }
    if line == "/codici" {
        return Err(irss_chat::SAFETY_TEXTS
            .iter()
            .map(|s| format!("{} = {}", s.code, s.texts[0]))
            .collect::<Vec<_>>()
            .join("\n"));
    }
    if line.starts_with('/') {
        return Err("Comandi: testo = chat · /ok N · /critico TESTO · /sicurezza CODICE · /codici · /invia PERCORSO · /fine".into());
    }
    Ok(Some(ChatAction::Text {
        text: line.into(),
        critical: false,
    }))
}
