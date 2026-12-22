//! Lavoratore dei file per una sessione: un thread che riceve i messaggi dal
//! canale, scrive su disco, invia i blocchi e avvisa l'interfaccia.

use crate::{FileError, FileMsg, FileRecord, OutgoingFile, Receiver, is_executable};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::mpsc::{self, RecvTimeoutError, TryRecvError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Impostazioni del lavoratore.
#[derive(Debug, Clone)]
pub struct WorkerConfig {
    /// Cartella dei file ricevuti.
    pub dest: PathBuf,
    /// Trasferimento file concesso dal cliente in questa sessione.
    pub allowed: bool,
    /// Registro dei file (una riga per file).
    pub log: Option<PathBuf>,
}

/// Avvisi per l'interfaccia.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    /// L'altro capo sta inviando un file.
    Incoming {
        /// Nome.
        name: String,
        /// Dimensione.
        size: u64,
        /// File eseguibile: avvisare l'utente.
        executable: bool,
        /// Ripresa di un trasferimento interrotto.
        resumed: bool,
    },
    /// Avanzamento (ogni 10%).
    Progress {
        /// Nome.
        name: String,
        /// Percentuale.
        percent: u64,
        /// Vero se in uscita.
        outgoing: bool,
    },
    /// File ricevuto e verificato.
    Received {
        /// Dove è stato salvato.
        path: PathBuf,
        /// Riga di registro.
        record: FileRecord,
    },
    /// File inviato e verificato dall'altro capo.
    Sent(FileRecord),
    /// Trasferimento non riuscito o rifiutato.
    Failed {
        /// Nome.
        name: String,
        /// Motivo.
        reason: String,
    },
}

enum Cmd {
    Incoming(Vec<u8>),
    Send(PathBuf),
    Allow(bool),
    Stop,
}

/// Maniglia verso il lavoratore. Quando tutte le copie sono eliminate il lavoratore termina.
#[derive(Debug, Clone)]
pub struct FileWorker {
    tx: mpsc::Sender<Cmd>,
}

impl FileWorker {
    /// Avvia il lavoratore. `out` invia un messaggio all'altro capo (falso se
    /// il canale è chiuso); `notify` riceve gli avvisi per l'interfaccia.
    pub fn spawn(
        cfg: WorkerConfig,
        out: Box<dyn FnMut(Vec<u8>) -> bool + Send>,
        notify: Box<dyn FnMut(Notice) + Send>,
    ) -> (Self, JoinHandle<()>) {
        let (tx, rx) = mpsc::channel();
        let h = std::thread::spawn(move || run(cfg, rx, out, notify));
        (FileWorker { tx }, h)
    }

    /// Messaggio ricevuto dall'altro capo.
    pub fn incoming(&self, bytes: Vec<u8>) {
        let _ = self.tx.send(Cmd::Incoming(bytes));
    }

    /// Mette in coda un file da inviare.
    pub fn send_file(&self, path: PathBuf) {
        let _ = self.tx.send(Cmd::Send(path));
    }

    /// Il cliente ha consentito o bloccato i file in questa sessione.
    pub fn set_allowed(&self, allowed: bool) {
        let _ = self.tx.send(Cmd::Allow(allowed));
    }

