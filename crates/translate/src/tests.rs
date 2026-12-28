#![allow(clippy::unwrap_used, clippy::panic)]

use super::*;
use std::path::Path;

/// Motore finto: traduce parola per parola da un dizionario; le parole
/// sconosciute restano uguali. `drop` fa perdere un segnaposto.
struct Fake {
    words: Vec<(&'static str, &'static str)>,
    drop: bool,
}

impl Engine for Fake {
    fn translate(&mut self, s: &str) -> Result<String, TranslateError> {
        let mut out: Vec<String> = s
            .split(' ')
            .map(|w| {
                self.words
                    .iter()
                    .find(|(a, _)| *a == w)
                    .map_or(w.to_owned(), |(_, b)| (*b).to_owned())
            })
            .collect();
        if self.drop {
            out.retain(|w| !w.starts_with("ZQ"));
        }
        Ok(out.join(" "))
    }
}

fn write_model(root: &Path, pair: &str, tamper: bool) {
    let dir = root.join(pair);
    std::fs::create_dir_all(&dir).unwrap();
    let mut manifest = String::new();
    for f in crate::store::REQUIRED {
        std::fs::write(dir.join(f), format!("contenuto di {f}")).unwrap();
        use sha2::Digest;
        let h: String = sha2::Sha256::digest(format!("contenuto di {f}").as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        manifest.push_str(&format!("{h}  {f}\n"));
    }
    std::fs::write(dir.join("MANIFEST.sha256"), manifest).unwrap();
    if tamper {
        std::fs::write(dir.join("model.safetensors"), "alterato").unwrap();
    }
}

fn fake_translator(root: &Path, drop: bool) -> Translator {
    Translator::with_loader(
        ModelStore::open(root),
        Glossary::parse("quadro elettrico | en=electrical cabinet | de=Schaltschrank\nProfinet"),
        Box::new(move |dir| {
            let name = dir.file_name().unwrap().to_str().unwrap().to_owned();
            let words = match name.as_str() {
                "it-en" => vec![
                    ("Premi", "Press"),
                    ("il", "the"),
                    ("pulsante", "button"),
                    ("sul", "on"),
                    ("e", "and"),
                    ("aspetta", "wait"),
                    ("Ciao", "Hello"),
                ],
                "en-de" => vec![
                    ("Press", "Drücke"),
                    ("the", "den"),
                    ("button", "Knopf"),
                    ("Hello", "Hallo"),
                ],
                _ => vec![],
            };
            Ok(Box::new(Fake { words, drop }) as Box<dyn Engine>)
        }),
    )
}

#[test]
fn frasi_divise_e_spazi_tenuti() {
    let p = split_sentences("Ciao. Premi S3!\nPoi 3. passo ok");
    let text: Vec<&str> = p.iter().filter(|x| x.1).map(|x| x.0.as_str()).collect();
    assert_eq!(text, ["Ciao.", "Premi S3!", "Poi 3. passo ok"]);
    let all: String = p.iter().map(|x| x.0.as_str()).collect();
    assert_eq!(all, "Ciao. Premi S3!\nPoi 3. passo ok");
}

#[test]
fn termini_protetti() {
    let g = Glossary::parse("quadro elettrico | en=electrical cabinet\nProfinet");
    let p = protect(
        "Premi S3 sul Quadro Elettrico Q12, imposta 24 V e 3,5 bar, poi apri C:\\TERS-Industry\\log.txt su 192.168.1.10:502 via Profinet e il PLC «Avvio».",
        &g,
        "it",
        "en",
    );
    let terms: Vec<String> = p
        .segments()
        .iter()
        .filter_map(|s| match s {
            protect::Segment::Term(t) => Some(t.clone()),
            protect::Segment::Text(_) => None,
        })
        .collect();
    assert_eq!(
        terms,
        [
            "S3",
            "electrical cabinet",
            "Q12",
            "24 V",
            "3,5 bar",
            "C:\\TERS-Industry\\log.txt",
            "192.168.1.10:502",
            "Profinet",
            "PLC",
            "«Avvio»"
        ]
    );
    assert!(p.masked.starts_with("Premi ZQ0 sul ZQ1 ZQ2,"));
    // Ogni segnaposto deve tornare una volta.
    let ok = p.masked.replace("Premi", "Press");
    assert!(
        p.restore_checked(&ok)
            .unwrap()
            .contains("Press S3 sul electrical cabinet Q12")
    );
    assert!(p.restore_checked(&ok.replace("ZQ3", "")).is_none());
    assert!(p.restore_checked(&format!("{ok} ZQ3")).is_none());
    assert!(p.restore_checked(&format!("{ok} ZQ99")).is_none());
}

#[test]
fn apostrofi_e_parole_normali_non_protetti() {
    let p = protect(
        "Controlla l'interruttore e riavvia",
        &Glossary::default(),
        "it",
        "en",
    );
    assert_eq!(p.masked, "Controlla l'interruttore e riavvia");
}

#[test]
fn traduzione_diretta_con_termini() {
    let d = tempfile::tempdir().unwrap();
    write_model(d.path(), "it-en", false);
    let mut t = fake_translator(d.path(), false);
    let r = t
        .translate(
            "Premi il pulsante S3 sul quadro elettrico. Ciao",
            "it",
            "en",
        )
        .unwrap();
    assert_eq!(r.text, "Press the button S3 on electrical cabinet. Hello");
    assert_eq!(r.quality, Quality::Ok);
    assert!(!r.pivot);
}

#[test]
fn passando_dall_inglese() {
    let d = tempfile::tempdir().unwrap();
    write_model(d.path(), "it-en", false);
    write_model(d.path(), "en-de", false);
    let mut t = fake_translator(d.path(), false);
    let r = t.translate("Premi il pulsante S3", "it", "de").unwrap();
    assert_eq!(r.text, "Drücke den Knopf S3");
    assert!(r.pivot);
    assert!(t.translate("Ciao", "de", "it").is_err());
}

#[test]
fn termine_perso_ripiego_a_pezzi() {
    let d = tempfile::tempdir().unwrap();
    write_model(d.path(), "it-en", false);
    let mut t = fake_translator(d.path(), true);
    let r = t
        .translate("Premi il pulsante S3 e aspetta", "it", "en")
        .unwrap();
    assert_eq!(r.text, "Press the button S3 and wait");
    assert_eq!(r.quality, Quality::Uncertain);
}

#[test]
fn stessa_lingua_e_solo_termini() {
    let d = tempfile::tempdir().unwrap();
    write_model(d.path(), "it-en", false);
    let mut t = fake_translator(d.path(), false);
    assert_eq!(
        t.translate("ciao", "it", "it").unwrap().quality,
        Quality::Same
    );
    assert_eq!(
        t.translate("S3 = 24 V", "it", "en").unwrap().text,
        "S3 = 24 V"
    );
}

fn write_package(root: &Path, pairs: &[&str]) {
    let mut pack = String::new();
    for pair in pairs {
        write_model(root, pair, false);
        let manifest = root.join(pair).join("MANIFEST.sha256");
        use sha2::Digest;
        let h: String = sha2::Sha256::digest(std::fs::read(&manifest).unwrap())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        pack.push_str(&format!("{h}  {pair}/MANIFEST.sha256\n"));
    }
    std::fs::write(root.join("PACCHETTO.sha256"), pack).unwrap();
}

#[test]
fn modello_fuori_dal_pacchetto_rifiutato() {
    let d = tempfile::tempdir().unwrap();
    write_package(d.path(), &["it-en"]);
    verify_package(d.path()).unwrap();
    write_model(d.path(), "en-it", false);
    let err = verify_package(d.path()).unwrap_err();
    assert!(
        err.to_string().contains("not in the package manifest"),
        "{err}"
    );
}

#[test]
fn modello_mancante_o_alterato() {
    let d = tempfile::tempdir().unwrap();
    write_model(d.path(), "it-en", true);
    let mut t = fake_translator(d.path(), false);
    assert!(matches!(
        t.translate("Ciao", "it", "en"),
        Err(TranslateError::BadModel(..))
    ));
    assert!(matches!(
        t.translate("Ciao", "it", "fr"),
        Err(TranslateError::Missing(..))
    ));
}

#[test]
fn glossario() {
    let g = Glossary::parse("# commento\nquadro elettrico | en=electrical cabinet | xx=no\n\nPLC");
    assert_eq!(g.len(), 2);
    assert_eq!(
        g.find("il Quadro Elettrico nuovo", "it", "en"),
        Some((3, 19, "electrical cabinet".into()))
    );
    assert_eq!(g.find("quadro elettricoX", "it", "en"), None);
    assert_eq!(
        g.find("electrical cabinet", "en", "it"),
        Some((0, 18, "quadro elettrico".into()))
    );
}

#[test]
fn glossario_con_lettere_che_cambiano_lunghezza() {
    // «İ» in minuscolo si allunga e «ẞ» si accorcia: stessa lunghezza in tutto,
    // posizioni diverse. Prima qui il programma si fermava.
    let g = Glossary::parse("PLC\nquadro | en=panel");
    let t = "İ PLC—ẞ quadro";
    let (s, e, out) = g.find(t, "it", "en").unwrap();
    assert_eq!((&t[s..e], out.as_str()), ("PLC", "PLC"));
    let p = protect(t, &g, "it", "en");
    assert_eq!(restore(&p.masked, &p), "İ PLC—ẞ panel");
}

#[test]
fn glossario_solo_nella_lingua_del_testo() {
    let g = Glossary::parse("fine | en=end\nProfinet");
    assert_eq!(g.find("everything is fine", "en", "it"), None);
    assert!(g.find("the end", "en", "it").is_some());
    assert!(g.find("Profinet", "de", "it").is_some());
}

#[test]
fn segni_e_unita_restano_con_il_numero() {
    for v in [
        "-5 °C",
        "−12,5 mm",
        "+24 VDC",
        "≥ 6 bar",
        "< 200 mbar",
        "±0,5 mm",
        "40 kg",
        "120 l/min",
        "10 min",
        "5 kN",
        "0,6 MPa",
        "4 kΩ",
        "80 µm",
        "180 °F",
    ] {
        let p = protect(
            &format!("porta a {v} e ferma"),
            &Glossary::default(),
            "it",
            "en",
        );
        assert_eq!(p.masked, "porta a ZQ0 e ferma", "{v}");
    }
    // Un intervallo non è un numero negativo.
    let p = protect("da 5-10 giri", &Glossary::default(), "it", "en");
    assert_eq!(restore(&p.masked, &p), "da 5-10 giri");
    assert_eq!(p.masked, "da ZQ0-ZQ1 giri");
}

fn tiny_vocab() -> Vocab {
    let json = r#"{"source": [["<unk>",0],["</s>",0],["<pad>",0],["▁ciao",-1.0],["▁c",-3.0],["iao",-3.0],["▁",-2.0],["m",-4.0],["ondo",-4.0],["▁mondo",-1.5]],
        "vocab": {"<unk>":1,"</s>":0,"<pad>":9,"▁ciao":2,"▁c":3,"iao":4,"▁":5,"m":6,"ondo":7,"▁mondo":8}}"#;
    Vocab::from_json(json.as_bytes()).unwrap()
}

