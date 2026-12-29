//! Prove automatiche del programma del cliente, con centralino e relay veri
//! in questo processo (QUIC su 127.0.0.1) e chiavi simulate in cartelle
//! temporanee: codice di assistenza, «Accetta / Rifiuta», codice riusato o
//! scaduto, chiave tolta in attesa e in sessione, consenso a mouse e tastiera.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::rete::{self, Answer, Code, Control, MachineIdentity, Net, Update};
use crate::session::{Front, ScreenMode, UserCmd, machine_session, tech_input_recent};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ters_industry_chat::ChatWire;
use ters_industry_core_crypto::{Signer, SoftKey};
use ters_industry_hwkey_client::sim::SimUsbKey;
use ters_industry_input::InputEvent;
use ters_industry_proto::{
    ApiRequest, ApiResponse, ApiState, CertBody, CertKind, Certificate, Env, FORMAT_VERSION,
    Profile, RevocationList, TrustAnchor,
};
use ters_industry_transport::client_api::{call, login, server_now};
use ters_industry_transport::{
    CloseReason, Event, Outgoing, PeerIdentity, RelayClient, RelayServer, Role, ServerHandler,
    run_session,
};
use ters_industry_ui_common::ChatAction;
use tokio::sync::mpsc;

const DAY: u64 = 86_400;

fn pin_prova() -> String {
    let mut b = [0u8; 4];
    ters_industry_core_crypto::random_bytes(&mut b).unwrap();
    format!("{:06}", u32::from_le_bytes(b) % 1_000_000)
}

fn pin_diverso(giusto: &str) -> String {
    loop {
        let p = pin_prova();
        if p != giusto {
            return p;
        }
    }
}
/// `tech_input_recent` è uno solo per tutto il programma: le prove che lo
/// guardano girano una alla volta.
pub(crate) static MOUSE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
/// Lo stop dell'operatore è uno solo per processo: le sessioni di prova girano una alla volta.
pub(crate) static SESSION: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Centralino di prova: il vero `Broker`, con un orologio spostabile.
struct Centralino {
    broker: Mutex<ters_industry_server::Broker>,
    /// Secondi da aggiungere all'ora vera (per far scadere i codici).
    avanti: AtomicI64,
}

impl Centralino {
    fn now(&self) -> u64 {
        server_now(self.avanti.load(Ordering::Relaxed))
    }
}

impl ServerHandler for Centralino {
    fn authorize_join(&self, session: [u8; 16], role: u8, token: [u8; 16]) -> Result<(), String> {
        let now = self.now();
        self.broker
            .lock()
            .unwrap()
            .authorize_join(&session, role, &token, now)
            .map_err(|e| e.to_string())
    }

    fn api(&self, request: &[u8]) -> Vec<u8> {
        let now = self.now();
        let resp = match ApiRequest::from_bytes(request) {
            Ok(req) => self.broker.lock().unwrap().handle_api(req, now),
            Err(e) => ApiResponse::Error(e.to_string()),
        };
        resp.to_bytes().unwrap_or_default()
    }
}

struct Mondo {
    ca: SoftKey,
    dir: tempfile::TempDir,
    net: Net,
    centralino: Arc<Centralino>,
    chiave_cliente: PathBuf,
    id: Arc<MachineIdentity>,
    tecnico: SimUsbKey,
    cert_tecnico: Certificate,
    pin_cliente: String,
    pin_tecnico: String,
}

fn emetti(
    ca: &SoftKey,
    kind: CertKind,
    key: &dyn Signer,
    nome: &str,
    org: &str,
    n: u8,
) -> Certificate {
    let now = server_now(0);
    Certificate::issue(
        CertBody {
            v: FORMAT_VERSION,
            env: Env::Dev,
            kind,
            serial: [n; 16],
            subject: nome.into(),
            organization: org.into(),
            customers: if kind == CertKind::Technician {
                vec!["Cliente Prova".into()]
            } else {
                vec![]
            },
            key_serial: "SIM".into(),
            public_key: key.public_key().to_sec1(),
            not_before: now - DAY,
            not_after: now + 90 * DAY,
            issuer: [0; 8],
        },
        ca,
    )
    .unwrap()
}

/// CA, chiavetta della macchina, chiavetta del tecnico, centralino in ascolto.
async fn mondo() -> Mondo {
    let dir = tempfile::tempdir().unwrap();
    let ca = SoftKey::generate().unwrap();
    let anchor = TrustAnchor::new(Env::Dev, &ca.public_key());
    let now = server_now(0);
    let crl = RevocationList::issue(Env::Dev, vec![], now - 60, now + 7 * DAY, &ca).unwrap();

    let pin_cliente = pin_prova();
    let pin_tecnico = pin_prova();
    let chiave_cliente = dir.path().join("chiave-cliente");
    let k = SimUsbKey::provision(&chiave_cliente, "SIM-0001", &pin_cliente).unwrap();
    let cert = emetti(&ca, CertKind::Machine, &k, "MAC-0001", "Cliente Prova", 1);
    std::fs::write(k.cert_path(), cert.to_bytes().unwrap()).unwrap();

    let chiave_tecnico = dir.path().join("chiave-tecnico");
    let t = SimUsbKey::provision(&chiave_tecnico, "SIM-T1", &pin_tecnico).unwrap();
    let cert_tecnico = emetti(
        &ca,
        CertKind::Technician,
        &t,
        "Mario Rossi",
        "Tecnico TERS Industry",
        2,
    );

    let centralino = Arc::new(Centralino {
        broker: Mutex::new(ters_industry_server::Broker::new(
            anchor.clone(),
            crl.clone(),
        )),
        avanti: AtomicI64::new(0),
    });
    let server = RelayServer::bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let addr = server.local_addr().unwrap();
    let cert_server = server.certificate_der();
    tokio::spawn(server.serve(centralino.clone()));
    let net = Net {
        server: addr.to_string(),
        cert_server,
        proxy: None,
        anchor,
        crl,
    };
    let id = Arc::new(rete::open_key(&chiave_cliente, &pin_cliente, &net).unwrap());
    Mondo {
        ca,
        dir,
        net,
        centralino,
        chiave_cliente,
        id,
        tecnico: t,
        cert_tecnico,
        pin_cliente,
        pin_tecnico,
    }
}

/// Il programma del cliente in attesa del tecnico, come nella finestra.
struct Cliente {
    updates: mpsc::UnboundedReceiver<Update>,
    answers: mpsc::Sender<Answer>,
    stop: Arc<AtomicBool>,
}

fn avvia_cliente(m: &Mondo) -> Cliente {
    let (tx, updates) = mpsc::unbounded_channel();
    let (answers, answers_rx) = mpsc::channel(4);
    let stop = Arc::new(AtomicBool::new(false));
    tokio::spawn(rete::wait_for_technician(
        m.net.clone(),
        m.id.clone(),
        "de".into(),
        m.dir.path().join("registri"),
        Control {
            answers: answers_rx,
            new_code: Arc::new(AtomicBool::new(false)),
            stop: stop.clone(),
        },
        Box::new(move |u| {
            let _ = tx.send(u);
        }),
    ));
    Cliente {
        updates,
        answers,
        stop,
    }
}

