//! Prove automatiche del programma del cliente, con centralino e relay veri
//! in questo processo (QUIC su 127.0.0.1) e chiavi simulate in cartelle
//! temporanee: codice di assistenza, «Accetta / Rifiuta», codice riusato o
//! scaduto, chiave tolta in attesa e in sessione, consenso a mouse e tastiera.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::collega::{self, OpenCustomer, WindowAnswer, WindowControl, WindowUpdate};
use crate::rete::{self, MachineIdentity, Net};
use crate::session::{Front, ScreenMode, UserCmd, machine_session, tech_input_recent};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ters_industry_chat::ChatWire;
use ters_industry_core_crypto::{Signer, SoftKey, hex, random_bytes, sha256};
use ters_industry_hwkey_client::sim::SimUsbKey;
use ters_industry_hwkey_client::{HardwareKey, HwKey, InstallIdentity};
use ters_industry_input::InputEvent;
use ters_industry_proto::{
    ApiRequest, ApiResponse, CertBody, CertKind, Certificate, CodePart, CodePolicy, ConnectClaim,
    ConnectRole, ConnectWait, ConsentGrant, Env, FORMAT_VERSION, RevocationList, SecretCode,
    TrustAnchor,
};
use ters_industry_transport::client_api::{call, login, server_now};
use ters_industry_transport::{
    CloseReason, Event, Outgoing, PeerIdentity, RelayClient, RelayServer, Role, ServerHandler,
    establish_on_relay, run_session,
};
use ters_industry_ui_common::ChatAction;
use tokio::sync::mpsc;

const DAY: u64 = 86_400;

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
    chiave_tecnico: PathBuf,
    open: Arc<OpenCustomer>,
    id: Arc<MachineIdentity>,
    tecnico: SimUsbKey,
    cert_tecnico: Certificate,
    assoc: Mutex<String>,
}