#[test]
fn vocabolario_viterbi() {
    let v = tiny_vocab();
    assert_eq!(v.pieces_of("ciao  mondo"), ["▁ciao", "▁mondo"]);
    assert_eq!(v.encode("ciao mondo"), [2, 8]);
    // «x» non è nel vocabolario: diventa <unk>.
    assert_eq!(v.encode("ciao x"), [2, 5, 1]);
    assert_eq!(v.decode(&[2, 8, 0, 9]), "ciao mondo");
}

#[test]
fn simbolo_della_lingua_di_arrivo() {
    let json = r#"{"source": [["▁ciao",-1.0]], "prefix": ">>pol<<",
        "vocab": {"<unk>":1,"</s>":0,"<pad>":9,"▁ciao":2,">>pol<<":3}}"#;
    let v = Vocab::from_json(json.as_bytes()).unwrap();
    assert_eq!(v.prefix, Some(3));
    // Il simbolo non finisce mai nel testo tradotto.
    assert_eq!(v.decode(&[3, 2]), "ciao");
    // Simbolo assente dal vocabolario o scritto male: modello rifiutato.
    for bad in [">>ces<<", "pol", "<pad>"] {
        let j = json.replace(">>pol<<\",", &format!("{bad}\","));
        assert!(Vocab::from_json(j.as_bytes()).is_err(), "{bad}");
    }
    assert_eq!(tiny_vocab().prefix, None);
    assert_eq!(LANGS.len(), 15);
    for l in LANGS {
        assert_ne!(lang_name(l), "unknown language", "{l}");
    }
}

