//! Chat e file di una sessione, uguali per cliente e tecnico: trasforma le
//! azioni dell'utente in messaggi per il canale e i messaggi ricevuti in righe
//! da mostrare.

use crate::report::{ReportContext, ReportData};
use crate::testi::{self, Testi, f1};
use crate::{ChatAction, Line, PhoneLine, is_image};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use ters_industry_chat::{
    CLIENTE, Chat, ChatEvent, ChatWire, GUEST_IDS, ReportText, Side, Translated, has_safety_texts,
    safety_text,
};
use ters_industry_files::{DirEntry, FileWorker, Notice, QueueItem, WorkerConfig};
use ters_industry_translate::{Quality, Translation, Translator, lang_name};
use ters_industry_transport::Outgoing;
use tokio::sync::mpsc;

fn now() -> i64 {
    jiff::Timestamp::now().as_second()
}

/// Dove mostrare le righe (finestra o terminale).
pub type Show = Arc<dyn Fn(Line) + Send + Sync>;

/// Impostazioni della chat di una sessione.
pub struct LinkConfig {
    /// Capo (tecnico o cliente).
    pub side: Side,
    /// Lingua di chi usa questo capo (una di `ters_industry_chat::CHAT_LANGUAGES`).
    pub lang: String,
    /// File concessi dal cliente.
    pub files_allowed: bool,
    /// Cartella dei file ricevuti e del registro.
    pub dest: PathBuf,
    /// Traduttore (solo sul PC del tecnico).
    pub translator: Option<Translator>,
    /// Flusso della sessione: i file aspettano che la rete abbia spazio.
    pub flow: Option<ters_industry_transport::Flow>,
    /// Dati per il rapporto PDF di fine sessione (`None`: nessun rapporto).
    pub report: Option<ReportContext>,
    /// Stato dei file condiviso con la finestra (`None`: stato interno).
    pub files_ui: Option<Arc<Mutex<FilesUi>>>,
}

/// Esito di un file, per ritrovarlo dopo l'intervento.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileEsito {
    /// Nome.
    pub name: String,
    /// Dove sta, se il file è arrivato o partito da un percorso noto.
    pub path: PathBuf,
    /// Vero se partito da questo PC.
    pub outgoing: bool,
    /// Come è finito.
    pub stato: StatoFile,
    /// File da rimandare, se era in uscita e non è arrivato.
    pub riprova: Option<PathBuf>,
}

/// Come è finito un trasferimento.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatoFile {
    /// Arrivato e verificato.
    Completato,
    /// Interrotto: la parte arrivata resta e il file riprende da lì.
    Parziale,
    /// Non passato.
    Rifiutato,
}

impl StatoFile {
    /// Testo nella lingua della finestra.
    pub fn testo(self, tx: &Testi) -> &'static str {
        match self {
            StatoFile::Completato => tx.file_completato,
            StatoFile::Parziale => tx.file_parziale,
            StatoFile::Rifiutato => tx.file_rifiutato,
        }
    }
}

/// Stato dei file mostrato nella finestra.
#[derive(Debug, Clone)]
pub struct FilesUi {
    /// Trasferimento concesso in questa sessione.
    pub allowed: bool,
    /// Cartella di arrivo.
    pub dest: PathBuf,
    /// Coda di invio.
    pub queue: Vec<QueueItem>,
    /// File in arrivo.
    pub incoming: Option<String>,
    /// Dimensione del file in arrivo.
    pub incoming_size: u64,
    /// Percentuale ricevuta.
    pub incoming_pct: u64,
    /// Ultimo elenco remoto.
    pub listed_path: String,
    /// Voci dell'elenco remoto.
    pub listed: Vec<DirEntry>,
    /// Errore dell'ultimo elenco.
    pub list_error: Option<String>,
    /// File completati, parziali e rifiutati.
    pub esiti: Vec<FileEsito>,
}

impl Default for FilesUi {
    fn default() -> Self {
        FilesUi {
            allowed: false,
            dest: PathBuf::new(),
            queue: Vec::new(),
            incoming: None,
            incoming_size: 0,
            incoming_pct: 0,
            listed_path: String::new(),
            listed: Vec::new(),
            list_error: None,
            esiti: Vec::new(),
        }
    }
}

/// Cartella di arrivo salvata, se c'è; altrimenti quella indicata.
pub fn session_files_dir(configured: PathBuf) -> PathBuf {
    saved_files_dir().unwrap_or(configured)
}

fn saved_files_path() -> PathBuf {
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .unwrap_or_else(|| ".".into());
    PathBuf::from(home).join("TERS-Industry-cartella-file")
}

fn saved_files_dir() -> Option<PathBuf> {
    let text = std::fs::read_to_string(saved_files_path()).ok()?;
    let p = PathBuf::from(text.trim());
    if p.as_os_str().is_empty() {
        None
    } else {
        Some(p)
    }
}

fn remember_files_dir(dir: &std::path::Path) {
    let _ = std::fs::write(saved_files_path(), dir.to_string_lossy().as_bytes());
}

/// Cosa è passato nella chat, per il rapporto.
#[derive(Debug, Default)]
struct Exchanged {
    /// File ricevuti e inviati, in ordine.
    files: Vec<PathBuf>,
    /// Primo messaggio dell'altro capo (il problema, di solito).
    first_peer: Option<String>,
}

enum Job {
    /// Il cliente ha comunicato la sua lingua.
    Hello,
    /// Il tecnico ha cambiato la propria lingua.
    MyLang,
    Out(ChatWire),
    In(ChatEvent),
    /// Chiudere la sessione dopo i messaggi già in coda (rapporto).
    End,
}

/// Un tecnico invitato: la sua chat è separata da quella del primo tecnico.
struct GuestChat {
    name: String,
    chat: Chat,
    out: mpsc::Sender<Outgoing>,
}

/// Tecnici invitati e istruzioni loro da confermare.
#[derive(Default)]
struct Guests {
    chats: HashMap<[u8; 16], GuestChat>,
    /// Numero mostrato qui → tecnico e numero suo.
    to_confirm: HashMap<u32, ([u8; 16], u32)>,
    next: u32,
}

/// Il messaggio come lo vedono gli altri tecnici: con il nome di chi l'ha
/// scritto e senza conferma da dare (quella è solo del cliente).
fn signed_copy(author: &str, ev: &ChatEvent, lang: &str) -> Option<Outgoing> {
    let (text, lang, critical) = match ev {
        ChatEvent::Message {
            text,
            lang,
            critical,
            ..
        } => (text, lang.as_str(), *critical),
        ChatEvent::Safety { text, .. } => (text, lang, true),
        _ => return None,
    };
    let mark = if critical {
        " · critical instruction"
    } else {
        ""
    };
    let text = format!("[{author}{mark}] {text}")
        .chars()
        .take(ters_industry_chat::MAX_TEXT)
        .collect();
    let w = ChatWire::Message {
        id: 0,
        text,
        lang: lang.into(),
        critical: false,
        translation: None,
    };
    Some(Outgoing::Chat(w.to_bytes()))
}

/// Chat e file della sessione.
pub struct ChatLink {
    chat: Arc<Mutex<Chat>>,
    files: FileWorker,
    sent_paths: Arc<Mutex<HashMap<String, PathBuf>>>,
    thread: Mutex<Option<JoinHandle<()>>>,
    jobs: Mutex<Option<std::sync::mpsc::Sender<Job>>>,
    tr_thread: Mutex<Option<JoinHandle<()>>>,
    show: Show,
    report: Option<ReportContext>,
    exchanged: Arc<Mutex<Exchanged>>,
    files_ui: Arc<Mutex<FilesUi>>,
    guests: Mutex<Guests>,
    /// Canale verso il primo tecnico (macchina), per i messaggi riservati.
    primo: Mutex<Option<([u8; 16], mpsc::Sender<Outgoing>)>>,
}

