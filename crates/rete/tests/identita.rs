//! Identità del processo di rete e tubo chat (passo 4).
#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::process::Command;
use ters_industry_rete::{account, chat_verso_cliente, schermo_durante_verifica};
use ters_industry_sessione_nt::{NOME_SERVIZIO_RETE, sid_rete};

#[test]
fn query_rete_non_installata() {
    let exe = env!("CARGO_BIN_EXE_ters-industry-rete");
    let out = Command::new(exe).arg("query").output().expect("query rete");
    assert!(out.status.success());
    let testo = String::from_utf8_lossy(&out.stdout);
    assert!(testo.contains(NOME_SERVIZIO_RETE));
}

#[test]
fn account_dedicato_non_network_service() {
    assert_eq!(account(), r"NT SERVICE\ters-industry-rete");
    assert!(!account().contains("NETWORK SERVICE"));
    assert!(!schermo_durante_verifica());
}

#[test]
fn sid_rete_senza_servizio_e_negato() {
    let r = sid_rete();
    assert!(
        r.is_err() || r.as_ref().is_ok_and(|s| s.contains("ters-industry-rete")),
        "senza servizio si nega; se c'è, il SID deve essere dell'account dedicato"
    );
}

#[test]
fn chat_non_porta_comandi() {
    assert!(chat_verso_cliente(b"ok").is_ok());
    assert!(chat_verso_cliente(b"CMD:mouse").is_err());
}

#[test]
fn install_rete_fuori_program_files_rifiuta() {
    let exe = env!("CARGO_BIN_EXE_ters-industry-rete");
    let out = Command::new(exe)
        .arg("install")
        .output()
        .expect("install rete");
    assert!(!out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("Program Files") || err.contains("solo Windows"),
        "messaggio inatteso: {err}"
    );
}
