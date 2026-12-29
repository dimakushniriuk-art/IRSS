//! Percorso vero: centralino, verifica del tecnico, canale cifrato, chat sul tubo.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[cfg(all(windows, feature = "sim-usb"))]
mod percorso {
    use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;
    use ters_industry_core_crypto::{Signer, SoftKey, hex, random_bytes, sha256};
    use ters_industry_hwkey_client::sim::SimUsbKey;
    use ters_industry_hwkey_client::{HardwareKey, HwKey, InstallIdentity};
    use ters_industry_proto::{
        ApiRequest, ApiResponse, CertBody, CertKind, Certificate, CodePart, CodePolicy,
        ConnectClaim, ConnectRole, ConnectWait, Env, FORMAT_VERSION, RevocationList, SecretCode,
        TrustAnchor,
    };
    use ters_industry_rete::{ConfigRete, Net, attendi_e_collega};
    use ters_industry_sessione_nt::{
        AssemblaTubo, MSG_CHAT, MSG_CODICE, TUBO_CHAT, Tubo, connetti_tubo, incornicia_tubo,
    };
    use ters_industry_transport::client_api::{call, login, server_now};
    use ters_industry_transport::{
        Event, Outgoing, PeerIdentity, RelayClient, RelayServer, Role, ServerHandler,
        establish_on_relay, run_session,
    };
    use tokio::sync::mpsc;

    const DAY: u64 = 86_400;

    fn leggi_msg(tubo: &Tubo, assembla: &mut AssemblaTubo) -> Option<(u8, Vec<u8>)> {
        if let Ok(n) = tubo.disponibili()
            && n > 0
        {
            let mut buf = [0u8; 4096];
            let letto = tubo.leggi(&mut buf).unwrap();
            assembla.push(&buf[..letto]);
        }
        assembla.prossimo().unwrap()
    }

