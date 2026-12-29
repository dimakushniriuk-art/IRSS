#![allow(clippy::unwrap_used, clippy::panic)]

use super::*;
use ters_industry_core_crypto::SoftKey;

const NOW: u64 = 1_800_000_000;

fn setup(version: &str) -> (tempfile::TempDir, SoftKey, Vec<u8>) {
    let d = tempfile::tempdir().unwrap();
    let src = d.path().join("src");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(src.join("ters-industry-technician.exe"), b"programma nuovo").unwrap();
    std::fs::write(src.join("glossario.txt"), b"PLC").unwrap();
    let key = SoftKey::generate().unwrap();
    let m = Manifest::for_dir(
        &src,
        "tecnico",
        "dev",
        version.parse().unwrap(),
        NOW,
        30,
        "prova",
    )
    .unwrap();
    let bytes = m.sign(&key).unwrap();
    (d, key, bytes)
}

fn policy(key: &SoftKey) -> Policy {
    Policy {
        key: key.public_key(),
        component: "tecnico".into(),
        channel: "dev".into(),
    }
}

#[test]
fn installa_e_rifiuta_downgrade_e_ripetizione() {
    let (d, key, bytes) = setup("1.2.0");
    let inst = Install::new(&d.path().join("inst"));
    let m = inst
        .apply(&bytes, &d.path().join("src"), &policy(&key), NOW + 10)
        .unwrap();
    assert_eq!(m.version, Version(1, 2, 0));
    assert_eq!(inst.active(), Some(Version(1, 2, 0)));
    assert_eq!(
        std::fs::read(
            inst.version_dir(m.version)
                .join("ters-industry-technician.exe")
        )
        .unwrap(),
        b"programma nuovo"
    );
    // Lo stesso manifesto una seconda volta: rifiutato.
    assert!(matches!(
        inst.apply(&bytes, &d.path().join("src"), &policy(&key), NOW + 20),
        Err(UpdateError::Downgrade { .. })
    ));
    // Una versione più vecchia, firmata correttamente: rifiutata.
    let old = Manifest::for_dir(
        &d.path().join("src"),
        "tecnico",
        "dev",
        Version(1, 1, 9),
        NOW,
        30,
        "",
    )
    .unwrap()
    .sign(&key)
    .unwrap();
    assert!(matches!(
        inst.apply(&old, &d.path().join("src"), &policy(&key), NOW + 20),
        Err(UpdateError::Downgrade { .. })
    ));
    // Anche se qualcuno riporta indietro «attiva.txt».
    std::fs::write(d.path().join("inst/attiva.txt"), "1.0.0").unwrap();
    assert!(matches!(
        inst.apply(&old, &d.path().join("src"), &policy(&key), NOW + 20),
        Err(UpdateError::Downgrade { .. })
    ));
}

#[test]
fn firma_chiave_e_destinazione() {
    let (d, key, mut bytes) = setup("1.0.0");
    let inst = Install::new(&d.path().join("inst"));
    let src = d.path().join("src");
    let other = SoftKey::generate().unwrap();
    assert!(matches!(
        inst.apply(&bytes, &src, &policy(&other), NOW),
        Err(UpdateError::BadSignature)
    ));
    let mut p = policy(&key);
    p.component = "cliente".into();
    assert!(matches!(
        inst.apply(&bytes, &src, &p, NOW),
        Err(UpdateError::Mismatch(_))
    ));
    let mut p = policy(&key);
    p.channel = "prod".into();
    assert!(matches!(
        inst.apply(&bytes, &src, &p, NOW),
        Err(UpdateError::Mismatch(_))
    ));
    // Un byte cambiato nel manifesto.
    let n = bytes.len() / 2;
    bytes[n] ^= 1;
    assert!(inst.apply(&bytes, &src, &policy(&key), NOW).is_err());
    assert_eq!(inst.active(), None);
}

#[test]
fn scadenza() {
    let (d, key, bytes) = setup("1.0.0");
    let inst = Install::new(&d.path().join("inst"));
    let src = d.path().join("src");
    assert!(matches!(
        inst.apply(&bytes, &src, &policy(&key), NOW + 31 * 86_400),
        Err(UpdateError::Expired)
    ));
    assert!(matches!(
        inst.apply(&bytes, &src, &policy(&key), NOW - 3600),
        Err(UpdateError::Expired)
    ));
    assert!(Manifest::for_dir(&src, "tecnico", "dev", Version(1, 0, 0), NOW, 365, "").is_err());
}

#[test]
fn file_alterato_non_attiva_nulla() {
    let (d, key, bytes) = setup("2.0.0");
    let inst = Install::new(&d.path().join("inst"));
    let src = d.path().join("src");
    std::fs::write(
        src.join("ters-industry-technician.exe"),
        b"programma alterato",
    )
    .unwrap();
    assert!(matches!(
        inst.apply(&bytes, &src, &policy(&key), NOW),
        Err(UpdateError::BadFile(n)) if n == "ters-industry-technician.exe"
    ));
    assert_eq!(inst.active(), None);
    std::fs::remove_file(src.join("glossario.txt")).unwrap();
    assert!(inst.apply(&bytes, &src, &policy(&key), NOW).is_err());
}

