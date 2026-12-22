//! Prove automatiche del programma del cliente, con centralino e relay veri
//! in questo processo (QUIC su 127.0.0.1) e chiavi simulate in cartelle
//! temporanee: codice di assistenza, «Accetta / Rifiuta», codice riusato o
//! scaduto, chiave tolta in attesa e in sessione, consenso a mouse e tastiera.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::rete::{self, Answer, Code, Control, MachineIdentity, Net, Update};
use crate::session::{Front, ScreenMode, UserCmd, machine_session, tech_input_recent};
use irss_chat::ChatWire;
use irss_core_crypto::{Signer, SoftKey};
use irss_hwkey_client::sim::SimUsbKey;
use irss_input::InputEvent;
use irss_proto::{
    ApiRequest, ApiResponse, ApiState, CertBody, CertKind, Certificate, Env, FORMAT_VERSION,
    Profile, RevocationList, TrustAnchor,
};
use irss_transport::client_api::{call, login, server_now};
use irss_transport::{
    CloseReason, Event, Outgoing, PeerIdentity, RelayClient, RelayServer, Role, ServerHandler,
    run_session,
};
use irss_ui_common::ChatAction;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

const DAY: u64 = 86_400;
const PIN_CLIENTE: &str = "123456";
const PIN_TECNICO: &str = "222222";

/// Centralino di prova: il vero `Broker`, con un orologio spostabile.
struct Centralino {
    broker: Mutex<irss_server::Broker>,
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
    dir: tempfile::TempDir,
    net: Net,
    centralino: Arc<Centralino>,
    chiave_cliente: PathBuf,
    id: Arc<MachineIdentity>,
    tecnico: SimUsbKey,
    cert_tecnico: Certificate,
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

    let chiave_cliente = dir.path().join("chiave-cliente");
    let k = SimUsbKey::provision(&chiave_cliente, "SIM-0001", PIN_CLIENTE).unwrap();
    let cert = emetti(&ca, CertKind::Machine, &k, "MAC-0001", "Cliente Prova", 1);
    std::fs::write(k.cert_path(), cert.to_bytes().unwrap()).unwrap();

    let chiave_tecnico = dir.path().join("chiave-tecnico");
    let t = SimUsbKey::provision(&chiave_tecnico, "SIM-T1", PIN_TECNICO).unwrap();
    let cert_tecnico = emetti(
        &ca,
        CertKind::Technician,
        &t,
        "Mario Rossi",
        "Tecnico IRSS",
        2,
    );

    let centralino = Arc::new(Centralino {
        broker: Mutex::new(irss_server::Broker::new(anchor.clone(), crl.clone())),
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
    let id = Arc::new(rete::open_key(&chiave_cliente, PIN_CLIENTE, &net).unwrap());
    Mondo {
        dir,
        net,
        centralino,
        chiave_cliente,
        id,
        tecnico: t,
        cert_tecnico,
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
) -> Result<(RelayClient, irss_transport::ApiClient, [u8; 16], [u8; 16]), String> {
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
async fn esito(api: &mut irss_transport::ApiClient, token: [u8; 16], id: [u8; 16]) -> ApiState {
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
    irss_transport::SecureChannel<irss_transport::RelayStream>,
    Cliente,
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
        let ch = irss_transport::establish_on_relay(
            io,
            Role::Technician,
            session_id,
            &me,
            server_now(0),
        )
        .await
        .unwrap();
        // Il client del tecnico resta vivo finché serve il canale.
        std::mem::forget(client);
        ch
    };
    let (tech_channel, update) = tokio::join!(tecnico, cliente.next(10));
    let Some(Update::Session(started)) = update else {
        panic!("sessione non aperta sul cliente");
    };
    assert_eq!(started.technician, "Mario Rossi");
    assert_eq!(started.technician_org, "Tecnico IRSS");
    assert_eq!(started.profile, profile);
    (*started, tech_channel, cliente)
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
    show: irss_ui_common::Show,
) -> (
    mpsc::Sender<UserCmd>,
    tokio::task::JoinHandle<CloseReason>,
    RelayClient,
) {
    let (cmd_tx, cmds) = mpsc::channel(16);
    let id = m.id.clone();
    let presence: Box<dyn FnMut() -> bool + Send> =
        Box::new(move || irss_hwkey_client::presence_check(&id.key).is_ok());
    let files = m.dir.path().join("ricevuti");
    let rete::Started {
        channel,
        client,
        profile,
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
        },
    ));
    (cmd_tx, task, client)
}

/// La sessione del tecnico: eventi ricevuti e canale per inviare.
fn avvia_tecnico(
    ch: irss_transport::SecureChannel<irss_transport::RelayStream>,
) -> (
    mpsc::Sender<Outgoing>,
    mpsc::Receiver<Event>,
    tokio::task::JoinHandle<CloseReason>,
) {
    let (out_tx, out_rx) = mpsc::channel(64);
    let (ev_tx, ev_rx) = mpsc::channel(256);
    let task = tokio::spawn(async move {
        let mut rx = out_rx;
        run_session(ch, None, &mut rx, ev_tx, irss_transport::Flow::new()).await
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

async fn muovi(out: &mpsc::Sender<Outgoing>, x: u16) {
    let ev = InputEvent::MouseMove { x, y: 100 };
    out.send(Outgoing::Input(ev.to_bytes())).await.unwrap();
    tokio::time::sleep(Duration::from_millis(400)).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn accetta_senza_file_e_mouse_e_tastiera_solo_dopo_il_consenso() {
    let m = mondo().await;
    let (started, tech_channel, _cliente) = sessione(&m).await;
    let (cmds, macchina, _client) = avvia_macchina(&m, started);
    let (out, mut ev, tecnico) = avvia_tecnico(tech_channel);

    // Prima del consenso nessun evento del tecnico arriva al sistema.
    muovi(&out, 100).await;
    muovi(&out, 200).await;
    assert!(!tech_input_recent(), "evento passato senza consenso");

    // Il cliente abilita: il tecnico lo sa e i suoi eventi passano.
    cmds.send(UserCmd::Chat(ChatAction::Control(true)))
        .await
        .unwrap();
    attendi_controllo(&mut ev, true).await;
    out.send(Outgoing::Input(
        InputEvent::MouseMove { x: 300, y: 100 }.to_bytes(),
    ))
    .await
    .unwrap();
    let t = Instant::now();
    while !tech_input_recent() && t.elapsed() < Duration::from_secs(5) {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(tech_input_recent(), "evento non passato dopo il consenso");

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
    let m = mondo().await;
    let (started, tech_channel, _cliente) = sessione(&m).await;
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
            irss_ui_common::testi::f1(irss_ui_common::testi::EN.hai_rifiutato, "Mario Rossi")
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
    assert!(rete::open_key(&m.chiave_cliente, "000000", &m.net).is_err());
    let mut altra = m.net.clone();
    altra.anchor = TrustAnchor::new(Env::Dev, &SoftKey::generate().unwrap().public_key());
    let e = rete::open_key(&m.chiave_cliente, PIN_CLIENTE, &altra)
        .err()
        .unwrap();
    assert!(e.contains("is not valid"), "{e}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn cellulare_codice_dal_tecnico_e_stato_al_cliente() {
    use irss_ui_common::{Line, PhoneLine};
    let m = mondo().await;
    let (started, tech_channel, _cliente) = sessione(&m).await;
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
    let url = "https://irss.example.com/t#1.abc.def.ghi";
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
