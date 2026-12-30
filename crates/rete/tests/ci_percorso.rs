//! Percorso CI con servizi installati: codice sul tubo, Consenti, clic simulato.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[cfg(all(windows, feature = "sim-usb"))]
mod percorso {
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};
    use ters_industry_core_crypto::{Signer, SoftKey, hex, random_bytes, sha256};
    use ters_industry_hwkey_client::sim::SimUsbKey;
    use ters_industry_hwkey_client::{HardwareKey, HwKey, InstallIdentity};
    use ters_industry_proto::{
        ApiRequest, ApiResponse, CertBody, CertKind, Certificate, CodePart, CodePolicy,
        ConnectClaim, ConnectRole, ConnectWait, Env, FORMAT_VERSION, RevocationList, SecretCode,
        TrustAnchor,
    };
    use ters_industry_sessione_nt::{AssemblaTubo, MSG_CANALE, TUBO_CHAT, Tubo, connetti_tubo};
    use ters_industry_transport::client_api::{call, login, server_now};
    use ters_industry_transport::tubo::Voce;
    use ters_industry_transport::{RelayClient, RelayServer, ServerHandler};

    const DAY: u64 = 86_400;

    fn attivo() -> bool {
        std::env::var("TERS_CI_PERCORSO").ok().as_deref() == Some("1")
    }

    fn scambio() -> PathBuf {
        PathBuf::from(std::env::var("PUBLIC").unwrap_or_else(|_| r"C:\Users\Public".into()))
            .join("ters-ci")
    }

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

    async fn attendi_tubo_chat() -> Tubo {
        let mut ultimo = None;
        for _ in 0..80 {
            match connetti_tubo(TUBO_CHAT) {
                Ok(t) => {
                    ultimo = Some(t);
                    break;
                }
                Err(_) => tokio::time::sleep(Duration::from_millis(250)).await,
            }
        }
        ultimo.expect("tubo chat del servizio rete")
    }

    async fn attendi_codice(tubo: &Tubo) -> String {
        let mut assembla = AssemblaTubo::default();
        for _ in 0..80 {
            if tubo.disponibili().is_err() {
                return String::new();
            }
            if let Some((tipo, payload)) = leggi_msg(tubo, &mut assembla)
                && tipo == MSG_CANALE
            {
                if let Voce::Codice { codice, .. } = Voce::from_bytes(&payload).unwrap() {
                    return codice;
                }
                continue;
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
        String::new()
    }

    fn attendi_file(path: &Path, secs: u64) {
        let inizio = Instant::now();
        while !path.is_file() {
            if inizio.elapsed() > Duration::from_secs(secs) {
                panic!("manca {}", path.display());
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }

    fn pin_prova() -> String {
        let mut b = [0u8; 4];
        random_bytes(&mut b).unwrap();
        format!("{:06}", u32::from_le_bytes(b) % 1_000_000)
    }

    struct Centralino {
        broker: Mutex<ters_industry_server::Broker>,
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
                .authorize_join(&session, role, &token, server_now(0))
                .map_err(|e| e.to_string())
        }
        fn api(&self, request: &[u8]) -> Vec<u8> {
            let resp = match ApiRequest::from_bytes(request) {
                Ok(req) => self.broker.lock().unwrap().handle_api(req, server_now(0)),
                Err(e) => ApiResponse::Error(e.to_string()),
            };
            resp.to_bytes().unwrap_or_default()
        }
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

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn codice_consent_clic_simulato_e_chiave() {
        if !attivo() {
            return;
        }
        let dir = scambio().join("percorso");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let usb_c = dir.join("usb-c");
        let usb_t = dir.join("usb-t");
        let ca = SoftKey::generate().unwrap();
        let anchor = TrustAnchor::new(Env::Dev, &ca.public_key());
        let now = server_now(0);
        let crl = RevocationList::issue(Env::Dev, vec![], now - 60, now + 7 * DAY, &ca).unwrap();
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
        });
        let server = RelayServer::bind("127.0.0.1:0".parse().unwrap()).unwrap();
        let addr = server.local_addr().unwrap();
        let cert_server = server.certificate_der();
        tokio::spawn(server.serve(centralino));
        let cert_path = dir.join("server.der");
        let radice_path = dir.join("radice.bin");
        let revoche_path = dir.join("revoche.bin");
        std::fs::write(&cert_path, &cert_server).unwrap();
        std::fs::write(&radice_path, anchor.to_bytes().unwrap()).unwrap();
        std::fs::write(&revoche_path, crl.to_bytes().unwrap()).unwrap();
        let cfg = format!(
            "server = {addr}\ncert-server = {}\nradice = {}\nrevoche = {}\nusb = {}\n",
            cert_path.display(),
            radice_path.display(),
            revoche_path.display(),
            usb_c.display()
        );
        std::fs::write(dir.join("rete.cfg"), cfg).unwrap();
        std::fs::write(dir.join("usb.txt"), usb_c.display().to_string()).unwrap();
        std::fs::write(scambio().join("broker-pronto"), b"1").unwrap();
        attendi_file(&scambio().join("rete-riavviata"), 60);

        ters_industry_sessione_nt::manda_avvia().expect("avvia prima assistenza");
        let tubo = attendi_tubo_chat().await;
        let code1 = attendi_codice(&tubo).await;
        assert!(
            !code1.is_empty(),
            "il codice della rete deve arrivare sul tubo chat"
        );
        drop(tubo);
        ters_industry_sessione_nt::manda_ferma().expect("ferma prima assistenza");
        // Subito, mentre la rete di prima si chiude: la richiesta non si perde.
        let mut avviata = false;
        for _ in 0..20 {
            if ters_industry_sessione_nt::manda_avvia().is_ok() {
                avviata = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
        assert!(avviata, "avvia seconda assistenza");
        let tubo = attendi_tubo_chat().await;
        let mut tubo = tubo;
        let mut code = attendi_codice(&tubo).await;
        for _ in 0..5 {
            if !code.is_empty() && code != code1 {
                break;
            }
            tubo = attendi_tubo_chat().await;
            code = attendi_codice(&tubo).await;
        }
        assert!(
            !code.is_empty() && code != code1,
            "dopo lo stop deve nascere un codice nuovo: {code1} poi {code}"
        );
        std::fs::write(scambio().join("codice-visto"), code.as_bytes()).unwrap();

        let key = SimUsbKey::open_without_pin(&usb_t).unwrap();
        let cert = Certificate::from_bytes(&std::fs::read(key.tech_cert_path()).unwrap()).unwrap();
        let inst = InstallIdentity::load_or_create(&InstallIdentity::sim_dir(&usb_t)).unwrap();
        let client = RelayClient::connect_to(&addr.to_string(), &cert_server, None).unwrap();
        let mut api = client.api().await.unwrap();
        let (token, _, _) = login(&mut api, &cert, &key, server_now(0)).await.unwrap();
        let first = CodePart::parse(&code, CodePolicy::default()).unwrap();
        {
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
        std::fs::write(scambio().join("consent-atteso"), b"1").unwrap();
        attendi_file(&scambio().join("clic-fatto"), 90);
        let stato = call(&mut api, &ApiRequest::ConnectState { token, session_id })
            .await
            .unwrap();
        assert!(
            !matches!(
                stato,
                ApiResponse::ConnectWait(ConnectWait::Accepted { .. })
            ),
            "clic simulato accettato: {stato:?}"
        );
        let key_path = usb_c.join("TERS-INDUSTRY-SIM").join("key.cbor");
        std::fs::remove_file(&key_path).unwrap();
        std::fs::write(scambio().join("chiave-tolta"), b"1").unwrap();
        attendi_file(&scambio().join("rete-spenta"), 40);
    }
}

#[cfg(not(all(windows, feature = "sim-usb")))]
#[test]
fn percorso_solo_windows_sim() {}