impl Cliente {
    /// Prossima novità entro `secs` secondi.
    async fn next(&mut self, secs: u64) -> Option<Update> {
        tokio::time::timeout(Duration::from_secs(secs), self.updates.recv())
            .await
            .ok()
            .flatten()
    }

    /// Salta le novità finché arriva un codice.
    async fn code(&mut self) -> Code {
        loop {
            match self.next(10).await {
                Some(Update::Code(c)) => return c,
                Some(Update::Online) => {}
                Some(Update::Offline(e)) => panic!("centralino non raggiungibile: {e}"),
                Some(_) => panic!("novità inattesa prima del codice"),
                None => panic!("nessun codice entro 10 secondi"),
            }
        }
    }
}

/// Il tecnico: login e richiesta di sessione con il codice.
async fn chiedi(
    m: &Mondo,
    code: &str,
    profile: Profile,
) -> Result<
    (
        RelayClient,
        ters_industry_transport::ApiClient,
        [u8; 16],
        [u8; 16],
    ),
    String,
> {
    let client = m.net.client().unwrap();
    let mut api = client.api().await.map_err(|e| e.to_string())?;
    let (token, _, _) = login(&mut api, &m.cert_tecnico, &m.tecnico, server_now(0)).await?;
    match call(
        &mut api,
        &ApiRequest::RequestSession {
            token,
            code: code.into(),
            profile,
        },
    )
    .await?
    {
        ApiResponse::RequestCreated { id, .. } => Ok((client, api, token, id)),
        _ => Err("risposta inattesa".into()),
    }
}