    fn pin_prova() -> String {
        let mut b = [0u8; 4];
        random_bytes(&mut b).unwrap();
        format!("{:06}", u32::from_le_bytes(b) % 1_000_000)
    }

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
        fn authorize_join(
            &self,
            session: [u8; 16],
            role: u8,
            token: [u8; 16],
        ) -> Result<(), String> {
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

    fn emetti(
        ca: &SoftKey,
        kind: CertKind,
        key: &dyn ters_industry_core_crypto::Signer,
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

    async fn tecnico_collega(
        net: &Net,
        usb_t: &std::path::Path,
        code: &str,
    ) -> ters_industry_transport::SecureChannel<ters_industry_transport::RelayStream> {
        let key = SimUsbKey::open_without_pin(usb_t).unwrap();
        let cert = Certificate::from_bytes(&std::fs::read(key.tech_cert_path()).unwrap()).unwrap();
        let inst = InstallIdentity::load_or_create(&InstallIdentity::sim_dir(usb_t)).unwrap();
        let client = RelayClient::connect_to(&net.server, &net.cert_server, None).unwrap();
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
        let machine = loop {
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
                        ters_industry_core_crypto::PublicKey::from_sec1(&body.public_key).unwrap();
                    if claim.verify(&public, &hw_sig).is_err() {
                        claim.verify_presence(&public, &hw_sig).unwrap();
                    }
                    break machine;
                }
                other => panic!("{other:?}"),
            }
        };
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
        establish_on_relay(io, Role::Technician, session_id, &me, server_now(offset))
            .await
            .unwrap()
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn rete_collega_verifica_chat_e_stop() {
        let dir = tempfile::tempdir().unwrap();
        let ca = SoftKey::generate().unwrap();
        let anchor = TrustAnchor::new(Env::Dev, &ca.public_key());
        let now = server_now(0);
        let crl = RevocationList::issue(Env::Dev, vec![], now - 60, now + 7 * DAY, &ca).unwrap();
        let usb_c = dir.path().join("usb-c");
        let usb_t = dir.path().join("usb-t");
        let kc = SimUsbKey::provision(&usb_c, "SIM-0001", &pin_prova()).unwrap();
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
        let kt = SimUsbKey::provision(&usb_t, "SIM-T1", &pin_prova()).unwrap();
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
        let inst_c = InstallIdentity::load_or_create(&InstallIdentity::sim_dir(&usb_c)).unwrap();
        let inst_t = InstallIdentity::load_or_create(&InstallIdentity::sim_dir(&usb_t)).unwrap();
        let mut broker = ters_industry_server::Broker::new(anchor.clone(), crl.clone());
        broker.register_machine(cert_c, now).unwrap();
        broker
            .load_associazioni(&format!(
                "macchina|MAC-0001|SIM-0001|{}|{}|approvata\ntecnico|Mario Rossi|SIM-T1|{}|{}|approvata\nautorizza|Mario Rossi|Cliente Prova\n",
                inst_c.id,
                hex(&inst_c.public_key().to_sec1()),
                inst_t.id,
                hex(&inst_t.public_key().to_sec1())
            ))
            .unwrap();
        let centralino = Arc::new(Centralino {
            broker: Mutex::new(broker),
            avanti: AtomicI64::new(0),
        });
        let server = RelayServer::bind("127.0.0.1:0".parse().unwrap()).unwrap();
        let addr = server.local_addr().unwrap();
        let cert_server = server.certificate_der();
        tokio::spawn(server.serve(centralino));
        let cert_path = dir.path().join("server.der");
        let radice_path = dir.path().join("radice.bin");
        let revoche_path = dir.path().join("revoche.bin");
        std::fs::write(&cert_path, &cert_server).unwrap();
        std::fs::write(&radice_path, anchor.to_bytes().unwrap()).unwrap();
        std::fs::write(&revoche_path, crl.to_bytes().unwrap()).unwrap();
        let cfg_path = dir.path().join("rete.cfg");
        std::fs::write(
            &cfg_path,
            format!(
                "server = {addr}\ncert-server = {}\nradice = {}\nrevoche = {}\nusb = {}\n",
                cert_path.display(),
                radice_path.display(),
                revoche_path.display(),
                usb_c.display()
            ),
        )
        .unwrap();
        let cfg = ConfigRete::load(&cfg_path).unwrap();
        let net = Net {
            server: addr.to_string(),
            cert_server,
            anchor,
            next_anchor: None,
            crl: ters_industry_rete::LiveCrl::new(crl),
        };
        let (code_tx, mut code_rx) = mpsc::unbounded_channel::<String>();
        let (nome_tx, mut nome_rx) = mpsc::unbounded_channel::<String>();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_r = Arc::clone(&stop);
        let rete = tokio::spawn(async move {
            attendi_e_collega(
                &cfg,
                &stop_r,
                &|code| {
                    let _ = code_tx.send(code.to_string());
                },
                &|nome| {
                    let _ = nome_tx.send(nome.to_string());
                    true
                },
            )
            .await
        });
        let code = tokio::time::timeout(Duration::from_secs(15), code_rx.recv())
            .await
            .unwrap()
            .unwrap();
        let usb_t2 = usb_t.clone();
        let net2 = net.clone();
        let tecnico = tokio::spawn(async move { tecnico_collega(&net2, &usb_t2, &code).await });
        let nome = tokio::time::timeout(Duration::from_secs(15), nome_rx.recv())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(nome, "Mario Rossi · Tecnico TERS Industry");
        let tech_ch = tokio::time::timeout(Duration::from_secs(15), tecnico)
            .await
            .unwrap()
            .unwrap();
        let (out_tx, mut out_rx) = mpsc::channel::<Outgoing>(8);
        let (ev_tx, mut ev_rx) = mpsc::channel::<Event>(8);
        let sessione = tokio::spawn(async move {
            run_session(
                tech_ch,
                None,
                &mut out_rx,
                ev_tx,
                ters_industry_transport::Flow::new(),
            )
            .await
        });
        let tubo = {
            let mut ultimo = None;
            for _ in 0..50 {
                match connetti_tubo(TUBO_CHAT) {
                    Ok(t) => {
                        ultimo = Some(t);
                        break;
                    }
                    Err(_) => tokio::time::sleep(Duration::from_millis(100)).await,
                }
            }
            ultimo.expect("tubo chat")
        };
        let mut assembla = AssemblaTubo::default();
        let mut visto_codice = false;
        for _ in 0..50 {
            if let Some((tipo, payload)) = leggi_msg(&tubo, &mut assembla)
                && tipo == MSG_CODICE
            {
                assert!(!payload.is_empty());
                visto_codice = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        assert!(visto_codice, "il codice deve arrivare come tipo CODICE");
        out_tx
            .send(Outgoing::Chat(b"ciao dal tecnico".to_vec()))
            .await
            .unwrap();
        let mut chat = Vec::new();
        for _ in 0..50 {
            if let Some((tipo, payload)) = leggi_msg(&tubo, &mut assembla)
                && tipo == MSG_CHAT
            {
                chat = payload;
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        assert_eq!(chat, b"ciao dal tecnico");
        let frame = incornicia_tubo(MSG_CHAT, b"ciao dal cliente").unwrap();
        tubo.scrivi(&frame).unwrap();
        let ev = tokio::time::timeout(Duration::from_secs(10), ev_rx.recv())
            .await
            .unwrap()
            .unwrap();
        match ev {
            Event::Chat(b) => assert_eq!(b, b"ciao dal cliente"),
            other => panic!("{other:?}"),
        }
        stop.store(true, Ordering::SeqCst);
        let esito = tokio::time::timeout(Duration::from_secs(10), rete)
            .await
            .unwrap()
            .unwrap();
        assert!(esito.is_err());
        drop(out_tx);
        let _ = tokio::time::timeout(Duration::from_secs(5), sessione).await;
    }
}
