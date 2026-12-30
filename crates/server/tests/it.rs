//! Prove della schermata IT: aggiunta con chiave madre, blocco senza.
#![allow(clippy::unwrap_used, clippy::panic, missing_docs)]

use ters_industry_core_crypto::{Signer, SoftKey};
use ters_industry_proto::*;
use ters_industry_server::*;

const NOW: u64 = 1_800_000_000;
const DAY: u64 = 86_400;

fn cert(
    ca: &SoftKey,
    kind: CertKind,
    key: &SoftKey,
    subject: &str,
    org: &str,
    serial: u8,
) -> Certificate {
    Certificate::issue(
        CertBody {
            v: FORMAT_VERSION,
            env: Env::Dev,
            kind,
            serial: [serial; 16],
            subject: subject.into(),
            person_id: format!("prs-{subject}"),
            organization: org.into(),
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

fn crl(ca: &SoftKey) -> RevocationList {
    RevocationList::issue(Env::Dev, vec![], NOW - 60, NOW + 7 * DAY, ca).unwrap()
}

fn condiviso(b: Broker) -> std::sync::Arc<std::sync::Mutex<Broker>> {
    std::sync::Arc::new(std::sync::Mutex::new(b))
}

/// Come fa la finestra: chiede la sfida, la chiave madre firma, il server controlla.
fn carica_con(
    s: &mut it::Sportello,
    madre: &SoftKey,
    c: &Certificate,
    sostituisci: bool,
) -> it::Risposta {
    let it::Risposta::Sfida(sfida) = s.rispondi(it::Domanda::Sfida, NOW) else {
        panic!("manca la sfida");
    };
    let cert = c.to_bytes().unwrap();
    let firma = it::firma_con(madre, &sfida, &cert, sostituisci).unwrap();
    s.rispondi(
        it::Domanda::Carica {
            cert,
            firma,
            sostituisci,
        },
        NOW,
    )
}

fn cartella(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("ters-industry-it-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Certificato della stessa persona con un'altra chiave.
fn di(ca: &SoftKey, key: &SoftKey, serial: u8, da: u64) -> Certificate {
    let mut b = cert(
        ca,
        CertKind::Technician,
        key,
        "Mario",
        "TERS Industry",
        serial,
    )
    .peek()
    .unwrap();
    b.not_before = da;
    Certificate::issue(b, ca).unwrap()
}

fn entra(b: &mut Broker, k: &SoftKey, c: &Certificate, now: u64) -> Result<Id, BrokerError> {
    let ch = b.login_challenge(now).unwrap();
    let sig = k
        .sign(ters_industry_core_crypto::Domain::TechLogin, &ch)
        .unwrap();
    b.login(c, ch, &sig, now)
}

#[test]
fn la_madre_firma_una_sfida_e_un_altra_chiave_no() {
    let ca = SoftKey::generate().unwrap();
    let k = SoftKey::generate().unwrap();
    let b = condiviso(Broker::new(
        TrustAnchor::new(Env::Dev, &ca.public_key()),
        crl(&ca),
    ));
    let mut s = it::Sportello::new(b.clone());
    let c = cert(&ca, CertKind::Machine, &k, "MAC-1", "Cliente", 1);
    let altra = SoftKey::generate().unwrap();
    assert!(matches!(
        carica_con(&mut s, &altra, &c, false),
        it::Risposta::Errore(_)
    ));
    assert!(it::cerca(&b.lock().unwrap(), "", NOW).is_empty());
    assert!(matches!(
        carica_con(&mut s, &ca, &c, false),
        it::Risposta::Fatto(_)
    ));
    assert_eq!(it::cerca(&b.lock().unwrap(), "mac", NOW).len(), 1);
}

#[test]
fn la_firma_madre_vale_una_volta_per_un_certificato_e_un_azione() {
    let ca = SoftKey::generate().unwrap();
    let [k1, k2] = [(); 2].map(|()| SoftKey::generate().unwrap());
    let b = condiviso(Broker::new(
        TrustAnchor::new(Env::Dev, &ca.public_key()),
        crl(&ca),
    ));
    let mut s = it::Sportello::new(b.clone());
    let c1 = cert(&ca, CertKind::Machine, &k1, "MAC-1", "Cliente", 1)
        .to_bytes()
        .unwrap();
    let c2 = cert(&ca, CertKind::Machine, &k2, "MAC-2", "Cliente", 2)
        .to_bytes()
        .unwrap();
    let mut prova = |firmato: &[u8], mandato: &[u8], sost_firmata, ripeti: bool| {
        let it::Risposta::Sfida(sfida) = s.rispondi(it::Domanda::Sfida, NOW) else {
            panic!("manca la sfida");
        };
        let firma = it::firma_con(&ca, &sfida, firmato, sost_firmata).unwrap();
        let d = it::Domanda::Carica {
            cert: mandato.to_vec(),
            firma,
            sostituisci: false,
        };
        let r = s.rispondi(d.clone(), NOW);
        if ripeti { s.rispondi(d, NOW) } else { r }
    };
    assert!(matches!(
        prova(&c1, &c2, false, false),
        it::Risposta::Errore(_)
    ));
    assert!(matches!(
        prova(&c1, &c1, true, false),
        it::Risposta::Errore(_)
    ));
    assert!(it::cerca(&b.lock().unwrap(), "", NOW).is_empty());
    assert!(matches!(
        prova(&c1, &c1, false, true),
        it::Risposta::Errore(_)
    ));
    assert_eq!(it::cerca(&b.lock().unwrap(), "", NOW).len(), 1);
}

#[test]
fn un_file_col_nome_giusto_non_e_la_chiave_madre() {
    let dir = cartella("finta");
    let sfida = [7u8; 16];
    assert!(it::firma_madre(&dir, &sfida, b"c", false).is_err());
    for finta in [&b""[..], &b"presente"[..]] {
        std::fs::write(dir.join("madre.key"), finta).unwrap();
        assert!(it::firma_madre(&dir, &sfida, b"c", false).is_err());
    }
    let ca = SoftKey::generate().unwrap();
    std::fs::write(dir.join("madre.key"), &ca.secret()[..]).unwrap();
    // Con le chiavi vere nessun file vale come chiave madre.
    assert_eq!(
        it::firma_madre(&dir, &sfida, b"c", false).is_ok(),
        cfg!(feature = "sim-usb")
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn la_finestra_gestisce_un_server_dall_altra_parte_del_canale() {
    use std::io::Write;
    let ca = SoftKey::generate().unwrap();
    let k = SoftKey::generate().unwrap();
    let b = condiviso(Broker::new(
        TrustAnchor::new(Env::Dev, &ca.public_key()),
        crl(&ca),
    ));
    let ascolto = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let dove = ascolto.local_addr().unwrap();
    let server = b.clone();
    let filo = std::thread::spawn(move || {
        for _ in 0..2 {
            let (mut c, _) = ascolto.accept().unwrap();
            it::servi(&mut c, &mut it::Sportello::new(server.clone()), || NOW);
        }
    });
    let mut c = std::net::TcpStream::connect(dove).unwrap();
    let it::Risposta::Sfida(sfida) = it::chiedi(&mut c, &it::Domanda::Sfida).unwrap() else {
        panic!("manca la sfida");
    };
    let cert = cert(&ca, CertKind::Machine, &k, "MAC-1", "Cliente", 1)
        .to_bytes()
        .unwrap();
    let firma = it::firma_con(&ca, &sfida, &cert, false).unwrap();
    let r = it::chiedi(
        &mut c,
        &it::Domanda::Carica {
            cert,
            firma,
            sostituisci: false,
        },
    )
    .unwrap();
    assert!(matches!(r, it::Risposta::Fatto(_)));
    it::chiedi(
        &mut c,
        &it::Domanda::Blocca {
            id: "prs-MAC-1".into(),
            motivo: "persa\n(finto)".into(),
            autore: "Anna".into(),
        },
    )
    .unwrap();
    let it::Risposta::Elenco(v) = it::chiedi(&mut c, &it::Domanda::Elenco("mac".into())).unwrap()
    else {
        panic!("manca l'elenco");
    };
    assert!(v[0].bloccata);
    drop(c);
    // Una lunghezza assurda chiude il collegamento, non il server.
    let mut c = std::net::TcpStream::connect(dove).unwrap();
    c.write_all(&u32::MAX.to_le_bytes()).unwrap();
    filo.join().unwrap();
    assert!(it::chiedi(&mut c, &it::Domanda::Stato).is_err());
    assert_eq!(it::cerca(&b.lock().unwrap(), "", NOW).len(), 1);
}

#[test]
fn chiave_rimossa_non_rientra_finche_non_si_aggiunge() {
    let ca = SoftKey::generate().unwrap();
    let k = SoftKey::generate().unwrap();
    let c = di(&ca, &k, 2, NOW - DAY);
    let dir = cartella("rimossa");
    let anchor = TrustAnchor::new(Env::Dev, &ca.public_key());
    {
        let mut b = Broker::with_storage(anchor.clone(), crl(&ca), &dir, NOW).unwrap();
        let token = entra(&mut b, &k, &c, NOW).unwrap();
        b.remove_key("prs-Mario", NOW + 1).unwrap();
        assert!(b.connect_challenge(&token, NOW + 2).is_err());
        assert!(entra(&mut b, &k, &c, NOW + 2).is_err());
    }
    let mut b = Broker::with_storage(anchor.clone(), crl(&ca), &dir, NOW + 3).unwrap();
    assert!(entra(&mut b, &k, &c, NOW + 4).is_err());
    b.aggiungi_chiave(c.clone(), NOW + 5).unwrap();
    entra(&mut b, &k, &c, NOW + 6).unwrap();
    drop(b);
    let mut b = Broker::with_storage(anchor, crl(&ca), &dir, NOW + 7).unwrap();
    entra(&mut b, &k, &c, NOW + 8).unwrap();
    drop(b);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn sostituita_la_vecchia_e_la_riserva_non_entrano() {
    let ca = SoftKey::generate().unwrap();
    let [vecchia, riserva, nuova, altro] = [(); 4].map(|()| SoftKey::generate().unwrap());
    let mut b = Broker::new(TrustAnchor::new(Env::Dev, &ca.public_key()), crl(&ca));
    let cv = di(&ca, &vecchia, 2, NOW - DAY);
    let cr = di(&ca, &riserva, 3, NOW - DAY);
    let cn = di(&ca, &nuova, 4, NOW - 60);
    assert!(b.sostituisci_chiave(cn.clone(), NOW).is_err());
    b.aggiungi_chiave(cv.clone(), NOW).unwrap();
    assert!(b.sostituisci_chiave(cv.clone(), NOW).is_err());
    let c_altro = cert(
        &ca,
        CertKind::Technician,
        &altro,
        "Luca",
        "TERS Industry",
        9,
    );
    b.aggiungi_chiave(c_altro.clone(), NOW).unwrap();
    b.sostituisci_chiave(cn.clone(), NOW + 1).unwrap();
    assert!(entra(&mut b, &vecchia, &cv, NOW + 2).is_err());
    assert!(entra(&mut b, &riserva, &cr, NOW + 2).is_err());
    entra(&mut b, &nuova, &cn, NOW + 2).unwrap();
    entra(&mut b, &altro, &c_altro, NOW + 2).unwrap();
    b.aggiungi_chiave(cr.clone(), NOW + 3).unwrap();
    entra(&mut b, &riserva, &cr, NOW + 4).unwrap();
    assert!(entra(&mut b, &vecchia, &cv, NOW + 4).is_err());
}

#[test]
fn sblocco_col_nome_toglie_il_blocco_della_persona() {
    let ca = SoftKey::generate().unwrap();
    let k = SoftKey::generate().unwrap();
    let c = di(&ca, &k, 2, NOW - DAY);
    let mut b = Broker::new(TrustAnchor::new(Env::Dev, &ca.public_key()), crl(&ca));
    b.aggiungi_chiave(c.clone(), NOW).unwrap();
    for (blocco, sblocco) in [
        ("Mario", "Mario"),
        ("Mario", "prs-Mario"),
        ("prs-Mario", "Mario"),
    ] {
        b.block(blocco, "IT", NOW + 1).unwrap();
        assert!(it::cerca(&b, "mario", NOW)[0].bloccata);
        assert!(entra(&mut b, &k, &c, NOW + 2).is_err());
        b.unblock(sblocco, NOW + 3).unwrap();
        entra(&mut b, &k, &c, NOW + 4).unwrap();
    }
}

#[test]
fn togliere_per_nome_rifiuta_gli_omonimi() {
    let ca = SoftKey::generate().unwrap();
    let [k1, k2] = [(); 2].map(|()| SoftKey::generate().unwrap());
    let mut b = Broker::new(TrustAnchor::new(Env::Dev, &ca.public_key()), crl(&ca));
    b.aggiungi_chiave(di(&ca, &k1, 2, NOW - DAY), NOW).unwrap();
    let mut altro = di(&ca, &k2, 3, NOW - DAY).peek().unwrap();
    altro.person_id = "prs-mario-2".into();
    let c2 = Certificate::issue(altro, &ca).unwrap();
    b.aggiungi_chiave(c2.clone(), NOW).unwrap();
    assert!(b.remove_key("Mario", NOW + 1).is_err());
    b.remove_key("prs-Mario", NOW + 1).unwrap();
    assert_eq!(it::cerca(&b, "", NOW).len(), 1);
    entra(&mut b, &k2, &c2, NOW + 2).unwrap();
}

#[test]
fn una_copia_vecchia_non_riabilita_una_chiave_tolta() {
    let ca = SoftKey::generate().unwrap();
    let k = SoftKey::generate().unwrap();
    let c = di(&ca, &k, 2, NOW - DAY);
    let dir = cartella("copia");
    let anchor = TrustAnchor::new(Env::Dev, &ca.public_key());
    let copia = {
        let mut b = Broker::with_storage(anchor.clone(), crl(&ca), &dir, NOW).unwrap();
        entra(&mut b, &k, &c, NOW).unwrap();
        let copia = b.backup(NOW + 1).unwrap();
        b.remove_key("Mario", NOW + 2).unwrap();
        copia
    };
    Broker::restore_storage(&dir, Some(&copia)).unwrap();
    let mut b = Broker::with_storage(anchor, crl(&ca), &dir, NOW + 3).unwrap();
    assert!(entra(&mut b, &k, &c, NOW + 4).is_err());
    drop(b);
    let _ = std::fs::remove_dir_all(&dir);
}
