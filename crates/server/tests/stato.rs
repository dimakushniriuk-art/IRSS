//! Prove dello stato per l'IT: guasti veri, blocchi con data, disco, firma.
#![allow(clippy::unwrap_used, missing_docs)]

use ters_industry_core_crypto::{Domain, Signer, SoftKey};
use ters_industry_proto::*;
use ters_industry_server::stato::{self, Spazio};
use ters_industry_server::*;

const NOW: u64 = 1_800_000_000;
const DAY: u64 = 86_400;

fn cert(ca: &SoftKey, key: &SoftKey, serial: u8) -> Certificate {
    Certificate::issue(
        CertBody {
            v: FORMAT_VERSION,
            env: Env::Dev,
            kind: CertKind::Technician,
            serial: [serial; 16],
            subject: "Mario".into(),
            person_id: "prs-mario".into(),
            organization: "TERS Industry".into(),
            company: String::new(),
            customers: vec![],
            key_serial: "SIM".into(),
            public_key: key.public_key().to_sec1(),
            not_before: NOW - DAY,
            not_after: NOW + 365 * DAY,
            issuer: [0; 8],
        },
        ca,
    )
    .unwrap()
}

fn crl(ca: &SoftKey, revocati: Vec<[u8; 16]>, emesso: u64) -> RevocationList {
    RevocationList::issue(Env::Dev, revocati, emesso, NOW + 7 * DAY, ca).unwrap()
}

fn anchor(ca: &SoftKey) -> TrustAnchor {
    TrustAnchor::new(Env::Dev, &ca.public_key())
}

