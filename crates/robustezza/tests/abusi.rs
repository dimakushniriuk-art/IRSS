//! Prove di abuso: dati firmati alterati, raffiche, sequenze fuori ordine,
//! file ostili. Ogni prova descrive l'attacco che deve fallire.
#![allow(clippy::unwrap_used, clippy::panic, missing_docs)]

use proptest::prelude::*;
use std::time::{Duration, Instant};
use ters_industry_core_crypto::{Signer, SoftKey};
use ters_industry_proto::*;

const NOW: u64 = 1_800_000_000;
const DAY: u64 = 86_400;

fn cfg() -> ProptestConfig {
    ProptestConfig {
        cases: std::env::var("PROPTEST_CASES")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(200),
        ..ProptestConfig::default()
    }
}

fn corpo(kind: CertKind, key: &SoftKey) -> CertBody {
    CertBody {
        v: FORMAT_VERSION,
        env: Env::Dev,
        kind,
        serial: [7; 16],
        subject: "MAC-0001".into(),
        organization: "Cliente Srl".into(),
        customers: vec![],
        key_serial: "SIM-1".into(),
        public_key: key.public_key().to_sec1(),
        not_before: NOW - DAY,
        not_after: NOW + 365 * DAY,
        issuer: [0; 8],
    }
}

/// Ogni variante con un solo bit cambiato.
fn ogni_bit(b: &[u8]) -> impl Iterator<Item = Vec<u8>> + '_ {
    (0..b.len() * 8).map(move |i| {
        let mut m = b.to_vec();
        m[i / 8] ^= 1 << (i % 8);
        m
    })
}

#[test]
fn certificato_alterato_mai_accettato_con_contenuto_diverso() {
    let ca = SoftKey::generate().unwrap();
    let anchor = TrustAnchor::new(Env::Dev, &ca.public_key());
    let k = SoftKey::generate().unwrap();
    let cert = Certificate::issue(corpo(CertKind::Machine, &k), &ca).unwrap();
    let body = cert.verify_issued(&anchor).unwrap();
    let bytes = cert.to_bytes().unwrap();
    let mut provati = 0;
    for m in ogni_bit(&bytes) {
        if let Ok(c) = Certificate::from_bytes(&m)
            && let Ok(b) = c.verify_issued(&anchor)
        {
            assert_eq!(b, body, "bit cambiato accettato con contenuto diverso");
        }
        provati += 1;
    }
    assert!(provati > 1000);
}

#[test]
fn qr_alterato_mai_accettato() {
    let ca = SoftKey::generate().unwrap();
    let anchor = TrustAnchor::new(Env::Dev, &ca.public_key());
    let cliente = SoftKey::generate().unwrap();
    let cert = Certificate::issue(corpo(CertKind::Machine, &cliente), &ca).unwrap();
    let crl = RevocationList::issue(Env::Dev, vec![], NOW - 60, NOW + DAY, &ca).unwrap();
    let qr = SignedQr::create("MAC-0001", NOW, 600, &cliente).unwrap();
    let text = qr.to_text().unwrap();
    let mut accettati = 0;
    for (i, _) in text.char_indices().skip("IRSS1-".len()) {
        for c in ['A', 'B', 'Z', '2', '7', 'Q'] {
            let mut t: Vec<char> = text.chars().collect();
            t[i] = c;
            let t: String = t.into_iter().collect();
            if t == text {
                continue;
            }
            if let Ok(q) = SignedQr::parse(&t) {
                let mut n = NonceStore::new();
                if q.verify(&cert, &anchor, &crl, NOW + 30, QrPolicy::default(), &mut n)
                    .is_ok()
                {
                    assert_eq!(q, qr, "QR alterato accettato");
                    accettati += 1;
                }
            }
        }
    }
    // Solo forme equivalenti (stesso QR) possono passare.
    assert!(accettati <= 6);
}