impl std::fmt::Debug for ChatLink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ChatLink")
    }
}

impl ChatLink {
    /// Avvia chat e file e comunica la propria lingua all'altro capo.
    /// I file passano solo se il cliente li ha concessi. Con un traduttore,
    /// i messaggi passano da un thread che traduce (in ordine).
    pub fn start(cfg: LinkConfig, out: mpsc::Sender<Outgoing>, show: Show) -> Arc<Self> {
        let exchanged: Arc<Mutex<Exchanged>> = Arc::default();
        let show: Show = {
            let ex = exchanged.clone();
            Arc::new(move |l: Line| {
                if let Ok(mut e) = ex.lock() {
                    match &l {
                        Line::FileIn(p) | Line::FileOut(p) => e.files.push(p.clone()),
                        Line::Peer(t) if e.first_peer.is_none() => e.first_peer = Some(t.clone()),
                        _ => {}
                    }
                }
                show(l);
            })
        };
        let sent_paths: Arc<Mutex<HashMap<String, PathBuf>>> = Arc::default();
        let files_ui = cfg.files_ui.clone().unwrap_or_default();
        if let Ok(mut u) = files_ui.lock() {
            u.allowed = cfg.files_allowed;
            u.dest = cfg.dest.clone();
        }
        let (files, thread) = {
            let show = show.clone();
            let sent_paths = sent_paths.clone();
            let files_ui = files_ui.clone();
            let out = out.clone();
            FileWorker::spawn(
                WorkerConfig {
                    log: Some(cfg.dest.join("registro-file.log")),
                    dest: cfg.dest,
                    allowed: cfg.files_allowed,
                    // La cartella del tecnico contiene file di altri clienti.
                    serve: cfg.side == Side::Machine,
                },
                {
                    let flow = cfg.flow.clone();
                    Box::new(move |b| {
                        flow.as_ref().is_none_or(|f| f.wait_file_room())
                            && out.blocking_send(Outgoing::File(b)).is_ok()
                    })
                },
                Box::new(move |n| {
                    apply_notice(&files_ui, &n, &sent_paths);
                    for l in notice_lines(n, &sent_paths) {
                        show(l);
                    }
                }),
            )
        };
        let chat = Arc::new(Mutex::new(Chat::new(cfg.side, &cfg.lang)));
        let hello = chat
            .lock()
            .map(|c| c.hello().to_bytes())
            .unwrap_or_default();
        let _ = out.try_send(Outgoing::Chat(hello));
        let (jobs, tr_thread) = if cfg.side == Side::Technician {
            let (tx, rx) = std::sync::mpsc::channel();
            let worker = TrWorker {
                tr: cfg.translator,
                chat: chat.clone(),
                out,
                show: show.clone(),
            };
            let h = std::thread::Builder::new()
                .name("ters-industry-traduzione".into())
                .spawn(move || worker.run(rx))
                .ok();
            (h.as_ref().map(|_| tx), h)
        } else {
            (None, None)
        };
        Arc::new(ChatLink {
            chat,
            files,
            sent_paths,
            thread: Mutex::new(Some(thread)),
            jobs: Mutex::new(jobs),
            tr_thread: Mutex::new(tr_thread),
            show,
            report: cfg.report,
            exchanged,
            files_ui,
            guests: Mutex::default(),
            primo: Mutex::default(),
        })
    }

    /// Sessione e canale del solo primo tecnico (lato macchina). Il canale
    /// della chat va anche agli invitati: per un messaggio riservato non basta.
    pub fn set_primo(&self, id: [u8; 16], out: mpsc::Sender<Outgoing>) {
        if let Ok(mut p) = self.primo.lock() {
            *p = Some((id, out));
        }
    }

    fn primo_id(&self) -> [u8; 16] {
        self.primo
            .lock()
            .ok()
            .and_then(|p| p.as_ref().map(|(id, _)| *id))
            .unwrap_or_default()
    }

    /// Vero finché un movimento aspetta la risposta del cliente.
    pub fn movimento_in_attesa(&self) -> bool {
        self.chat.lock().is_ok_and(|c| c.movimento().is_some())
    }

    /// Consegna un messaggio riservato (macchina). `da` è chi l'ha scritto,
    /// verificato dal canale da cui è arrivato, non da ciò che dice il messaggio.
    fn consegna(&self, da: [u8; 16], nome: &str, a: [u8; 16], testo: String) {
        if a == CLIENTE {
            (self.show)(Line::Riservato {
                con: da,
                nome: nome.into(),
                testo,
                mio: false,
            });
            return;
        }
        let w = Outgoing::Chat(
            ChatWire::RiservatoDa {
                da,
                nome: nome.into(),
                testo,
            }
            .to_bytes(),
        );
        let invitato = self.guests().chats.get(&a).map(|g| g.out.clone());
        let out = invitato.or_else(|| {
            let p = self.primo.lock().ok()?;
            p.as_ref()
                .filter(|(id, _)| *id == a)
                .map(|(_, out)| out.clone())
        });
        let inviato = out.is_some_and(|o| o.try_send(w).is_ok());
        if !inviato {
            (self.show)(Line::System(
                "Private message not delivered: that person is no longer connected.".into(),
            ));
        }
    }

    fn guests(&self) -> std::sync::MutexGuard<'_, Guests> {
        self.guests.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Un tecnico invitato è entrato (lato macchina).
    pub fn add_guest(&self, session: [u8; 16], name: &str, out: mpsc::Sender<Outgoing>) {
        let chat = Chat::new(Side::Machine, &self.lang());
        let _ = out.try_send(Outgoing::Chat(chat.hello().to_bytes()));
        self.guests().chats.insert(
            session,
            GuestChat {
                name: name.into(),
                chat,
                out,
            },
        );
    }

    /// Un tecnico invitato è uscito.
    pub fn remove_guest(&self, session: [u8; 16]) {
        self.guests().chats.remove(&session);
    }

    /// Messaggio di un tecnico invitato: compare con il suo nome. Restituisce la
    /// copia per gli altri tecnici, se è un messaggio da far vedere a tutti.
    pub fn guest_in(&self, session: [u8; 16], bytes: &[u8]) -> Option<Outgoing> {
        let mut g = self.guests();
        let next = GUEST_IDS + g.next;
        let c = g.chats.get_mut(&session)?;
        let name = c.name.clone();
        let ev = match ChatWire::from_bytes(bytes) {
            // Rapporto, cellulare, passi, movimenti e segni sono del primo tecnico.
            Ok(
                ChatWire::Report { .. }
                | ChatWire::PhoneInvite { .. }
                | ChatWire::PhoneState { .. }
                | ChatWire::Passi { .. }
                | ChatWire::Movimento { .. }
                | ChatWire::AnnullaMovimento { .. }
                | ChatWire::Segni { .. },
            ) => Err(ters_industry_chat::ChatError::NotAllowed(
                "from an invited technician",
            )),
            Ok(w) => c.chat.receive(w),
            Err(e) => Err(e),
        };
        let copy = ev
            .as_ref()
            .ok()
            .and_then(|e| signed_copy(&name, e, c.chat.lang()));
        if let Ok(
            ChatEvent::Message {
                id, critical: true, ..
            }
            | ChatEvent::Safety { id, .. },
        ) = &ev
        {
            let theirs = *id;
            g.to_confirm.insert(next, (session, theirs));
            g.next += 1;
        }
        drop(g);
        match ev {
            Ok(ChatEvent::Hello { .. }) | Err(ters_industry_chat::ChatError::Repeated) => {}
            Ok(ChatEvent::Riservato { a, testo }) => self.consegna(session, &name, a, testo),
            Ok(ChatEvent::ControlRequest) => {
                (self.show)(Line::System(format!("{name} asks for mouse and keyboard")));
                (self.show)(Line::ControlRequest);
            }
            Ok(ev) => {
                for l in event_lines(ev, None, self.texts()) {
                    (self.show)(match l {
                        Line::Peer(t) => Line::Guest {
                            name: name.clone(),
                            text: t,
                        },
                        Line::Critical {
                            text, mine, safety, ..
                        } => Line::Critical {
                            id: next,
                            text: format!("[{name}] {text}"),
                            mine,
                            safety,
                        },
                        l => l,
                    });
                }
            }
            Err(e) => (self.show)(Line::System(format!("Message from {name} ignored: {e}"))),
        }
        copy
    }

