//! Chat e file di una sessione, uguali per cliente e tecnico: trasforma le
//! azioni dell'utente in messaggi per il canale e i messaggi ricevuti in righe
//! da mostrare.

use crate::testi::{self, Testi, f1};
use crate::{ChatAction, Line, PhoneLine};
use irss_chat::{Chat, ChatEvent, ChatWire, Side, Translated, has_safety_texts, safety_text};
use irss_files::{FileWorker, Notice, WorkerConfig};
use irss_translate::{Quality, Translation, Translator, lang_name};
use irss_transport::Outgoing;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use tokio::sync::mpsc;

/// Dove mostrare le righe (finestra o terminale).
pub type Show = Arc<dyn Fn(Line) + Send + Sync>;

/// Impostazioni della chat di una sessione.
pub struct LinkConfig {
    /// Capo (tecnico o cliente).
    pub side: Side,
    /// Lingua di chi usa questo capo (una di `irss_chat::CHAT_LANGUAGES`).
    pub lang: String,
    /// File concessi dal cliente.
    pub files_allowed: bool,
    /// Cartella dei file ricevuti e del registro.
    pub dest: PathBuf,
    /// Traduttore (solo sul PC del tecnico).
    pub translator: Option<Translator>,
    /// Flusso della sessione: i file aspettano che la rete abbia spazio.
    pub flow: Option<irss_transport::Flow>,
}

enum Job {
    /// Il cliente ha comunicato la sua lingua.
    Hello,
    /// Il tecnico ha cambiato la propria lingua.
    MyLang,
    Out(ChatWire),
    In(ChatEvent),
}

