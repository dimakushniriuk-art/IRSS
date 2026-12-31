//! Prove del servizio vuoto (passo 1). Su Windows: `query` senza installazione.
#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::process::Command;
use ters_industry_servizio::{NOME_SERVIZIO, ServizioVuoto};

#[test]
fn servizio_vuoto_inerte() {
    let s = ServizioVuoto::nuovo();
    assert!(!s.rete && !s.cattura);
}

#[test]
fn query_senza_installazione() {
    let exe = env!("CARGO_BIN_EXE_ters-industry-servizio");
    let out = Command::new(exe)
        .arg("query")
        .output()
        .expect("lanciare query");
    assert!(out.status.success());
    let testo = String::from_utf8_lossy(&out.stdout);
    assert!(
        testo.contains(NOME_SERVIZIO),
        "query deve nominare il servizio: {testo}"
    );
    assert!(
        testo.contains("non installato") || testo.contains("Stopped") || testo.contains("Running"),
        "query deve dire se è installato: {testo}"
    );
}

#[test]
fn install_fuori_program_files_rifiuta() {
    let exe = env!("CARGO_BIN_EXE_ters-industry-servizio");
    let out = Command::new(exe)
        .arg("install")
        .output()
        .expect("lanciare install");
    assert!(
        !out.status.success(),
        "install da fuori Program Files deve fallire"
    );
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("Program Files") || err.contains("solo su Windows"),
        "messaggio inatteso: {err}"
    );
}
