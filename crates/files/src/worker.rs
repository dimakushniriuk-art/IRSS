//! Lavoratore dei file per una sessione: un thread che riceve i messaggi dal
//! canale, scrive su disco, invia i blocchi e avvisa l'interfaccia.

use crate::{
    DirEntry, Direction, FileError, FileMsg, FileRecord, OutgoingFile, Receiver, collect_send,
    is_executable, list_dir, shared_path, shared_rel_path,
};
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
    /// L'altro capo può elencare e prelevare dalla cartella dei file ricevuti.
    pub serve: bool,
    /// Registro dei file (una riga per file).
    pub log: Option<PathBuf>,
}

/// Voce della coda di invio.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueItem {
    /// Nome relativo.
    pub name: String,
    /// Percentuale (0 se in attesa).
    pub percent: u64,
    /// Vero se è il file in corso.
    pub active: bool,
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
        /// File di questo PC da rimandare, se era in uscita.
        source: Option<PathBuf>,
        /// Una parte è già arrivata: lo stesso file riprende da lì.
        partial: bool,
    },
    /// Coda di invio aggiornata.
    Queue(Vec<QueueItem>),
    /// Elenco remoto arrivato.
    Listed {
        /// Percorso relativo.
        path: String,
        /// Voci.
        entries: Vec<DirEntry>,
    },
    /// Cartella di arrivo cambiata.
    Dest(PathBuf),
    /// Elenco remoto rifiutato.
    ListFailed {
        /// Motivo.
        reason: String,
    },
}

enum Cmd {
    Incoming(Vec<u8>),
    Send(PathBuf),
    CancelCurrent,
    CancelAll,
    SetDest(PathBuf),
    SetAllowed(bool),
    ListRemote(String),
    Pull(String),
    Lost,
    Back,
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

    /// Mette in coda un file o una cartella da inviare.
    pub fn send_file(&self, path: PathBuf) {
        let _ = self.tx.send(Cmd::Send(path));
    }

    /// Annulla il file in corso; la coda prosegue.
    pub fn cancel_current(&self) {
        let _ = self.tx.send(Cmd::CancelCurrent);
    }

    /// Annulla il file in corso e svuota la coda.
    pub fn cancel_all(&self) {
        let _ = self.tx.send(Cmd::CancelAll);
    }

    /// Cambia la cartella di arrivo.
    pub fn set_dest(&self, dest: PathBuf) {
        let _ = self.tx.send(Cmd::SetDest(dest));
    }

    /// Accende o spegne il trasferimento. Spegnendo si fermano coda e file in corso.
    pub fn set_allowed(&self, allowed: bool) {
        let _ = self.tx.send(Cmd::SetAllowed(allowed));
    }

    /// Chiede l'elenco remoto.
    pub fn list_remote(&self, path: String) {
        let _ = self.tx.send(Cmd::ListRemote(path));
    }

    /// Chiede all'altro capo di inviare un percorso della sua cartella di arrivo.
    pub fn pull(&self, path: String) {
        let _ = self.tx.send(Cmd::Pull(path));
    }

    /// La rete è caduta: il file in corso torna in coda e si aspetta.
    pub fn lost(&self) {
        let _ = self.tx.send(Cmd::Lost);
    }