/// Chat e file della sessione.
pub struct ChatLink {
    side: Side,
    chat: Arc<Mutex<Chat>>,
    files: FileWorker,
    sent_paths: Arc<Mutex<HashMap<String, PathBuf>>>,
    thread: Mutex<Option<JoinHandle<()>>>,
    jobs: Mutex<Option<std::sync::mpsc::Sender<Job>>>,
    tr_thread: Mutex<Option<JoinHandle<()>>>,
    show: Show,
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
        let sent_paths: Arc<Mutex<HashMap<String, PathBuf>>> = Arc::default();
        let (files, thread) = {
            let show = show.clone();
            let sent_paths = sent_paths.clone();
            let out = out.clone();
            FileWorker::spawn(
                WorkerConfig {
                    log: Some(cfg.dest.join("registro-file.log")),
                    dest: cfg.dest,
                    allowed: cfg.files_allowed,
                },
                {
                    let flow = cfg.flow.clone();
                    Box::new(move |b| {
                        flow.as_ref().is_none_or(|f| f.wait_file_room())
                            && out.blocking_send(Outgoing::File(b)).is_ok()
                    })
                },
                Box::new(move |n| {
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
                .name("irss-traduzione".into())
                .spawn(move || worker.run(rx))
                .ok();
            (h.as_ref().map(|_| tx), h)
        } else {
            (None, None)
        };
        Arc::new(ChatLink {
            side: cfg.side,
            chat,
            files,
            sent_paths,
            thread: Mutex::new(Some(thread)),
            jobs: Mutex::new(jobs),
            tr_thread: Mutex::new(tr_thread),
            show,
        })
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
                if let Some(p) = chat.peer_lang()
                    && !has_safety_texts(p)
                {
                    (self.show)(Line::System(format!(
                        "Il cliente scrive in {}: per questa lingua non c'è un testo di \
                         sicurezza approvato, lo riceve in inglese (mai tradotto in automatico).",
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
            ChatAction::Lang(code) => chat.set_lang(&code).map(|w| {
                (
                    Line::Lang {
                        mine: true,
                        code: code.clone(),
                    },
                    w,
                )
            }),
        };
        drop(chat);
        match r {
            Ok((line, w)) => {
                let new_lang = matches!(line, Line::Lang { .. });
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

    /// Messaggio di chat ricevuto.
    pub fn chat_in(&self, bytes: &[u8]) {
        let r = ChatWire::from_bytes(bytes).and_then(|w| {
            self.chat
                .lock()
                .map_err(|_| irss_chat::ChatError::Invalid)?
                .receive(w)
        });
        match r {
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
            Err(e) => (self.show)(Line::System(format!("Messaggio ignorato: {e}"))),
        }
    }

    /// Lingua attuale di questo capo.
    pub fn lang(&self) -> String {
        self.chat
            .lock()
            .map_or_else(|_| "it".into(), |c| c.lang().to_owned())
    }

    /// Testi delle note per chi legge (il cliente nella sua lingua attuale).
    fn texts(&self) -> &'static Testi {
        match self.side {
            Side::Machine => self
                .chat
                .lock()
                .map_or(&testi::IT, |c| testi::testi(c.lang())),
            Side::Technician => &testi::IT,
        }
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
                    let mut n = format!("tradotto, originale in {}", lang_name(&lang));
                    if t.pivot {
                        n.push_str(" passando dall'inglese");
                    }
                    if t.quality == Quality::Uncertain {
                        n.push_str(", traduzione incerta");
                    }
                    (t.text, Some(format!("{n}. Originale: {text}")))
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
        ChatEvent::Hello { .. } => vec![],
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
                Job::In(ev) => {
                    let local = self.incoming(&ev);
                    for l in event_lines(ev, local, &testi::IT) {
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
                    "Scrivi nella stessa lingua del cliente ({name}): nessuna traduzione."
                )));
            } else {
                (self.show)(Line::System(format!(
                    "Il cliente scrive in {name}, come te: nessuna traduzione."
                )));
            }
            return;
        }
        let msg = match &self.tr {
            Some(t) if t.route(&me, &peer).is_some() && t.route(&peer, &me).is_some() => format!(
                "Il cliente scrive in {name}: traduzione automatica attiva su questo PC \
                 (modelli OPUS-MT di Helsinki-NLP, licenza in ATTRIBUZIONE.txt). Il cliente vede \
                 sempre anche il tuo testo originale."
            ),
            Some(_) => format!(
                "Il cliente scrive in {name}: modelli di traduzione {me}↔{peer} non installati, \
                 i messaggi restano nella lingua originale."
            ),
            None => format!(
                "Il cliente scrive in {name}: traduzione non attiva (nessuna cartella dei modelli)."
            ),
        };
        (self.show)(Line::System(msg));
    }

    fn outgoing(&mut self, mut w: ChatWire) -> ChatWire {
        let (_, peer) = self.langs();
        let Some(peer) = peer else {
            return w;
        };
        let Some(tr) = self.tr.as_mut() else {
            return w;
        };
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
                    let mut n = format!("inviato anche in {}", lang_name(&peer));
                    if t.quality == Quality::Uncertain {
                        n.push_str(" (traduzione incerta)");
                    }
                    (self.show)(Line::Note(format!("{n}: {}", t.text)));
                    *translation = Some(Translated {
                        lang: peer,
                        text: t.text,
                        uncertain: t.quality == Quality::Uncertain,
                    });
                }
                Err(e) => (self.show)(Line::Note(format!(
                    "traduzione non riuscita ({e}): il cliente riceve solo l'originale"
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
                Err(e) => Received::Failed(format!("traduzione non disponibile: {e}")),
            },
            None => Received::Failed("traduzione non attiva".into()),
        })
    }
}

/// Dimensione, durata, velocità e impronta di un file arrivato o inviato:
/// compare sotto il file nella chat e finisce nel registro di sessione.
fn file_note(r: &irss_files::FileRecord) -> Line {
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
                return Vec::new();
            }
            let d = if outgoing { "inviato" } else { "ricevuto" };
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
        Notice::Failed { name, reason } => {
            Line::System(format!("File non riuscito: {name}: {reason}"))
        }
    }]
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
    if let Some(a) = line.strip_prefix("/comando") {
        return match a.trim() {
            "si" | "sì" => Ok(Some(ChatAction::Control(true))),
            "no" => Ok(Some(ChatAction::Control(false))),
            "" => Ok(Some(ChatAction::RequestControl)),
            _ => {
                Err("uso: /comando si | /comando no (cliente) · /comando (tecnico: chiede)".into())
            }
        };
    }
    if let Some(l) = line.strip_prefix("/lingua") {
        let l = l.trim().to_ascii_lowercase();
        return if crate::LANG_CHOICES.iter().any(|(c, _)| *c == l) {
            Ok(Some(ChatAction::Lang(l)))
        } else {
            Err(format!(
                "uso: /lingua {}",
                irss_chat::CHAT_LANGUAGES.join("|")
            ))
        };
    }
    if line == "/codici" {
        return Err(irss_chat::SAFETY_TEXTS
            .iter()
            .map(|s| format!("{} = {}", s.code, s.texts[0]))
            .collect::<Vec<_>>()
            .join("\n"));
    }
    if line.starts_with('/') {
        return Err("Comandi: testo = chat · /ok N · /critico TESTO · /sicurezza CODICE · /codici · /comando [si|no] · /lingua CODICE · /invia PERCORSO · /fine".into());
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
    use irss_translate::{Engine, Glossary, ModelStore, TranslateError};
    use std::path::Path;
    use std::time::Duration;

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
            "vocab.irss.json",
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
        let tr = irss_translate::Translator::with_loader(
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
        assert!(matches!(&t[3], Line::System(x) if x.contains("francese") && x.contains("attiva")));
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
            matches!(&m[3], Line::Note(n) if n == "Traduction automatique. Original : Premi il pulsante S3")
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
                .any(|l| matches!(l, Line::System(x) if x.contains("nessuna traduzione")))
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
                |l| matches!(l, Line::System(x) if x.contains("polacco") && x.contains("inglese"))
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
        let tr = irss_translate::Translator::with_loader(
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
            },
            mout,
            mshow,
        );
        // Scambio delle lingue.
        mach.chat_in(&chat_bytes(&mut trx));
        tech.chat_in(&chat_bytes(&mut mrx));
        let l = wait_for(&tlines, 1);
        assert!(matches!(&l[0], Line::System(t) if t.contains("tedesco") && t.contains("attiva")));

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
            matches!(&m[1], Line::Note(n) if n == "Automatische Übersetzung. Original: Premi il pulsante S3")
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
            matches!(&t[4], Line::Note(n) if n.contains("originale in tedesco") && n.contains("Fertig"))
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
            },
            tout,
            tshow,
        );
        let mut m = Chat::new(Side::Machine, "fr");
        tech.chat_in(&m.hello().to_bytes());
        let (_, w) = m.compose("Bonjour", false).unwrap();
        tech.chat_in(&w.to_bytes());
        let t = wait_for(&tlines, 3);
        assert!(matches!(&t[0], Line::System(x) if x.contains("non attiva")));
        assert!(matches!(&t[1], Line::Peer(x) if x == "Bonjour"));
        assert!(matches!(&t[2], Line::Note(x) if x.contains("non attiva")));
        tech.finish();
    }
}