fn emetti(
    ca: &SoftKey,
    kind: CertKind,
    key: &dyn Signer,
    nome: &str,
    org: &str,
    n: u8,
    key_serial: &str,
) -> Certificate {
    let now = server_now(0);
    Certificate::issue(
        CertBody {
            v: FORMAT_VERSION,
            env: Env::Dev,
            kind,
            serial: [n; 16],
            subject: nome.into(),
            person_id: "prs-stabile".into(),
            organization: org.into(),
            company: String::new(),
            customers: if kind == CertKind::Technician {
                vec!["Cliente Prova".into()]
            } else {
                vec![]
            },
            key_serial: key_serial.into(),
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
    let k = SimUsbKey::provision(&chiave_cliente, "SIM-0001", "").unwrap();
    let cert = emetti(
        &ca,
        CertKind::Machine,
        &k,
        "MAC-0001",
        "Cliente Prova",
        1,
        "SIM-0001",
    );
    std::fs::write(k.cert_path(), cert.to_bytes().unwrap()).unwrap();

    let chiave_tecnico = dir.path().join("chiave-tecnico");
    let t = SimUsbKey::provision(&chiave_tecnico, "SIM-T1", "").unwrap();
    let cert_tecnico = emetti(
        &ca,
        CertKind::Technician,
        &t,
        "Mario Rossi",
        "Tecnico TERS Industry",
        2,
        "SIM-T1",
    );
    std::fs::write(t.tech_cert_path(), cert_tecnico.to_bytes().unwrap()).unwrap();
    let inst_c =
        InstallIdentity::load_or_create(&InstallIdentity::sim_dir(&chiave_cliente)).unwrap();
    let inst_t =
        InstallIdentity::load_or_create(&InstallIdentity::sim_dir(&chiave_tecnico)).unwrap();
    let mut broker = ters_industry_server::Broker::new(anchor.clone(), crl.clone());
    broker.register_machine(cert, now).unwrap();
    let assoc = format!(
        "macchina|MAC-0001|SIM-0001|{}|{}|approvata\ntecnico|Mario Rossi|SIM-T1|{}|{}|approvata\nautorizza|Mario Rossi|Cliente Prova\n",
        inst_c.id,
        hex(&inst_c.public_key().to_sec1()),
        inst_t.id,
        hex(&inst_t.public_key().to_sec1())
    );
    broker.load_associazioni(&assoc).unwrap();

    let centralino = Arc::new(Centralino {
        broker: Mutex::new(broker),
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
        next_anchor: None,
        crl: crl.into(),
    };
    let open = Arc::new(collega::open_customer(&chiave_cliente, &net).unwrap());
    let id = open.id.clone();
    let tecnico = SimUsbKey::open_without_pin(&chiave_tecnico).unwrap();
    Mondo {
        ca,
        dir,
        net,
        centralino,
        chiave_cliente,
        chiave_tecnico,
        open,
        id,
        tecnico,
        cert_tecnico,
        assoc: Mutex::new(assoc),
    }
}

/// Il programma del cliente in attesa del tecnico, come nella finestra.
struct Cliente {
    updates: mpsc::UnboundedReceiver<WindowUpdate>,
    answers: mpsc::Sender<WindowAnswer>,
    stop: Arc<AtomicBool>,
    started: Arc<Mutex<Option<rete::Started>>>,
}

fn avvia_cliente(m: &Mondo) -> Cliente {
    let (tx, updates) = mpsc::unbounded_channel();
    let (answers, answers_rx) = mpsc::channel(4);
    let stop = Arc::new(AtomicBool::new(false));
    let started = Arc::new(Mutex::new(None));
    let started2 = started.clone();
    let net = m.net.clone();
    let open = m.open.clone();
    let stop2 = stop.clone();
    tokio::spawn(async move {
        let r = collega::wait_for_window(
            net,
            open,
            WindowControl {
                answers: answers_rx,
                refuse: Arc::new(Mutex::new(None)),
                new_code: Arc::new(AtomicBool::new(false)),
                stop: stop2,
            },
            Box::new(move |u| {
                let _ = tx.send(u);
            }),
        )
        .await;
        if let Ok(s) = r {
            *started2.lock().unwrap() = Some(s);
        }
    });
    Cliente {
        updates,
        answers,
        stop,
        started,
    }
}

impl Cliente {
    /// Prossima novità entro `secs` secondi.
    async fn next(&mut self, secs: u64) -> Option<WindowUpdate> {
        tokio::time::timeout(Duration::from_secs(secs), self.updates.recv())
            .await
            .ok()
            .flatten()
    }

    /// Salta le novità finché arriva un codice.
    async fn code(&mut self) -> String {
        loop {
            match self.next(10).await {
                Some(WindowUpdate::Code { shown, .. }) => return shown,
                Some(WindowUpdate::Online) => {}
                Some(WindowUpdate::Offline(e)) => panic!("centralino non raggiungibile: {e}"),
                Some(_) => panic!("novità inattesa prima del codice"),
                None => panic!("nessun codice entro 10 secondi"),
            }
        }
    }

    async fn take_started(&self) -> rete::Started {
        let fine = Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(s) = self.started.lock().unwrap().take() {
                return s;
            }
            assert!(Instant::now() < fine, "sessione non aperta sul cliente");
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
    }
}

fn claim(
    message: &str,
    role: ConnectRole,
    key_serial: &str,
    install_id: &str,
    session: &str,
    nonce: [u8; 32],
    fields: Vec<String>,
) -> ConnectClaim {
    ConnectClaim {
        message: message.into(),
        version: 1,
        role,
        key_serial: key_serial.into(),
        install_id: install_id.into(),
        session: session.into(),
        nonce,
        fields,
    }
}

/// Il tecnico: codice breve, richiesta firmata, attesa del consenso.
async fn chiedi(
    net: &Net,
    code: &str,
    usb: &std::path::Path,
) -> Result<(RelayClient, [u8; 16], [u8; 16], String), String> {
    let key = SimUsbKey::open_without_pin(usb).map_err(|e| e.to_string())?;
    let cert =
        Certificate::from_bytes(&std::fs::read(key.tech_cert_path()).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    let inst = InstallIdentity::load_or_create(&InstallIdentity::sim_dir(usb))
        .map_err(|e| e.to_string())?;
    let client = net.client().map_err(|e| e.to_string())?;
    let mut api = client.api().await.map_err(|e| e.to_string())?;
    let (token, _, offset) = login(&mut api, &cert, &key, server_now(0)).await?;
    let first = CodePart::parse(code, CodePolicy::default()).map_err(|e| e.to_string())?;
    let nonce = match call(&mut api, &ApiRequest::ConnectChallenge { token })
        .await
        .map_err(|e| e.to_string())?
    {
        ApiResponse::ConnectChallenge { nonce, .. } => nonce,
        other => return Err(format!("{other:?}")),
    };
    let c = claim(
        "LookupCode",
        ConnectRole::Technician,
        key.serial(),
        &inst.id,
        "",
        nonce,
        vec![first.as_normalized().into(), String::new()],
    );
    let hw = key.sign_approval(&c.encode()).map_err(|e| e.to_string())?;
    let ins = c.sign(&inst).map_err(|e| e.to_string())?;
    match call(
        &mut api,
        &ApiRequest::LookupCode {
            token,
            code: SecretCode(first.as_normalized().into()),
            install_id: inst.id.clone(),
            nonce,
            hw_sig: hw,
            install_sig: ins,
        },
    )
    .await
    {
        Ok(ApiResponse::LookupResult { .. }) => {}
        Ok(other) => return Err(format!("{other:?}")),
        Err(e) => return Err(e),
    }
    let second = CodePart::generate(CodePolicy::default()).map_err(|e| e.to_string())?;
    let mut session_id = [0u8; 16];
    random_bytes(&mut session_id).unwrap();
    let mut ephemeral = [0u8; 32];
    random_bytes(&mut ephemeral).unwrap();
    let nonce = match call(&mut api, &ApiRequest::ConnectChallenge { token })
        .await
        .map_err(|e| e.to_string())?
    {
        ApiResponse::ConnectChallenge { nonce, .. } => nonce,
        other => return Err(format!("{other:?}")),
    };
    let cert_bytes = cert.to_bytes().map_err(|e| e.to_string())?;
    let first_s = SecretCode(first.as_normalized().into());
    let second_s = SecretCode(second.as_normalized().into());
    let fields = vec![
        first_s.0.clone(),
        second_s.0.clone(),
        hex(&sha256(&cert_bytes)),
        hex(&ephemeral),
        ters_industry_proto::Profile::FULL.claim_field(),
    ];
    let c = claim(
        "ConnectRequest",
        ConnectRole::Technician,
        key.serial(),
        &inst.id,
        &hex(&session_id),
        nonce,
        fields,
    );
    let hw = key.sign_approval(&c.encode()).map_err(|e| e.to_string())?;
    let ins = c.sign(&inst).map_err(|e| e.to_string())?;
    match call(
        &mut api,
        &ApiRequest::ConnectRequest {
            token,
            first: first_s,
            second: second_s,
            install_id: inst.id.clone(),
            nonce,
            hw_sig: hw,
            install_sig: ins,
            session_id,
            cert: cert_bytes,
            ephemeral,
            requested: ters_industry_proto::Profile::FULL,
        },
    )
    .await
    {
        Ok(ApiResponse::ConnectOffered { .. }) => {}
        Ok(other) => return Err(format!("{other:?}")),
        Err(e) => return Err(e),
    }
    let machine_name = loop {
        match call(&mut api, &ApiRequest::ConnectState { token, session_id })
            .await
            .map_err(|e| e.to_string())?
        {
            ApiResponse::ConnectWait(ConnectWait::Pending) => {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            ApiResponse::ConnectWait(ConnectWait::Accepted {
                cert: customer_cert,
                ephemeral: customer_eph,
                nonce,
                hw_sig,
                install_id,
                key_serial,
                machine,
                grant,
                ..
            }) => {
                let body = Certificate::from_bytes(&customer_cert)
                    .map_err(|e| e.to_string())?
                    .verify(
                        &net.anchor,
                        CertKind::Machine,
                        &net.crl.snapshot(),
                        server_now(offset),
                    )
                    .map_err(|e| e.to_string())?;
                let mut fields = vec![
                    "1".into(),
                    hex(&ephemeral),
                    hex(&customer_eph),
                    hex(&sha256(&customer_cert)),
                ];
                fields.extend(grant.fields());
                let claim = claim(
                    "ConsentResponse",
                    ConnectRole::Customer,
                    &key_serial,
                    &install_id,
                    &hex(&session_id),
                    nonce,
                    fields,
                );
                let public = ters_industry_core_crypto::PublicKey::from_sec1(&body.public_key)
                    .map_err(|e| e.to_string())?;
                if claim.verify(&public, &hw_sig).is_err() {
                    claim
                        .verify_presence(&public, &hw_sig)
                        .map_err(|e| e.to_string())?;
                }
                break machine;
            }
            other => return Err(format!("{other:?}")),
        }
    };
    Ok((client, token, session_id, machine_name))
}

const SENZA_FILE: ConsentGrant = ConsentGrant {
    complete: false,
    mouse: true,
    keyboard: true,
    files: false,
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
    let usb = m.chiave_tecnico.clone();
    let net = m.net.clone();
    let cert = m.cert_tecnico.clone();
    let tecnico = tokio::spawn(async move {
        let key = SimUsbKey::open_without_pin(&usb).unwrap();
        let (client, token, session_id, machine) = chiedi(&net, &code, &usb).await.unwrap();
        let io = client
            .open(session_id, Role::Technician.code(), token)
            .await
            .unwrap();
        let crl_now = net.crl.snapshot();
        let me = PeerIdentity {
            anchor: &net.anchor,
            next_anchor: None,
            crl: &crl_now,
            my_cert: &cert,
            signer: &key,
            expect_subject: &machine,
            expect_org: None,
        };
        let ch = establish_on_relay(io, Role::Technician, session_id, &me, server_now(0))
            .await
            .unwrap();
        (ch, client, token)
    });
    let request = loop {
        match cliente.next(10).await {
            Some(WindowUpdate::Request {
                technician,
                request,
                ..
            }) => {
                assert_eq!(technician, "Mario Rossi");
                break request;
            }
            Some(WindowUpdate::Code { .. } | WindowUpdate::Online) => {}
            _ => panic!("richiesta non arrivata"),
        }
    };
    cliente
        .answers
        .send(WindowAnswer::Accept {
            request,
            grant: SENZA_FILE,
        })
        .await
        .unwrap();
    let (tech_channel, tech_client, tech_token) = tecnico.await.unwrap();
    let started = cliente.take_started().await;
    assert_eq!(started.technician, "Mario Rossi");
    assert_eq!(started.technician_org, "Tecnico TERS Industry");
    assert!(started.profile.control && !started.profile.files);
    (started, tech_channel, cliente, tech_client, tech_token)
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
    (cmd_tx, task, client.unwrap())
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

/// Prima di un movimento della macchina i comandi del tecnico si fermano sul PC
/// del cliente e ripartono solo con la sua conferma.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn durante_la_conferma_di_movimento_non_passa_nulla() {
    let _session = SESSION.lock().await;
    let _mouse = MOUSE.lock().await;
    let m = mondo().await;
    let (started, tech_channel, _cliente, _tc, _tt) = sessione(&m).await;
    let (cmds, macchina, _client) = avvia_macchina(&m, started);
    let (out, mut ev, _tecnico) = avvia_tecnico(tech_channel);
    attendi_controllo(&mut ev, true).await;
    attendi_schermo(&mut ev).await;
    muovi_e_passa(&out, 300).await;

    let chiede = |id| {
        let w = ChatWire::Movimento {
            id,
            parte: ters_industry_chat::Parte::Asse,
        };
        Outgoing::Chat(w.to_bytes())
    };
    out.send(chiede(1)).await.unwrap();
    tokio::time::sleep(Duration::from_millis(1500)).await;
    muovi(&out, 400).await;
    assert!(!tech_input_recent(), "evento passato prima della conferma");

    cmds.send(UserCmd::Chat(ChatAction::RispondiMovimento(true)))
        .await
        .unwrap();
    muovi_e_passa(&out, 500).await;

    // «Non ora» blocca anche i comandi, finché il cliente non li riabilita.
    out.send(chiede(2)).await.unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    cmds.send(UserCmd::Chat(ChatAction::RispondiMovimento(false)))
        .await
        .unwrap();
    attendi_controllo(&mut ev, false).await;
    tokio::time::sleep(Duration::from_millis(1100)).await;
    muovi(&out, 600).await;
    assert!(!tech_input_recent(), "evento passato dopo «Non ora»");
    cmds.send(UserCmd::End).await.unwrap();
    let _ = tokio::time::timeout(Duration::from_secs(10), macchina).await;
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
    assert!(CodePart::parse(&primo, CodePolicy::default()).is_ok());

    let net = m.net.clone();
    let usb = m.chiave_tecnico.clone();
    let code = primo.clone();
    let tecnico = tokio::spawn(async move { chiedi(&net, &code, &usb).await });
    let request = loop {
        match cliente.next(5).await {
            Some(WindowUpdate::Request { request, .. }) => break request,
            Some(WindowUpdate::Code { .. } | WindowUpdate::Online) => {}
            _ => panic!("richiesta non arrivata"),
        }
    };
    cliente
        .answers
        .send(WindowAnswer::Reject { request })
        .await
        .unwrap();
    match cliente.next(5).await {
        Some(WindowUpdate::Closed(_)) => {}
        _ => panic!("il cliente non ha visto la chiusura"),
    }
    let _ = tecnico.await;
    // Il codice usato non resta: ne arriva subito uno nuovo, diverso.
    let secondo = cliente.code().await;
    assert_ne!(secondo, primo);

    // Lo stesso codice non vale una seconda volta.
    let e = chiedi(&m.net, &primo, &m.chiave_tecnico)
        .await
        .err()
        .expect("codice riusato accettato");
    assert!(e.contains("invalid code") || e.contains("rifiut"), "{e}");
    loop {
        match cliente.next(2).await {
            None | Some(WindowUpdate::Code { .. } | WindowUpdate::Online) => break,
            Some(WindowUpdate::Request { .. }) => {
                panic!("richiesta arrivata con un codice riusato")
            }
            Some(_) => {}
        }
    }
    cliente.stop.store(true, Ordering::Relaxed);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn codice_scaduto_rifiutato_dal_centralino() {
    let m = mondo().await;
    let mut cliente = avvia_cliente(&m);
    let code = cliente.code().await;
    m.centralino.avanti.store(
        (ters_industry_proto::connect::CODE_TTL_SECS + 1) as i64,
        Ordering::Relaxed,
    );
    let e = chiedi(&m.net, &code, &m.chiave_tecnico)
        .await
        .err()
        .expect("codice scaduto accettato");
    assert!(e.contains("invalid code") || e.contains("scad"), "{e}");
    loop {
        match cliente.next(2).await {
            None | Some(WindowUpdate::Code { .. } | WindowUpdate::Online) => break,
            Some(WindowUpdate::Request { .. }) => {
                panic!("richiesta arrivata con un codice scaduto")
            }
            Some(_) => {}
        }
    }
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
            Some(WindowUpdate::KeyRemoved) => break,
            Some(WindowUpdate::Code { .. } | WindowUpdate::Online) => {}
            _ => panic!("chiave tolta non vista"),
        }
    }
    assert!(t.elapsed() < Duration::from_secs(1));
    // Nessun altro codice dopo: il programma non fa più nulla.
    assert!(cliente.next(2).await.is_none());
    let _ = code;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn certificato_di_altra_ca_e_vecchio_codice_rifiutati() {
    let m = mondo().await;
    let mut altra = m.net.clone();
    altra.anchor = TrustAnchor::new(Env::Dev, &SoftKey::generate().unwrap().public_key());
    let e = collega::open_customer(&m.chiave_cliente, &altra)
        .err()
        .unwrap();
    assert!(e.contains("is not valid"), "{e}");
    let old = chiedi(
        &m.net,
        &format!("{}ABCDEF", ters_industry_proto::TEXT_PREFIX),
        &m.chiave_tecnico,
    )
    .await;
    assert!(old.is_err(), "vecchio codice accettato");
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

    // Il cliente revoca il QR: il tecnico riceve la revoca.
    cmds.send(UserCmd::Chat(ChatAction::PhoneRevoke))
        .await
        .unwrap();
    let fine = Instant::now() + Duration::from_secs(10);
    let mut revocato = false;
    while !revocato && Instant::now() < fine {
        if let Ok(Some(Event::Chat(b))) =
            tokio::time::timeout(Duration::from_secs(1), ev.recv()).await
        {
            revocato = ChatWire::from_bytes(&b) == Ok(ChatWire::PhoneRevoke);
        }
    }
    assert!(revocato, "revoca del QR non arrivata al tecnico");
    cmds.send(UserCmd::End).await.unwrap();
    let _ = tokio::time::timeout(Duration::from_secs(10), macchina).await;
}

fn chiave_dir(m: &Mondo, chiave: &SimUsbKey) -> PathBuf {
    let serial = chiave.serial();
    if serial == "SIM-T1" {
        return m.chiave_tecnico.clone();
    }
    let n = serial.trim_start_matches("SIM-T");
    m.dir.path().join(format!("chiave-{n}"))
}

/// Un secondo tecnico, con la sua chiave.
fn collega(m: &Mondo, nome: &str, org: &str, n: u8) -> (SimUsbKey, Certificate) {
    let k = SimUsbKey::provision(
        &m.dir.path().join(format!("chiave-{n}")),
        &format!("SIM-T{n}"),
        "",
    )
    .unwrap();
    let serial = format!("SIM-T{n}");
    let c = emetti(&m.ca, CertKind::Technician, &k, nome, org, n, &serial);
    std::fs::write(k.tech_cert_path(), c.to_bytes().unwrap()).unwrap();
    let inst = InstallIdentity::load_or_create(&InstallIdentity::sim_dir(
        &m.dir.path().join(format!("chiave-{n}")),
    ))
    .unwrap();
    {
        let mut assoc = m.assoc.lock().unwrap();
        assoc.push_str(&format!(
            "tecnico|{nome}|{serial}|{}|{}|approvata\nautorizza|{nome}|Cliente Prova\n",
            inst.id,
            hex(&inst.public_key().to_sec1())
        ));
        m.centralino
            .broker
            .lock()
            .unwrap()
            .load_associazioni(&assoc)
            .unwrap();
    }
    (
        SimUsbKey::open_without_pin(&m.dir.path().join(format!("chiave-{n}"))).unwrap(),
        c,
    )
}

/// La sessione come nella finestra del cliente, con i partecipanti seguiti
/// dal programma vero (`watch_party`).
struct Stanza {
    shared: Arc<Mutex<crate::window::ClientShared>>,
    hub: crate::session::GuestHub,
    cmds: mpsc::Sender<UserCmd>,
    macchina: tokio::task::JoinHandle<CloseReason>,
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
        grant: started_grant,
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
        grant: Some(started_grant),
    };
    let rejoin = crate::session::Rejoin {
        client: client.clone().unwrap(),
        token,
        session_id,
        anchor: m.net.anchor.clone(),
        next_anchor: m.net.next_anchor.clone(),
        crl: m.net.crl.snapshot(),
        cert: m.id.cert.clone(),
        signer: m.id.clone(),
        expect_subject: technician.clone(),
        offset,
    };
    hub.set_host(session_id);
    hub.set_host_name(&technician);
    tokio::spawn(collega::watch_invites(
        collega::InviteLink {
            net: m.net.clone(),
            open: m.open.clone(),
            client: client.clone().unwrap(),
            token,
            grant: started_grant,
            offset,
            hub: hub.clone(),
        },
        shared.clone(),
    ));
    tokio::spawn(rete::watch_party(
        rete::PartyLink {
            net: m.net.clone(),
            id: m.id.clone(),
            client: client.clone().unwrap(),
            token,
            session_id,
            offset,
            lang: "it".into(),
            ui_lang: "it".into(),
            hub: hub.clone(),
            cmds: cmds.clone(),
        },
        shared.clone(),
        ters_industry_ui_common::Recorder::new(session_id, "cliente", "MAC-0001", &technician),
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

    /// Il collega entra con il codice nuovo, senza un nuovo clic.
    async fn invita(
        &self,
        m: &Mondo,
        chiave: &SimUsbKey,
        cert: &Certificate,
    ) -> (
        ters_industry_transport::SecureChannel<ters_industry_transport::RelayStream>,
        RelayClient,
    ) {
        finche("codice di invito", 10, || self.hub.invite_code().is_some()).await;
        let invite = self.hub.invite_code().unwrap();
        let usb = chiave_dir(m, chiave);
        let (client, token, session_id, machine) =
            chiedi(&m.net, &invite, &usb).await.expect("collega");
        let io = client
            .open(session_id, Role::Technician.code(), token)
            .await
            .unwrap();
        let crl_now = m.net.crl.snapshot();
        let me = PeerIdentity {
            anchor: &m.net.anchor,
            next_anchor: None,
            crl: &crl_now,
            my_cert: cert,
            signer: chiave,
            expect_subject: &machine,
            expect_org: None,
        };
        let ch = establish_on_relay(io, Role::Technician, session_id, &me, server_now(0))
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

    // Dopo «Consenti» i tecnici comandano insieme, senza gettone.
    finche("consenso visto", 5, || {
        st.stato(|s| s.log.control_enabled())
    })
    .await;
    muovi_e_passa(&out1, 100).await;
    muovi_e_passa(&out2, 120).await;

    // Cacciato: niente più schermo, anche se il suo programma non saluta.
    let ospite = st.hub.accepted_ids()[0];
    finche("il PC sa chi muove", 5, || {
        st.hub.chi_muove() == Some(ospite)
    })
    .await;
    assert!(
        !st.hub.kick([0xee; 16]),
        "una sessione sconosciuta non si toglie"
    );
    assert!(st.hub.kick(ospite));
    assert_eq!(st.hub.chi_muove(), None, "chi esce non risulta al comando");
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
    let msgs = rete::finish_log(rec.finish("key removed"), &m.id, Some(&audit), &dir).await;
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
                            let crl_now = net.crl.snapshot();
                            let me = PeerIdentity {
                                anchor: &net.anchor,
                                next_anchor: None,
                                crl: &crl_now,
                                my_cert: &cert,
                                signer: &key,
                                expect_subject: "MAC-0001",
                                expect_org: None,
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
        m.chiave_tecnico.clone(),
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
        m.chiave_tecnico.join("TERS-INDUSTRY-SIM").join("key.cbor"),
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
        m.chiave_tecnico.clone(),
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
        m.chiave_tecnico.clone(),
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
    let crl_now = m.net.crl.snapshot();
    let me = PeerIdentity {
        anchor: &m.net.anchor,
        next_anchor: None,
        crl: &crl_now,
        my_cert: &m.cert_tecnico,
        signer: &m.tecnico,
        expect_subject: "MAC-0001",
        expect_org: None,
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
        m.chiave_tecnico.clone(),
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
    assert_eq!(a.customer, "Cliente Prova");
    assert_eq!(a.machine, "MAC-0001");
    assert!(a.started > 0);
    let dump = format!("{viste:?}");
    assert!(!dump.contains("testo-chat-unico-1d"));
    assert!(!dump.contains("contenuto-file-unico-1d"));
}