    /// Conferma di un'istruzione di un tecnico invitato: va solo a lui.
    fn confirm_guest(&self, local: u32) {
        let mut g = self.guests();
        let found = g.to_confirm.remove(&local);
        let sent = found.and_then(|(session, id)| {
            let c = g.chats.get_mut(&session)?;
            let w = c.chat.confirm(id).ok()?;
            c.out.try_send(Outgoing::Chat(w.to_bytes())).ok()
        });
        drop(g);
        (self.show)(Line::Confirmed(local));
        if sent.is_none() {
            (self.show)(Line::System(
                "The invited technician is no longer connected: confirmation not delivered.".into(),
            ));
        }
    }

    /// Copia per gli invitati di un messaggio del primo tecnico, con il suo nome.
    fn host_copy(&self, author: &str, ev: &ChatEvent) -> Option<Outgoing> {
        signed_copy(author, ev, &self.lang())
    }

    /// La rete è caduta: il trasferimento in corso aspetta.
    pub fn lost(&self) {
        self.files.lost();
    }

    /// Dopo una riconnessione rimanda ciò che la caduta può aver perso e fa
    /// ripartire i file.
    pub fn resync(&self) -> Vec<Outgoing> {
        self.files.back();
        let Ok((critica, movimento)) = self.chat.lock().map(|c| (c.resync(), c.resync_movimento()))
        else {
            return Vec::new();
        };
        [critica, movimento]
            .into_iter()
            .flatten()
            .filter_map(|w| match self.job(Job::Out(w)) {
                Some(Job::Out(w)) => Some(Outgoing::Chat(w.to_bytes())),
                _ => None,
            })
            .collect()
    }

    /// Copia dello stato dei file per la finestra.
    pub fn files_ui(&self) -> FilesUi {
        self.files_ui.lock().map(|u| u.clone()).unwrap_or_default()
    }

    /// Accende o spegne i file in questa sessione. Non concede più di quanto
    /// il cliente aveva accettato: chi chiama passa già il valore filtrato.
    pub fn set_files_allowed(&self, on: bool) {
        self.files.set_allowed(on);
        if let Ok(mut u) = self.files_ui.lock() {
            u.allowed = on;
        }
    }

    fn job(&self, j: Job) -> Option<Job> {
        match self.jobs.lock().ok().and_then(|g| g.clone()) {
            Some(tx) => tx.send(j).err().map(|e| e.0),
            None => Some(j),
        }
    }