    /// Ferma il lavoratore (a fine sessione). I trasferimenti in corso restano
    /// riprendibili.
    pub fn stop(&self) {
        let _ = self.tx.send(Cmd::Stop);
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

struct State {
    cfg: WorkerConfig,
    out: Box<dyn FnMut(Vec<u8>) -> bool + Send>,
    notify: Box<dyn FnMut(Notice) + Send>,
    receiver: Option<Receiver>,
    queue: VecDeque<PathBuf>,
    outgoing: Option<OutgoingFile>,
    next_id: u32,
    last_in_pct: u64,
    last_out_pct: u64,
    in_started: Instant,
    out_started: Instant,
    open: bool,
}

impl State {
    fn send(&mut self, m: &FileMsg) {
        if !(self.out)(m.to_bytes()) {
            self.open = false;
        }
    }

    fn log(&mut self, rec: &FileRecord) {
        if let Some(log) = &self.cfg.log
            && let Err(e) = rec.append_to(log, now())
        {
            (self.notify)(Notice::Failed {
                name: rec.name.clone(),
                reason: format!("registro dei file non scrivibile: {e}"),
            });
        }
    }

    fn fail_out(&mut self, reason: String) {
        if let Some(o) = self.outgoing.take() {
            let rec = o.record(&format!("fallito: {reason}"));
            self.log(&rec);
            (self.notify)(Notice::Failed {
                name: rec.name,
                reason,
            });
        }
    }

    fn start_next(&mut self) {
        while self.outgoing.is_none() {
            let Some(path) = self.queue.pop_front() else {
                return;
            };
            if !self.cfg.allowed {
                (self.notify)(Notice::Failed {
                    name: path.display().to_string(),
                    reason: "file transfer was not granted".into(),
                });
                continue;
            }
            self.next_id = self.next_id.wrapping_add(1);
            match OutgoingFile::open(self.next_id, &path) {
                Ok(o) => {
                    let offer = o.offer();
                    self.outgoing = Some(o);
                    self.last_out_pct = 0;
                    self.send(&offer);
                }
                Err(e) => (self.notify)(Notice::Failed {
                    name: path.display().to_string(),
                    reason: e.to_string(),
                }),
            }
        }
    }

    fn handle(&mut self, bytes: &[u8]) {
        let msg = match FileMsg::from_bytes(bytes) {
            Ok(m) => m,
            Err(e) => {
                (self.notify)(Notice::Failed {
                    name: String::new(),
                    reason: e.to_string(),
                });
                return;
            }
        };
        match msg {
            FileMsg::Offer {
                id,
                name,
                size,
                key,
            } => self.on_offer(id, &name, size, &key),
            FileMsg::Chunk {
                id,
                index,
                lz4,
                data,
            } => self.on_chunk(id, index, lz4, &data),
            FileMsg::End { id, sha256 } => self.on_end(id, &sha256),
            FileMsg::Cancel { id } => {
                if let Some(r) = self.receiver.as_mut()
                    && let Some(rec) = r.abort()
                {
                    let _ = id;
                    self.log(&rec);
                    (self.notify)(Notice::Failed {
                        name: rec.name,
                        reason: "annullato dall'altro capo".into(),
                    });
                }
            }
            FileMsg::Accept { id, from_chunk } => {
                self.out_started = Instant::now();
                let res = match self.outgoing.as_mut().filter(|o| o.id() == id) {
                    Some(o) => o.start(from_chunk),
                    None => return,
                };
                if let Err(e) = res {
                    self.send(&FileMsg::Cancel { id });
                    self.fail_out(e.to_string());
                    self.start_next();
                }
            }
            FileMsg::Reject { id, reason } | FileMsg::Failed { id, reason } => {
                if self.outgoing.as_ref().is_some_and(|o| o.id() == id) {
                    self.fail_out(reason);
                    self.start_next();
                }
            }
            FileMsg::Done { id } => {
                if let Some(o) = self.outgoing.take_if(|o| o.id() == id) {
                    let mut rec = o.record("completato");
                    rec.millis = self.out_started.elapsed().as_millis() as u64;
                    self.log(&rec);
                    (self.notify)(Notice::Sent(rec));
                    self.start_next();
                }
            }
        }
    }

    fn on_offer(&mut self, id: u32, name: &str, size: u64, key: &[u8]) {
        if !self.cfg.allowed {
            self.send(&FileMsg::Reject {
                id,
                reason: "file transfer was not granted".into(),
            });
            return;
        }
        if self.receiver.is_none() {
            match Receiver::new(&self.cfg.dest) {
                Ok(r) => self.receiver = Some(r),
                Err(e) => {
                    self.send(&FileMsg::Reject {
                        id,
                        reason: e.to_string(),
                    });
                    return;
                }
            }
        }
        let Some(r) = self.receiver.as_mut() else {
            return;
        };
        match r.offer(id, name, size, key) {
            Ok(accept) => {
                let resumed =
                    matches!(accept, FileMsg::Accept { from_chunk, .. } if from_chunk > 0);
                let shown = r.current().map(|c| c.0.to_owned()).unwrap_or_default();
                self.last_in_pct = 0;
                self.in_started = Instant::now();
                (self.notify)(Notice::Incoming {
                    executable: is_executable(&shown),
                    name: shown,
                    size,
                    resumed,
                });
                self.send(&accept);
            }
            Err(e) => self.send(&FileMsg::Reject {
                id,
                reason: e.to_string(),
            }),
        }
    }

    fn on_chunk(&mut self, id: u32, index: u64, lz4: bool, data: &[u8]) {
        let Some(r) = self.receiver.as_mut() else {
            return;
        };
        match r.chunk(id, index, lz4, data) {
            Ok(()) => {
                let pct = r.percent();
                if pct >= self.last_in_pct + 10 && pct < 100 {
                    self.last_in_pct = pct - pct % 10;
                    let name = r.current().map(|c| c.0.to_owned()).unwrap_or_default();
                    (self.notify)(Notice::Progress {
                        name,
                        percent: self.last_in_pct,
                        outgoing: false,
                    });
                }
            }
            Err(e) => self.in_failed(id, &e),
        }
    }

    fn on_end(&mut self, id: u32, sha256: &[u8]) {
        let Some(r) = self.receiver.as_mut() else {
            return;
        };
        match r.end(id, sha256) {
            Ok((path, mut record)) => {
                record.millis = self.in_started.elapsed().as_millis() as u64;
                self.log(&record);
                self.send(&FileMsg::Done { id });
                (self.notify)(Notice::Received { path, record });
            }
            Err(e) => self.in_failed(id, &e),
        }
    }

    fn in_failed(&mut self, id: u32, e: &FileError) {
        let Some(r) = self.receiver.as_mut() else {
            return;
        };
        let rec = r.fail(e);
        self.send(&FileMsg::Failed {
            id,
            reason: e.to_string(),
        });
        if let Some(rec) = rec {
            self.log(&rec);
            (self.notify)(Notice::Failed {
                name: rec.name,
                reason: e.to_string(),
            });
        }
    }

    fn pump(&mut self) {
        let Some(o) = self.outgoing.as_mut() else {
            return;
        };
        match o.next_chunk() {
            Ok(Some(m)) => {
                let pct = o.percent();
                let name = o.name().to_owned();
                self.send(&m);
                if pct >= self.last_out_pct + 10 && pct < 100 {
                    self.last_out_pct = pct - pct % 10;
                    (self.notify)(Notice::Progress {
                        name,
                        percent: self.last_out_pct,
                        outgoing: true,
                    });
                }
            }
            Ok(None) => {}
            Err(e) => {
                let id = o.id();
                self.send(&FileMsg::Cancel { id });
                self.fail_out(e.to_string());
                self.start_next();
            }
        }
    }

    fn close(&mut self) {
        if let Some(rec) = self.receiver.as_mut().and_then(Receiver::abort) {
            self.log(&rec);
        }
        if let Some(o) = self.outgoing.take() {
            self.log(&o.record("interrotto"));
        }
    }
}

fn run(
    cfg: WorkerConfig,
    rx: mpsc::Receiver<Cmd>,
    out: Box<dyn FnMut(Vec<u8>) -> bool + Send>,
    notify: Box<dyn FnMut(Notice) + Send>,
) {
    // La cartella serve anche a chi invia soltanto (registro dei file).
    let _ = std::fs::create_dir_all(&cfg.dest);
    let mut s = State {
        cfg,
        out,
        notify,
        receiver: None,
        queue: VecDeque::new(),
        outgoing: None,
        next_id: 0,
        last_in_pct: 0,
        last_out_pct: 0,
        in_started: Instant::now(),
        out_started: Instant::now(),
        open: true,
    };
    while s.open {
        let busy = s.outgoing.as_ref().is_some_and(OutgoingFile::sending);
        let cmd = if busy {
            match rx.try_recv() {
                Ok(c) => Some(c),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => break,
            }
        } else {
            match rx.recv_timeout(Duration::from_millis(500)) {
                Ok(c) => Some(c),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => break,
            }
        };
        match cmd {
            Some(Cmd::Incoming(b)) => s.handle(&b),
            Some(Cmd::Stop) => break,
            Some(Cmd::Send(p)) => {
                s.queue.push_back(p);
                s.start_next();
            }
            Some(Cmd::Allow(on)) => s.cfg.allowed = on,
            None => {}
        }
        s.pump();
    }
    s.close();
}

impl From<FileError> for Notice {
    fn from(e: FileError) -> Self {
        Notice::Failed {
            name: String::new(),
            reason: e.to_string(),
        }
    }
}