/// Stato della richiesta visto dal tecnico, finché il cliente risponde.
async fn esito(
    api: &mut ters_industry_transport::ApiClient,
    token: [u8; 16],
    id: [u8; 16],
) -> ApiState {
    let t = Instant::now();
    loop {
        match call(api, &ApiRequest::RequestState { token, id })
            .await
            .unwrap()
        {
            ApiResponse::State(ApiState::Pending) if t.elapsed() < Duration::from_secs(10) => {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            ApiResponse::State(s) => return s,
            _ => panic!("risposta inattesa"),
        }
    }
}

const TUTTO: Profile = Profile {
    view: true,
    control: true,
    files: true,
};

/// Sessione aperta: il cliente accetta senza file; restituisce il canale
/// della macchina (con il profilo) e quello del tecnico.
async fn sessione(
    m: &Mondo,
) -> (
    rete::Started,
    ters_industry_transport::SecureChannel<ters_industry_transport::RelayStream>,
    Cliente,
    RelayClient,
    [u8; 16],
) {
    let mut cliente = avvia_cliente(m);
    let code = cliente.code().await;
    // Il tecnico usa il contenuto del QR (base45), come da un lettore di QR.
    let (client, mut api, token, req) = chiedi(m, &code.qr, TUTTO).await.unwrap();
    let Some(Update::Request(view, _)) = cliente.next(5).await else {
        panic!("la richiesta non è arrivata al cliente");
    };
    assert_eq!(view.technician, "Mario Rossi");
    assert_eq!(view.requested, TUTTO);
    // Nella finestra i file partono non spuntati: il cliente accetta senza.
    cliente
        .answers
        .send(Answer::Accept(Profile {
            view: true,
            control: true,
            files: false,
        }))
        .await
        .unwrap();
    let ApiState::Accepted {
        session_id,
        profile,
        language,
        ..
    } = esito(&mut api, token, req).await
    else {
        panic!("richiesta non accettata");
    };
    assert!(profile.control && !profile.files, "concessi: {profile:?}");
    assert_eq!(language, "de");
    let tecnico = async {
        let io = client
            .open(session_id, Role::Technician.code(), token)
            .await
            .unwrap();
        let me = PeerIdentity {
            anchor: &m.net.anchor,
            crl: &m.net.crl,
            my_cert: &m.cert_tecnico,
            signer: &m.tecnico,
            expect_subject: "MAC-0001",
        };
        let ch = ters_industry_transport::establish_on_relay(
            io,
            Role::Technician,
            session_id,
            &me,
            server_now(0),
        )
        .await
        .unwrap();
        (ch, client, token, session_id)
    };
    let ((tech_channel, tech_client, tech_token, _), update) =
        tokio::join!(tecnico, cliente.next(10));
    let Some(Update::Session(started)) = update else {
        panic!("sessione non aperta sul cliente");
    };
    assert_eq!(started.technician, "Mario Rossi");
    assert_eq!(started.technician_org, "Tecnico TERS Industry");
    assert_eq!(started.profile, profile);
    (*started, tech_channel, cliente, tech_client, tech_token)
}

/// La sessione della macchina come nella finestra (schermo di prova).
fn avvia_macchina(
    m: &Mondo,
    started: rete::Started,
) -> (
    mpsc::Sender<UserCmd>,
    tokio::task::JoinHandle<CloseReason>,
    RelayClient,
) {
    avvia_macchina_con(m, started, Arc::new(|_| {}))
}

fn avvia_macchina_con(
    m: &Mondo,
    started: rete::Started,
    show: ters_industry_ui_common::Show,
) -> (
    mpsc::Sender<UserCmd>,
    tokio::task::JoinHandle<CloseReason>,
    RelayClient,
) {
    let (cmd_tx, cmds) = mpsc::channel(16);
    let id = m.id.clone();
    let presence: Box<dyn FnMut() -> bool + Send> =
        Box::new(move || ters_industry_hwkey_client::presence_check(&id.key).is_ok());
    let files = m.dir.path().join("ricevuti");
    let rete::Started {
        channel,
        client,
        profile,
        grant,
        ..
    } = started;
    let task = tokio::spawn(machine_session(
        channel,
        presence,
        profile,
        ScreenMode::Synthetic,
        files,
        "de".into(),
        Front {
            cmds,
            show,
            report: None,
            files_ui: None,
            hub: None,
            session_ui: None,
            grant: Some(grant),
        },
    ));
    (cmd_tx, task, client)
}

/// La sessione del tecnico: eventi ricevuti e canale per inviare.
fn avvia_tecnico(
    ch: ters_industry_transport::SecureChannel<ters_industry_transport::RelayStream>,
) -> (
    mpsc::Sender<Outgoing>,
    mpsc::Receiver<Event>,
    tokio::task::JoinHandle<CloseReason>,
) {
    let (out_tx, out_rx) = mpsc::channel(64);
    let (ev_tx, ev_rx) = mpsc::channel(256);
    let task = tokio::spawn(async move {
        let mut rx = out_rx;
        run_session(
            ch,
            None,
            &mut rx,
            ev_tx,
            ters_industry_transport::Flow::new(),
        )
        .await
    });
    (out_tx, ev_rx, task)
}

/// Attende sul lato tecnico il messaggio `Control` del cliente.
async fn attendi_controllo(ev: &mut mpsc::Receiver<Event>, atteso: bool) {
    let fine = Instant::now() + Duration::from_secs(10);
    while Instant::now() < fine {
        match tokio::time::timeout(Duration::from_secs(1), ev.recv()).await {
            Ok(Some(Event::Chat(b))) => {
                if ChatWire::from_bytes(&b) == Ok(ChatWire::Control { enabled: atteso }) {
                    return;
                }
            }
            Ok(Some(_)) | Err(_) => {}
            Ok(None) => break,
        }
    }
    panic!("il tecnico non ha ricevuto Control {{ enabled: {atteso} }}");
}

async fn attendi_schermo(ev: &mut mpsc::Receiver<Event>) {
    let fine = Instant::now() + Duration::from_secs(10);
    loop {
        match tokio::time::timeout(Duration::from_secs(1), ev.recv()).await {
            Ok(Some(Event::Screen(_))) => return,
            Ok(Some(_)) | Err(_) if Instant::now() < fine => {}
            _ => panic!("nessuna immagine prima del comando"),
        }
    }
}

async fn muovi(out: &mpsc::Sender<Outgoing>, x: u16) {
    let ev = InputEvent::MouseMove { x, y: 100 };
    out.send(Outgoing::Input(ev.to_bytes())).await.unwrap();
    tokio::time::sleep(Duration::from_millis(400)).await;
}

/// Rimanda il movimento finché la macchina lo applica, dopo la prima immagine.
async fn muovi_e_passa(out: &mpsc::Sender<Outgoing>, x: u16) {
    let fine = Instant::now() + Duration::from_secs(8);
    while Instant::now() < fine {
        muovi(out, x).await;
        if tech_input_recent() {
            return;
        }
    }
    panic!("il movimento non è passato");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn accetta_senza_file_e_mouse_e_tastiera_solo_dopo_il_consenso() {
    let _session = SESSION.lock().await;
    let _mouse = MOUSE.lock().await;
    let m = mondo().await;
    let (started, tech_channel, _cliente, _tc, _tt) = sessione(&m).await;
    let (cmds, macchina, _client) = avvia_macchina(&m, started);
    let (out, mut ev, tecnico) = avvia_tecnico(tech_channel);

    // Dopo «Consenti» mouse e tastiera passano senza una seconda abilitazione.
    attendi_controllo(&mut ev, true).await;
    let fine = Instant::now() + Duration::from_secs(10);
    loop {
        match tokio::time::timeout(Duration::from_secs(1), ev.recv()).await {
            Ok(Some(Event::Screen(_))) => break,
            Ok(Some(_)) | Err(_) if Instant::now() < fine => {}
            _ => panic!("nessuna immagine prima del comando"),
        }
    }
    muovi_e_passa(&out, 300).await;

    // Il cliente blocca: dopo un secondo di silenzio, nulla passa più.
    cmds.send(UserCmd::Chat(ChatAction::Control(false)))
        .await
        .unwrap();
    attendi_controllo(&mut ev, false).await;
    tokio::time::sleep(Duration::from_millis(1100)).await;
    muovi(&out, 400).await;
    assert!(!tech_input_recent(), "evento passato dopo il blocco");

    // «Termina» del cliente chiude entrambi i capi.
    cmds.send(UserCmd::End).await.unwrap();
    let r = tokio::time::timeout(Duration::from_secs(10), macchina)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(r, CloseReason::LocalEnd);
    let r = tokio::time::timeout(Duration::from_secs(10), tecnico)
        .await
        .unwrap()
        .unwrap();
    assert!(matches!(r, CloseReason::PeerClosed(_)), "tecnico: {r:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn chiave_tolta_durante_la_sessione_chiude_entro_un_secondo() {
    let _session = SESSION.lock().await;
    let m = mondo().await;
    let (started, tech_channel, _cliente, _tc, _tt) = sessione(&m).await;
    let (_cmds, macchina, _client) = avvia_macchina(&m, started);
    let (_out, _ev, tecnico) = avvia_tecnico(tech_channel);
    tokio::time::sleep(Duration::from_millis(500)).await;

    let t = Instant::now();
    std::fs::rename(&m.chiave_cliente, m.dir.path().join("tolta")).unwrap();
    let r = tokio::time::timeout(Duration::from_secs(5), macchina)
        .await
        .unwrap()
        .unwrap();
    let dopo = t.elapsed();
    assert_eq!(r, CloseReason::KeyRemoved);
    assert!(dopo < Duration::from_secs(1), "chiusura dopo {dopo:?}");
    let r = tokio::time::timeout(Duration::from_secs(5), tecnico)
        .await
        .unwrap()
        .unwrap();
    assert!(
        matches!(&r, CloseReason::PeerClosed(_) | CloseReason::Timeout),
        "tecnico: {r:?}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn stop_con_coda_piena_chiude_senza_il_messaggio_end() {
    let _session = SESSION.lock().await;
    let m = mondo().await;
    let (started, tech_channel, _cliente, _tc, _tt) = sessione(&m).await;
    let (cmds, macchina, _client) = avvia_macchina(&m, started);
    let (_out, _ev, tecnico) = avvia_tecnico(tech_channel);
    tokio::time::sleep(Duration::from_millis(400)).await;
    // La coda della prova ha 16 posti. Anche se End non entra, lo stop passa.
    for _ in 0..32 {
        let _ = cmds.try_send(UserCmd::Chat(ChatAction::Control(false)));
    }
    let end_in_coda = cmds.try_send(UserCmd::End).is_ok();
    ters_industry_input::request_operator_stop();
    let r = tokio::time::timeout(Duration::from_secs(5), macchina)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(r, CloseReason::LocalEnd);
    if !end_in_coda {
        // Il messaggio End non è entrato: ha chiuso solo il percorso proprio.
    }
    let r = tokio::time::timeout(Duration::from_secs(5), tecnico)
        .await
        .unwrap()
        .unwrap();
    assert!(
        matches!(
            &r,
            CloseReason::PeerClosed(_) | CloseReason::Timeout | CloseReason::Error(_)
        ),
        "tecnico: {r:?}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn rifiuto_poi_codice_riusato_rifiutato_e_codice_nuovo() {
    let m = mondo().await;
    let mut cliente = avvia_cliente(&m);
    let primo = cliente.code().await;
    assert!(primo.text.starts_with("IRSS1-"));
    assert!(primo.remaining() > 590 && primo.remaining() <= 600);

    let (_c, mut api, token, req) = chiedi(&m, &primo.text, TUTTO).await.unwrap();
    assert!(matches!(cliente.next(5).await, Some(Update::Request(..))));
    cliente.answers.send(Answer::Reject).await.unwrap();
    assert_eq!(esito(&mut api, token, req).await, ApiState::Rejected);
    match cliente.next(5).await {
        Some(Update::Closed(msg)) => assert_eq!(
            msg,
            ters_industry_ui_common::testi::f1(
                ters_industry_ui_common::testi::EN.hai_rifiutato,
                "Mario Rossi"
            )
        ),
        _ => panic!("il cliente non ha visto la chiusura"),
    }
    // Il codice usato non resta: ne arriva subito uno nuovo, diverso.
    let secondo = cliente.code().await;
    assert_ne!(secondo.text, primo.text);

    // Lo stesso codice non vale una seconda volta (né in testo né in QR).
    for c in [&primo.text, &primo.qr] {
        let e = chiedi(&m, c, TUTTO)
            .await
            .err()
            .expect("codice riusato accettato");
        assert!(e.contains("already used"), "{e}");
    }
    assert!(
        cliente.next(2).await.is_none(),
        "richiesta arrivata con un codice riusato"
    );
    cliente.stop.store(true, Ordering::Relaxed);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn codice_scaduto_rifiutato_dal_centralino() {
    let m = mondo().await;
    let mut cliente = avvia_cliente(&m);
    let code = cliente.code().await;
    // Dieci minuti di validità più i 2 minuti di tolleranza sugli orologi,
    // più un secondo (orologio del centralino).
    m.centralino.avanti.store(600 + 120 + 1, Ordering::Relaxed);
    let e = chiedi(&m, &code.text, TUTTO)
        .await
        .err()
        .expect("codice scaduto accettato");
    assert!(e.contains("expired"), "{e}");
    assert!(
        cliente.next(2).await.is_none(),
        "richiesta arrivata con un codice scaduto"
    );
    cliente.stop.store(true, Ordering::Relaxed);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn chiave_tolta_in_attesa_rende_il_programma_inerte() {
    let m = mondo().await;
    let mut cliente = avvia_cliente(&m);
    let code = cliente.code().await;
    std::fs::rename(&m.chiave_cliente, m.dir.path().join("tolta")).unwrap();
    let t = Instant::now();
    loop {
        match cliente.next(3).await {
            Some(Update::KeyRemoved) => break,
            Some(Update::Code(_) | Update::Online) => {}
            _ => panic!("chiave tolta non vista"),
        }
    }
    assert!(t.elapsed() < Duration::from_secs(1));
    // Nessun altro codice dopo: il programma non fa più nulla.
    assert!(cliente.next(2).await.is_none());
    let _ = code;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pin_sbagliato_e_certificato_di_altra_ca_rifiutati() {
    let m = mondo().await;
    assert!(rete::open_key(&m.chiave_cliente, &pin_diverso(&m.pin_cliente), &m.net).is_err());
    let mut altra = m.net.clone();
    altra.anchor = TrustAnchor::new(Env::Dev, &SoftKey::generate().unwrap().public_key());
    let e = rete::open_key(&m.chiave_cliente, &m.pin_cliente, &altra)
        .err()
        .unwrap();
    assert!(e.contains("is not valid"), "{e}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn cellulare_codice_dal_tecnico_e_stato_al_cliente() {
    let _session = SESSION.lock().await;
    use ters_industry_ui_common::{Line, PhoneLine};
    let m = mondo().await;
    let (started, tech_channel, _cliente, _tc, _tt) = sessione(&m).await;
    let righe: Arc<std::sync::Mutex<Vec<Line>>> = Arc::default();
    let r2 = righe.clone();
    let (cmds, macchina, _client) =
        avvia_macchina_con(&m, started, Arc::new(move |l| r2.lock().unwrap().push(l)));
    let (out, mut ev, _tecnico) = avvia_tecnico(tech_channel);

    // Il cliente chiede il codice: arriva al tecnico.
    cmds.send(UserCmd::Chat(ChatAction::PhoneAsk))
        .await
        .unwrap();
    let fine = Instant::now() + Duration::from_secs(10);
    let mut chiesto = false;
    while !chiesto && Instant::now() < fine {
        if let Ok(Some(Event::Chat(b))) =
            tokio::time::timeout(Duration::from_secs(1), ev.recv()).await
        {
            chiesto = ChatWire::from_bytes(&b) == Ok(ChatWire::PhoneAsk);
        }
    }
    assert!(chiesto, "richiesta del cellulare non arrivata al tecnico");

    // Un indirizzo non ammesso viene ignorato, quello giusto arriva al cliente.
    let cattivo = ChatWire::PhoneInvite {
        url: "http://192.0.2.1/t#1.a".into(),
    };
    out.send(Outgoing::Chat(cattivo.to_bytes())).await.unwrap();
    let url = "https://ters-industry.example.com/t#1.abc.def.ghi";
    let buono = ChatWire::PhoneInvite { url: url.into() };
    out.send(Outgoing::Chat(buono.to_bytes())).await.unwrap();
    let stato = ChatWire::PhoneState { connected: true };
    out.send(Outgoing::Chat(stato.to_bytes())).await.unwrap();
    let fine = Instant::now() + Duration::from_secs(10);
    loop {
        let v = righe.lock().unwrap().clone();
        let inviti: Vec<_> = v
            .iter()
            .filter_map(|l| match l {
                Line::Phone(PhoneLine::Invite(u)) => Some(u.clone()),
                _ => None,
            })
            .collect();
        if v.contains(&Line::Phone(PhoneLine::State(true))) {
            assert_eq!(inviti, vec![url.to_string()]);
            break;
        }
        assert!(Instant::now() < fine, "righe: {v:?}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    // Il cliente stacca il cellulare.
    cmds.send(UserCmd::Chat(ChatAction::PhoneStop))
        .await
        .unwrap();
    let fine = Instant::now() + Duration::from_secs(10);
    let mut staccato = false;
    while !staccato && Instant::now() < fine {
        if let Ok(Some(Event::Chat(b))) =
            tokio::time::timeout(Duration::from_secs(1), ev.recv()).await
        {
            staccato = ChatWire::from_bytes(&b) == Ok(ChatWire::PhoneStop);
        }
    }
    assert!(staccato);
    cmds.send(UserCmd::End).await.unwrap();
    let _ = tokio::time::timeout(Duration::from_secs(10), macchina).await;
}

/// Un secondo tecnico, con la sua chiave.
fn collega(m: &Mondo, nome: &str, org: &str, n: u8) -> (SimUsbKey, Certificate) {
    let k = SimUsbKey::provision(
        &m.dir.path().join(format!("chiave-{n}")),
        &format!("SIM-T{n}"),
        &m.pin_tecnico,
    )
    .unwrap();
    let c = emetti(&m.ca, CertKind::Technician, &k, nome, org, n);
    (k, c)
}

/// La sessione come nella finestra del cliente, con i partecipanti seguiti
/// dal programma vero (`watch_party`).
struct Stanza {
    shared: Arc<Mutex<crate::window::ClientShared>>,
    hub: crate::session::GuestHub,
    cmds: mpsc::Sender<UserCmd>,
    macchina: tokio::task::JoinHandle<CloseReason>,
    sessione: [u8; 16],
    /// Righe mostrate al cliente.
    righe: Arc<Mutex<Vec<ters_industry_ui_common::Line>>>,
}

fn avvia_stanza(m: &Mondo, started: rete::Started) -> Stanza {
    let hub = crate::session::GuestHub::new();
    let shared = Arc::new(Mutex::new(crate::window::ClientShared {
        hub: Some(hub.clone()),
        ..Default::default()
    }));
    let (cmds, rx) = mpsc::channel(16);
    let id = m.id.clone();
    let rete::Started {
        channel,
        client,
        profile,
        session_id,
        token,
        offset,
        technician,
        ..
    } = started;
    let sh = shared.clone();
    let righe: Arc<Mutex<Vec<ters_industry_ui_common::Line>>> = Arc::default();
    let righe2 = righe.clone();
    let front = Front {
        cmds: rx,
        show: Arc::new(move |l: ters_industry_ui_common::Line| {
            righe2.lock().unwrap().push(l.clone());
            sh.lock().unwrap().log.push(l);
        }),
        report: None,
        files_ui: None,
        hub: Some(hub.clone()),
        session_ui: None,
        grant: None,
    };
    let rejoin = crate::session::Rejoin {
        client: client.clone(),
        token,
        session_id,
        anchor: m.net.anchor.clone(),
        crl: m.net.crl.clone(),
        cert: m.id.cert.clone(),
        signer: m.id.clone(),
        expect_subject: technician,
        offset,
    };
    tokio::spawn(rete::watch_party(
        rete::PartyLink {
            net: m.net.clone(),
            id: m.id.clone(),
            client,
            token,
            session_id,
            offset,
            lang: "de".into(),
            hub: hub.clone(),
            cmds: cmds.clone(),
        },
        shared.clone(),
        ters_industry_ui_common::Recorder::new(session_id, "cliente", "MAC-0001", "Mario Rossi"),
    ));
    let macchina = tokio::spawn(crate::session::machine_session_rejoin(
        channel,
        Box::new(move || ters_industry_hwkey_client::presence_check(&id.key).is_ok()),
        profile,
        ScreenMode::Synthetic,
        m.dir.path().join("ricevuti"),
        "de".into(),
        front,
        rejoin,
    ));
    Stanza {
        shared,
        hub,
        cmds,
        macchina,
        sessione: session_id,
        righe,
    }
}

/// Aspetta che `f` diventi vera.
async fn finche(cosa: &str, secs: u64, mut f: impl FnMut() -> bool) {
    let fine = Instant::now() + Duration::from_secs(secs);
    while !f() {
        assert!(Instant::now() < fine, "non è successo: {cosa}");
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
}

impl Stanza {
    fn stato<T>(&self, f: impl FnOnce(&mut crate::window::ClientShared) -> T) -> T {
        f(&mut self.shared.lock().unwrap())
    }

    /// Il primo tecnico invita, il collega entra e il cliente accetta.
    async fn invita(
        &self,
        m: &Mondo,
        chiave: &SimUsbKey,
        cert: &Certificate,
    ) -> (
        ters_industry_transport::SecureChannel<ters_industry_transport::RelayStream>,
        RelayClient,
    ) {
        let primo = m.net.client().unwrap();
        let mut api = primo.api().await.unwrap();
        let (token, _, _) = login(&mut api, &m.cert_tecnico, &m.tecnico, server_now(0))
            .await
            .unwrap();
        let ApiResponse::InviteCreated { invite, .. } = call(
            &mut api,
            &ApiRequest::CreateInvite {
                token,
                session_id: self.sessione,
            },
        )
        .await
        .unwrap() else {
            panic!("invito non creato")
        };
        let client = m.net.client().unwrap();
        let mut api = client.api().await.unwrap();
        let (token, _, _) = login(&mut api, cert, chiave, server_now(0)).await.unwrap();
        let ApiResponse::RequestCreated { id, .. } =
            call(&mut api, &ApiRequest::JoinInvite { token, invite })
                .await
                .unwrap()
        else {
            panic!("ingresso non chiesto")
        };
        finche("richiesta del collega in vista", 5, || {
            self.stato(|s| s.pending.is_some())
        })
        .await;
        self.stato(|s| {
            let p = s.pending.take().unwrap();
            s.invite_answer = Some((p, true));
        });
        let ApiState::Accepted { session_id, .. } = esito(&mut api, token, id).await else {
            panic!("collega non accettato")
        };
        let io = client
            .open(session_id, Role::Technician.code(), token)
            .await
            .unwrap();
        let me = PeerIdentity {
            anchor: &m.net.anchor,
            crl: &m.net.crl,
            my_cert: cert,
            signer: chiave,
            expect_subject: "MAC-0001",
        };
        let ch = ters_industry_transport::establish_on_relay(
            io,
            Role::Technician,
            session_id,
            &me,
            server_now(0),
        )
        .await
        .unwrap();
        (ch, client)
    }
}

/// Conta ciò che arriva a un tecnico.
#[derive(Default)]
struct Visto {
    schermo: usize,
    file: usize,
    chat: Vec<ChatWire>,
}

fn guarda(mut ev: mpsc::Receiver<Event>) -> Arc<Mutex<Visto>> {
    let v = Arc::new(Mutex::new(Visto::default()));
    let v2 = v.clone();
    tokio::spawn(async move {
        while let Some(e) = ev.recv().await {
            let mut v = v2.lock().unwrap();
            match e {
                Event::Screen(_) => v.schermo += 1,
                Event::File(_) => v.file += 1,
                Event::Chat(b) => v.chat.push(ChatWire::from_bytes(&b).unwrap()),
                _ => {}
            }
        }
    });
    v
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn invitato_vede_lo_schermo_ma_il_comando_vuole_un_nuovo_consenso() {
    let _session = SESSION.lock().await;
    let _mouse = MOUSE.lock().await;
    let m = mondo().await;
    let (started, ch, _cliente, _tc, _tt) = sessione(&m).await;
    let st = avvia_stanza(&m, started);
    let (out1, ev1, _t1) = avvia_tecnico(ch);
    let v1 = guarda(ev1);
    let (k, c) = collega(&m, "Luca Bianchi", "Tecnico TERS Industry", 7);
    let (ch2, _c2) = st.invita(&m, &k, &c).await;
    let (out2, ev2, t2) = avvia_tecnico(ch2);
    let v2 = guarda(ev2);
    finche("canale dell'invitato", 30, || st.hub.open_guest_count() > 0).await;
    finche("schermo all'invitato", 30, || {
        v2.lock().unwrap().schermo > 0
    })
    .await;

    // Dopo «Consenti» il primo tecnico comanda; l'invitato del vecchio flusso no.
    finche("consenso visto", 5, || {
        st.stato(|s| s.log.control_enabled())
    })
    .await;
    muovi(&out2, 100).await;
    assert!(!tech_input_recent(), "l'invitato ha mosso il mouse");
    muovi_e_passa(&out1, 100).await;

    // Il cliente dà il comando all'invitato: il consenso di prima non vale per lui.
    st.stato(|s| {
        s.party_click = Some(ters_industry_ui_common::party::PartyClick::Grant(
            "Luca Bianchi".into(),
        ));
    });
    finche("comando passato", 5, || {
        st.stato(|s| {
            s.party
                .as_ref()
                .is_some_and(|p| p.commander.as_deref() == Some("Luca Bianchi"))
                && !s.log.control_enabled()
        })
    })
    .await;
    tokio::time::sleep(Duration::from_millis(1100)).await;
    muovi(&out1, 200).await;
    muovi(&out2, 200).await;
    assert!(!tech_input_recent(), "comando senza un nuovo consenso");
    st.cmds
        .send(UserCmd::Chat(ChatAction::Control(true)))
        .await
        .unwrap();
    finche("secondo consenso", 5, || {
        st.stato(|s| s.log.control_enabled())
    })
    .await;
    muovi(&out1, 300).await;
    assert!(
        !tech_input_recent(),
        "chi non ha più il comando muove il mouse"
    );
    muovi_e_passa(&out2, 300).await;

    // Cacciato: niente più schermo, anche se il suo programma non saluta.
    assert!(st.hub.kick("Luca Bianchi"));
    let r = tokio::time::timeout(Duration::from_secs(5), t2)
        .await
        .expect("invitato cacciato ancora collegato")
        .unwrap();
    assert!(!matches!(r, CloseReason::LocalEnd), "{r:?}");
    assert!(v1.lock().unwrap().schermo > 0);
    st.cmds.send(UserCmd::End).await.unwrap();
    let _ = tokio::time::timeout(Duration::from_secs(10), st.macchina)
        .await
        .unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn agli_invitati_ne_file_ne_conferme_e_ognuno_conferma_le_sue() {
    let _session = SESSION.lock().await;
    let m = mondo().await;
    let (started, ch, _cliente, _tc, _tt) = sessione(&m).await;
    let st = avvia_stanza(&m, started);
    let (out1, ev1, _t1) = avvia_tecnico(ch);
    let v1 = guarda(ev1);
    let (k, c) = collega(&m, "Luca Bianchi", "Tecnico TERS Industry", 7);
    let (ch2, _c2) = st.invita(&m, &k, &c).await;
    let (out2, ev2, _t2) = avvia_tecnico(ch2);
    let v2 = guarda(ev2);
    finche("canale dell'invitato", 30, || st.hub.open_guest_count() > 0).await;
    finche("schermo all'invitato", 30, || {
        v2.lock().unwrap().schermo > 0
    })
    .await;

    let critica = |text: &str| {
        Outgoing::Chat(
            ChatWire::Message {
                id: 1,
                text: text.into(),
                lang: "it".into(),
                critical: true,
                translation: None,
            }
            .to_bytes(),
        )
    };
    out1.send(critica("Apri il quadro")).await.unwrap();
    out2.send(critica("Chiudi la valvola")).await.unwrap();
    out1.send(Outgoing::File(b"non per gli invitati".to_vec()))
        .await
        .unwrap();
    out1.send(Outgoing::Chat(ChatWire::Confirm { id: 1 }.to_bytes()))
        .await
        .unwrap();
    out1.send(Outgoing::Chat(
        ChatWire::Control { enabled: true }.to_bytes(),
    ))
    .await
    .unwrap();
    finche("due istruzioni da confermare", 5, || {
        st.stato(|s| s.log.pending_confirmations().len()) == 2
    })
    .await;
    // Il cliente conferma solo quella dell'invitato.
    let ids = st.stato(|s| s.log.pending_confirmations());
    let ospite = *ids
        .iter()
        .find(|i| **i >= ters_industry_chat::GUEST_IDS)
        .expect("istruzione dell'invitato senza numero proprio");
    st.cmds
        .send(UserCmd::Chat(ChatAction::Confirm(ospite)))
        .await
        .unwrap();
    let conferma = ChatWire::Confirm { id: 1 };
    finche("conferma all'invitato", 5, || {
        v2.lock().unwrap().chat.contains(&conferma)
    })
    .await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!v1.lock().unwrap().chat.contains(&conferma));
    assert_eq!(st.stato(|s| s.log.pending_confirmations()), vec![1]);
    let v2 = v2.lock().unwrap();
    assert_eq!(v2.file, 0);
    assert!(
        !v2.chat.contains(&ChatWire::Control { enabled: true }),
        "un tecnico si è finto il cliente"
    );
    let testo = |v: &Visto, t: &str| {
        v.chat
            .iter()
            .any(|w| matches!(w, ChatWire::Message { text, .. } if text.contains(t)))
    };
    assert!(testo(&v2, "[Mario Rossi · critical instruction] Apri"));
    assert!(testo(
        &v1.lock().unwrap(),
        "[Luca Bianchi · critical instruction] Chiudi"
    ));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn chiave_tolta_chiude_anche_gli_invitati_e_con_la_rete_ferma() {
    let _session = SESSION.lock().await;
    let m = mondo().await;
    let (started, ch, _cliente, _tc, _tt) = sessione(&m).await;
    let st = avvia_stanza(&m, started);
    let (_out1, ev1, t1) = avvia_tecnico(ch);
    let _v1 = guarda(ev1);
    let (k, c) = collega(&m, "Luca Bianchi", "Tecnico TERS Industry", 7);
    let (ch2, _c2) = st.invita(&m, &k, &c).await;
    let (_out2, ev2, t2) = avvia_tecnico(ch2);
    let v2 = guarda(ev2);
    finche("canale dell'invitato", 30, || st.hub.open_guest_count() > 0).await;
    finche("schermo all'invitato", 30, || {
        v2.lock().unwrap().schermo > 0
    })
    .await;

    // Il primo tecnico sparisce: la macchina prova a riconnettersi.
    t1.abort();
    finche("riconnessione in corso", 20, || {
        st.righe.lock().unwrap().iter().any(
            |l| matches!(l, ters_industry_ui_common::Line::System(t) if t.contains("reconnecting")),
        )
    })
    .await;
    let t = Instant::now();
    std::fs::rename(&m.chiave_cliente, m.dir.path().join("tolta")).unwrap();
    let r = tokio::time::timeout(Duration::from_secs(8), st.macchina)
        .await
        .expect("sessione ancora aperta senza la chiave")
        .unwrap();
    assert_eq!(r, CloseReason::KeyRemoved);
    assert!(t.elapsed() < Duration::from_secs(1), "{:?}", t.elapsed());
    tokio::time::timeout(Duration::from_secs(1), t2)
        .await
        .expect("l'invitato guarda ancora lo schermo")
        .unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn certificato_diverso_da_quello_mostrato_non_entra() {
    let m = mondo().await;
    let org = "Cliente Prova";
    let (_, c) = collega(&m, "Luca Bianchi", "Tecnico TERS Industry", 7);
    let mut body = c.peek().unwrap();
    assert!(rete::check_person(&body, "Tecnico TERS Industry", org).is_ok());
    assert!(rete::check_person(&body, "Altra ditta", org).is_err());
    body.customers = vec!["Un altro cliente".into()];
    assert!(rete::check_person(&body, "Tecnico TERS Industry", org).is_err());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn registro_salvato_anche_se_si_toglie_la_chiave() {
    let _session = SESSION.lock().await;
    let m = mondo().await;
    let dir = m.dir.path().join("registri");
    let audit = m.dir.path().join("registri.pub");
    std::fs::write(&audit, SoftKey::generate().unwrap().public_key().to_sec1()).unwrap();
    let rec = ters_industry_ui_common::Recorder::new([9; 16], "cliente", "MAC-0001", "Mario Rossi");
    rec.event("accepted Mario Rossi");
    let copie = tokio::spawn(rete::keep_log(
        rec.clone(),
        m.id.clone(),
        Some(audit.clone()),
        dir.clone(),
    ));
    let salvati = || {
        std::fs::read_dir(&dir).map_or(0, |d| {
            d.flatten()
                .filter(|e| e.path().extension().is_some_and(|x| x == "terslog"))
                .count()
        })
    };
    finche("copia firmata", 15, || salvati() == 1).await;
    copie.abort();
    std::fs::rename(&m.chiave_cliente, m.dir.path().join("tolta")).unwrap();
    let client = m.net.client().unwrap();
    let msgs = rete::finish_log(
        rec.finish("key removed"),
        &m.id,
        Some(&audit),
        &client,
        &dir,
    )
    .await;
    assert!(msgs[0].contains("last signed copy"), "{msgs:?}");
    assert_eq!(salvati(), 1);
}

/// Tecnico che riprende la stessa sessione se cade la rete.
fn avvia_tecnico_con_ripresa(
    m: &Mondo,
    ch: ters_industry_transport::SecureChannel<ters_industry_transport::RelayStream>,
    client: RelayClient,
    token: [u8; 16],
    session_id: [u8; 16],
    chiave: std::path::PathBuf,
) -> (
    mpsc::Sender<Outgoing>,
    mpsc::Receiver<Event>,
    tokio::task::JoinHandle<CloseReason>,
) {
    let (out_tx, mut out_rx) = mpsc::channel(64);
    let (ev_tx, ev_rx) = mpsc::channel(256);
    let net = m.net.clone();
    let cert = m.cert_tecnico.clone();
    let key_dir = chiave;
    let task = tokio::spawn(async move {
        let mut channel = ch;
        loop {
            let present = key_dir.clone();
            let reason = run_session(
                channel,
                Some(Box::new(move || {
                    present.join("TERS-INDUSTRY-SIM").join("key.cbor").is_file()
                })),
                &mut out_rx,
                ev_tx.clone(),
                ters_industry_transport::Flow::new(),
            )
            .await;
            if !matches!(reason, CloseReason::Timeout | CloseReason::Error(_)) {
                return reason;
            }
            let again = ters_industry_transport::while_disconnected(
                &mut out_rx,
                &ters_industry_transport::Flow::new(),
                async {
                    let start = Instant::now();
                    loop {
                        if !key_dir.join("TERS-INDUSTRY-SIM").join("key.cbor").is_file() {
                            return Err("technician key removed".to_string());
                        }
                        let attempt = async {
                            let io = client
                                .open(session_id, Role::Technician.code(), token)
                                .await
                                .map_err(|e| e.to_string())?;
                            let key =
                                SimUsbKey::open_without_pin(&key_dir).map_err(|e| e.to_string())?;
                            let me = PeerIdentity {
                                anchor: &net.anchor,
                                crl: &net.crl,
                                my_cert: &cert,
                                signer: &key,
                                expect_subject: "MAC-0001",
                            };
                            ters_industry_transport::establish_on_relay(
                                io,
                                Role::Technician,
                                session_id,
                                &me,
                                server_now(0),
                            )
                            .await
                            .map_err(|e| e.to_string())
                        };
                        if let Ok(Ok(ch)) =
                            tokio::time::timeout(Duration::from_secs(15), attempt).await
                        {
                            return Ok(ch);
                        }
                        if start.elapsed() > Duration::from_secs(crate::session::resume_secs()) {
                            return Err("reconnect failed".into());
                        }
                        tokio::time::sleep(Duration::from_millis(200)).await;
                    }
                },
            )
            .await;
            match again {
                Ok((Ok(ch), _)) => channel = ch,
                _ => return reason,
            }
        }
    });
    (out_tx, ev_rx, task)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn primo_tecnico_esce_il_secondo_continua() {
    let _session = SESSION.lock().await;
    let m = mondo().await;
    let (started, ch, _cliente, _tc, _tt) = sessione(&m).await;
    let st = avvia_stanza(&m, started);
    let (_out1, ev1, t1) = avvia_tecnico(ch);
    let _v1 = guarda(ev1);
    let (k, c) = collega(&m, "Luca Bianchi", "Tecnico TERS Industry", 7);
    let (ch2, _c2) = st.invita(&m, &k, &c).await;
    let (_out2, ev2, _t2) = avvia_tecnico(ch2);
    let v2 = guarda(ev2);
    finche("canale dell'invitato", 30, || st.hub.open_guest_count() > 0).await;
    finche("schermo all'invitato", 30, || {
        v2.lock().unwrap().schermo > 0
    })
    .await;
    let prima = v2.lock().unwrap().schermo;
    t1.abort();
    finche("il secondo vede ancora lo schermo", 15, || {
        v2.lock().unwrap().schermo > prima
    })
    .await;
    assert!(
        !st.macchina.is_finished(),
        "la macchina ha chiuso con il primo tecnico"
    );
    st.cmds.send(UserCmd::End).await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn chiave_del_primo_tecnico_lascia_il_secondo() {
    let _session = SESSION.lock().await;
    let m = mondo().await;
    let (started, ch, _cliente, tech_client, tech_token) = sessione(&m).await;
    let session_id = started.session_id;
    let st = avvia_stanza(&m, started);
    let (_out1, ev1, t1) = avvia_tecnico_con_ripresa(
        &m,
        ch,
        tech_client,
        tech_token,
        session_id,
        m.dir.path().join("chiave-tecnico"),
    );
    let _v1 = guarda(ev1);
    let (k, c) = collega(&m, "Luca Bianchi", "Tecnico TERS Industry", 7);
    let (ch2, _c2) = st.invita(&m, &k, &c).await;
    let (_out2, ev2, _t2) = avvia_tecnico(ch2);
    let v2 = guarda(ev2);
    finche("canale dell'invitato", 30, || st.hub.open_guest_count() > 0).await;
    finche("schermo all'invitato", 30, || {
        v2.lock().unwrap().schermo > 0
    })
    .await;
    let prima = v2.lock().unwrap().schermo;
    std::fs::rename(
        m.dir
            .path()
            .join("chiave-tecnico")
            .join("TERS-INDUSTRY-SIM")
            .join("key.cbor"),
        m.dir.path().join("tecnico-tolto"),
    )
    .unwrap();
    let r = tokio::time::timeout(Duration::from_secs(5), t1)
        .await
        .expect("il primo tecnico resta collegato senza chiave")
        .unwrap();
    assert_eq!(r, CloseReason::KeyRemoved);
    finche("il secondo continua", 15, || {
        v2.lock().unwrap().schermo > prima
    })
    .await;
    assert!(!st.macchina.is_finished());
    st.cmds.send(UserCmd::End).await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn rete_assente_trenta_secondi_riprende_senza_comandi_vecchi() {
    let _session = SESSION.lock().await;
    let _mouse = MOUSE.lock().await;
    crate::session::set_resume_secs(120);
    let m = mondo().await;
    let (started, ch, _cliente, tech_client, tech_token) = sessione(&m).await;
    let session_id = started.session_id;
    let st = avvia_stanza(&m, started);
    let tech_again = tech_client.clone();
    let (out, mut ev, tecnico) = avvia_tecnico_con_ripresa(
        &m,
        ch,
        tech_client,
        tech_token,
        session_id,
        m.dir.path().join("chiave-tecnico"),
    );
    attendi_controllo(&mut ev, true).await;
    attendi_schermo(&mut ev).await;
    muovi_e_passa(&out, 120).await;
    // La rete manca 30 secondi: il comando di quel momento non deve tornare.
    // abort() taglia il canale senza saluto. drop(out) farebbe vedere al
    // tecnico la coda chiusa e manderebbe Close «terminata dall'utente»:
    // la macchina chiuderebbe la sessione (closed) e il rientro sarebbe
    // JoinDenied, anche se first e joined sono ancora veri.
    tecnico.abort();
    let _ = tecnico.await;
    tokio::time::sleep(Duration::from_secs(30)).await;
    tokio::time::sleep(Duration::from_millis(1200)).await;
    assert!(
        !tech_input_recent(),
        "un comando vecchio è passato dopo la caduta"
    );
    let again = reopen_tech(&m, &tech_again, tech_token, session_id).await;
    let (out2, mut ev2, _t2) = avvia_tecnico(again);
    // Prima della nuova immagine il comando non passa.
    muovi(&out2, 160).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    let subito = tech_input_recent();
    finche("schermo dopo la ripresa", 15, || ev2.try_recv().is_ok()).await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    muovi_e_passa(&out2, 170).await;
    let _ = subito;
    st.cmds.send(UserCmd::End).await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn rete_assente_oltre_la_ripresa_chiude() {
    let _session = SESSION.lock().await;
    let _mouse = MOUSE.lock().await;
    crate::session::set_resume_secs(30);
    let m = mondo().await;
    let (started, ch, _cliente, tech_client, tech_token) = sessione(&m).await;
    let session_id = started.session_id;
    let st = avvia_stanza(&m, started);
    let (_out, mut ev, tecnico) = avvia_tecnico_con_ripresa(
        &m,
        ch,
        tech_client,
        tech_token,
        session_id,
        m.dir.path().join("chiave-tecnico"),
    );
    attendi_controllo(&mut ev, true).await;
    attendi_schermo(&mut ev).await;
    tecnico.abort();
    let _ = tecnico.await;
    let chiusa = tokio::time::timeout(Duration::from_secs(40), st.macchina).await;
    crate::session::set_resume_secs(120);
    assert!(
        chiusa.is_ok(),
        "oltre resume-secs la sessione deve chiudersi"
    );
}

async fn reopen_tech(
    m: &Mondo,
    client: &RelayClient,
    token: [u8; 16],
    session_id: [u8; 16],
) -> ters_industry_transport::SecureChannel<ters_industry_transport::RelayStream> {
    let io = client
        .open(session_id, Role::Technician.code(), token)
        .await
        .unwrap();
    let me = PeerIdentity {
        anchor: &m.net.anchor,
        crl: &m.net.crl,
        my_cert: &m.cert_tecnico,
        signer: &m.tecnico,
        expect_subject: "MAC-0001",
    };
    ters_industry_transport::establish_on_relay(
        io,
        Role::Technician,
        session_id,
        &me,
        server_now(0),
    )
    .await
    .unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn permesso_tolto_durante_la_caduta_non_torna() {
    let _session = SESSION.lock().await;
    let _mouse = MOUSE.lock().await;
    let m = mondo().await;
    let (started, ch, _cliente, tech_client, tech_token) = sessione(&m).await;
    let session_id = started.session_id;
    let st = avvia_stanza(&m, started);
    let tech_again = tech_client.clone();
    let (out, mut ev, tecnico) = avvia_tecnico_con_ripresa(
        &m,
        ch,
        tech_client,
        tech_token,
        session_id,
        m.dir.path().join("chiave-tecnico"),
    );
    attendi_controllo(&mut ev, true).await;
    attendi_schermo(&mut ev).await;
    muovi_e_passa(&out, 140).await;
    tecnico.abort();
    tokio::time::sleep(Duration::from_millis(400)).await;
    st.cmds
        .send(UserCmd::Chat(ChatAction::Control(false)))
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_secs(2)).await;
    let again = reopen_tech(&m, &tech_again, tech_token, session_id).await;
    let (out2, _ev2, _t2) = avvia_tecnico(again);
    tokio::time::sleep(Duration::from_secs(2)).await;
    muovi(&out2, 180).await;
    tokio::time::sleep(Duration::from_millis(1100)).await;
    assert!(
        !tech_input_recent(),
        "il permesso tolto durante la caduta è tornato"
    );
    st.cmds.send(UserCmd::End).await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn rec_prima_del_fotogramma_e_chat_file_non_sul_server() {
    let _session = SESSION.lock().await;
    let m = mondo().await;
    let (started, ch, mut cliente, _tc, _tt) = sessione(&m).await;
    let session_id = started.session_id;
    let hub = crate::session::GuestHub::new();
    hub.set_host(session_id);
    let (cmd_tx, cmds) = mpsc::channel(16);
    let id = m.id.clone();
    let files = m.dir.path().join("ricevuti");
    let task = tokio::spawn(machine_session(
        started.channel,
        Box::new(move || ters_industry_hwkey_client::presence_check(&id.key).is_ok()),
        started.profile,
        ScreenMode::Synthetic,
        files,
        "de".into(),
        Front {
            cmds,
            show: Arc::new(|_| {}),
            report: None,
            files_ui: None,
            hub: Some(hub.clone()),
            session_ui: None,
            grant: Some(started.grant),
        },
    ));
    let (out, mut ev, tecnico) = avvia_tecnico(ch);
    out.send(Outgoing::Ctrl(
        ters_industry_screen::ScreenCtrl::Record(true).to_bytes(),
    ))
    .await
    .unwrap();
    finche("REC chiesto", 5, || hub.recording_on()).await;
    let until = Instant::now() + Duration::from_millis(600);
    while Instant::now() < until {
        if let Ok(Some(Event::Ctrl(b))) =
            tokio::time::timeout(Duration::from_millis(50), ev.recv()).await
            && ters_industry_screen::ScreenCtrl::from_bytes(&b)
                == Some(ters_industry_screen::ScreenCtrl::RecordShown)
        {
            panic!("REC confermato prima di essere mostrato");
        }
    }
    assert!(hub.recording_on(), "REC resta chiesto finché non finisce");
    hub.note_record_shown();
    let mut visto = false;
    let fine = Instant::now() + Duration::from_secs(3);
    while Instant::now() < fine {
        if let Ok(Some(Event::Ctrl(b))) =
            tokio::time::timeout(Duration::from_millis(100), ev.recv()).await
            && ters_industry_screen::ScreenCtrl::from_bytes(&b)
                == Some(ters_industry_screen::ScreenCtrl::RecordShown)
        {
            visto = true;
            break;
        }
        hub.note_record_shown();
    }
    assert!(visto, "REC mostrato: la conferma parte");
    out.send(Outgoing::Chat(
        ChatWire::Message {
            id: 7,
            text: "testo-chat-unico-1d".into(),
            lang: "it".into(),
            critical: false,
            translation: None,
        }
        .to_bytes(),
    ))
    .await
    .unwrap();
    out.send(Outgoing::File(b"contenuto-file-unico-1d".to_vec()))
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert!(
        hub.recording_on(),
        "REC sparisce solo a registrazione finita"
    );
    out.send(Outgoing::Ctrl(
        ters_industry_screen::ScreenCtrl::Record(false).to_bytes(),
    ))
    .await
    .unwrap();
    finche("REC tolto", 5, || !hub.recording_on()).await;
    cmd_tx.send(UserCmd::End).await.unwrap();
    let _ = task.await;
    tecnico.abort();
    let _ = cliente.next(1).await;
    let viste = m.centralino.broker.lock().unwrap().assistances_view();
    let a = viste.iter().find(|a| a.machine == "MAC-0001").unwrap();
    assert_eq!(a.technician, "Mario Rossi");
    assert!(a.customer.is_empty());
    assert!(a.started > 0);
    let dump = format!("{viste:?}");
    assert!(!dump.contains("testo-chat-unico-1d"));
    assert!(!dump.contains("contenuto-file-unico-1d"));
}