    /// Esegue un'azione dell'utente. Restituisce il messaggio da inviare
    /// (`None` se lo invia il thread della traduzione o non c'è niente).
    pub fn apply(&self, action: ChatAction) -> Option<Outgoing> {
        if let ChatAction::Confirm(id) = action
            && id >= GUEST_IDS
        {
            self.confirm_guest(id);
            return None;
        }
        let Ok(mut chat) = self.chat.lock() else {
            return None;
        };
        let lang = chat.lang().to_owned();
        let r = match action {
            ChatAction::File(p) => {
                if let Some(name) = p.file_name().and_then(|n| n.to_str())
                    && let Ok(mut m) = self.sent_paths.lock()
                {
                    m.insert(name.to_owned(), p.clone());
                }
                // Un nuovo invio dello stesso file sostituisce quello non riuscito.
                if let Ok(mut u) = self.files_ui.lock() {
                    u.esiti.retain(|e| e.riprova.as_ref() != Some(&p));
                }
                (self.show)(Line::System(format!("Sending: {}", p.display())));
                self.files.send_file(p);
                return None;
            }
            ChatAction::CancelCurrent => {
                self.files.cancel_current();
                return None;
            }
            ChatAction::CancelAll => {
                self.files.cancel_all();
                return None;
            }
            ChatAction::SetDest(dest) => {
                remember_files_dir(&dest);
                self.files.set_dest(dest);
                return None;
            }
            ChatAction::ListRemote(path) => {
                self.files.list_remote(path);
                return None;
            }
            ChatAction::Pull(path) => {
                self.files.pull(path);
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
                if let Some(p) = chat.peer_lang()
                    && !has_safety_texts(p)
                {
                    (self.show)(Line::System(format!(
                        "The customer writes in {}: there is no approved safety text for \
                         this language, they receive it in English (never machine-translated).",
                        lang_name(p)
                    )));
                }
                let text = safety_text(&code, &lang).unwrap_or_default().to_owned();
                (
                    Line::Critical {
                        id,
                        text,
                        mine: true,
                        safety: true,
                    },
                    w,
                )
            }),
            ChatAction::Confirm(id) => chat.confirm(id).map(|w| (Line::Confirmed(id), w)),
            ChatAction::Control(on) => chat.control(on).map(|w| (Line::Control(on), w)),
            ChatAction::RequestControl => chat.request_control().map(|w| (Line::ControlRequest, w)),
            ChatAction::PhoneAsk => chat.phone_ask().map(|w| (Line::Phone(PhoneLine::Ask), w)),
            ChatAction::PhoneInvite(url) => chat
                .phone_invite(&url)
                .map(|w| (Line::Phone(PhoneLine::Invite(url)), w)),
            ChatAction::PhoneState(on) => chat
                .phone_state(on)
                .map(|w| (Line::Phone(PhoneLine::State(on)), w)),
            ChatAction::PhoneStop => chat.phone_stop().map(|w| (Line::Phone(PhoneLine::Stop), w)),
            ChatAction::PhoneRevoke => chat
                .phone_revoke()
                .map(|w| (Line::Phone(PhoneLine::Revoke), w)),
            ChatAction::Lang(code) => chat.set_lang(&code).map(|w| {
                (
                    Line::Lang {
                        mine: true,
                        code: code.clone(),
                    },
                    w,
                )
            }),
            ChatAction::Passi(p) => chat.passi(p).map(|w| {
                let l = match &w {
                    ChatWire::Passi { passi } => passi.clone(),
                    _ => Vec::new(),
                };
                (Line::Passi(l), w)
            }),
            ChatAction::PassoFatto(n, fatto) => chat
                .passo_fatto(n, fatto)
                .map(|w| (Line::PassoFatto(n, fatto), w)),
            ChatAction::Movimento(p) => chat.chiedi_movimento(p).map(|w| (Line::Movimento(p), w)),
            ChatAction::AnnullaMovimento => chat
                .annulla_movimento()
                .map(|w| (Line::MovimentoAnnullato, w)),
            ChatAction::RispondiMovimento(ok) => chat
                .rispondi_movimento(ok)
                .map(|w| (Line::EsitoMovimento(ok), w)),
            ChatAction::Segni(area, segni) => {
                // Restano disegnati dal programma del tecnico: qui solo l'invio.
                let w = chat.segni(area, segni).ok()?;
                drop(chat);
                return Some(Outgoing::Chat(w.to_bytes()));
            }
            ChatAction::Riservato { a, testo } => {
                if chat.side() == Side::Machine {
                    drop(chat);
                    (self.show)(Line::Riservato {
                        con: a,
                        nome: String::new(),
                        testo: testo.trim().to_owned(),
                        mio: true,
                    });
                    self.consegna(CLIENTE, &self.nome_macchina(), a, testo);
                    return None;
                }
                chat.riservato(a, &testo).map(|w| {
                    (
                        Line::Riservato {
                            con: a,
                            nome: String::new(),
                            testo: testo.trim().to_owned(),
                            mio: true,
                        },
                        w,
                    )
                })
            }
            ChatAction::RevokeFiles => {
                self.set_files_allowed(false);
                (self.show)(Line::System("File transfer revoked on this PC.".into()));
                return None;
            }
        };
        drop(chat);
        match r {
            Ok((line, w)) => {
                let new_lang = matches!(line, Line::Lang { .. });
                if new_lang {
                    let lang = self.lang();
                    for g in self.guests().chats.values_mut() {
                        let _ = g.chat.set_lang(&lang);
                    }
                }
                (self.show)(line);
                // In coda dopo i messaggi già scritti: si traducono ancora
                // dalla lingua in cui sono stati scritti.
                let out = match self.job(Job::Out(w)) {
                    Some(Job::Out(w)) => Some(Outgoing::Chat(w.to_bytes())),
                    _ => None,
                };
                if new_lang {
                    let _ = self.job(Job::MyLang);
                }
                out
            }
            Err(e) => {
                (self.show)(Line::System(e.to_string()));
                None
            }
        }
    }

    fn nome_macchina(&self) -> String {
        self.report
            .as_ref()
            .map(|r| r.machine.clone())
            .filter(|m| !m.is_empty())
            .unwrap_or_else(|| "Customer".into())
    }

    /// Messaggio di chat ricevuto.
    pub fn chat_in(&self, bytes: &[u8]) {
        self.chat_from("", bytes);
    }

    /// Come [`Self::chat_in`]; restituisce la copia firmata con il nome del primo
    /// tecnico da mandare agli invitati. Conferme, consensi e indirizzi del
    /// cellulare non si copiano: da un tecnico sembrerebbero del cliente.
    pub fn chat_from(&self, author: &str, bytes: &[u8]) -> Option<Outgoing> {
        let r = ChatWire::from_bytes(bytes).and_then(|w| {
            self.chat
                .lock()
                .map_err(|_| ters_industry_chat::ChatError::Invalid)?
                .receive(w)
        });
        let copy = r.as_ref().ok().and_then(|ev| self.host_copy(author, ev));
        match r {
            Err(ters_industry_chat::ChatError::Repeated) => {}
            Ok(ChatEvent::Report {
                text,
                lang,
                translation,
            }) => self.received_report(text, lang, translation),
            Ok(ChatEvent::Riservato { a, testo }) => {
                self.consegna(self.primo_id(), author, a, testo);
            }
            Ok(ChatEvent::Hello { lang }) => {
                (self.show)(Line::Lang {
                    mine: false,
                    code: lang,
                });
                // Il tecnico dice se la traduzione è attiva per la coppia.
                let _ = self.job(Job::Hello);
            }
            Ok(ev) => {
                if let Some(Job::In(ev)) = self.job(Job::In(ev)) {
                    for l in event_lines(ev, None, self.texts()) {
                        (self.show)(l);
                    }
                }
            }
            Err(e) => (self.show)(Line::System(format!("Message ignored: {e}"))),
        }
        copy
    }

    /// Primo messaggio dell'altro capo (per proporre il problema).
    pub fn first_peer_message(&self) -> Option<String> {
        self.exchanged
            .lock()
            .ok()
            .and_then(|e| e.first_peer.clone())
    }

    /// Dati del rapporto con i testi indicati e le immagini della chat.
    fn report_data(
        &self,
        text: ReportText,
        original: Option<(String, ReportText)>,
    ) -> Option<ReportData> {
        let ctx = self.report.clone()?;
        let files = self
            .exchanged
            .lock()
            .map(|e| e.files.clone())
            .unwrap_or_default();
        let (images, others): (Vec<PathBuf>, Vec<PathBuf>) =
            files.into_iter().partition(|p| is_image(p));
        let mut seen = std::collections::HashSet::new();
        let images = images
            .into_iter()
            .filter(|p| seen.insert(p.clone()))
            .collect();
        let files = others
            .iter()
            .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
            .collect();
        Some(ReportData {
            ctx,
            ended: now(),
            text,
            original,
            images,
            files,
        })
    }

    /// Salva il rapporto PDF su questo PC (anche a sessione chiusa).
    pub fn save_report(&self, text: &ReportText) -> Result<PathBuf, String> {
        let text = text.cleaned().map_err(|e| e.to_string())?;
        let data = self
            .report_data(text, None)
            .ok_or_else(|| "no report expected in this session".to_string())?;
        crate::report::save(&data)
    }

    /// Invia il rapporto al cliente e poi chiude la sessione (solo tecnico).
    /// Restituisce i messaggi da mettere in coda, in ordine; se c'è il
    /// traduttore li invia lui, dopo la traduzione.
    pub fn send_report_and_end(&self, text: &ReportText) -> Vec<Outgoing> {
        let w = match self.chat.lock().map(|c| c.compose_report(text)) {
            Ok(Ok(w)) => w,
            Ok(Err(e)) => {
                (self.show)(Line::System(e.to_string()));
                return vec![Outgoing::End];
            }
            Err(_) => return vec![Outgoing::End],
        };
        match self.job(Job::Out(w)) {
            None => match self.job(Job::End) {
                None => vec![],
                Some(_) => vec![Outgoing::End],
            },
            Some(Job::Out(w)) => vec![Outgoing::Chat(w.to_bytes()), Outgoing::End],
            Some(_) => vec![Outgoing::End],
        }
    }

    /// Rapporto ricevuto dal tecnico: il PDF si crea su questo PC, nella
    /// lingua del cliente, con le immagini della chat.
    fn received_report(&self, text: ReportText, lang: String, translation: Option<ReportText>) {
        let tx = self.texts();
        let (shown, original) = match translation {
            Some(t) => (t, Some((lang, text))),
            None => (text, None),
        };
        let Some(data) = self.report_data(shown, original) else {
            return;
        };
        let show = self.show.clone();
        let spawned = std::thread::Builder::new()
            .name("ters-industry-rapporto".into())
            .spawn(move || {
                let line = match crate::report::save(&data) {
                    Ok(p) => f1(tx.rapporto_salvato, p.display()),
                    Err(e) => f1(tx.rapporto_ko, e),
                };
                show(Line::System(line));
            });
        if spawned.is_err() {
            (self.show)(Line::System(f1(tx.rapporto_ko, "thread")));
        }
    }

    /// Lingua attuale di questo capo.
    pub fn lang(&self) -> String {
        self.chat
            .lock()
            .map_or_else(|_| "it".into(), |c| c.lang().to_owned())
    }

    /// Testi delle note (in inglese come tutto il programma).
    fn texts(&self) -> &'static Testi {
        &testi::EN
    }

    /// Messaggio di trasferimento file ricevuto.
    pub fn file_in(&self, bytes: Vec<u8>) {
        self.files.incoming(bytes);
    }

    /// A sessione chiusa: attende la fine dei lavoratori (file, traduzione).
    pub fn finish(&self) {
        self.files.stop();
        let t = self.thread.lock().ok().and_then(|mut t| t.take());
        if let Some(t) = t {
            let _ = t.join();
        }
        if let Ok(mut j) = self.jobs.lock() {
            j.take();
        }
        let t = self.tr_thread.lock().ok().and_then(|mut t| t.take());
        if let Some(t) = t {
            let _ = t.join();
        }
    }
}

