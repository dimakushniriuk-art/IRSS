//! Chat e file del tecnico, usati sia dalla finestra sia dal terminale.

use irss_chat::{Chat, ChatEvent, ChatWire, SAFETY_TEXTS, Side, safety_text};
use irss_files::{FileWorker, Notice, WorkerConfig};
use irss_transport::Outgoing;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use tokio::sync::mpsc;

/// Comandi disponibili.
pub const COMMANDS: &str = "Comandi: testo = chat · /critico TESTO = istruzione da confermare · \
/sicurezza CODICE = testo di sicurezza approvato (/codici per l'elenco) · /invia PERCORSO = file · /fine";

/// Chat e file della sessione.
pub struct Tools {
    /// Stato della chat.
    pub chat: Arc<Mutex<Chat>>,
    /// Lavoratore dei file.
    pub files: FileWorker,
    thread: JoinHandle<()>,
}

impl Tools {
    /// Avvia chat e file. `show` riceve le righe da mostrare al tecnico.
    pub fn start(
        out: mpsc::Sender<Outgoing>,
        files_allowed: bool,
        dest: PathBuf,
        mut show: Box<dyn FnMut(String) + Send>,
    ) -> Self {
        let (files, thread) = FileWorker::spawn(
            WorkerConfig {
                log: Some(dest.join("registro-file.log")),
                dest,
                allowed: files_allowed,
            },
            Box::new(move |b| out.blocking_send(Outgoing::File(b)).is_ok()),
            Box::new(move |n| show(notice_text(n))),
        );
        Tools {
            chat: Arc::new(Mutex::new(Chat::new(Side::Technician, "it"))),
            files,
            thread,
        }
    }

    /// Attende la fine del lavoratore dei file (dopo la chiusura della sessione).
    pub fn finish(self) {
        drop(self.files);
        let _ = self.thread.join();
    }
}

/// Cosa fare con una riga digitata.
pub enum Action {
    /// Inviare all'altro capo e mostrare `echo` nella chat.
    Send {
        /// Riga da mostrare.
        echo: String,
        /// Messaggio.
        out: Outgoing,
    },
    /// Solo un'informazione per il tecnico.
    Info(String),
    /// Niente da fare.
    None,
}

/// Interpreta una riga (testo o comando). `/fine` va gestito da chi chiama.
pub fn command(line: &str, critical: bool, tools: &Tools) -> Action {
    let line = line.trim();
    if line.is_empty() {
        return Action::None;
    }
    if let Some(p) = line.strip_prefix("/invia ") {
        tools
            .files
            .send_file(PathBuf::from(p.trim().trim_matches('"')));
        return Action::Info(format!("[file] In coda: {}", p.trim()));
    }
    if line == "/codici" {
        let list: Vec<String> = SAFETY_TEXTS
            .iter()
            .map(|s| format!("{} = {}", s.code, s.texts[0]))
            .collect();
        return Action::Info(list.join("\n"));
    }
    let Ok(mut chat) = tools.chat.lock() else {
        return Action::None;
    };
    let r = if let Some(code) = line.strip_prefix("/sicurezza ") {
        let code = code.trim().to_ascii_uppercase();
        chat.compose_safety(&code).map(|(id, w)| {
            let t = safety_text(&code, "it").unwrap_or_default();
            (
                format!("[io] SICUREZZA n.{id}: {t} (in attesa di conferma)"),
                w,
            )
        })
    } else if let Some(t) = line.strip_prefix("/critico ") {
        chat.compose(t, true).map(|(id, w)| {
            (
                format!("[io] CRITICA n.{id}: {t} (in attesa di conferma)"),
                w,
            )
        })
    } else if line.starts_with('/') {
        return Action::Info(COMMANDS.into());
    } else {
        chat.compose(line, critical).map(|(id, w)| {
            let echo = if critical {
                format!("[io] CRITICA n.{id}: {line} (in attesa di conferma)")
            } else {
                format!("[io] {line}")
            };
            (echo, w)
        })
    };
    match r {
        Ok((echo, w)) => Action::Send {
            echo,
            out: Outgoing::Chat(w.to_bytes()),
        },
        Err(e) => Action::Info(format!("[chat] {e}")),
    }
}

/// Testo da mostrare per un messaggio di chat ricevuto.
pub fn chat_text(bytes: &[u8], chat: &Mutex<Chat>, label: &str) -> String {
    let r = ChatWire::from_bytes(bytes).and_then(|w| {
        chat.lock()
            .map_err(|_| irss_chat::ChatError::Invalid)?
            .receive(w)
    });
    match r {
        Ok(ChatEvent::Message { text, .. }) => format!("[{label}] {text}"),
        Ok(ChatEvent::Confirmed { id }) => {
            format!("[chat] ✓ Il cliente ha confermato di aver capito l'istruzione n.{id}")
        }
        Ok(ChatEvent::Safety { .. }) => String::new(),
        Err(e) => format!("[chat] messaggio ignorato: {e}"),
    }
}

fn notice_text(n: Notice) -> String {
    match n {
        Notice::Incoming {
            name,
            size,
            resumed,
            ..
        } => {
            let r = if resumed { " (ripresa)" } else { "" };
            format!("[file] In arrivo dal cliente: {name} ({size} byte){r}")
        }
        Notice::Progress {
            name,
            percent,
            outgoing,
        } => {
            let d = if outgoing { "inviato" } else { "ricevuto" };
            format!("[file] {name}: {d} {percent}%")
        }
        Notice::Received { path, record } => format!(
            "[file] Ricevuto e verificato: {} (SHA-256 {}…)",
            path.display(),
            &record.sha256[..16]
        ),
        Notice::Sent(r) => format!(
            "[file] Inviato e verificato dal cliente: {} (SHA-256 {}…)",
            r.name,
            &r.sha256[..16]
        ),
        Notice::Failed { name, reason } => format!("[file] Non riuscito: {name}: {reason}"),
    }
}
