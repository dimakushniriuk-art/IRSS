//! Prove dell'approvazione dei PC: chiede il PC, decide l'IT con la chiave madre.
#![allow(clippy::unwrap_used, clippy::panic, missing_docs)]

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use ters_industry_core_crypto::{Domain, Signer, SoftKey, hex};
use ters_industry_proto::connect::{ASK_INSTALL, codice_pc};
use ters_industry_proto::*;
use ters_industry_server::pc::PcVista;
use ters_industry_server::*;

const NOW: u64 = 1_800_000_000;
const DAY: u64 = 86_400;
const CODICE: &str = "K7M4X9PR";

struct Titolare {
    hw: SoftKey,
    pc: SoftKey,
    cert: Certificate,
    role: ConnectRole,
    seriale: &'static str,
    inst: &'static str,
}

struct Mondo {
    ca: SoftKey,
    dir: PathBuf,
    broker: Arc<Mutex<Broker>>,
    macchina: Titolare,
    tecnico: Titolare,
}

fn titolare(ca: &SoftKey, kind: CertKind, nome: &str, org: &str, clienti: &[&str]) -> Titolare {
    let hw = SoftKey::generate().unwrap();
    let tecnico = kind == CertKind::Technician;
    let seriale = if tecnico { "SIM-T1" } else { "SIM-1" };
    let cert = Certificate::issue(
        CertBody {
            v: FORMAT_VERSION,
            env: Env::Dev,
            kind,
            serial: [if tecnico { 2 } else { 1 }; 16],
            subject: nome.into(),
            person_id: format!("prs-{nome}"),
            organization: org.into(),
            company: String::new(),
            customers: clienti.iter().map(|c| (*c).to_owned()).collect(),
            key_serial: seriale.into(),
            public_key: hw.public_key().to_sec1(),
            not_before: NOW - DAY,
            not_after: NOW + 365 * DAY,
            issuer: [0; 8],
        },
        ca,
    )
    .unwrap();
    Titolare {
        hw,
        pc: SoftKey::generate().unwrap(),
        cert,
        role: if tecnico {
            ConnectRole::Technician
        } else {
            ConnectRole::Customer
        },
        seriale,
        inst: if tecnico { "inst-t" } else { "inst-c" },
    }
}

fn apri(ca: &SoftKey, dir: &std::path::Path) -> Broker {
    let crl = RevocationList::issue(Env::Dev, vec![], NOW - 60, NOW + 7 * DAY, ca).unwrap();
    Broker::with_storage(TrustAnchor::new(Env::Dev, &ca.public_key()), crl, dir, NOW).unwrap()
}