/// Esito della traduzione di un messaggio ricevuto.
enum Received {
    Translated(Translation),
    Failed(String),
}

/// Righe da mostrare per un evento. `local` è la traduzione fatta su questo
/// PC (lato tecnico); altrimenti si usa quella allegata dal tecnico.
fn event_lines(ev: ChatEvent, local: Option<Received>, tx: &Testi) -> Vec<Line> {
    match ev {
        ChatEvent::Message {
            id,
            text,
            lang,
            critical,
            translation,
        } => {
            let (shown, note) = match (local, translation) {
                (Some(Received::Translated(t)), _) => {
                    let mut n = format!("translated from {}", lang_name(&lang));
                    if t.pivot {
                        n.push_str(" via English");
                    }
                    if t.quality == Quality::Uncertain {
                        n.push_str(", uncertain translation");
                    }
                    (t.text, Some(format!("{n}. Original: {text}")))
                }
                (Some(Received::Failed(e)), _) => (text, Some(e)),
                (None, Some(t)) => {
                    let n = if t.uncertain {
                        tx.trad_incerta
                    } else {
                        tx.trad_auto
                    };
                    (t.text, Some(f1(n, &text)))
                }
                (None, None) => (text, None),
            };
            let main = if critical {
                Line::Critical {
                    id,
                    text: shown,
                    mine: false,
                    safety: false,
                }
            } else {
                Line::Peer(shown)
            };
            let mut v = vec![main];
            v.extend(note.map(Line::Note));
            v
        }
        ChatEvent::Safety { id, text, .. } => vec![Line::Critical {
            id,
            text,
            mine: false,
            safety: true,
        }],
        ChatEvent::Confirmed { id } => vec![Line::Confirmed(id)],
        ChatEvent::Control { enabled } => vec![Line::Control(enabled)],
        ChatEvent::ControlRequest => vec![Line::ControlRequest],
        ChatEvent::PhoneAsk => vec![Line::Phone(PhoneLine::Ask)],
        ChatEvent::PhoneInvite { url } => vec![Line::Phone(PhoneLine::Invite(url))],
        ChatEvent::PhoneState { connected } => vec![Line::Phone(PhoneLine::State(connected))],
        ChatEvent::PhoneStop => vec![Line::Phone(PhoneLine::Stop)],
        ChatEvent::PhoneRevoke => vec![Line::Phone(PhoneLine::Revoke)],
        ChatEvent::Passi { passi } => vec![Line::Passi(passi)],
        ChatEvent::PassoFatto { n, fatto } => vec![Line::PassoFatto(n, fatto)],
        ChatEvent::Movimento { parte } => vec![Line::Movimento(parte)],
        ChatEvent::MovimentoAnnullato => vec![Line::MovimentoAnnullato],
        ChatEvent::EsitoMovimento { ok } => vec![Line::EsitoMovimento(ok)],
        ChatEvent::Segni { area, segni } => vec![Line::Segni(area, segni)],
        ChatEvent::RiservatoDa { da, nome, testo } => vec![Line::Riservato {
            con: da,
            nome,
            testo,
            mio: false,
        }],
        ChatEvent::Hello { .. } | ChatEvent::Report { .. } | ChatEvent::Riservato { .. } => {
            vec![]
        }
    }
}

/// Thread della traduzione (PC del tecnico): traduce i messaggi in uscita
/// nella lingua del cliente e quelli in arrivo nella lingua del tecnico,
/// sempre nell'ordine in cui arrivano.
struct TrWorker {
    tr: Option<Translator>,
    chat: Arc<Mutex<Chat>>,
    out: mpsc::Sender<Outgoing>,
    show: Show,
}

impl TrWorker {
    fn langs(&self) -> (String, Option<String>) {
        self.chat.lock().map_or_else(
            |_| ("it".into(), None),
            |c| (c.lang().to_owned(), c.peer_lang().map(str::to_owned)),
        )
    }

    fn run(mut self, rx: std::sync::mpsc::Receiver<Job>) {
        while let Ok(job) = rx.recv() {
            match job {
                Job::Hello | Job::MyLang => self.status(matches!(job, Job::MyLang)),
                Job::Out(w) => {
                    let w = self.outgoing(w);
                    if self
                        .out
                        .blocking_send(Outgoing::Chat(w.to_bytes()))
                        .is_err()
                    {
                        break;
                    }
                }
                Job::End => {
                    if self.out.blocking_send(Outgoing::End).is_err() {
                        break;
                    }
                }
                Job::In(ev) => {
                    let local = self.incoming(&ev);
                    for l in event_lines(ev, local, &testi::EN) {
                        (self.show)(l);
                    }
                }
            }
        }
    }

    /// Dice al tecnico se la traduzione è attiva, quando una delle due
    /// lingue cambia (`mine`: l'ha cambiata il tecnico).
    fn status(&self, mine: bool) {
        let (me, peer) = self.langs();
        let Some(peer) = peer else {
            return;
        };
        let name = lang_name(&peer);
        if peer == me {
            if mine {
                (self.show)(Line::System(format!(
                    "You write in the customer's language ({name}): no translation."
                )));
            } else {
                (self.show)(Line::System(format!(
                    "The customer writes in {name}, like you: no translation."
                )));
            }
            return;
        }
        let msg = match &self.tr {
            Some(t) if t.route(&me, &peer).is_some() && t.route(&peer, &me).is_some() => format!(
                "The customer writes in {name}: automatic translation active on this PC \
                 (OPUS-MT models by Helsinki-NLP, licence in ATTRIBUZIONE.txt). The customer always \
                 sees your original text too."
            ),
            Some(_) => format!(
                "The customer writes in {name}: translation models {me}↔{peer} not installed, \
                 messages stay in their original language."
            ),
            None => {
                format!("The customer writes in {name}: translation not active (no models folder).")
            }
        };
        (self.show)(Line::System(msg));
    }

    fn outgoing(&mut self, mut w: ChatWire) -> ChatWire {
        let (_, peer) = self.langs();
        let Some(peer) = peer else {
            return w;
        };
        if let ChatWire::Passi { passi } = &mut w {
            let (me, _) = self.langs();
            if me != peer {
                let Some(tr) = self.tr.as_mut() else {
                    return w;
                };
                for p in passi {
                    p.tradotto = tr.translate(&p.testo, &me, &peer).ok().map(|t| t.text);
                }
            }
            return w;
        }
        let Some(tr) = self.tr.as_mut() else {
            return w;
        };
        if let ChatWire::Report {
            text,
            lang,
            translation,
        } = &mut w
        {
            if *lang != peer {
                let mut one = |s: &str| {
                    if s.is_empty() {
                        Ok(String::new())
                    } else {
                        tr.translate(s, lang, &peer).map(|t| t.text)
                    }
                };
                let t = (|| {
                    Ok::<_, ters_industry_translate::TranslateError>(ReportText {
                        problem: one(&text.problem)?,
                        cause: one(&text.cause)?,
                        solution: one(&text.solution)?,
                        solved: text.solved,
                    })
                })();
                match t.map(|t| t.cleaned()) {
                    Ok(Ok(t)) => *translation = Some((peer, t)),
                    _ => (self.show)(Line::Note(
                        "report: translation failed, the customer gets the original".into(),
                    )),
                }
            }
            return w;
        }
        if let ChatWire::Message {
            text,
            translation,
            lang,
            ..
        } = &mut w
        {
            // Dalla lingua in cui è stato scritto (il tecnico può averla
            // cambiata subito dopo).
            if *lang == peer {
                return w;
            }
            match tr.translate(text, lang, &peer) {
                Ok(t) => {
                    let mut n = format!("also sent in {}", lang_name(&peer));
                    if t.quality == Quality::Uncertain {
                        n.push_str(" (uncertain translation)");
                    }
                    (self.show)(Line::Note(format!("{n}: {}", t.text)));
                    *translation = Some(Translated {
                        lang: peer,
                        text: t.text,
                        uncertain: t.quality == Quality::Uncertain,
                    });
                }
                Err(e) => (self.show)(Line::Note(format!(
                    "translation failed ({e}): the customer receives only the original"
                ))),
            }
        }
        w
    }