#[test]
fn nomi_e_versioni() {
    assert!(safe_name("ters-industry-technician.exe"));
    for bad in ["", "..", "a/b", "a\\b", "C:x", "con fine spazio "] {
        assert!(!safe_name(bad), "{bad}");
    }
    assert_eq!("1.2.3".parse::<Version>().unwrap(), Version(1, 2, 3));
    assert!("1.2".parse::<Version>().is_err());
    assert!(Version(1, 10, 0) > Version(1, 9, 9));
}

/// Interruzione tra i due file di stato: la versione nuova è già attiva e
/// quella vecchia resta rifiutata.
#[test]
fn fermato_a_meta_la_versione_nuova_e_attiva() {
    let (d, key, bytes) = setup("1.2.0");
    let inst = Install::new(&d.path().join("inst"));
    std::fs::create_dir_all(d.path().join("inst/massima-vista.txt")).unwrap();
    assert!(
        inst.apply(&bytes, &d.path().join("src"), &policy(&key), NOW + 10)
            .is_err()
    );
    assert_eq!(inst.active(), Some(Version(1, 2, 0)));
    assert_eq!(inst.highest_seen(), Some(Version(1, 2, 0)));
}

/// Centralino finto: `len` byte di file, a pezzi da 1000.
struct Pezzi(usize);

impl ters_industry_transport::ServerHandler for Pezzi {
    fn authorize_join(&self, _: [u8; 16], _: u8, _: [u8; 16]) -> Result<(), String> {
        Err("no".into())
    }
    fn api(&self, request: &[u8]) -> Vec<u8> {
        let Ok(ters_industry_proto::ApiRequest::FetchUpdateFile { offset, .. }) =
            ters_industry_proto::ApiRequest::from_bytes(request)
        else {
            panic!()
        };
        let n = (self.0 - offset as usize).min(1000);
        ters_industry_proto::ApiResponse::UpdateChunk {
            data: vec![7; n],
            last: offset as usize + n == self.0,
        }
        .to_bytes()
        .unwrap()
    }
}

async fn scarica(len: usize, size: u64) -> Result<Vec<u8>, String> {
    let relay = ters_industry_transport::RelayServer::bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let addr = relay.local_addr().unwrap();
    let cert = relay.certificate_der();
    tokio::spawn(relay.serve(std::sync::Arc::new(Pezzi(len))));
    let client = ters_industry_transport::RelayClient::new(addr, &cert).unwrap();
    let mut api = client.api().await.unwrap();
    let file = FileEntry {
        name: "ters-industry-technician.exe".into(),
        size,
        sha256: vec![0; 32],
    };
    fetch::download(&mut api, "tecnico", &file).await
}

/// Il centralino chiude chi fa più di 20 richieste al secondo: un programma di
/// molti pezzi deve arrivare lo stesso.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_file_di_molti_pezzi_si_scarica() {
    assert_eq!(scarica(45_500, 45_500).await.unwrap().len(), 45_500);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn un_file_piu_lungo_del_manifesto_si_ferma() {
    assert!(scarica(1_000_000, 2_500).await.is_err());
}

#[test]
fn programma_aperto_rifiuta_aggiornamento() {
    let (d, key, bytes) = setup("1.2.0");
    let inst = Install::new(&d.path().join("inst"));
    std::fs::create_dir_all(d.path().join("inst")).unwrap();
    std::fs::write(
        d.path().join("inst").join("in-esecuzione"),
        std::process::id().to_string(),
    )
    .unwrap();
    let err = inst
        .apply(&bytes, &d.path().join("src"), &policy(&key), NOW + 10)
        .unwrap_err();
    assert!(err.to_string().contains("programma aperto"), "{err}");
}

#[test]
fn programma_chiuso_non_blocca_aggiornamento() {
    let (d, key, bytes) = setup("1.2.0");
    let inst = Install::new(&d.path().join("inst"));
    std::fs::create_dir_all(d.path().join("inst").join("versioni").join("1.0.0")).unwrap();
    std::fs::write(
        d.path()
            .join("inst")
            .join("versioni")
            .join("1.0.0")
            .join("in-esecuzione"),
        "999999",
    )
    .unwrap();
    inst.apply(&bytes, &d.path().join("src"), &policy(&key), NOW + 10)
        .unwrap();
}

#[test]
fn programma_aperto_nella_cartella_versione_rifiuta() {
    let (d, key, bytes) = setup("1.2.0");
    let inst = Install::new(&d.path().join("inst"));
    let ver = d.path().join("inst").join("versioni").join("1.0.0");
    std::fs::create_dir_all(&ver).unwrap();
    std::fs::write(ver.join("in-esecuzione"), std::process::id().to_string()).unwrap();
    let err = inst
        .apply(&bytes, &d.path().join("src"), &policy(&key), NOW + 10)
        .unwrap_err();
    assert!(err.to_string().contains("programma aperto"), "{err}");
}