/// Modello Marian minuscolo con pesi casuali: prova caricamento, nomi dei
/// pesi e ciclo di decodifica (l'uscita non ha senso).
#[test]
fn marian_minuscolo_end_to_end() {
    use candle_core::{DType, Device};
    use candle_nn::{VarBuilder, VarMap};
    use candle_transformers::models::marian::{Config, MTModel};
    let cfg: Config = serde_json::from_str(
        r#"{"vocab_size":10,"decoder_vocab_size":10,"max_position_embeddings":64,
        "encoder_layers":1,"encoder_ffn_dim":16,"encoder_attention_heads":2,
        "decoder_layers":1,"decoder_ffn_dim":16,"decoder_attention_heads":2,
        "use_cache":true,"is_encoder_decoder":true,"activation_function":"swish",
        "d_model":8,"decoder_start_token_id":9,"scale_embedding":true,"pad_token_id":9,
        "eos_token_id":0,"forced_eos_token_id":0,"share_encoder_decoder_embeddings":true}"#,
    )
    .unwrap();
    let vm = VarMap::new();
    let vb = VarBuilder::from_varmap(&vm, DType::F32, &Device::Cpu);
    MTModel::new(&cfg, vb).unwrap();
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("model.safetensors");
    vm.save(&path).unwrap();
    let mut e = MarianEngine::from_parts(cfg, tiny_vocab(), std::fs::read(&path).unwrap()).unwrap();
    let a = e.translate("ciao mondo").unwrap();
    let b = e.translate("ciao mondo").unwrap();
    assert_eq!(a, b, "stessa frase, stessa uscita");
    assert!(e.translate("").unwrap().is_empty());
    let long = "ciao ".repeat(marian::MAX_INPUT + 1);
    assert!(matches!(e.translate(&long), Err(TranslateError::TooLong)));
}