fn mondo(tag: &str, clienti: &[&str]) -> Mondo {
    let ca = SoftKey::generate().unwrap();
    let dir = std::env::temp_dir().join(format!("ters-industry-pc-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut b = apri(&ca, &dir);
    let macchina = titolare(&ca, CertKind::Machine, "MAC-0001", "Cliente Srl", &[]);
    let tecnico = titolare(&ca, CertKind::Technician, "Mario Rossi", "Tecnico", clienti);
    b.register_machine(macchina.cert.clone(), NOW).unwrap();
    Mondo {
        ca,
        dir,
        broker: Arc::new(Mutex::new(b)),
        macchina,
        tecnico,
    }
}

fn entra(b: &mut Broker, t: &Titolare) -> Id {
    let c = b.login_challenge(NOW).unwrap();
    let sig = t.hw.sign(Domain::TechLogin, &c).unwrap();
    b.login(&t.cert, c, &sig, NOW).unwrap()
}

fn claim(t: &Titolare, message: &str, nonce: [u8; 32], fields: Vec<String>) -> ConnectClaim {
    ConnectClaim {
        message: message.into(),
        version: 1,
        role: t.role,
        key_serial: t.seriale.into(),
        install_id: t.inst.into(),
        session: String::new(),
        nonce,
        fields,
    }
}

/// Il PC chiede, firmando con `firma` e dichiarando la chiave di `pc`.
fn chiede(
    b: &mut Broker,
    t: &Titolare,
    pc: &SoftKey,
    firma: &SoftKey,
) -> Result<bool, BrokerError> {
    let token = entra(b, t);
    let nonce = b.connect_challenge(&token, NOW).unwrap();
    let chiave = pc.public_key().to_sec1();
    let sig = claim(t, ASK_INSTALL, nonce, vec![hex(&chiave)])
        .sign(firma)
        .unwrap();
    b.chiedi_pc(&token, t.inst, &chiave, &nonce, &sig, NOW)
}

fn registra(b: &mut Broker, t: &Titolare) -> Result<u64, BrokerError> {
    let token = entra(b, t);
    let nonce = b.connect_challenge(&token, NOW).unwrap();
    let c = claim(t, "RegisterCode", nonce, vec![CODICE.into(), String::new()]);
    let (hw, inst) = (c.sign(&t.hw).unwrap(), c.sign(&t.pc).unwrap());
    b.register_code(
        &token,
        &SecretCode(CODICE.into()),
        t.inst,
        &nonce,
        &hw,
        &inst,
        NOW,
    )
}

fn cerca(b: &mut Broker, t: &Titolare) -> bool {
    let token = entra(b, t);
    let nonce = b.connect_challenge(&token, NOW).unwrap();
    let c = claim(t, "LookupCode", nonce, vec![CODICE.into(), String::new()]);
    let (hw, inst) = (c.sign(&t.hw).unwrap(), c.sign(&t.pc).unwrap());
    b.lookup_code(
        &token,
        &SecretCode(CODICE.into()),
        t.inst,
        &nonce,
        &hw,
        &inst,
        NOW,
    )
    .is_ok()
}

fn elenco(m: &Mondo) -> Vec<PcVista> {
    m.broker.lock().unwrap().pc_view(NOW)
}

fn approva(m: &Mondo, madre: &SoftKey, impronta: [u8; 32], firmata: [u8; 32]) -> bool {
    let mut s = it::Sportello::new(m.broker.clone());
    let it::Risposta::Sfida(sfida) = s.rispondi(it::Domanda::Sfida, NOW) else {
        panic!("manca la sfida");
    };
    let firma = it::firma_pc_con(madre, &sfida, &firmata).unwrap();
    let d = it::Domanda::ApprovaPc { impronta, firma };
    let esito = matches!(s.rispondi(d.clone(), NOW), it::Risposta::Fatto(_));
    // La sfida vale una volta.
    assert!(matches!(s.rispondi(d, NOW), it::Risposta::Errore(_)));
    esito
}

#[test]
fn un_pc_nuovo_lavora_solo_dopo_la_chiave_madre() {
    let m = mondo("nuovo", &["Cliente Srl"]);
    for t in [&m.macchina, &m.tecnico] {
        assert!(!chiede(&mut m.broker.lock().unwrap(), t, &t.pc, &t.pc).unwrap());
        // Chiedere di nuovo non crea un'altra voce.
        assert!(!chiede(&mut m.broker.lock().unwrap(), t, &t.pc, &t.pc).unwrap());
    }
    assert!(registra(&mut m.broker.lock().unwrap(), &m.macchina).is_err());
    let attesa = elenco(&m);
    assert_eq!(attesa.len(), 2);
    assert_eq!(
        attesa[0].codice,
        codice_pc(&m.macchina.pc.public_key().to_sec1())
    );
    let altra = SoftKey::generate().unwrap();
    assert!(!approva(&m, &altra, attesa[0].impronta, attesa[0].impronta));
    assert!(!approva(&m, &m.ca, attesa[0].impronta, attesa[1].impronta));
    assert!(registra(&mut m.broker.lock().unwrap(), &m.macchina).is_err());
    for p in &attesa {
        assert!(approva(&m, &m.ca, p.impronta, p.impronta));
    }
    assert!(
        chiede(
            &mut m.broker.lock().unwrap(),
            &m.macchina,
            &m.macchina.pc,
            &m.macchina.pc
        )
        .unwrap()
    );
    registra(&mut m.broker.lock().unwrap(), &m.macchina).unwrap();
    assert!(cerca(&mut m.broker.lock().unwrap(), &m.tecnico));
}

#[test]
fn il_certificato_decide_i_clienti_del_tecnico() {
    let m = mondo("clienti", &["Altro Cliente"]);
    for t in [&m.macchina, &m.tecnico] {
        chiede(&mut m.broker.lock().unwrap(), t, &t.pc, &t.pc).unwrap();
    }
    for p in elenco(&m) {
        assert!(approva(&m, &m.ca, p.impronta, p.impronta));
    }
    registra(&mut m.broker.lock().unwrap(), &m.macchina).unwrap();
    assert!(!cerca(&mut m.broker.lock().unwrap(), &m.tecnico));
}

#[test]
fn chi_non_ha_la_chiave_del_pc_non_chiede() {
    let m = mondo("firma", &[]);
    let ladro = SoftKey::generate().unwrap();
    let t = &m.macchina;
    assert!(chiede(&mut m.broker.lock().unwrap(), t, &t.pc, &ladro).is_err());
    assert!(elenco(&m).is_empty());
    // Stesso identificativo, chiave diversa: non prende il posto di quello approvato.
    chiede(&mut m.broker.lock().unwrap(), t, &t.pc, &t.pc).unwrap();
    let i = elenco(&m)[0].impronta;
    assert!(approva(&m, &m.ca, i, i));
    assert!(!chiede(&mut m.broker.lock().unwrap(), t, &ladro, &ladro).unwrap());
    assert_eq!(elenco(&m).len(), 1);
}

#[test]
fn approvazione_e_rimozione_restano_dopo_il_riavvio() {
    let mut m = mondo("riavvio", &[]);
    let t = &m.macchina;
    chiede(&mut m.broker.lock().unwrap(), t, &t.pc, &t.pc).unwrap();
    let i = elenco(&m)[0].impronta;
    assert!(approva(&m, &m.ca, i, i));
    let copia = m.broker.lock().unwrap().backup(NOW + 1).unwrap();
    m.broker = Arc::new(Mutex::new(Broker::new(
        TrustAnchor::new(Env::Dev, &m.ca.public_key()),
        RevocationList::issue(Env::Dev, vec![], NOW - 60, NOW + DAY, &m.ca).unwrap(),
    )));
    m.broker = Arc::new(Mutex::new(apri(&m.ca, &m.dir)));
    registra(&mut m.broker.lock().unwrap(), &m.macchina).unwrap();
    m.broker.lock().unwrap().togli_pc(&i, NOW).unwrap();
    assert!(registra(&mut m.broker.lock().unwrap(), &m.macchina).is_err());
    assert!(elenco(&m).is_empty());
    // Una copia più vecchia non fa tornare il PC tolto.
    m.broker = Arc::new(Mutex::new(Broker::new(
        TrustAnchor::new(Env::Dev, &m.ca.public_key()),
        RevocationList::issue(Env::Dev, vec![], NOW - 60, NOW + DAY, &m.ca).unwrap(),
    )));
    Broker::restore_storage(&m.dir, Some(&copia)).unwrap();
    m.broker = Arc::new(Mutex::new(apri(&m.ca, &m.dir)));
    assert!(elenco(&m).is_empty());
    assert!(registra(&mut m.broker.lock().unwrap(), &m.macchina).is_err());
}

#[test]
fn una_chiave_non_riempie_l_attesa() {
    let m = mondo("tanti", &[]);
    for _ in 0..10 {
        let pc = SoftKey::generate().unwrap();
        chiede(&mut m.broker.lock().unwrap(), &m.macchina, &pc, &pc).unwrap();
    }
    assert_eq!(elenco(&m).len(), 3);
}