    fn incoming(&mut self, ev: &ChatEvent) -> Option<Received> {
        let ChatEvent::Message { text, lang, .. } = ev else {
            return None;
        };
        let (me, _) = self.langs();
        if *lang == me {
            return None;
        }
        Some(match self.tr.as_mut() {
            Some(tr) => match tr.translate(text, lang, &me) {
                Ok(t) => Received::Translated(t),
                Err(e) => Received::Failed(format!("translation not available: {e}")),
            },
            None => Received::Failed("translation not active".into()),
        })
    }
}

/// Dimensione, durata, velocità e impronta di un file arrivato o inviato:
/// compare sotto il file nella chat e finisce nel registro di sessione.
fn file_note(r: &ters_industry_files::FileRecord) -> Line {
    let speed = if r.millis > 0 {
        let mbs = r.size as f64 / 1e6 / (r.millis as f64 / 1000.0);
        format!(" in {:.1} s ({mbs:.1} MB/s)", r.millis as f64 / 1000.0)
    } else {
        String::new()
    };
    Line::Note(format!(
        "{}{speed}, SHA-256 {}",
        size_text(r.size),
        r.sha256
    ))
}

fn notice_lines(n: Notice, sent: &Mutex<HashMap<String, PathBuf>>) -> Vec<Line> {
    vec![match n {
        Notice::Incoming {
            name,
            size,
            executable,
            resumed,
        } => {
            let r = if resumed { " (resumed)" } else { "" };
            let w = if executable {
                " WARNING: this is an executable program, open it only if you are sure."
            } else {
                ""
            };
            Line::System(format!(
                "Incoming file: {name} ({}){r}.{w}",
                size_text(size)
            ))
        }
        Notice::Progress {
            name,
            percent,
            outgoing,
        } => {
            if percent % 50 != 0 {
                return Vec::new();
            }
            let d = if outgoing { "sent" } else { "received" };
            Line::System(format!("{name}: {d} {percent}%"))
        }
        Notice::Received { path, record } => return vec![Line::FileIn(path), file_note(&record)],
        Notice::Sent(r) => {
            let p = sent
                .lock()
                .ok()
                .and_then(|mut m| m.remove(&r.name))
                .unwrap_or_else(|| PathBuf::from(&r.name));
            return vec![Line::FileOut(p), file_note(&r)];
        }
        Notice::Failed { name, reason, .. } => {
            Line::System(format!("File failed: {name}: {reason}"))
        }
        Notice::Dest(p) => Line::System(format!("Receive folder: {}", p.display())),
        Notice::ListFailed { reason } => Line::System(format!("Remote folder: {reason}")),
        Notice::Queue(_) | Notice::Listed { .. } => return Vec::new(),
    }]
}

fn apply_notice(ui: &Mutex<FilesUi>, n: &Notice, sent: &Mutex<HashMap<String, PathBuf>>) {
    let Ok(mut u) = ui.lock() else {
        return;
    };
    match n {
        Notice::Incoming { name, size, .. } => {
            u.incoming = Some(name.clone());
            u.incoming_size = *size;
            u.incoming_pct = 0;
        }
        Notice::Progress {
            name,
            percent,
            outgoing,
        } => {
            if *outgoing {
                if let Some(q) = u.queue.iter_mut().find(|q| q.name == *name) {
                    q.percent = *percent;
                    q.active = true;
                }
            } else {
                u.incoming = Some(name.clone());
                u.incoming_pct = *percent;
            }
        }
        Notice::Received { path, record } => {
            u.incoming = None;
            u.incoming_pct = 0;
            u.esiti.push(FileEsito {
                name: record.name.clone(),
                path: path.clone(),
                outgoing: false,
                stato: StatoFile::Completato,
                riprova: None,
            });
        }
        Notice::Sent(record) => {
            u.esiti.push(FileEsito {
                name: record.name.clone(),
                path: sent
                    .lock()
                    .ok()
                    .and_then(|m| m.get(&record.name).cloned())
                    .unwrap_or_else(|| PathBuf::from(&record.name)),
                outgoing: true,
                stato: StatoFile::Completato,
                riprova: None,
            });
        }
        Notice::Failed {
            name,
            source,
            partial,
            ..
        } => {
            if source.is_none() {
                u.incoming = None;
            }
            let path = source.clone().unwrap_or_else(|| u.dest.join(name));
            u.esiti.push(FileEsito {
                name: name.clone(),
                path,
                outgoing: source.is_some(),
                stato: if *partial {
                    StatoFile::Parziale
                } else {
                    StatoFile::Rifiutato
                },
                riprova: source.clone(),
            });
        }
        Notice::Queue(q) => u.queue = q.clone(),
        Notice::Listed { path, entries } => {
            u.listed_path = path.clone();
            u.listed = entries.clone();
            u.list_error = None;
        }
        Notice::Dest(p) => u.dest = p.clone(),
        Notice::ListFailed { reason } => u.list_error = Some(reason.clone()),
    }
}

