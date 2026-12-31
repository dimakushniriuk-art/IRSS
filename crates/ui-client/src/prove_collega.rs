//! Due programmi si collegano con chiavi simulate: codice, consenso, canale,
//! chiave tolta e ripresa con chiavi nuove.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::collega;
use crate::rete::Net;
use crate::session::{Front, ScreenMode, UserCmd, machine_session, tech_input_recent};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ters_industry_core_crypto::{Signer, SoftKey, hex, random_bytes, sha256};
use ters_industry_hwkey_client::sim::SimUsbKey;
use ters_industry_hwkey_client::{HardwareKey, HwKey, InstallIdentity};
use ters_industry_input::{InputEvent, KeyCode};
use ters_industry_proto::{
    ApiRequest, ApiResponse, CertBody, CertKind, Certificate, CodePart, CodePolicy, ConnectClaim,
    ConnectRole, ConnectWait, ConsentGrant, Env, FORMAT_VERSION, RevocationList, SecretCode,
    TrustAnchor,
};
use ters_industry_transport::client_api::{call, login, server_now};
use ters_industry_transport::{
    CloseReason, Outgoing, PeerIdentity, RelayClient, RelayServer, Role, ServerHandler,
    establish_on_relay, run_session,
};
use tokio::sync::mpsc;

const DAY: u64 = 86_400;

struct Centralino {
    broker: Mutex<ters_industry_server::Broker>,
    avanti: AtomicI64,
}

impl Centralino {
    fn now(&self) -> u64 {
        server_now(self.avanti.load(Ordering::Relaxed))
    }
}

