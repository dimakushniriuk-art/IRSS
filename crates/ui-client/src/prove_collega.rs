//! Due programmi si collegano con chiavi simulate: codice, consenso, canale,
//! chiave tolta e ripresa con chiavi nuove.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::collega;
use crate::rete::Net;
use irss_core_crypto::{Signer, SoftKey, hex, random_bytes, sha256};
use irss_hwkey_client::sim::SimUsbKey;
use irss_hwkey_client::{HardwareKey, HwKey, InstallIdentity};
use irss_proto::{
    ApiRequest, ApiResponse, CertBody, CertKind, Certificate, CodePart, CodePolicy, ConnectClaim,
    ConnectRole, ConnectWait, ConsentGrant, Env, FORMAT_VERSION, RevocationList, SecretCode,
    TrustAnchor,
};
use irss_transport::client_api::{call, login, server_now};
use irss_transport::{
    PeerIdentity, RelayClient, RelayServer, Role, ServerHandler, establish_on_relay,
};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const DAY: u64 = 86_400;

fn pin_prova() -> String {
    let mut b = [0u8; 4];
    random_bytes(&mut b).unwrap();
    format!("{:06}", u32::from_le_bytes(b) % 1_000_000)
}

struct Centralino {
    broker: Mutex<irss_server::Broker>,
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

struct Mondo {
    net: Net,
    _centralino: Arc<Centralino>,
    usb_c: std::path::PathBuf,
    usb_t: std::path::PathBuf,
    usb_t2: std::path::PathBuf,
    _dir: tempfile::TempDir,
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
            organization: org.into(),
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

async fn mondo() -> Mondo {
    let dir = tempfile::tempdir().unwrap();
    let ca = SoftKey::generate().unwrap();
    let anchor = TrustAnchor::new(Env::Dev, &ca.public_key());
    let now = server_now(0);
    let crl = RevocationList::issue(Env::Dev, vec![], now - 60, now + 7 * DAY, &ca).unwrap();
    let usb_c = dir.path().join("usb-c");
    let usb_t = dir.path().join("usb-t");
    let usb_t2 = dir.path().join("usb-t2");
    let pin_c = pin_prova();
    let pin_t = pin_prova();
    let kc = SimUsbKey::provision(&usb_c, "SIM-0001", &pin_c).unwrap();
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
    let kt = SimUsbKey::provision(&usb_t, "SIM-T1", &pin_t).unwrap();
    let cert_t = emetti(
        &ca,
        CertKind::Technician,
        &kt,
        "Mario Rossi",
        "Tecnico IRSS",
        2,
        "SIM-T1",
    );
    std::fs::write(kt.tech_cert_path(), cert_t.to_bytes().unwrap()).unwrap();
    let kt2 = SimUsbKey::provision(&usb_t2, "SIM-T2", &pin_t).unwrap();
    let cert_t2 = emetti(
        &ca,
        CertKind::Technician,
        &kt2,
        "Anna Bianchi",
        "Tecnico IRSS",
        3,
        "SIM-T2",
    );
    std::fs::write(kt2.tech_cert_path(), cert_t2.to_bytes().unwrap()).unwrap();
    let inst_c = InstallIdentity::load_or_create(&InstallIdentity::sim_dir(&usb_c)).unwrap();
    let inst_t = InstallIdentity::load_or_create(&InstallIdentity::sim_dir(&usb_t)).unwrap();
    let inst_t2 = InstallIdentity::load_or_create(&InstallIdentity::sim_dir(&usb_t2)).unwrap();
    let mut broker = irss_server::Broker::new(anchor.clone(), crl.clone());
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
            crl,
        },
        _centralino: centralino,
        usb_c,
        usb_t,
        usb_t2,
        _dir: dir,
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

async fn tecnico_collega_on(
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
                            .verify(&net.anchor, CertKind::Machine, &net.crl, server_now(offset))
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
                            irss_core_crypto::PublicKey::from_sec1(&body.public_key).unwrap();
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
        let me = PeerIdentity {
            anchor: &net.anchor,
            crl: &net.crl,
            my_cert: &cert,
            signer: &key,
            expect_subject: &machine,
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
    let pending = irss_proto::PendingConnectView {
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
    };
    // Il cliente verifica da solo: un certificato di un'altra CA non passa.
    let cert = Certificate::from_bytes(&pending.cert).unwrap();
    assert!(
        cert.verify(
            &m.net.anchor,
            CertKind::Technician,
            &m.net.crl,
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
    std::fs::remove_file(m.usb_c.join("IRSS-SIM").join("key.cbor")).unwrap();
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
        let me = PeerIdentity {
            anchor: &net.anchor,
            crl: &net.crl,
            my_cert: &cert,
            signer: &key,
            expect_subject: &machine,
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
        let me = PeerIdentity {
            anchor: &net.anchor,
            crl: &net.crl,
            my_cert: &open.id.cert,
            signer: &open.id.key,
            expect_subject: &technician,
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
        let me = PeerIdentity {
            anchor: &net.anchor,
            crl: &net.crl,
            my_cert: &cert,
            signer: &key,
            expect_subject: &machine,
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
        let me = PeerIdentity {
            anchor: &net.anchor,
            crl: &net.crl,
            my_cert: &cert,
            signer: &key,
            expect_subject: &machine,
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
        if let collega::WindowUpdate::Request { technician, .. } = update {
            assert_eq!(technician, "Mario Rossi");
            answers_tx
                .send(collega::WindowAnswer::Accept(ConsentGrant::COMPLETE))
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
        let me = PeerIdentity {
            anchor: &net.anchor,
            crl: &net.crl,
            my_cert: &cert,
            signer: &key,
            expect_subject: &machine,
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
        if let collega::WindowUpdate::Request { technician, .. } = update {
            assert_eq!(technician, "Mario Rossi");
            answers_tx
                .send(collega::WindowAnswer::Accept(ConsentGrant::COMPLETE))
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
            client: started.client.clone(),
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
            irss_transport::run_session(
                machine_ch,
                None,
                &mut m_out_rx,
                m_ev,
                irss_transport::Flow::default(),
            )
            .await;
        });
        let (t_out, mut t_out_rx) = tokio::sync::mpsc::channel(8);
        let (t_ev, mut t_ev_rx) = tokio::sync::mpsc::channel(8);
        let tech_run = tokio::spawn(async move {
            irss_transport::run_session(
                tech_ch,
                None,
                &mut t_out_rx,
                t_ev,
                irss_transport::Flow::default(),
            )
            .await;
            drop(t_out);
        });
        let code = tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                match t_ev_rx.recv().await {
                    Some(irss_transport::Event::Ctrl(b)) => {
                        if let Some(c) = irss_proto::invite_from_ctrl(&b) {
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
        let me = PeerIdentity {
            anchor: &net.anchor,
            crl: &net.crl,
            my_cert: &cert,
            signer: &key,
            expect_subject: &machine,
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
        .open(sid2, Role::Machine.code(), started.token)
        .await
        .unwrap();
    let me = PeerIdentity {
        anchor: &m.net.anchor,
        crl: &m.net.crl,
        my_cert: &open.id.cert,
        signer: &open.id.key,
        expect_subject: "Anna Bianchi",
    };
    let machine_guest = establish_on_relay(io, Role::Machine, sid2, &me, server_now(0))
        .await
        .unwrap();
    let (sid2_tech, tech2_ch) = secondo.await.unwrap();
    assert_eq!(sid2, sid2_tech);
    assert_eq!(tech2_ch.peer.subject, "MAC-0001");
    assert_eq!(machine_guest.peer.subject, "Anna Bianchi");

    let mut api = started.client.api().await.unwrap();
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
            assert!(p.together);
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