fn size_text(b: u64) -> String {
    match b {
        b if b >= 1 << 30 => format!("{:.2} GB", b as f64 / f64::from(1 << 30)),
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
            .map_err(|_| "usage: /ok NUMBER".into());
    }
    if let Some(a) = line.strip_prefix("/comando") {
        return match a.trim() {
            "si" | "sì" => Ok(Some(ChatAction::Control(true))),
            "no" => Ok(Some(ChatAction::Control(false))),
            "" => Ok(Some(ChatAction::RequestControl)),
            _ => Err(
                "usage: /comando si | /comando no (customer) · /comando (technician: asks)".into(),
            ),
        };
    }
    if let Some(l) = line.strip_prefix("/lingua") {
        let l = l.trim().to_ascii_lowercase();
        return if crate::LANG_CHOICES.iter().any(|(c, _)| *c == l) {
            Ok(Some(ChatAction::Lang(l)))
        } else {
            Err(format!(
                "usage: /lingua {}",
                ters_industry_chat::CHAT_LANGUAGES.join("|")
            ))
        };
    }
    if line.starts_with('/') {
        return Err(
            "Commands: text = chat · /ok N · /comando [si|no] · /lingua CODE · /invia PATH · /fine"
                .into(),
        );
    }
    Ok(Some(ChatAction::Text {
        text: line.into(),
        critical: false,
    }))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;
    use std::path::Path;
    use std::time::Duration;
    use ters_industry_translate::{Engine, Glossary, ModelStore, TranslateError};

    /// Motore finto: sostituisce parole note, il resto resta uguale.
    struct Fake(&'static [(&'static str, &'static str)]);
    impl Engine for Fake {
        fn translate(&mut self, s: &str) -> Result<String, TranslateError> {
            let mut t = s.to_owned();
            for (a, b) in self.0 {
                t = t.replace(a, b);
            }
            Ok(t)
        }
    }

    fn fake_model(root: &Path, pair: &str) {
        use sha2::Digest;
        let dir = root.join(pair);
        std::fs::create_dir_all(&dir).unwrap();
        let mut m = String::new();
        for f in [
            "config.json",
            "model.safetensors",
            "vocab.ters-industry.json",
            "ATTRIBUZIONE.txt",
        ] {
            std::fs::write(dir.join(f), f).unwrap();
            let h: String = sha2::Sha256::digest(f.as_bytes())
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            m.push_str(&format!("{h}  {f}\n"));
        }
        std::fs::write(dir.join("MANIFEST.sha256"), m).unwrap();
    }

    fn collect() -> (Show, Arc<Mutex<Vec<Line>>>) {
        let v: Arc<Mutex<Vec<Line>>> = Arc::default();
        let v2 = v.clone();
        // Le righe della lingua sono provate a parte.
        (
            Arc::new(move |l| {
                if !matches!(l, Line::Lang { .. }) {
                    v2.lock().unwrap().push(l)
                }
            }),
            v,
        )
    }

    fn chat_bytes(rx: &mut mpsc::Receiver<Outgoing>) -> Vec<u8> {
        for _ in 0..200 {
            match rx.try_recv() {
                Ok(Outgoing::Chat(b)) => return b,
                Ok(_) => {}
                Err(_) => std::thread::sleep(Duration::from_millis(10)),
            }
        }
        panic!("nessun messaggio di chat")
    }

    fn wait_for(v: &Mutex<Vec<Line>>, n: usize) -> Vec<Line> {
        for _ in 0..200 {
            let l = v.lock().unwrap().clone();
            if l.len() >= n {
                return l;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        v.lock().unwrap().clone()
    }

    #[test]
    fn lingua_cambiata_a_sessione_aperta() {
        let models = tempfile::tempdir().unwrap();
        for p in ["it-de", "de-it", "it-fr", "fr-it"] {
            fake_model(models.path(), p);
        }
        let tr = ters_industry_translate::Translator::with_loader(
            ModelStore::open(models.path()),
            Glossary::default(),
            Box::new(|dir| {
                let words: &'static [(&str, &str)] = if dir.ends_with("it-fr") {
                    &[("Premi il pulsante", "Appuie sur le bouton")]
                } else if dir.ends_with("it-de") {
                    &[("Premi il pulsante", "Drücke den Knopf")]
                } else {
                    &[]
                };
                Ok(Box::new(Fake(words)) as Box<dyn Engine>)
            }),
        );
        let dirs = tempfile::tempdir().unwrap();
        let tlines: Arc<Mutex<Vec<Line>>> = Arc::default();
        let mlines: Arc<Mutex<Vec<Line>>> = Arc::default();
        let (t2, m2) = (tlines.clone(), mlines.clone());
        let (tout, mut trx) = mpsc::channel(16);
        let (mout, mut mrx) = mpsc::channel(16);
        let tech = ChatLink::start(
            LinkConfig {
                side: Side::Technician,
                lang: "it".into(),
                files_allowed: false,
                dest: dirs.path().join("t"),
                translator: Some(tr),
                flow: None,
                report: None,
                files_ui: None,
            },
            tout,
            Arc::new(move |l| t2.lock().unwrap().push(l)),
        );
        let mach = ChatLink::start(
            LinkConfig {
                side: Side::Machine,
                lang: "de".into(),
                files_allowed: false,
                dest: dirs.path().join("m"),
                translator: None,
                flow: None,
                report: None,
                files_ui: None,
            },
            mout,
            Arc::new(move |l| m2.lock().unwrap().push(l)),
        );
        mach.chat_in(&chat_bytes(&mut trx));
        tech.chat_in(&chat_bytes(&mut mrx));
        wait_for(&tlines, 2);

        // Il cliente passa al francese: il tecnico lo vede e traduce in francese.
        let Some(Outgoing::Chat(b)) = mach.apply(ChatAction::Lang("fr".into())) else {
            panic!()
        };
        assert_eq!(mach.lang(), "fr");
        tech.chat_in(&b);
        let t = wait_for(&tlines, 4);
        assert!(matches!(&t[2], Line::Lang { mine: false, code } if code == "fr"));
        assert!(matches!(&t[3], Line::System(x) if x.contains("French") && x.contains("active")));
        assert!(
            tech.apply(ChatAction::Text {
                text: "Premi il pulsante S3".into(),
                critical: true,
            })
            .is_none()
        );
        mach.chat_in(&chat_bytes(&mut trx));
        let m = wait_for(&mlines, 4);
        assert!(
            matches!(&m[2], Line::Critical { text, .. } if text == "Appuie sur le bouton S3"),
            "{m:?}"
        );
        assert!(
            matches!(&m[3], Line::Note(n) if n == "Automatic translation. Original: Premi il pulsante S3")
        );

        // Il tecnico passa al francese: nessuna traduzione, il cliente lo sa.
        assert!(tech.apply(ChatAction::Lang("fr".into())).is_none());
        mach.chat_in(&chat_bytes(&mut trx));
        let t = wait_for(&tlines, 8);
        assert!(
            t.iter()
                .any(|l| matches!(l, Line::Lang { mine: true, code } if code == "fr"))
        );
        assert!(
            t.iter()
                .any(|l| matches!(l, Line::System(x) if x.contains("no translation")))
        );
        assert!(
            tech.apply(ChatAction::Text {
                text: "Bonjour".into(),
                critical: false,
            })
            .is_none()
        );
        mach.chat_in(&chat_bytes(&mut trx));
        let m = wait_for(&mlines, 6);
        assert!(matches!(&m[4], Line::Lang { mine: false, code } if code == "fr"));
        assert!(matches!(&m[5], Line::Peer(x) if x == "Bonjour"));
        assert_eq!(m.len(), 6, "nessuna nota di traduzione: {m:?}");

        // Il cliente passa al polacco: niente testi di sicurezza approvati in
        // polacco, li riceve in inglese e il tecnico è avvisato.
        let Some(Outgoing::Chat(b)) = mach.apply(ChatAction::Lang("pl".into())) else {
            panic!()
        };
        tech.chat_in(&b);
        wait_for(&tlines, t.len() + 2);
        let Some(Outgoing::Chat(b)) = mach.apply(ChatAction::Confirm(1)) else {
            panic!()
        };
        tech.chat_in(&b);
        wait_for(&tlines, t.len() + 3);
        let n = tlines.lock().unwrap().len();
        assert!(tech.apply(ChatAction::Safety("STOP".into())).is_none());
        mach.chat_in(&chat_bytes(&mut trx));
        let t = wait_for(&tlines, n + 2);
        assert!(
            t.iter().any(
                |l| matches!(l, Line::System(x) if x.contains("Polish") && x.contains("English"))
            ),
            "{t:?}"
        );
        let m = mlines.lock().unwrap().clone();
        assert!(m.iter().any(|l| matches!(l,
            Line::Critical { text, safety: true, .. }
                if Some(text.as_str()) == safety_text("STOP", "en"))));

        // Lingua non supportata: rifiutata, resta la precedente.
        assert!(mach.apply(ChatAction::Lang("xx".into())).is_none());
        assert_eq!(mach.lang(), "pl");
        assert_eq!(
            parse_console("/lingua DE").unwrap(),
            Some(ChatAction::Lang("de".into()))
        );
        assert!(parse_console("/lingua ja").is_err());
        tech.finish();
        mach.finish();
    }

    #[test]
    fn tecnico_traduce_in_entrambe_le_direzioni() {
        let models = tempfile::tempdir().unwrap();
        fake_model(models.path(), "it-de");
        fake_model(models.path(), "de-it");
        let tr = ters_industry_translate::Translator::with_loader(
            ModelStore::open(models.path()),
            Glossary::default(),
            Box::new(|dir| {
                let words: &'static [(&str, &str)] = if dir.ends_with("it-de") {
                    &[("Premi il pulsante", "Drücke den Knopf")]
                } else {
                    &[("Fertig", "Fatto")]
                };
                Ok(Box::new(Fake(words)) as Box<dyn Engine>)
            }),
        );
        let dirs = tempfile::tempdir().unwrap();
        let (tshow, tlines) = collect();
        let (mshow, mlines) = collect();
        let (tout, mut trx) = mpsc::channel(16);
        let (mout, mut mrx) = mpsc::channel(16);
        let tech = ChatLink::start(
            LinkConfig {
                side: Side::Technician,
                lang: "it".into(),
                files_allowed: false,
                dest: dirs.path().join("t"),
                translator: Some(tr),
                flow: None,
                report: None,
                files_ui: None,
            },
            tout,
            tshow,
        );
        let mach = ChatLink::start(
            LinkConfig {
                side: Side::Machine,
                lang: "de".into(),
                files_allowed: false,
                dest: dirs.path().join("m"),
                translator: None,
                flow: None,
                report: None,
                files_ui: None,
            },
            mout,
            mshow,
        );
        // Scambio delle lingue.
        mach.chat_in(&chat_bytes(&mut trx));
        tech.chat_in(&chat_bytes(&mut mrx));
        let l = wait_for(&tlines, 1);
        assert!(matches!(&l[0], Line::System(t) if t.contains("German") && t.contains("active")));

        // Tecnico → cliente: istruzione critica tradotta, originale visibile.
        assert!(
            tech.apply(ChatAction::Text {
                text: "Premi il pulsante S3".into(),
                critical: true,
            })
            .is_none()
        );
        mach.chat_in(&chat_bytes(&mut trx));
        let m = wait_for(&mlines, 2);
        assert!(
            matches!(&m[0], Line::Critical { text, mine: false, .. } if text == "Drücke den Knopf S3")
        );
        // Nota nella lingua del cliente.
        assert!(
            matches!(&m[1], Line::Note(n) if n == "Automatic translation. Original: Premi il pulsante S3")
        );
        let t = wait_for(&tlines, 3);
        assert!(matches!(&t[2], Line::Note(n) if n.contains("Drücke den Knopf S3")));

        // Cliente → tecnico: tradotto sul PC del tecnico.
        let out = mach
            .apply(ChatAction::Text {
                text: "Fertig".into(),
                critical: false,
            })
            .unwrap();
        let Outgoing::Chat(b) = out else { panic!() };
        tech.chat_in(&b);
        let t = wait_for(&tlines, 5);
        assert!(matches!(&t[3], Line::Peer(x) if x == "Fatto"));
        assert!(
            matches!(&t[4], Line::Note(n) if n.contains("translated from German") && n.contains("Fertig"))
        );
        tech.finish();
        mach.finish();
    }

    #[test]
    fn senza_modelli_resta_l_originale() {
        let dirs = tempfile::tempdir().unwrap();
        let (tshow, tlines) = collect();
        let (tout, _trx) = mpsc::channel(16);
        let tech = ChatLink::start(
            LinkConfig {
                side: Side::Technician,
                lang: "it".into(),
                files_allowed: false,
                dest: dirs.path().join("t"),
                translator: None,
                flow: None,
                report: None,
                files_ui: None,
            },
            tout,
            tshow,
        );
        let mut m = Chat::new(Side::Machine, "fr");
        tech.chat_in(&m.hello().to_bytes());
        let (_, w) = m.compose("Bonjour", false).unwrap();
        tech.chat_in(&w.to_bytes());
        let t = wait_for(&tlines, 3);
        assert!(matches!(&t[0], Line::System(x) if x.contains("not active")));
        assert!(matches!(&t[1], Line::Peer(x) if x == "Bonjour"));
        assert!(matches!(&t[2], Line::Note(x) if x.contains("not active")));
        tech.finish();
    }

    #[test]
    fn rapporto_arriva_al_cliente_prima_della_fine() {
        let dirs = tempfile::tempdir().unwrap();
        let ctx = |dir: &str, lang: &str| ReportContext {
            dir: dirs.path().join(dir),
            lang: lang.into(),
            customer: "Cliente Prova".into(),
            machine: "MAC-0001".into(),
            technician: "Mario Rossi".into(),
            perms: String::new(),
            started: now() - 600,
        };
        let (tshow, _tlines) = collect();
        let (tout, mut trx) = mpsc::channel(16);
        let tech = ChatLink::start(
            LinkConfig {
                side: Side::Technician,
                lang: "it".into(),
                files_allowed: false,
                dest: dirs.path().join("t"),
                translator: None,
                flow: None,
                report: Some(ctx("tecnico", "it")),
                files_ui: None,
            },
            tout,
            tshow,
        );
        let (mshow, mlines) = collect();
        let (mout, mut mrx) = mpsc::channel(16);
        let machine = ChatLink::start(
            LinkConfig {
                side: Side::Machine,
                lang: "de".into(),
                files_allowed: false,
                dest: dirs.path().join("m"),
                translator: None,
                flow: None,
                report: Some(ctx("cliente", "de")),
                files_ui: None,
            },
            mout,
            mshow,
        );
        // Lingue e primo messaggio del cliente: diventa il problema proposto.
        tech.chat_in(&chat_bytes(&mut mrx));
        let _hello = chat_bytes(&mut trx);
        let out = machine.apply(ChatAction::Text {
            text: "Presse steht".into(),
            critical: false,
        });
        let Some(Outgoing::Chat(b)) = out else {
            panic!()
        };
        tech.chat_in(&b);
        for _ in 0..200 {
            if tech.first_peer_message().is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(tech.first_peer_message().as_deref(), Some("Presse steht"));
        let text = ReportText {
            problem: "Presse steht".into(),
            cause: "Sensore S3 sporco".into(),
            solution: "Pulito".into(),
            solved: true,
        };
        let local = tech.save_report(&text);
        // Il rapporto parte dal thread della chat, seguito dalla fine.
        assert!(tech.send_report_and_end(&text).is_empty());
        let b = chat_bytes(&mut trx);
        let mut ended = false;
        for _ in 0..200 {
            match trx.try_recv() {
                Ok(Outgoing::End) => {
                    ended = true;
                    break;
                }
                Ok(_) => {}
                Err(_) => std::thread::sleep(Duration::from_millis(10)),
            }
        }
        assert!(ended, "fine dopo il rapporto");
        machine.chat_in(&b);
        if local.is_err() {
            eprintln!("nessun carattere di sistema: PDF non provato");
            return;
        }
        assert!(local.unwrap().starts_with(dirs.path().join("tecnico")));
        let l = wait_for(&mlines, 2);
        assert!(
            matches!(&l[1], Line::System(x) if x.contains("support report")),
            "{l:?}"
        );
        let saved: Vec<_> = std::fs::read_dir(dirs.path().join("cliente"))
            .unwrap()
            .collect();
        assert_eq!(saved.len(), 1);
        tech.finish();
        machine.finish();
    }
}