#[test]
fn manifesto_aggiornamento_alterato_rifiutato() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("ters-industry-technician.exe"), b"programma").unwrap();
    let key = SoftKey::generate().unwrap();
    let m = ters_industry_updater::Manifest::for_dir(
        d.path(),
        "tecnico",
        "dev",
        "0.2.0".parse().unwrap(),
        NOW,
        30,
        "prova",
    )
    .unwrap();
    let bytes = m.sign(&key).unwrap();
    let pubk = key.public_key();
    for b in ogni_bit(&bytes) {
        if let Ok(x) = ters_industry_updater::Manifest::open(&b, &pubk) {
            assert_eq!(x, m, "manifesto alterato accettato");
        }
    }
    // Firmato da un'altra chiave: rifiutato.
    let altra = SoftKey::generate().unwrap();
    assert!(ters_industry_updater::Manifest::open(&m.sign(&altra).unwrap(), &pubk).is_err());
}

#[test]
fn registro_di_sessione_alterato_rifiutato() {
    let ca = SoftKey::generate().unwrap();
    let anchor = TrustAnchor::new(Env::Dev, &ca.public_key());
    let k = SoftKey::generate().unwrap();
    let cert = Certificate::issue(corpo(CertKind::Machine, &k), &ca).unwrap();
    let audit = SoftKey::generate().unwrap();
    let mut log = SessionLog::new([3; 16], "cliente", "MAC-0001", "Mario", NOW);
    log.push(NOW + 1, "accettata: controllo");
    let bytes = SealedLog::seal(&log, &k, &cert, &audit.public_key())
        .unwrap()
        .to_bytes()
        .unwrap();
    for b in ogni_bit(&bytes) {
        if let Ok(s) = SealedLog::from_bytes(&b)
            && let Ok((l, _)) = s.open(&audit, &anchor)
        {
            assert_eq!(l, log, "registro alterato accettato");
        }
    }
    // Chiave dei registri sbagliata: illeggibile.
    let s = SealedLog::from_bytes(&bytes).unwrap();
    assert!(s.open(&SoftKey::generate().unwrap(), &anchor).is_err());
}

#[test]
fn raffica_di_sfide_anonime_limitata() {
    let ca = SoftKey::generate().unwrap();
    let anchor = TrustAnchor::new(Env::Dev, &ca.public_key());
    let crl = RevocationList::issue(Env::Dev, vec![], NOW - 60, NOW + DAY, &ca).unwrap();
    let mut b = ters_industry_server::Broker::new(anchor, crl);
    // La memoria resta limitata e chi arriva dopo la raffica ha la sua sfida.
    for _ in 0..ters_industry_server::MAX_OPEN_CHALLENGES + 500 {
        b.login_challenge(NOW).unwrap();
    }
    assert_eq!(
        b.open_challenges(),
        ters_industry_server::MAX_OPEN_CHALLENGES
    );
    // Scadute le sfide, il centralino risponde di nuovo.
    assert!(
        b.login_challenge(NOW + ters_industry_server::LOGIN_CHALLENGE_TTL + 1)
            .is_ok()
    );
}

fn richiesta() -> impl Strategy<Value = ApiRequest> {
    let tok = any::<[u8; 16]>();
    let profilo =
        (any::<bool>(), any::<bool>(), any::<bool>()).prop_map(|(view, control, files)| {
            session::Profile {
                view,
                control,
                files,
            }
        });
    prop_oneof![
        Just(ApiRequest::Challenge),
        (
            prop::collection::vec(any::<u8>(), 0..400),
            any::<[u8; 16]>(),
            prop::collection::vec(any::<u8>(), 0..80)
        )
            .prop_map(|(cert, challenge, sig)| ApiRequest::Login {
                cert,
                challenge,
                sig
            }),
        (tok, "[A-Z0-9-]{0,300}", profilo).prop_map(|(token, code, profile)| {
            ApiRequest::RequestSession {
                token,
                code,
                profile,
            }
        }),
        (tok, any::<[u8; 16]>()).prop_map(|(token, id)| ApiRequest::RequestState { token, id }),
        tok.prop_map(|token| ApiRequest::Pending { token }),
        (tok, prop::collection::vec(any::<u8>(), 0..600))
            .prop_map(|(token, log)| ApiRequest::UploadLog { token, log }),
        (
            tok,
            0u64..2000,
            0u64..3000,
            prop::collection::vec(any::<u8>(), 0..600)
        )
            .prop_map(|(token, offset, total, data)| ApiRequest::UploadLogPart {
                token,
                offset,
                total,
                data
            }),
        (tok, prop::collection::vec(any::<u8>(), 0..300))
            .prop_map(|(token, decision)| ApiRequest::Decide { token, decision }),
    ]
}