/// Rinomina un tensore nell'intestazione, senza toccare i dati.
fn rinomina_tensore(bytes: &[u8], da: &str, a: &str) -> Vec<u8> {
    let n = u64::from_le_bytes(bytes[..8].try_into().unwrap()) as usize;
    let mut header: serde_json::Map<String, serde_json::Value> =
        serde_json::from_slice(&bytes[8..8 + n]).unwrap();
    let info = header.remove(da).unwrap();
    header.insert(a.to_string(), info);
    let mut nuovo = serde_json::to_vec(&header).unwrap();
    while !nuovo.len().is_multiple_of(8) {
        nuovo.push(b' ');
    }
    let mut out = Vec::with_capacity(8 + nuovo.len() + bytes.len() - 8 - n);
    out.extend_from_slice(&(nuovo.len() as u64).to_le_bytes());
    out.extend_from_slice(&nuovo);
    out.extend_from_slice(&bytes[8 + n..]);
    out
}

fn pesi_minuscoli() -> (candle_transformers::models::marian::Config, Vec<u8>) {
    use candle_core::{DType, Device};
    use candle_nn::{VarBuilder, VarMap};
    use candle_transformers::models::marian::{Config, MTModel};
    let cfg: Config = serde_json::from_str(
        r#"{"vocab_size":10,"decoder_vocab_size":10,"max_position_embeddings":64,
        "encoder_layers":1,"encoder_ffn_dim":16,"encoder_attention_heads":2,
        "decoder_layers":1,"decoder_ffn_dim":16,"decoder_attention_heads":2,
        "use_cache":true,"is_encoder_decoder":true,"activation_function":"swish",
        "d_model":8,"decoder_start_token_id":9,"scale_embedding":true,"pad_token_id":9,
        "eos_token_id":0,"forced_eos_token_id":0,"share_encoder_decoder_embeddings":true}"#,
    )
    .unwrap();
    let vm = VarMap::new();
    let vb = VarBuilder::from_varmap(&vm, DType::F32, &Device::Cpu);
    MTModel::new(&cfg, vb).unwrap();
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("model.safetensors");
    vm.save(&path).unwrap();
    (cfg, std::fs::read(&path).unwrap())
}

/// Un modello senza `model.shared.weight` si carica dagli embedding.
#[test]
fn marian_senza_shared_usa_embed_tokens() {
    let (cfg, pesi) = pesi_minuscoli();
    for nome in [
        "model.decoder.embed_tokens.weight",
        "model.encoder.embed_tokens.weight",
    ] {
        let senza = rinomina_tensore(&pesi, "model.shared.weight", nome);
        let mut e = MarianEngine::from_parts(cfg.clone(), tiny_vocab(), senza).unwrap();
        let a = e.translate("ciao mondo").unwrap();
        let b = e.translate("ciao mondo").unwrap();
        assert_eq!(a, b, "{nome}");
    }
    let vuoto = rinomina_tensore(&pesi, "model.shared.weight", "model.altro.weight");
    // Nessun embedding: il caricamento deve fallire in modo chiaro.
    let err = MarianEngine::from_parts(cfg, tiny_vocab(), vuoto).unwrap_err();
    assert!(err.to_string().contains("model.shared.weight"), "{}", err);
}

