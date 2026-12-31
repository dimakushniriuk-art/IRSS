//! `--help` deve uscire con 0: la CI misura la RAM con questo comando.
#![allow(clippy::unwrap_used, missing_docs)]

use std::process::Command;

fn esegui(arg: &str) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_ters-industry-server"))
        .arg(arg)
        .output()
        .unwrap()
}

#[test]
fn help_esce_con_zero() {
    for arg in ["--help", "-h"] {
        let out = esegui(arg);
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            out.status.success(),
            "{arg} è uscito con {:?}\nstdout:\n{stdout}\nstderr:\n{stderr}",
            out.status.code()
        );
        assert!(
            stdout.contains("ters-industry-server: centralino"),
            "{arg} non ha stampato l'aiuto:\n{stdout}"
        );
        assert!(
            !stderr.contains("RIFIUTATO"),
            "{arg} ha stampato RIFIUTATO:\n{stderr}"
        );
    }
}

#[test]
fn console_web_si_rifiuta() {
    let out = Command::new(env!("CARGO_BIN_EXE_ters-industry-server"))
        .args(["avvia", "--console", "127.0.0.1:8443"])
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success());
    assert!(
        stderr.contains("TERS Industry") && stderr.contains("console web"),
        "{stderr}"
    );
}

#[test]
fn servizio_server_solo_windows() {
    let query = esegui("query-servizio");
    let testo = String::from_utf8_lossy(&query.stdout);
    assert!(query.status.success(), "{testo}");
    assert!(
        testo.contains("non installato") || testo.contains("Stopped") || testo.contains("Running"),
        "{testo}"
    );
    if !cfg!(windows) {
        let install = esegui("install-servizio");
        let err = String::from_utf8_lossy(&install.stderr);
        assert!(!install.status.success());
        assert!(
            err.contains("TERS Industry") && err.contains("Windows"),
            "{err}"
        );
        let run = esegui("servizio");
        let err = String::from_utf8_lossy(&run.stderr);
        assert!(!run.status.success());
        assert!(err.contains("TERS Industry"), "{err}");
    }
}
