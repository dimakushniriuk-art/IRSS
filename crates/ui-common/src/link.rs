//! Chat e file di una sessione, uguali per cliente e tecnico: trasforma le
//! azioni dell'utente in messaggi per il canale e i messaggi ricevuti in righe
//! da mostrare.

use crate::{ChatAction, Line, PhoneLine};
use irss_chat::{Chat, ChatEvent, ChatWire, Side, Translated, safety_text};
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
    /// Lingua di chi usa questo capo (it, en, de, fr, es).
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
    Hello(String),
    Out(ChatWire),
    In(ChatEvent),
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
                    if let Some(l) = notice_line(n, &sent_paths) {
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
                let text = safety_text(&code, &lang)
                    .or_else(|| safety_text(&code, "it"))
                    .unwrap_or_default()
                    .to_owned();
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
        };
        drop(chat);
        match r {
            Ok((line, w)) => {
                (self.show)(line);
                match self.job(Job::Out(w)) {
                    Some(Job::Out(w)) => Some(Outgoing::Chat(w.to_bytes())),
                    _ => None,
                }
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
                // Solo il tecnico lo segnala (e decide se tradurre).
                let _ = self.job(Job::Hello(lang));
            }
            Ok(ev) => {
                if let Some(Job::In(ev)) = self.job(Job::In(ev)) {
                    for l in event_lines(ev, None) {
                        (self.show)(l);
                    }
                }
            }
            Err(e) => (self.show)(Line::System(format!("Messaggio ignorato: {e}"))),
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
fn event_lines(ev: ChatEvent, local: Option<Received>) -> Vec<Line> {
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
                    let mut n = format!("tradotto {}", from_lang(&lang));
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
                    let mut n = format!("Traduzione automatica {}", from_lang(&lang));
                    if t.uncertain {
                        n.push_str(", incerta: chiedi conferma al tecnico");
                    }
                    (t.text, Some(format!("{n}. Originale: {text}")))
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

/// «dall'italiano», «dal tedesco»...
fn from_lang(code: &str) -> String {
    match code {
        "it" | "en" => format!("dall'{}", lang_name(code)),
        "es" => format!("dallo {}", lang_name(code)),
        _ => format!("dal {}", lang_name(code)),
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
                Job::Hello(peer) => self.hello(&peer),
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
                    for l in event_lines(ev, local) {
                        (self.show)(l);
                    }
                }
            }
        }
    }

    fn hello(&self, peer: &str) {
        let (me, _) = self.langs();
        if peer == me {
            return;
        }
        let name = lang_name(peer);
        let msg = match &self.tr {
            Some(t) if t.route(&me, peer).is_some() && t.route(peer, &me).is_some() => format!(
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
        let (me, peer) = self.langs();
        let Some(peer) = peer.filter(|p| *p != me) else {
            return w;
        };
        let Some(tr) = self.tr.as_mut() else {
            return w;
        };
        if let ChatWire::Message {
            text, translation, ..
        } = &mut w
        {
            match tr.translate(text, &me, &peer) {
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
    if line == "/codici" {
        return Err(irss_chat::SAFETY_TEXTS
            .iter()
            .map(|s| format!("{} = {}", s.code, s.texts[0]))
            .collect::<Vec<_>>()
            .join("\n"));
    }
    if line.starts_with('/') {
        return Err("Comandi: testo = chat · /ok N · /critico TESTO · /sicurezza CODICE · /codici · /comando [si|no] · /invia PERCORSO · /fine".into());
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
        (Arc::new(move |l| v2.lock().unwrap().push(l)), v)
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
        assert!(matches!(&m[1], Line::Note(n) if n.contains("Originale: Premi il pulsante S3")));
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
            matches!(&t[4], Line::Note(n) if n.contains("dal tedesco") && n.contains("Fertig"))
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