/// Prova con i modelli veri (CI): `TERS_INDUSTRY_MODELLI=cartella cargo test -- --ignored`.
#[test]
#[ignore = "richiede i modelli OPUS-MT (scripts/prepara-modelli-traduzione.py)"]
fn modelli_veri() {
    let root = std::env::var("TERS_INDUSTRY_MODELLI").unwrap();
    verify_package(Path::new(&root)).unwrap();
    let store = ModelStore::open(Path::new(&root));
    assert!(store.has("it", "en"), "manca it-en");
    let mut t = Translator::new(
        store,
        Glossary::parse("quadro elettrico | en=electrical cabinet"),
    );
    let casi = [
        (
            "it",
            "en",
            "Premi il pulsante S3 sul quadro elettrico e aspetta 10 secondi.",
        ),
        (
            "it",
            "en",
            "Controlla che la pressione sia 6 bar. Poi riavvia il PLC.",
        ),
        (
            "it",
            "en",
            "Ciao, mi vedi? Apri il file C:\\TERS-Industry\\log.txt per favore.",
        ),
        (
            "en",
            "it",
            "Please press the green button and wait for the motor M2 to stop.",
        ),
        ("en", "it", "The machine shows alarm E-4021 on the HMI."),
        // Lingue aggiunte il 22/12 (modelli con simbolo della lingua di
        // arrivo e modelli «tc-big»), anche passando dall'inglese.
        (
            "en",
            "pl",
            "Please press the green button and wait for the motor M2 to stop.",
        ),
        (
            "pl",
            "en",
            "Maszyna jest zatrzymana. Sprawdź ciśnienie 6 bar.",
        ),
        ("en", "zh", "The machine shows alarm E-4021 on the HMI."),
        (
            "en",
            "pt",
            "Please press the green button and wait for the motor M2 to stop.",
        ),
        (
            "it",
            "pl",
            "Premi il pulsante S3 sul quadro elettrico e aspetta 10 secondi.",
        ),
    ];
    for (from, to, text) in casi {
        if !t.store().has(from, to) {
            continue;
        }
        let start = std::time::Instant::now();
        let r = t.translate(text, from, to).unwrap();
        println!(
            "[{from}→{to} {:?} {} ms] {text}\n    => {}",
            r.quality,
            start.elapsed().as_millis(),
            r.text
        );
        assert!(!r.text.is_empty());
        assert_ne!(r.text, text);
        for term in [
            "S3",
            "10",
            "6 bar",
            "PLC",
            "C:\\TERS-Industry\\log.txt",
            "M2",
            "E-4021",
            "HMI",
        ] {
            if text.contains(term) {
                assert!(r.text.contains(term), "{term} perso in: {}", r.text);
            }
        }
        if text.contains("quadro elettrico") && to == "en" {
            assert!(r.text.contains("electrical cabinet"));
        }
        if to == "zh" {
            assert!(
                r.text
                    .chars()
                    .any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c)),
                "niente caratteri cinesi: {}",
                r.text
            );
        }
        if to == "pl" {
            assert!(r.text.contains("M2") || r.text.contains("S3"));
        }
    }
    // Tutte le 15 lingue: frase tecnica dall'inglese e verso l'inglese.
    let frase = "Please press the green button and wait for the motor M2 to stop.";
    for lang in crate::LANGS {
        if lang == "en" {
            continue;
        }
        if t.store().has("en", lang) {
            let r = t.translate(frase, "en", lang).unwrap();
            assert!(!r.text.is_empty(), "en→{lang} vuoto");
            assert!(r.text.contains("M2"), "M2 perso in en→{lang}: {}", r.text);
        }
        if t.store().has(lang, "en") {
            let r = t
                .translate("The machine shows alarm E-4021 on the HMI.", lang, "en")
                .unwrap();
            assert!(!r.text.is_empty(), "{lang}→en vuoto");
        }
    }
}

/// Frasi tecniche: i termini protetti restano in ogni lingua dichiarata.
#[test]
fn frasi_tecniche_conservano_i_termini() {
    let g = Glossary::default();
    for lang in crate::LANGS {
        let p = protect(
            "Press S3, wait 10 seconds, check 6 bar on the HMI, motor M2, alarm E-4021.",
            &g,
            "en",
            lang,
        );
        let back = restore(&p.masked, &p);
        for term in ["S3", "10", "6 bar", "HMI", "M2", "E-4021"] {
            assert!(back.contains(term), "{term} perso per {lang}: {back}");
        }
    }
    assert!(
        !crate::is_supported("ar"),
        "arabo solo quando il testo misto si legge dritto"
    );
}