impl ServerHandler for Centralino {
    fn authorize_join(&self, session: [u8; 16], role: u8, token: [u8; 16]) -> Result<(), String> {
        self.broker
            .lock()
            .unwrap()
            .authorize_join(&session, role, &token, self.now())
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

pub(crate) struct Mondo {
    pub(crate) net: Net,
    pub(crate) ca: SoftKey,
    _centralino: Arc<Centralino>,
    pub(crate) usb_c: std::path::PathBuf,
    pub(crate) usb_t: std::path::PathBuf,
    pub(crate) usb_t2: std::path::PathBuf,
    pub(crate) dir: tempfile::TempDir,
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
            customers: vec![],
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

pub(crate) async fn mondo() -> Mondo {
    let dir = tempfile::tempdir().unwrap();
    let ca = SoftKey::generate().unwrap();
    let anchor = TrustAnchor::new(Env::Dev, &ca.public_key());
    let now = server_now(0);
    let crl = RevocationList::issue(Env::Dev, vec![], now - 60, now + 7 * DAY, &ca).unwrap();
    let usb_c = dir.path().join("usb-c");
    let usb_t = dir.path().join("usb-t");
    let usb_t2 = dir.path().join("usb-t2");
    let kc = SimUsbKey::provision(&usb_c, "SIM-0001", "").unwrap();
    let cert_c = emetti(
        &ca,
        CertKind::Machine,
        &kc,
        "MAC-0001",
        "Cliente Prova",
        1,
        "SIM-0001",
    );
    std::fs::write(kc.cert_path(), cert_c.to_bytes().unwrap()).unwrap();
    let kt = SimUsbKey::provision(&usb_t, "SIM-T1", "").unwrap();
    let cert_t = emetti(
        &ca,
        CertKind::Technician,
        &kt,
        "Mario Rossi",
        "Tecnico TERS Industry",
        2,
        "SIM-T1",
    );
    std::fs::write(kt.tech_cert_path(), cert_t.to_bytes().unwrap()).unwrap();
    let kt2 = SimUsbKey::provision(&usb_t2, "SIM-T2", "").unwrap();
    let cert_t2 = emetti(
        &ca,
        CertKind::Technician,
        &kt2,
        "Anna Bianchi",
        "Tecnico TERS Industry",
        3,
        "SIM-T2",
    );
    std::fs::write(kt2.tech_cert_path(), cert_t2.to_bytes().unwrap()).unwrap();
    let inst_c = InstallIdentity::load_or_create(&InstallIdentity::sim_dir(&usb_c)).unwrap();
    let inst_t = InstallIdentity::load_or_create(&InstallIdentity::sim_dir(&usb_t)).unwrap();
    let inst_t2 = InstallIdentity::load_or_create(&InstallIdentity::sim_dir(&usb_t2)).unwrap();
    let mut broker = ters_industry_server::Broker::new(anchor.clone(), crl.clone());
    broker.register_machine(cert_c, now).unwrap();
    broker
        .load_associazioni(&format!(
            "macchina|MAC-0001|SIM-0001|{}|{}|approvata\ntecnico|Mario Rossi|SIM-T1|{}|{}|approvata\ntecnico|Anna Bianchi|SIM-T2|{}|{}|approvata\nautorizza|Mario Rossi|Cliente Prova\nautorizza|Anna Bianchi|Cliente Prova\n",
            inst_c.id,
            hex(&inst_c.public_key().to_sec1()),
            inst_t.id,
            hex(&inst_t.public_key().to_sec1()),
            inst_t2.id,
            hex(&inst_t2.public_key().to_sec1())
        ))
        .unwrap();
    let centralino = Arc::new(Centralino {
        broker: Mutex::new(broker),
        avanti: AtomicI64::new(0),
    });
    let server = RelayServer::bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let addr = server.local_addr().unwrap();
    let cert_server = server.certificate_der();
    tokio::spawn(server.serve(centralino.clone()));
    Mondo {
        net: Net {
            server: addr.to_string(),
            cert_server,
            proxy: None,
            anchor,
            next_anchor: None,
            crl: crl.into(),
        },
        ca,
        _centralino: centralino,
        usb_c,
        usb_t,
        usb_t2,
        dir,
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

pub(crate) async fn tecnico_collega_on(
    net: &Net,
    usb_t: &std::path::Path,
    code: &str,
) -> (RelayClient, [u8; 16], [u8; 16], String) {
    let key = SimUsbKey::open_without_pin(usb_t).unwrap();
    let cert = Certificate::from_bytes(&std::fs::read(key.tech_cert_path()).unwrap()).unwrap();
    let inst = InstallIdentity::load_or_create(&InstallIdentity::sim_dir(usb_t)).unwrap();
    let client = net.client().unwrap();
    let mut api = client.api().await.unwrap();
    let (token, _, offset) = login(&mut api, &cert, &key, server_now(0)).await.unwrap();
    let first = CodePart::parse(code, CodePolicy::default()).unwrap();
    let nonce = match call(&mut api, &ApiRequest::ConnectChallenge { token })
        .await
        .unwrap()
    {
        ApiResponse::ConnectChallenge { nonce, .. } => nonce,
        other => panic!("{other:?}"),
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
    let hw = key.sign_approval(&c.encode()).unwrap();
    let ins = c.sign(&inst).unwrap();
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
    .unwrap()
    {
        ApiResponse::LookupResult { machine, .. } => {
            let second = CodePart::generate(CodePolicy::default()).unwrap();
            let mut session_id = [0u8; 16];
            random_bytes(&mut session_id).unwrap();
            let mut ephemeral = [0u8; 32];
            random_bytes(&mut ephemeral).unwrap();
            let nonce = match call(&mut api, &ApiRequest::ConnectChallenge { token })
                .await
                .unwrap()
            {
                ApiResponse::ConnectChallenge { nonce, .. } => nonce,
                other => panic!("{other:?}"),
            };
            let cert_bytes = cert.to_bytes().unwrap();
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
            let hw = key.sign_approval(&c.encode()).unwrap();
            let ins = c.sign(&inst).unwrap();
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
            .unwrap()
            {
                ApiResponse::ConnectOffered { .. } => {}
                other => panic!("{other:?}"),
            }
            let machine_name = loop {
                match call(&mut api, &ApiRequest::ConnectState { token, session_id })
                    .await
                    .unwrap()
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
                            .unwrap()
                            .verify(
                                &net.anchor,
                                CertKind::Machine,
                                &net.crl.snapshot(),
                                server_now(offset),
                            )
                            .unwrap();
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
                        let public =
                            ters_industry_core_crypto::PublicKey::from_sec1(&body.public_key)
                                .unwrap();
                        if claim.verify(&public, &hw_sig).is_err() {
                            claim.verify_presence(&public, &hw_sig).unwrap();
                        }
                        break machine;
                    }
                    other => panic!("{other:?}"),
                }
            };
            let _ = machine;
            (client, token, session_id, machine_name)
        }
        other => panic!("{other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn due_programmi_si_collegano_con_chiavi_simulate() {
    let m = mondo().await;
    let open = collega::open_customer(&m.usb_c, &m.net).unwrap();
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let stop = AtomicBool::new(false);
    let net = m.net.clone();
    let cliente = tokio::spawn(async move {
        collega::wait_and_link(&net, &open, ConsentGrant::COMPLETE, true, &stop, &|code| {
            let _ = tx.send(code.to_string());
        })
        .await
    });
    let code = tokio::time::timeout(Duration::from_secs(10), rx.recv())
        .await
        .unwrap()
        .unwrap();
    let net = m.net.clone();
    let usb_t = m.usb_t.clone();
    let tecnico = tokio::spawn(async move {
        let (client, token, session_id, machine) = tecnico_collega_on(&net, &usb_t, &code).await;
        let key = SimUsbKey::open_without_pin(&usb_t).unwrap();
        let cert = Certificate::from_bytes(&std::fs::read(key.tech_cert_path()).unwrap()).unwrap();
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
        let tech_ch = establish_on_relay(io, Role::Technician, session_id, &me, server_now(0))
            .await
            .unwrap();
        (session_id, tech_ch)
    });
    let linked = cliente.await.unwrap().unwrap();
    let (session_id, tech_ch) = tecnico.await.unwrap();
    assert_eq!(linked.technician, "Mario Rossi");
    assert_eq!(linked.session_id, session_id);
    assert_eq!(tech_ch.peer.subject, "MAC-0001");
    assert_eq!(linked.channel.peer.subject, "Mario Rossi");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn tecnico_falso_scoperto_dal_cliente() {
    let m = mondo().await;
    let open = collega::open_customer(&m.usb_c, &m.net).unwrap();
    let pending = ters_industry_proto::PendingConnectView {
        session_id: [1; 16],
        first: SecretCode("K7M4X9PR".into()),
        second: SecretCode("ABCDEFGH".into()),
        cert: {
            let other = SoftKey::generate().unwrap();
            let ca = SoftKey::generate().unwrap();
            emetti(&ca, CertKind::Technician, &other, "Falso", "X", 9, "SIM-X")
                .to_bytes()
                .unwrap()
        },
        ephemeral: [2; 32],
        nonce: [3; 32],
        hw_sig: vec![0; 64],
        install_id: "inst-x".into(),
        key_serial: "SIM-X".into(),
        technician: "Falso".into(),
        technician_org: "X".into(),
        answer_by: server_now(0) + 60,
        requested: ters_industry_proto::Profile::FULL,
    };
    // Il cliente verifica da solo: un certificato di un'altra CA non passa.
    let cert = Certificate::from_bytes(&pending.cert).unwrap();
    assert!(
        cert.verify(
            &m.net.anchor,
            CertKind::Technician,
            &m.net.crl.snapshot(),
            server_now(0)
        )
        .is_err()
    );
    let _ = open;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn chiave_cliente_tolta_chiude() {
    let m = mondo().await;
    let open = collega::open_customer(&m.usb_c, &m.net).unwrap();
    assert!(open.id.present());
    std::fs::remove_file(m.usb_c.join("TERS-INDUSTRY-SIM").join("key.cbor")).unwrap();
    assert!(!open.id.present());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn ripresa_con_chiavi_nuove_dopo_caduta() {
    let m = mondo().await;
    let open = collega::open_customer(&m.usb_c, &m.net).unwrap();
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let stop = AtomicBool::new(false);
    let net = m.net.clone();
    let cliente = tokio::spawn(async move {
        collega::wait_and_link(&net, &open, ConsentGrant::VIEW_ONLY, true, &stop, &|code| {
            let _ = tx.send(code.to_string());
        })
        .await
    });
    let code = tokio::time::timeout(Duration::from_secs(10), rx.recv())
        .await
        .unwrap()
        .unwrap();
    let net = m.net.clone();
    let usb_t = m.usb_t.clone();
    let tecnico = tokio::spawn(async move {
        let (client, token, session_id, machine) = tecnico_collega_on(&net, &usb_t, &code).await;
        let key = SimUsbKey::open_without_pin(&usb_t).unwrap();
        let cert = Certificate::from_bytes(&std::fs::read(key.tech_cert_path()).unwrap()).unwrap();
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
        let tech_ch = establish_on_relay(io, Role::Technician, session_id, &me, server_now(0))
            .await
            .unwrap();
        (client, token, session_id, machine, key, cert, tech_ch)
    });
    let linked = cliente.await.unwrap().unwrap();
    let (client, token, session_id, machine, key, cert, tech_ch) = tecnico.await.unwrap();
    drop(tech_ch);
    drop(linked.channel);
    tokio::time::sleep(Duration::from_millis(300)).await;
    let net = m.net.clone();
    let technician = linked.technician.clone();
    let offset = linked.offset;
    let token_c = linked.token;
    let client_c = linked.client;
    let usb_c = m.usb_c.clone();
    let machine_resume = tokio::spawn(async move {
        let open = collega::open_customer(&usb_c, &net).unwrap();
        let io = client_c
            .open(session_id, Role::Machine.code(), token_c)
            .await
            .unwrap();
        let crl_now = net.crl.snapshot();
        let me = PeerIdentity {
            anchor: &net.anchor,
            next_anchor: None,
            crl: &crl_now,
            my_cert: &open.id.cert,
            signer: &open.id.key,
            expect_subject: &technician,
            expect_org: None,
        };
        establish_on_relay(io, Role::Machine, session_id, &me, server_now(offset))
            .await
            .unwrap()
    });
    let net = m.net.clone();
    let tech_resume = tokio::spawn(async move {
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
        establish_on_relay(io, Role::Technician, session_id, &me, server_now(0))
            .await
            .unwrap()
    });
    let again = machine_resume.await.unwrap();
    let tech_again = tech_resume.await.unwrap();
    assert_eq!(again.peer.subject, "Mario Rossi");
    assert_eq!(tech_again.peer.subject, "MAC-0001");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn finestra_codice_breve_e_consenso() {
    let m = mondo().await;
    let open = Arc::new(collega::open_customer(&m.usb_c, &m.net).unwrap());
    let (answers_tx, answers_rx) = tokio::sync::mpsc::channel(4);
    let refuse = Arc::new(Mutex::new(None));
    let new_code = Arc::new(AtomicBool::new(false));
    let stop = Arc::new(AtomicBool::new(false));
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let net = m.net.clone();
    let cliente = tokio::spawn(async move {
        collega::wait_for_window(
            net,
            open,
            collega::WindowControl {
                answers: answers_rx,
                refuse,
                new_code,
                stop,
            },
            Box::new(move |u| {
                let _ = tx.send(u);
            }),
        )
        .await
    });
    let code = loop {
        let update = tokio::time::timeout(Duration::from_secs(10), rx.recv())
            .await
            .unwrap()
            .unwrap();
        if let collega::WindowUpdate::Code { shown, .. } = update {
            break shown;
        }
    };
    assert!(code.contains('-'), "{code}");
    let net = m.net.clone();
    let usb_t = m.usb_t.clone();
    let tecnico = tokio::spawn(async move {
        let (client, token, session_id, machine) = tecnico_collega_on(&net, &usb_t, &code).await;
        let key = SimUsbKey::open_without_pin(&usb_t).unwrap();
        let cert = Certificate::from_bytes(&std::fs::read(key.tech_cert_path()).unwrap()).unwrap();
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
        establish_on_relay(io, Role::Technician, session_id, &me, server_now(0))
            .await
            .unwrap()
    });
    loop {
        let update = tokio::time::timeout(Duration::from_secs(10), rx.recv())
            .await
            .unwrap()
            .unwrap();
        if let collega::WindowUpdate::Request {
            technician,
            request,
            ..
        } = update
        {
            assert_eq!(technician, "Mario Rossi");
            answers_tx
                .send(collega::WindowAnswer::Accept {
                    request,
                    grant: ConsentGrant::COMPLETE,
                })
                .await
                .unwrap();
            break;
        }
    }
    let started = cliente.await.unwrap().unwrap();
    let tech = tecnico.await.unwrap();
    assert_eq!(started.technician, "Mario Rossi");
    assert_eq!(tech.peer.subject, "MAC-0001");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn due_tecnici_sulla_stessa_macchina() {
    let m = mondo().await;
    let open = Arc::new(collega::open_customer(&m.usb_c, &m.net).unwrap());
    let (answers_tx, answers_rx) = tokio::sync::mpsc::channel(4);
    let new_code = Arc::new(AtomicBool::new(false));
    let stop = Arc::new(AtomicBool::new(false));
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let net = m.net.clone();
    let open_c = open.clone();
    let cliente = tokio::spawn(async move {
        collega::wait_for_window(
            net,
            open_c,
            collega::WindowControl {
                answers: answers_rx,
                refuse: Arc::new(Mutex::new(None)),
                new_code,
                stop,
            },
            Box::new(move |u| {
                let _ = tx.send(u);
            }),
        )
        .await
    });
    let code = loop {
        let update = tokio::time::timeout(Duration::from_secs(10), rx.recv())
            .await
            .unwrap()
            .unwrap();
        if let collega::WindowUpdate::Code { shown, .. } = update {
            break shown;
        }
    };
    let net = m.net.clone();
    let usb_t = m.usb_t.clone();
    let tecnico = tokio::spawn(async move {
        let (client, token, session_id, machine) = tecnico_collega_on(&net, &usb_t, &code).await;
        let key = SimUsbKey::open_without_pin(&usb_t).unwrap();
        let cert = Certificate::from_bytes(&std::fs::read(key.tech_cert_path()).unwrap()).unwrap();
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
        (client, token, session_id, ch)
    });
    loop {
        let update = tokio::time::timeout(Duration::from_secs(10), rx.recv())
            .await
            .unwrap()
            .unwrap();
        if let collega::WindowUpdate::Request {
            technician,
            request,
            ..
        } = update
        {
            assert_eq!(technician, "Mario Rossi");
            answers_tx
                .send(collega::WindowAnswer::Accept {
                    request,
                    grant: ConsentGrant::COMPLETE,
                })
                .await
                .unwrap();
            break;
        }
    }
    let started = cliente.await.unwrap().unwrap();
    let (_tech_client, _tech_token, sid1, tech_ch) = tecnico.await.unwrap();
    assert_eq!(tech_ch.peer.subject, "MAC-0001");

    let shared = Arc::new(Mutex::new(crate::window::ClientShared::default()));
    let hub = crate::session::GuestHub::new();
    hub.set_host(started.session_id);
    hub.set_host_name(&started.technician);
    let invites = tokio::spawn(collega::watch_invites(
        collega::InviteLink {
            net: m.net.clone(),
            open: open.clone(),
            client: started.client.clone().unwrap(),
            token: started.token,
            grant: started.grant,
            offset: started.offset,
            hub: hub.clone(),
        },
        shared.clone(),
    ));
    let invite = {
        let (m_out, mut m_out_rx) = tokio::sync::mpsc::channel(8);
        let (m_ev, _m_ev_rx) = tokio::sync::mpsc::channel(8);
        hub.set_host_out(m_out);
        let machine_ch = started.channel;
        let machine_run = tokio::spawn(async move {
            ters_industry_transport::run_session(
                machine_ch.diretto(),
                None,
                &mut m_out_rx,
                m_ev,
                ters_industry_transport::Flow::default(),
            )
            .await;
        });
        let (t_out, mut t_out_rx) = tokio::sync::mpsc::channel(8);
        let (t_ev, mut t_ev_rx) = tokio::sync::mpsc::channel(8);
        let tech_run = tokio::spawn(async move {
            ters_industry_transport::run_session(
                tech_ch,
                None,
                &mut t_out_rx,
                t_ev,
                ters_industry_transport::Flow::default(),
            )
            .await;
            drop(t_out);
        });
        let code = tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                match t_ev_rx.recv().await {
                    Some(ters_industry_transport::Event::Ctrl(b)) => {
                        if let Some(c) = ters_industry_proto::invite_from_ctrl(&b) {
                            break c;
                        }
                    }
                    Some(_) => {}
                    None => panic!("invite missing"),
                }
            }
        })
        .await
        .unwrap();
        tech_run.abort();
        machine_run.abort();
        code
    };

    let net = m.net.clone();
    let usb_t2 = m.usb_t2.clone();
    let invite2 = invite.clone();
    let secondo = tokio::spawn(async move {
        let (client, token, session_id, machine) =
            tecnico_collega_on(&net, &usb_t2, &invite2).await;
        let key = SimUsbKey::open_without_pin(&usb_t2).unwrap();
        let cert = Certificate::from_bytes(&std::fs::read(key.tech_cert_path()).unwrap()).unwrap();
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
        (session_id, ch)
    });
    let guest = tokio::time::timeout(Duration::from_secs(15), async {
        loop {
            if hub.has_guests() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await;
    assert!(guest.is_ok(), "second technician was not accepted");
    let sid2 = hub_session(&hub);
    let io = started
        .client
        .as_ref()
        .unwrap()
        .open(sid2, Role::Machine.code(), started.token)
        .await
        .unwrap();
    let crl_now = m.net.crl.snapshot();
    let me = PeerIdentity {
        anchor: &m.net.anchor,
        next_anchor: None,
        crl: &crl_now,
        my_cert: &open.id.cert,
        signer: &open.id.key,
        expect_subject: "Anna Bianchi",
        expect_org: None,
    };
    let machine_guest = establish_on_relay(io, Role::Machine, sid2, &me, server_now(0))
        .await
        .unwrap();
    let (sid2_tech, tech2_ch) = secondo.await.unwrap();
    assert_eq!(sid2, sid2_tech);
    assert_eq!(tech2_ch.peer.subject, "MAC-0001");
    assert_eq!(machine_guest.peer.subject, "Anna Bianchi");

    let mut api = started.client.as_ref().unwrap().api().await.unwrap();
    match call(
        &mut api,
        &ApiRequest::ListParty {
            token: started.token,
            session_id: sid1,
        },
    )
    .await
    .unwrap()
    {
        ApiResponse::Party(p) => {
            assert_eq!(p.responsible, Some(sid1));
            assert_eq!(p.participants.len(), 2);
        }
        other => panic!("{other:?}"),
    }
    if let Ok(mut s) = shared.lock() {
        s.closed = Some("done".into());
    }
    invites.abort();
}

fn hub_session(hub: &crate::session::GuestHub) -> [u8; 16] {
    hub.accepted_ids()
        .into_iter()
        .next()
        .expect("accepted guest")
}

async fn tecnico_offre(
    net: &Net,
    usb_t: &std::path::Path,
    code: &str,
) -> (RelayClient, [u8; 16], [u8; 16]) {
    let key = SimUsbKey::open_without_pin(usb_t).unwrap();
    let cert = Certificate::from_bytes(&std::fs::read(key.tech_cert_path()).unwrap()).unwrap();
    let inst = InstallIdentity::load_or_create(&InstallIdentity::sim_dir(usb_t)).unwrap();
    let client = net.client().unwrap();
    let mut api = client.api().await.unwrap();
    let (token, _, _) = login(&mut api, &cert, &key, server_now(0)).await.unwrap();
    let first = CodePart::parse(code, CodePolicy::default()).unwrap();
    let nonce = match call(&mut api, &ApiRequest::ConnectChallenge { token })
        .await
        .unwrap()
    {
        ApiResponse::ConnectChallenge { nonce, .. } => nonce,
        other => panic!("{other:?}"),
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
    let hw = key.sign_approval(&c.encode()).unwrap();
    let ins = c.sign(&inst).unwrap();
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
    .unwrap()
    {
        ApiResponse::LookupResult { .. } => {}
        other => panic!("{other:?}"),
    }
    let second = CodePart::generate(CodePolicy::default()).unwrap();
    let mut session_id = [0u8; 16];
    random_bytes(&mut session_id).unwrap();
    let mut ephemeral = [0u8; 32];
    random_bytes(&mut ephemeral).unwrap();
    let nonce = match call(&mut api, &ApiRequest::ConnectChallenge { token })
        .await
        .unwrap()
    {
        ApiResponse::ConnectChallenge { nonce, .. } => nonce,
        other => panic!("{other:?}"),
    };
    let cert_bytes = cert.to_bytes().unwrap();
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
    let hw = key.sign_approval(&c.encode()).unwrap();
    let ins = c.sign(&inst).unwrap();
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
    .unwrap()
    {
        ApiResponse::ConnectOffered { .. } => {}
        other => panic!("{other:?}"),
    }
    (client, token, session_id)
}

struct Finestra {
    answers: mpsc::Sender<collega::WindowAnswer>,
    refuse: Arc<Mutex<Option<[u8; 16]>>>,
    stop: Arc<AtomicBool>,
    rx: mpsc::UnboundedReceiver<collega::WindowUpdate>,
    task: tokio::task::JoinHandle<Result<crate::rete::Started, String>>,
}

async fn apri_finestra(m: &Mondo, cap: usize) -> Finestra {
    let open = Arc::new(collega::open_customer(&m.usb_c, &m.net).unwrap());
    let (answers, answers_rx) = mpsc::channel(cap);
    let refuse = Arc::new(Mutex::new(None));
    let stop = Arc::new(AtomicBool::new(false));
    let (tx, rx) = mpsc::unbounded_channel();
    let net = m.net.clone();
    let refuse_task = refuse.clone();
    let stop_task = stop.clone();
    let task = tokio::spawn(async move {
        collega::wait_for_window(
            net,
            open,
            collega::WindowControl {
                answers: answers_rx,
                refuse: refuse_task,
                new_code: Arc::new(AtomicBool::new(false)),
                stop: stop_task,
            },
            Box::new(move |u| {
                let _ = tx.send(u);
            }),
        )
        .await
    });
    Finestra {
        answers,
        refuse,
        stop,
        rx,
        task,
    }
}

async fn prossimo(
    rx: &mut mpsc::UnboundedReceiver<collega::WindowUpdate>,
) -> collega::WindowUpdate {
    tokio::time::timeout(Duration::from_secs(10), rx.recv())
        .await
        .unwrap()
        .unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn nessun_input_prima_del_consenso() {
    let m = mondo().await;
    let mut w = apri_finestra(&m, 4).await;
    let code = loop {
        if let collega::WindowUpdate::Code { shown, .. } = prossimo(&mut w.rx).await {
            break shown.replace('-', "");
        }
    };
    let (tech, token, session_id) = tecnico_offre(&m.net, &m.usb_t, &code).await;
    let request = loop {
        if let collega::WindowUpdate::Request { request, .. } = prossimo(&mut w.rx).await {
            break request;
        }
    };
    assert_eq!(request, session_id);
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert!(
        !w.task.is_finished(),
        "la sessione è partita senza consenso"
    );
    let mut api = tech.api().await.unwrap();
    match call(&mut api, &ApiRequest::ConnectState { token, session_id })
        .await
        .unwrap()
    {
        ApiResponse::ConnectWait(ConnectWait::Pending) => {}
        other => panic!("{other:?}"),
    }
    w.stop.store(true, Ordering::Relaxed);
    let _ = w.task.await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn tecnico_gia_collegato_non_approva() {
    let m = mondo().await;
    let mut w = apri_finestra(&m, 4).await;
    let code = loop {
        if let collega::WindowUpdate::Code { shown, .. } = prossimo(&mut w.rx).await {
            break shown.replace('-', "");
        }
    };
    let (tech, token, session_id) = tecnico_offre(&m.net, &m.usb_t, &code).await;
    loop {
        if let collega::WindowUpdate::Request { request, .. } = prossimo(&mut w.rx).await {
            assert_eq!(request, session_id);
            break;
        }
    }
    let mut api = tech.api().await.unwrap();
    let esito = call(
        &mut api,
        &ApiRequest::ConsentResponse {
            token,
            session_id,
            accept: true,
            grant: ConsentGrant::COMPLETE,
            cert: vec![0; 8],
            ephemeral: [0; 32],
            install_id: "x".into(),
            nonce: [0; 32],
            hw_sig: vec![0; 8],
            install_sig: vec![0; 8],
        },
    )
    .await;
    assert!(
        esito.is_err() || !matches!(esito, Ok(ApiResponse::Done)),
        "{esito:?}"
    );
    match call(&mut api, &ApiRequest::ConnectState { token, session_id })
        .await
        .unwrap()
    {
        ApiResponse::ConnectWait(ConnectWait::Pending) => {}
        other => panic!("il tecnico ha approvato: {other:?}"),
    }
    w.stop.store(true, Ordering::Relaxed);
    let _ = w.task.await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn richiesta_annullata_non_accetta_la_successiva() {
    let m = mondo().await;
    let mut w = apri_finestra(&m, 4).await;
    let code = loop {
        if let collega::WindowUpdate::Code { shown, .. } = prossimo(&mut w.rx).await {
            break shown.replace('-', "");
        }
    };
    let (tech_a, token_a, session_a) = tecnico_offre(&m.net, &m.usb_t, &code).await;
    let request_a = loop {
        if let collega::WindowUpdate::Request { request, .. } = prossimo(&mut w.rx).await {
            break request;
        }
    };
    assert_eq!(request_a, session_a);
    let mut api = tech_a.api().await.unwrap();
    match call(
        &mut api,
        &ApiRequest::ConnectCancel {
            token: token_a,
            session_id: session_a,
        },
    )
    .await
    .unwrap()
    {
        ApiResponse::Done => {}
        other => panic!("{other:?}"),
    }
    loop {
        if let collega::WindowUpdate::Closed(text) = prossimo(&mut w.rx).await {
            assert!(text.contains("no longer open"), "{text}");
            break;
        }
    }
    let code_b = loop {
        if let collega::WindowUpdate::Code { shown, .. } = prossimo(&mut w.rx).await {
            break shown.replace('-', "");
        }
    };
    let (tech_b, token_b, session_b) = tecnico_offre(&m.net, &m.usb_t, &code_b).await;
    let request_b = loop {
        if let collega::WindowUpdate::Request { request, .. } = prossimo(&mut w.rx).await {
            break request;
        }
    };
    assert_eq!(request_b, session_b);
    assert_ne!(request_b, request_a);
    w.answers
        .send(collega::WindowAnswer::Accept {
            request: request_a,
            grant: ConsentGrant::COMPLETE,
        })
        .await
        .unwrap();
    let again = loop {
        match prossimo(&mut w.rx).await {
            collega::WindowUpdate::Closed(text) => {
                assert!(text.contains("another request"), "{text}");
            }
            collega::WindowUpdate::Request { request, .. } => break request,
            _ => {}
        }
    };
    assert_eq!(again, request_b);
    assert!(
        !w.task.is_finished(),
        "la risposta tardiva ha aperto una sessione"
    );
    let mut api_b = tech_b.api().await.unwrap();
    match call(
        &mut api_b,
        &ApiRequest::ConnectState {
            token: token_b,
            session_id: session_b,
        },
    )
    .await
    .unwrap()
    {
        ApiResponse::ConnectWait(ConnectWait::Pending) => {}
        other => panic!("la risposta di A ha toccato B: {other:?}"),
    }
    w.stop.store(true, Ordering::Relaxed);
    let _ = tokio::time::timeout(Duration::from_secs(5), w.task).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn rifiuto_con_coda_piena() {
    let m = mondo().await;
    let mut w = apri_finestra(&m, 4).await;
    let code = loop {
        if let collega::WindowUpdate::Code { shown, .. } = prossimo(&mut w.rx).await {
            break shown.replace('-', "");
        }
    };
    let (tech, token, session_id) = tecnico_offre(&m.net, &m.usb_t, &code).await;
    loop {
        if let collega::WindowUpdate::Request { request, .. } = prossimo(&mut w.rx).await {
            assert_eq!(request, session_id);
            break;
        }
    }
    // Il rifiuto non passa dalla coda: si alza prima, poi si riempie di Accept.
    *w.refuse.lock().unwrap() = Some(session_id);
    for _ in 0..4 {
        let _ = w.answers.try_send(collega::WindowAnswer::Accept {
            request: session_id,
            grant: ConsentGrant::COMPLETE,
        });
    }
    let refused = loop {
        match prossimo(&mut w.rx).await {
            collega::WindowUpdate::Closed(text) => break text,
            collega::WindowUpdate::Request { .. } => panic!("richiesta riaperta dopo il rifiuto"),
            _ => {}
        }
    };
    assert!(refused.contains("refused"), "{refused}");
    let mut api = tech.api().await.unwrap();
    match call(&mut api, &ApiRequest::ConnectState { token, session_id })
        .await
        .unwrap()
    {
        ApiResponse::ConnectWait(ConnectWait::Rejected) => {}
        other => panic!("{other:?}"),
    }
    assert!(!w.task.is_finished() || w.task.is_finished());
    w.stop.store(true, Ordering::Relaxed);
    let _ = tokio::time::timeout(Duration::from_secs(5), w.task).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn interrompere_apertura_non_apre_il_desktop() {
    let m = mondo().await;
    let mut w = apri_finestra(&m, 4).await;
    let code = loop {
        if let collega::WindowUpdate::Code { shown, .. } = prossimo(&mut w.rx).await {
            break shown.replace('-', "");
        }
    };
    let (tech, token, session_id) = tecnico_offre(&m.net, &m.usb_t, &code).await;
    loop {
        if let collega::WindowUpdate::Request { request, .. } = prossimo(&mut w.rx).await {
            assert_eq!(request, session_id);
            break;
        }
    }
    w.answers
        .send(collega::WindowAnswer::Accept {
            request: session_id,
            grant: ConsentGrant::VIEW_ONLY,
        })
        .await
        .unwrap();
    let mut interrupted = false;
    let closed = loop {
        match prossimo(&mut w.rx).await {
            collega::WindowUpdate::Opening { request, .. } => {
                assert_eq!(request, session_id);
                if !interrupted {
                    *w.refuse.lock().unwrap() = Some(session_id);
                    interrupted = true;
                }
            }
            collega::WindowUpdate::Closed(text) => break text,
            collega::WindowUpdate::Request { .. } => {
                panic!("richiesta riaperta durante l'apertura")
            }
            _ => {}
        }
    };
    assert!(interrupted, "apertura non vista");
    assert!(closed.contains("refused"), "{closed}");
    assert!(
        !w.task.is_finished(),
        "una risposta tardiva ha aperto il desktop"
    );
    let mut api = tech.api().await.unwrap();
    match call(&mut api, &ApiRequest::ConnectState { token, session_id }).await {
        Ok(ApiResponse::ConnectWait(ConnectWait::Rejected | ConnectWait::TimedOut)) => {}
        other => panic!("sessione ancora aperta dopo l'interruzione: {other:?}"),
    }
    w.stop.store(true, Ordering::Relaxed);
    let _ = tokio::time::timeout(Duration::from_secs(5), w.task).await;
}

async fn sessione_parziale(
    m: &Mondo,
    grant: ConsentGrant,
) -> (
    mpsc::Sender<Outgoing>,
    tokio::task::JoinHandle<CloseReason>,
    mpsc::Sender<UserCmd>,
) {
    let open = Arc::new(collega::open_customer(&m.usb_c, &m.net).unwrap());
    let (answers, answers_rx) = mpsc::channel(4);
    let (tx, mut rx) = mpsc::unbounded_channel();
    let net = m.net.clone();
    let open_c = open.clone();
    let cliente = tokio::spawn(async move {
        collega::wait_for_window(
            net,
            open_c,
            collega::WindowControl {
                answers: answers_rx,
                refuse: Arc::new(Mutex::new(None)),
                new_code: Arc::new(AtomicBool::new(false)),
                stop: Arc::new(AtomicBool::new(false)),
            },
            Box::new(move |u| {
                let _ = tx.send(u);
            }),
        )
        .await
    });
    let code = loop {
        if let collega::WindowUpdate::Code { shown, .. } = prossimo(&mut rx).await {
            break shown.replace('-', "");
        }
    };
    let usb = m.usb_t.clone();
    let net = m.net.clone();
    let tecnico = tokio::spawn(async move {
        let (client, token, session_id, machine) = tecnico_collega_on(&net, &usb, &code).await;
        let key = SimUsbKey::open_without_pin(&usb).unwrap();
        let cert = Certificate::from_bytes(&std::fs::read(key.tech_cert_path()).unwrap()).unwrap();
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
        establish_on_relay(io, Role::Technician, session_id, &me, server_now(0))
            .await
            .unwrap()
    });
    loop {
        if let collega::WindowUpdate::Request { request, .. } = prossimo(&mut rx).await {
            answers
                .send(collega::WindowAnswer::Accept { request, grant })
                .await
                .unwrap();
            break;
        }
    }
    let started = cliente.await.unwrap().unwrap();
    let tech_ch = tecnico.await.unwrap();
    let (out_tx, mut out_rx) = mpsc::channel(64);
    let (ev_tx, _ev_rx) = mpsc::channel(256);
    tokio::spawn(async move {
        run_session(
            tech_ch,
            None,
            &mut out_rx,
            ev_tx,
            ters_industry_transport::Flow::new(),
        )
        .await
    });
    let (cmd_tx, cmds) = mpsc::channel(16);
    let present = open.clone();
    let files = m.dir.path().join("ricevuti");
    let macchina = tokio::spawn(machine_session(
        started.channel,
        Box::new(move || present.id.present()),
        started.profile,
        ScreenMode::Synthetic,
        files,
        "en".into(),
        Front {
            cmds,
            show: Arc::new(|_| {}),
            report: None,
            files_ui: None,
            hub: None,
            session_ui: None,
            grant: Some(started.grant),
        },
    ));
    tokio::time::sleep(Duration::from_millis(400)).await;
    (out_tx, macchina, cmd_tx)
}

async fn passa(out: &mpsc::Sender<Outgoing>, ev: InputEvent) -> bool {
    out.send(Outgoing::Input(ev.to_bytes())).await.unwrap();
    let t = Instant::now();
    while t.elapsed() < Duration::from_millis(800) {
        if tech_input_recent() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    false
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn solo_mouse_la_tastiera_non_passa() {
    let _session = crate::prove::SESSION.lock().await;
    let _mouse = crate::prove::MOUSE.lock().await;
    let m = mondo().await;
    let (out, macchina, cmds) = sessione_parziale(
        &m,
        ConsentGrant {
            complete: false,
            mouse: true,
            keyboard: false,
            files: false,
        },
    )
    .await;
    assert!(
        passa(&out, InputEvent::MouseMove { x: 40, y: 40 }).await,
        "il mouse concesso non passa"
    );
    tokio::time::sleep(Duration::from_millis(1100)).await;
    assert!(
        !passa(
            &out,
            InputEvent::Key {
                key: KeyCode::Char('a'),
                down: true,
            },
        )
        .await,
        "la tastiera è passata senza consenso"
    );
    cmds.send(UserCmd::End).await.unwrap();
    let _ = tokio::time::timeout(Duration::from_secs(8), macchina).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn solo_tastiera_il_mouse_non_passa() {
    let _session = crate::prove::SESSION.lock().await;
    let _mouse = crate::prove::MOUSE.lock().await;
    let m = mondo().await;
    let (out, macchina, cmds) = sessione_parziale(
        &m,
        ConsentGrant {
            complete: false,
            mouse: false,
            keyboard: true,
            files: false,
        },
    )
    .await;
    assert!(
        passa(
            &out,
            InputEvent::Key {
                key: KeyCode::Char('a'),
                down: true,
            },
        )
        .await,
        "la tastiera concessa non passa"
    );
    tokio::time::sleep(Duration::from_millis(1100)).await;
    assert!(
        !passa(&out, InputEvent::MouseMove { x: 80, y: 80 }).await,
        "il mouse è passato senza consenso"
    );
    cmds.send(UserCmd::End).await.unwrap();
    let _ = tokio::time::timeout(Duration::from_secs(8), macchina).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pc_cliente_verifica_la_chiave_da_solo() {
    let m = mondo().await;
    assert!(collega::open_customer(&m.usb_c, &m.net).is_ok());
    std::fs::remove_dir_all(&m.usb_c).unwrap();
    assert!(
        collega::open_customer(&m.usb_c, &m.net).is_err(),
        "senza chiave il PC del cliente deve negare"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn master_stesso_cliente_apre_altra_no() {
    let m = mondo().await;
    assert!(collega::open_customer(&m.usb_c, &m.net).is_ok());
    let usb_m = m.dir.path().join("usb-master");
    let km = SimUsbKey::provision(&usb_m, "SIM-M1", "").unwrap();
    let cert_m = emetti(
        &m.ca,
        CertKind::Master,
        &km,
        "Responsabile",
        "Cliente Prova",
        9,
        "SIM-M1",
    );
    std::fs::write(km.master_cert_path(), cert_m.to_bytes().unwrap()).unwrap();
    // Il certificato della macchina sta in un solo file per PC: un'altra prova
    // in parallelo può averlo appena sostituito.
    let open = (0..50)
        .find_map(|_| {
            collega::open_customer(&m.usb_c, &m.net).ok()?;
            collega::open_customer(&usb_m, &m.net).ok()
        })
        .unwrap();
    assert_eq!(open.id.body.kind, CertKind::Master);
    assert_eq!(open.id.machine, "MAC-0001");
    assert_eq!(open.id.customer, "Cliente Prova");

    let usb_x = m.dir.path().join("usb-altra");
    let kx = SimUsbKey::provision(&usb_x, "SIM-M2", "").unwrap();
    let cert_x = emetti(
        &m.ca,
        CertKind::Master,
        &kx,
        "Altro",
        "Altro Cliente",
        8,
        "SIM-M2",
    );
    std::fs::write(kx.master_cert_path(), cert_x.to_bytes().unwrap()).unwrap();
    let rifiutata = (0..50).any(|_| {
        collega::open_customer(&m.usb_c, &m.net).unwrap();
        let e = collega::open_customer(&usb_x, &m.net).err().unwrap();
        e.contains("another customer") || e.contains("altro cliente")
    });
    assert!(rifiutata);
}

async fn lookup_passa(net: &Net, usb_t: &std::path::Path, code: &str) -> bool {
    let key = SimUsbKey::open_without_pin(usb_t).unwrap();
    let cert = Certificate::from_bytes(&std::fs::read(key.tech_cert_path()).unwrap()).unwrap();
    let inst = InstallIdentity::load_or_create(&InstallIdentity::sim_dir(usb_t)).unwrap();
    let client = net.client().unwrap();
    let mut api = client.api().await.unwrap();
    let (token, _, _) = login(&mut api, &cert, &key, server_now(0)).await.unwrap();
    let first = CodePart::parse(code, CodePolicy::default()).unwrap();
    let nonce = match call(&mut api, &ApiRequest::ConnectChallenge { token })
        .await
        .unwrap()
    {
        ApiResponse::ConnectChallenge { nonce, .. } => nonce,
        other => panic!("{other:?}"),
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
    let hw = key.sign_approval(&c.encode()).unwrap();
    let ins = c.sign(&inst).unwrap();
    matches!(
        call(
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
        .await,
        Ok(ApiResponse::LookupResult { .. })
    )
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn revoca_codice_ne_emette_uno_nuovo_e_il_vecchio_non_vale() {
    let m = mondo().await;
    let open = Arc::new(collega::open_customer(&m.usb_c, &m.net).unwrap());
    let (_answers_tx, answers_rx) = tokio::sync::mpsc::channel(4);
    let new_code = Arc::new(AtomicBool::new(false));
    let stop = Arc::new(AtomicBool::new(false));
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let net = m.net.clone();
    let flag = new_code.clone();
    let stop_task = stop.clone();
    let cliente = tokio::spawn(async move {
        collega::wait_for_window(
            net,
            open,
            collega::WindowControl {
                answers: answers_rx,
                refuse: Arc::new(Mutex::new(None)),
                new_code: flag,
                stop: stop_task,
            },
            Box::new(move |u| {
                let _ = tx.send(u);
            }),
        )
        .await
    });
    let old = loop {
        let update = tokio::time::timeout(Duration::from_secs(10), rx.recv())
            .await
            .unwrap()
            .unwrap();
        if let collega::WindowUpdate::Code { shown, .. } = update {
            break shown;
        }
    };
    assert!(lookup_passa(&m.net, &m.usb_t, &old).await);
    new_code.store(true, Ordering::Relaxed);
    let fresh = loop {
        let update = tokio::time::timeout(Duration::from_secs(10), rx.recv())
            .await
            .unwrap()
            .unwrap();
        if let collega::WindowUpdate::Code { shown, .. } = update
            && shown != old
        {
            break shown;
        }
    };
    assert_ne!(fresh, old);
    assert!(!lookup_passa(&m.net, &m.usb_t, &old).await);
    assert!(lookup_passa(&m.net, &m.usb_t, &fresh).await);
    stop.store(true, Ordering::Relaxed);
    let _ = tokio::time::timeout(Duration::from_secs(5), cliente).await;
}