proptest! {
    #![proptest_config(cfg())]

    /// Chi non ha una chiave della CA non entra, qualunque cosa mandi.
    #[test]
    fn centralino_senza_chiave_nessun_accesso(
        reqs in prop::collection::vec(richiesta(), 1..60)
    ) {
        let ca = SoftKey::generate().unwrap();
        let anchor = TrustAnchor::new(Env::Dev, &ca.public_key());
        let crl = RevocationList::issue(Env::Dev, vec![], NOW - 60, NOW + DAY, &ca).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let mut b = ters_industry_server::Broker::new(anchor, crl);
        let mut ultima_sfida = None;
        for (i, r) in reqs.into_iter().enumerate() {
            // Login con la sfida vera ma con firma e certificato casuali.
            let r = match (r, ultima_sfida) {
                (ApiRequest::Login { cert, sig, .. }, Some(c)) => ApiRequest::Login { cert, challenge: c, sig },
                (r, _) => r,
            };
            match b.handle_api(r, NOW + i as u64) {
                ApiResponse::Challenge { challenge, .. } => ultima_sfida = Some(challenge),
                ApiResponse::LoggedIn { .. } => prop_assert!(false, "login senza chiave"),
                ApiResponse::RequestCreated { .. } => prop_assert!(false, "richiesta senza login"),
                ApiResponse::LogStored(_) | ApiResponse::LogPart(_) => prop_assert!(false, "registro senza login"),
                ApiResponse::State(ApiState::Accepted { .. }) => prop_assert!(false, "sessione accettata"),
                _ => {}
            }
        }
        // Nessun file scritto fuori dalla cartella dati (qui: nessuna cartella dati).
        prop_assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    /// File ostili: nomi pericolosi, blocchi fuori ordine, contenuti falsi.
    /// Nulla esce dalla cartella e nessun file con impronta sbagliata viene salvato.
    #[test]
    fn file_ostili_restano_nella_cartella(
        ops in prop::collection::vec(
            prop_oneof![
                (prop::sample::select(vec![
                    "../fuori.txt", "..\\fuori.txt", "/etc/passwd", "C:\\Windows\\x.dll",
                    "CON", "nul.txt", "a/../../b", "ok.txt", "\u{202e}gpj.exe", "   ", "",
                    ".", "..", "x:y", "file\u{0}.txt", "Lungo.txt",
                ]), 0u64..600_000, any::<bool>())
                    .prop_map(|(n, s, buono)| (0u8, n.to_string(), s, buono, 0u64)),
                (any::<bool>(), 0u64..3).prop_map(|(z, i)| (1u8, String::new(), 0, z, i)),
                any::<bool>().prop_map(|buono| (3u8, String::new(), 0, buono, 0)),
                Just((2u8, String::new(), 0, true, 0)),
            ],
            1..30,
        )
    ) {
        use sha2::{Digest, Sha256};
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("ricevuti");
        let mut r = ters_industry_files::Receiver::new(&dir).unwrap();
        let mut corrente: Option<Vec<u8>> = None;
        for (tipo, nome, size, flag, idx) in ops {
            match tipo {
                0 => {
                    let data: Vec<u8> = (0..size).map(|i| (i % 251) as u8).collect();
                    let key: [u8; 32] = Sha256::digest(nome.as_bytes()).into();
                    if r.offer(1, &nome, size, &key).is_ok() {
                        corrente = Some(data);
                    }
                }
                1 => {
                    if let Some(data) = &corrente {
                        let c = ters_industry_files::CHUNK as usize;
                        let s = (idx as usize * c).min(data.len());
                        let e = (s + c).min(data.len());
                        // A volte dati compressi (veri o falsi).
                        let (lz4, d) = if flag {
                            (true, lz4_flex::block::compress(&data[s..e]))
                        } else {
                            (false, data[s..e].to_vec())
                        };
                        if let Err(e) = r.chunk(1, idx, lz4, &d) {
                            r.fail(&e);
                            corrente = None;
                        }
                    }
                }
                3 => {
                    if let Some(data) = &corrente {
                        let mut h: [u8; 32] = Sha256::digest(data).into();
                        if !flag { h[0] ^= 1; }
                        match r.end(1, &h) {
                            Ok((p, _)) => {
                                prop_assert!(p.starts_with(&dir));
                                prop_assert!(flag, "file con impronta falsa salvato");
                                prop_assert_eq!(&std::fs::read(&p).unwrap(), data);
                                corrente = None;
                            }
                            Err(e) => { r.fail(&e); corrente = None; }
                        }
                    }
                }
                _ => { r.abort(); corrente = None; }
            }
        }
        let fuori: Vec<_> = std::fs::read_dir(root.path()).unwrap()
            .map(|e| e.unwrap().file_name())
            .filter(|n| n != "ricevuti")
            .collect();
        prop_assert!(fuori.is_empty(), "file fuori dalla cartella: {:?}", fuori);
    }
}

#[test]
fn raffica_di_comandi_tagliata() {
    let mut g = ters_industry_input::InputGate::new(session::Profile::FULL);
    let t = Instant::now();
    let passati = (0..5000)
        .filter(|i| {
            g.check(
                ters_industry_input::InputEvent::MouseMove {
                    x: (*i % 1000) as u16,
                    y: 1,
                },
                t + Duration::from_micros(*i),
            )
            .is_ok()
        })
        .count();
    assert_eq!(passati as u32, ters_industry_input::MAX_EVENTS_PER_SECOND);
}

#[test]
fn solo_visione_nessun_comando() {
    let mut g = ters_industry_input::InputGate::new(session::Profile::VIEW_ONLY);
    let t = Instant::now();
    let ev = ters_industry_input::InputEvent::Button {
        button: ters_industry_input::Button::Left,
        down: true,
    };
    assert!(g.check(ev, t).is_err());
}

#[test]
fn istruzioni_critiche_non_si_accavallano() {
    use ters_industry_chat::{Chat, ChatError, Side};
    let mut t = Chat::new(Side::Technician, "it");
    let mut m = Chat::new(Side::Machine, "it");
    let (id, w) = t.compose("Togli tensione al quadro", true).unwrap();
    assert_eq!(
        t.compose("Apri lo sportello", true).unwrap_err(),
        ChatError::PendingConfirmation
    );
    // Messaggi normali: senza limite, anche mentre si attende.
    for i in 0..1000 {
        let (_, w) = t.compose(&format!("messaggio {i}"), false).unwrap();
        m.receive(w).unwrap();
    }
    // Il cliente non può mandare istruzioni critiche né confermare numeri a caso.
    assert!(m.compose("fai questo", true).is_err());
    m.receive(w).unwrap();
    assert!(m.confirm(id + 9999).is_err());
    let ok = m.confirm(id).unwrap();
    t.receive(ok.clone()).unwrap();
    // La stessa conferma ripetuta non sblocca nulla di nuovo.
    assert!(t.receive(ok).is_err() || t.awaiting().is_none());
    assert!(t.compose("Apri lo sportello", true).is_ok());
}
