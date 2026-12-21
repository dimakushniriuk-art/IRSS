#![allow(clippy::unwrap_used, clippy::panic)]

use super::*;
use irss_core_crypto::SoftKey;

const NOW: u64 = 1_800_000_000;

fn setup(version: &str) -> (tempfile::TempDir, SoftKey, Vec<u8>) {
    let d = tempfile::tempdir().unwrap();
    let src = d.path().join("src");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(src.join("irss-ui-tech.exe"), b"programma nuovo").unwrap();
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
        std::fs::read(inst.version_dir(m.version).join("irss-ui-tech.exe")).unwrap(),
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
    std::fs::write(src.join("irss-ui-tech.exe"), b"programma alterato").unwrap();
    assert!(matches!(
        inst.apply(&bytes, &src, &policy(&key), NOW),
        Err(UpdateError::BadFile(n)) if n == "irss-ui-tech.exe"
    ));
    assert_eq!(inst.active(), None);
    std::fs::remove_file(src.join("glossario.txt")).unwrap();
    assert!(inst.apply(&bytes, &src, &policy(&key), NOW).is_err());
}

#[test]
fn nomi_e_versioni() {
    assert!(safe_name("irss-ui-tech.exe"));
    for bad in ["", "..", "a/b", "a\\b", "C:x", "con fine spazio "] {
        assert!(!safe_name(bad), "{bad}");
    }
    assert_eq!("1.2.3".parse::<Version>().unwrap(), Version(1, 2, 3));
    assert!("1.2".parse::<Version>().is_err());
    assert!(Version(1, 10, 0) > Version(1, 9, 9));
}
