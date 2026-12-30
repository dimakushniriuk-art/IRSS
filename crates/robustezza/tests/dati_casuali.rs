//! Dati casuali contro ogni lettore di formati: nessun panico, solo errori.
#![allow(clippy::unwrap_used, clippy::panic, missing_docs)]

use proptest::prelude::*;
use ters_industry_proto::*;

fn cfg() -> ProptestConfig {
    ProptestConfig {
        cases: std::env::var("PROPTEST_CASES")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(400),
        ..ProptestConfig::default()
    }
}

/// Byte casuali, con preferenza per l'inizio di strutture CBOR plausibili.
fn bytes() -> impl Strategy<Value = Vec<u8>> {
    prop_oneof![
        prop::collection::vec(any::<u8>(), 0..2048),
        // Array/mappe CBOR con lunghezze enormi dichiarate.
        (
            prop::sample::select(vec![0x9b_u8, 0xbb, 0x5b, 0x7b, 0x9f, 0xbf]),
            prop::collection::vec(any::<u8>(), 0..64)
        )
            .prop_map(|(h, mut t)| {
                t.insert(0, h);
                t
            }),
        // Annidamento profondo.
        (1usize..5000).prop_map(|n| vec![0x81; n]),
    ]
}

proptest! {
    #![proptest_config(cfg())]

    #[test]
    fn formati_firmati(b in bytes()) {
        let _ = Certificate::from_bytes(&b);
        let _ = TrustAnchor::from_bytes(&b);
        let _ = RevocationList::from_bytes(&b);
        let _ = SignedDecision::from_bytes(&b);
        let _ = SealedLog::from_bytes(&b);
    }

    #[test]
    fn messaggi_del_centralino(b in bytes()) {
        let _ = ApiRequest::from_bytes(&b);
        let _ = ApiResponse::from_bytes(&b);
    }

    #[test]
    fn messaggi_del_canale(b in bytes()) {
        if let Ok(w) = ters_industry_chat::ChatWire::from_bytes(&b) {
            let mut t = ters_industry_chat::Chat::new(ters_industry_chat::Side::Technician, "it");
            let mut m = ters_industry_chat::Chat::new(ters_industry_chat::Side::Machine, "de");
            let _ = t.receive(w.clone());
            let _ = m.receive(w);
        }
        let _ = ters_industry_files::FileMsg::from_bytes(&b);
        if let Ok(ev) = ters_industry_input::InputEvent::from_bytes(&b) {
            let mut g = ters_industry_input::InputGate::new(Profile::FULL);
            let _ = g.check(ev, std::time::Instant::now());
            let _ = g.release_all();
        }
        let mut d = ters_industry_screen::Decoder::new();
        let _ = d.apply(&b);
    }

    #[test]
    fn schermo_dati_casuali(msgs in prop::collection::vec(bytes(), 1..4)) {
        // Più messaggi di fila sullo stesso decodificatore: lo stato non deve rompersi.
        let mut d = ters_industry_screen::Decoder::new();
        for m in &msgs {
            let _ = d.apply(m);
        }
    }

    #[test]
    fn aggiornamenti_e_cifratura(b in bytes()) {
        let k = ters_industry_core_crypto::SoftKey::generate().unwrap();
        use ters_industry_core_crypto::Signer;
        let _ = ters_industry_updater::Manifest::open(&b, &k.public_key());
        let _ = ters_industry_core_crypto::open_sealed(&k, b"x", &b);
        let _ = ters_industry_core_crypto::PublicKey::from_sec1(&b);
    }

    #[test]
    fn testi(s in ".{0,400}") {
        let _ = SignedQr::parse(&s);
        let _ = ters_industry_proto::base45::decode(&s);
        let _ = ters_industry_ui_common::parse_console(&s);
        let _ = ters_industry_files::safe_name(&s);
        let _ = ters_industry_files::safe_rel_path(&s);
        let _ = ters_industry_files::is_executable(&s);
        let _ = ters_industry_translate::Glossary::parse(&s);
        let _ = s.parse::<ters_industry_updater::Version>();
    }

    /// I nomi dei file ricevuti, una volta ripuliti, non escono mai dalla cartella.
    #[test]
    fn nomi_di_file_sicuri(s in ".{0,300}") {
        if let Ok(n) = ters_industry_files::safe_name(&s) {
            prop_assert!(!n.is_empty());
            prop_assert!(!n.contains('/') && !n.contains('\\') && !n.contains(':'));
            prop_assert!(n != "." && n != "..");
            prop_assert!(!n.chars().any(char::is_control));
        }
    }

    /// Proteggere e rimettere i termini restituisce esattamente il testo.
    #[test]
    fn termini_protetti_tornano_uguali(s in "[ -~àèéìòù«»\n]{0,300}") {
        // Si cambia il testo invece di scartarlo: con milioni di casi gli scarti
        // superano il limite della libreria e la prova si ferma da sola.
        let s = s.replace("ZQ", "Zq");
        let g = ters_industry_translate::Glossary::default();
        let p = ters_industry_translate::protect(&s, &g, "it", "en");
        prop_assert_eq!(ters_industry_translate::restore(&p.masked, &p), s.clone());
        prop_assert!(p.restore_checked(&p.masked).is_some());
        let all: String = ters_industry_translate::split_sentences(&s).into_iter().map(|x| x.0).collect();
        prop_assert_eq!(all, s);
    }
}