fn cartella(tag: &str) -> std::path::PathBuf {
    let dir =
        std::env::temp_dir().join(format!("ters-industry-stato-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn il_blocco_ricorda_data_autore_e_motivo_dopo_un_riavvio() {
    let ca = SoftKey::generate().unwrap();
    let k = SoftKey::generate().unwrap();
    let dir = cartella("blocco");
    let atteso = {
        let mut b =
            Broker::with_storage(anchor(&ca), crl(&ca, vec![], NOW - 60), &dir, NOW).unwrap();
        b.aggiungi_chiave(cert(&ca, &k, 1), NOW).unwrap();
        b.block_da("Mario", "chiave persa", "Anna", NOW + 10)
            .unwrap();
        b.chiavi_view(NOW + 10)[0].blocco.clone()
    };
    assert!(atteso.contains("da Anna: chiave persa"), "{atteso}");
    let mut b =
        Broker::with_storage(anchor(&ca), crl(&ca, vec![], NOW - 60), &dir, NOW + 90_000).unwrap();
    assert_eq!(b.chiavi_view(NOW + 90_000)[0].blocco, atteso);
    // Un motivo nuovo non cambia la data di nascita.
    b.block_da("Mario", "trovata", "Luca", NOW + 90_001)
        .unwrap();
    let dopo = b.chiavi_view(NOW + 90_001)[0].blocco.clone();
    let data = atteso.split(" da Anna").next().unwrap();
    assert!(
        dopo.starts_with(data) && dopo.contains("modificato il"),
        "{dopo}"
    );
    drop(b);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn blocco_vecchio_senza_data_non_mostra_il_1970() {
    let b = stato::Blocco {
        motivo: "console".into(),
        autore: String::new(),
        da: None,
        cambiato: None,
    };
    assert_eq!(b.descrivi(), "bloccata data non disponibile: console");
}

#[test]
fn tolto_il_blocco_si_dice_se_resta_la_revoca() {
    use std::sync::{Arc, Mutex};
    let ca = SoftKey::generate().unwrap();
    let k = SoftKey::generate().unwrap();
    let mut b = Broker::new(anchor(&ca), crl(&ca, vec![], NOW - 60));
    b.aggiungi_chiave(cert(&ca, &k, 1), NOW).unwrap();
    b.block("Mario", "IT", NOW).unwrap();
    let b = Arc::new(Mutex::new(b));
    let mut s = it::Sportello::new(b.clone());
    let it::Risposta::Fatto(t) = s.rispondi(it::Domanda::Sblocca("prs-mario".into()), NOW) else {
        unreachable!()
    };
    assert!(!t.contains("Attenzione"), "{t}");
    b.lock().unwrap().block("Mario", "IT", NOW).unwrap();
    b.lock()
        .unwrap()
        .carica_revoche(crl(&ca, vec![[1; 16]], NOW), NOW + 1)
        .unwrap();
    let it::Risposta::Fatto(t) = s.rispondi(it::Domanda::Sblocca("prs-mario".into()), NOW + 2)
    else {
        unreachable!()
    };
    assert!(t.contains("resta negato") && t.contains("revocato"), "{t}");
}

#[test]
fn un_rifiuto_non_e_un_guasto_e_una_copia_fallita_si() {
    let ca = SoftKey::generate().unwrap();
    let k = SoftKey::generate().unwrap();
    let mut b = Broker::new(anchor(&ca), crl(&ca, vec![], NOW - 60));
    let c = b.login_challenge(NOW).unwrap();
    let sig = SoftKey::generate()
        .unwrap()
        .sign(Domain::TechLogin, &c)
        .unwrap();
    assert!(b.login(&cert(&ca, &k, 1), c, &sig, NOW).is_err());
    assert!(b.guasti(NOW).is_empty(), "{:?}", b.guasti(NOW));
    b.esito(stato::COPIA, NOW, Ok(()));
    for t in 1..4 {
        b.esito(stato::COPIA, NOW + t, Err("disco staccato".into()));
    }
    let g = b.guasti(NOW + 5);
    assert_eq!(g.len(), 1);
    assert!(g[0].contains("disco staccato") && g[0].contains("ultimo riuscito"));
    // Tre tentativi uguali, una sola riga nel registro.
    let righe = |b: &Broker, p: &str| b.log().iter().filter(|e| e.what.starts_with(p)).count();
    assert_eq!(righe(&b, "GUASTO"), 1);
    b.esito(stato::COPIA, NOW + 9, Ok(()));
    assert!(b.guasti(NOW + 9).is_empty());
    assert_eq!(righe(&b, "RIPRESO"), 1);
}

#[test]
fn elenco_nuovo_ma_piu_vecchio_si_segnala_e_non_si_usa() {
    let ca = SoftKey::generate().unwrap();
    let mut b = Broker::new(anchor(&ca), crl(&ca, vec![[7; 16]], NOW - 60));
    assert!(b.carica_revoche(crl(&ca, vec![], NOW - 600), NOW).is_err());
    assert_eq!(b.revocations_view(NOW).unwrap(), vec![[7; 16]]);
    assert!(b.carica_revoche(crl(&ca, vec![], NOW - 10), NOW).is_ok());
}

#[test]
fn elenco_in_scadenza_avvisa_prima() {
    let ca = SoftKey::generate().unwrap();
    let b = Broker::new(anchor(&ca), crl(&ca, vec![], NOW - 60));
    assert!(b.guasti(NOW).is_empty());
    assert!(b.guasti(NOW + 6 * DAY)[0].contains("scade il"));
    assert!(b.guasti(NOW + 8 * DAY)[0].contains("nessuno può collegarsi"));
}

#[test]
fn la_misura_conta_le_sottocartelle_e_dice_se_e_parziale() {
    let dir = cartella("disco");
    std::fs::create_dir_all(dir.join("backup")).unwrap();
    std::fs::create_dir_all(dir.join("TERS Industry Log/2026/12")).unwrap();
    std::fs::write(dir.join("centralino.sqlite"), vec![0; 3000]).unwrap();
    std::fs::write(dir.join("backup/a.sqlite"), vec![0; 5000]).unwrap();
    std::fs::write(dir.join("TERS Industry Log/2026/12/a.txt"), vec![0; 700]).unwrap();
    let s = stato::misura(&dir, NOW);
    assert_eq!(s.voci["archivio"], 3000);
    assert_eq!(s.voci["copie"], 5000);
    assert_eq!(s.voci["log giornaliero"], 700);
    assert_eq!(s.non_letti, 0);
    assert!(s.libero.is_some());
    assert_eq!(stato::misura(&dir.join("non-esiste"), NOW).non_letti, 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn disco_quasi_pieno_ferma_le_nuove_assistenze_e_poi_riparte() {
    let ca = SoftKey::generate().unwrap();
    let mut b = Broker::new(anchor(&ca), crl(&ca, vec![], NOW - 60));
    let spazio = |libero| Spazio {
        libero: Some(libero),
        misurato: NOW,
        ..Spazio::default()
    };
    b.segna_spazio(spazio(stato::SPAZIO_BASSO - 1));
    assert!(b.disco_ok());
    assert_eq!(b.guasti(NOW).len(), 1);
    b.segna_spazio(spazio(stato::SPAZIO_FINITO - 1));
    assert!(!b.disco_ok());
    b.segna_spazio(spazio(stato::SPAZIO_BASSO));
    assert!(b.disco_ok() && b.guasti(NOW).is_empty());
}

#[test]
fn si_firma_mentre_il_server_scrive() {
    let ca = SoftKey::generate().unwrap();
    let dir = cartella("firma");
    let mut b = Broker::with_storage(anchor(&ca), crl(&ca, vec![], NOW - 60), &dir, NOW).unwrap();
    let key = SoftKey::generate().unwrap();
    let punto = b.punto_registro();
    b.block("Uno", "scritto dopo", NOW + 1).unwrap();
    audit::seal(&dir, &punto, &key, NOW + 2).unwrap();
    audit::verify_with_seals(
        &dir.join("registro.log"),
        &dir.join("registro.firme"),
        Some(&key.public_key()),
    )
    .unwrap();
    // Una riga cambiata a mano si scopre alla firma seguente.
    let p = dir.join("registro.log");
    let t = std::fs::read_to_string(&p).unwrap();
    std::fs::write(&p, t.replacen("scritto dopo", "scritto dxpo", 1)).unwrap();
    assert!(audit::seal(&dir, &b.punto_registro(), &key, NOW + 3).is_err());
    drop(b);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn la_copia_non_ferma_il_server() {
    let ca = SoftKey::generate().unwrap();
    let dir = cartella("copia");
    let mut b = Broker::with_storage(anchor(&ca), crl(&ca, vec![], NOW - 60), &dir, NOW).unwrap();
    b.block("Uno", "prima", NOW + 1).unwrap();
    let copia = store::copia(&dir, NOW + 2).unwrap();
    b.block("Due", "dopo", NOW + 3).unwrap();
    drop(b);
    Broker::restore_storage(&dir, Some(&copia)).unwrap();
    let b = Broker::with_storage(anchor(&ca), crl(&ca, vec![], NOW - 60), &dir, NOW + 4).unwrap();
    assert!(b.is_blocked("Uno") && b.is_blocked("Due"));
    drop(b);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn chi_riparte_aspetta_che_il_vecchio_esca() {
    use std::time::Duration;
    let dir = cartella("riavvio");
    assert!(store::attendi_libera(&dir, Duration::ZERO));
    let vecchio = store::lock_dir(&dir).unwrap();
    assert!(!store::attendi_libera(&dir, Duration::from_millis(150)));
    let filo = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        drop(vecchio);
    });
    assert!(store::attendi_libera(&dir, Duration::from_secs(10)));
    filo.join().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}