    /// Riconnesso: si propone di nuovo il file, che riprende da dov'era.
    pub fn back(&self) {
        let _ = self.tx.send(Cmd::Back);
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
    queue: VecDeque<(PathBuf, String)>,
    outgoing: Option<OutgoingFile>,
    /// Voce della coda da cui viene il file in uscita.
    source: Option<(PathBuf, String)>,
    /// Rete caduta: non parte nulla.
    paused: bool,
    next_id: u32,
    next_list: u32,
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
                source: None,
                partial: false,
            });
        }
    }

    fn queue_notice(&mut self) {
        let mut items = Vec::new();
        if let Some(o) = &self.outgoing {
            items.push(QueueItem {
                name: o.name().to_owned(),
                percent: o.percent(),
                active: true,
            });
        }
        for (_, name) in &self.queue {
            items.push(QueueItem {
                name: name.clone(),
                percent: 0,
                active: false,
            });
        }
        (self.notify)(Notice::Queue(items));
    }

    fn fail_out(&mut self, reason: String) {
        if let Some(o) = self.outgoing.take() {
            let rec = o.record(&format!("fallito: {reason}"));
            self.log(&rec);
            let source = self.source.take().map(|(p, _)| p);
            (self.notify)(Notice::Failed {
                name: rec.name,
                reason,
                source,
                partial: o.percent() > 0,
            });
        }
    }

    fn start_next(&mut self) {
        if self.paused {
            self.queue_notice();
            return;
        }
        while self.outgoing.is_none() {
            let Some((path, remote)) = self.queue.pop_front() else {
                self.queue_notice();
                return;
            };
            if !self.cfg.allowed {
                (self.notify)(Notice::Failed {
                    name: remote,
                    reason: "file transfer was not granted".into(),
                    source: Some(path),
                    partial: false,
                });
                continue;
            }
            self.next_id = self.next_id.wrapping_add(1);
            match OutgoingFile::open_as(self.next_id, &path, &remote) {
                Ok(o) => {
                    let offer = o.offer();
                    self.outgoing = Some(o);
                    self.source = Some((path, remote));
                    self.last_out_pct = 0;
                    self.send(&offer);
                    self.queue_notice();
                }
                Err(e) => (self.notify)(Notice::Failed {
                    name: remote,
                    reason: e.to_string(),
                    source: Some(path),
                    partial: false,
                }),
            }
        }
    }

    fn enqueue(&mut self, path: PathBuf) {
        match collect_send(&path) {
            Ok(items) => {
                for item in items {
                    self.queue.push_back(item);
                }
                self.start_next();
            }
            Err(e) => (self.notify)(Notice::Failed {
                name: path.display().to_string(),
                reason: e.to_string(),
                source: None,
                partial: false,
            }),
        }
    }

    fn cancel_current(&mut self) {
        if let Some(o) = self.outgoing.as_ref() {
            let id = o.id();
            self.send(&FileMsg::Cancel { id });
            self.fail_out("cancelled".into());
            self.start_next();
        }
    }

    fn set_allowed(&mut self, on: bool) {
        self.cfg.allowed = on;
        if on {
            return;
        }
        self.queue.clear();
        self.cancel_current();
        self.queue_notice();
        if let Some(r) = self.receiver.as_mut()
            && let Some(rec) = r.abort()
        {
            self.log(&rec);
            (self.notify)(Notice::Failed {
                name: rec.name,
                reason: "file transfer paused".into(),
                source: None,
                partial: true,
            });
        }
    }

    fn handle(&mut self, bytes: &[u8]) {
        let msg = match FileMsg::from_bytes(bytes) {
            Ok(m) => m,
            Err(e) => {
                (self.notify)(Notice::Failed {
                    name: String::new(),
                    reason: e.to_string(),
                    source: None,
                    partial: false,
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
                if let Some(r) = self.receiver.as_mut().filter(|r| r.is_current(id))
                    && let Some(rec) = r.abort()
                {
                    self.log(&rec);
                    (self.notify)(Notice::Failed {
                        name: rec.name,
                        reason: "cancelled by the other side".into(),
                        source: None,
                        partial: true,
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
            FileMsg::List { id, path } => self.on_list(id, &path),
            FileMsg::Listed { path, entries, .. } => {
                (self.notify)(Notice::Listed { path, entries });
            }
            FileMsg::ListFailed { reason, .. } => {
                (self.notify)(Notice::ListFailed { reason });
            }
            FileMsg::Pull { path } => self.enqueue_rel(&path),
        }
    }

    /// Il canale è caduto: ciò che era in viaggio è perso. Il parziale resta.
    fn on_lost(&mut self) {
        self.paused = true;
        if let Some(rec) = self.receiver.as_mut().and_then(Receiver::abort) {
            self.log(&rec);
        }
        if self.outgoing.take().is_some()
            && let Some(s) = self.source.take()
        {
            self.queue.push_front(s);
        }
        self.queue_notice();
    }

    fn enqueue_rel(&mut self, rel: &str) {
        let path = if self.cfg.serve {
            match shared_rel_path(rel) {
                // La cartella intera non si preleva: contiene i registri.
                Ok(rel) if rel.is_empty() => Err(FileError::BadName),
                Ok(rel) => shared_path(&self.cfg.dest, &rel),
                Err(e) => Err(e),
            }
        } else {
            Err(FileError::Protocol("this folder is not shared"))
        };
        match path {
            Ok(p) => self.enqueue(p),
            Err(e) => (self.notify)(Notice::Failed {
                name: rel.to_owned(),
                reason: e.to_string(),
                source: None,
                partial: false,
            }),
        }
    }

    fn on_list(&mut self, id: u32, path: &str) {
        if !self.cfg.allowed {
            self.send(&FileMsg::ListFailed {
                id,
                reason: "file transfer was not granted".into(),
            });
            return;
        }
        if !self.cfg.serve {
            self.send(&FileMsg::ListFailed {
                id,
                reason: "the technician's folder is not shared".into(),
            });
            return;
        }
        let _ = std::fs::create_dir_all(&self.cfg.dest);
        let listed = shared_rel_path(path).and_then(|rel| {
            let mut entries = list_dir(&shared_path(&self.cfg.dest, &rel)?)?;
            if rel.is_empty() {
                entries.retain(|e| shared_rel_path(&e.name).is_ok());
            }
            Ok((rel, entries))
        });
        match listed {
            Ok((path, entries)) => self.send(&FileMsg::Listed { id, path, entries }),
            Err(e) => self.send(&FileMsg::ListFailed {
                id,
                reason: e.to_string(),
            }),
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
        // Chi invia ne manda uno alla volta: una proposta nuova vuol dire che
        // quella di prima è stata lasciata (caduta di rete).
        if let Some(rec) = self.receiver.as_mut().and_then(Receiver::abort) {
            self.log(&rec);
        }
        let Some(r) = self.receiver.as_mut() else {
            return;
        };
        match shared_rel_path(name).and_then(|name| r.offer(id, &name, size, key)) {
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
        // Un pezzo di un trasferimento lasciato non tocca quello in corso.
        let Some(r) = self.receiver.as_mut().filter(|r| r.is_current(id)) else {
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
            Err(e) => self.in_failed(id, &e, None),
        }
    }

    fn on_end(&mut self, id: u32, sha256: &[u8]) {
        let Some(r) = self.receiver.as_mut().filter(|r| r.is_current(id)) else {
            return;
        };
        let was = r.current().map(|(n, s)| (n.to_owned(), s));
        match r.end(id, sha256) {
            Ok((path, mut record)) => {
                record.millis = self.in_started.elapsed().as_millis() as u64;
                self.log(&record);
                self.send(&FileMsg::Done { id });
                (self.notify)(Notice::Received { path, record });
            }
            Err(e) => self.in_failed(id, &e, was),
        }
    }

    /// `was`: il file, quando il destinatario l'ha già lasciato (impronta
    /// diversa, nome finale non scrivibile).
    fn in_failed(&mut self, id: u32, e: &FileError, was: Option<(String, u64)>) {
        let Some(r) = self.receiver.as_mut() else {
            return;
        };
        let rec = r.fail(e).or_else(|| {
            was.map(|(name, size)| FileRecord {
                name,
                size,
                sha256: "-".into(),
                direction: Direction::In,
                outcome: format!("fallito: {e}"),
                millis: 0,
            })
        });
        self.send(&FileMsg::Failed {
            id,
            reason: e.to_string(),
        });
        if let Some(rec) = rec {
            self.log(&rec);
            (self.notify)(Notice::Failed {
                name: rec.name,
                reason: e.to_string(),
                source: None,
                partial: false,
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
                    self.queue_notice();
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
        source: None,
        paused: false,
        next_id: 0,
        next_list: 0,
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
            Some(Cmd::Lost) => s.on_lost(),
            Some(Cmd::Back) => {
                s.paused = false;
                s.start_next();
            }
            Some(Cmd::Send(p)) => s.enqueue(p),
            Some(Cmd::CancelCurrent) => s.cancel_current(),
            Some(Cmd::CancelAll) => {
                s.queue.clear();
                s.cancel_current();
                s.queue_notice();
            }
            Some(Cmd::SetAllowed(on)) => s.set_allowed(on),
            Some(Cmd::SetDest(dest)) => {
                if s.receiver.as_ref().and_then(Receiver::current).is_some() {
                    (s.notify)(Notice::Failed {
                        name: dest.display().to_string(),
                        reason: "cannot change the folder while a file is arriving".into(),
                        source: None,
                        partial: false,
                    });
                } else {
                    let _ = std::fs::create_dir_all(&dest);
                    s.cfg.dest = dest.clone();
                    s.cfg.log = Some(dest.join("registro-file.log"));
                    s.receiver = None;
                    (s.notify)(Notice::Dest(dest));
                }
            }
            Some(Cmd::ListRemote(path)) => match crate::safe_rel_path(&path) {
                Ok(path) => {
                    s.next_list = s.next_list.wrapping_add(1);
                    let id = s.next_list;
                    s.send(&FileMsg::List { id, path });
                }
                Err(_) => (s.notify)(Notice::ListFailed {
                    reason: "invalid path".into(),
                }),
            },
            Some(Cmd::Pull(path)) => match crate::safe_rel_path(&path) {
                Ok(path) if !path.is_empty() => s.send(&FileMsg::Pull { path }),
                _ => (s.notify)(Notice::Failed {
                    name: path,
                    reason: "invalid path".into(),
                    source: None,
                    partial: false,
                }),
            },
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
            source: None,
            partial: false,
        }
    }
}
