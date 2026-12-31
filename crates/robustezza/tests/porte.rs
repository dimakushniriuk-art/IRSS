//! I due PC dell'assistenza non restano mai in ascolto: solo collegamenti in uscita.
#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};

/// Programmi e librerie che girano sul PC del tecnico o del cliente.
const SUI_DUE_PC: &[&str] = &[
    "aiuto",
    "chat",
    "files",
    "hwkey-client",
    "hwkey-tech",
    "input",
    "phone",
    "proto",
    "rete",
    "screen",
    "servizio",
    "sessione-nt",
    "translate",
    "ui-client",
    "ui-common",
    "ui-tech",
    "updater",
];

/// Modi di aprire una porta. I primi due sono quelli del sistema, gli altri nostri.
const ASCOLTO: &[&str] = &[
    "TcpListener",
    "Endpoint::server",
    "set_server_config",
    "RelayServer::bind",
    "PhoneHub::bind",
];

fn sorgenti(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        let nome = p.file_name().unwrap().to_string_lossy().into_owned();
        if p.is_dir() {
            sorgenti(&p, out);
        } else if nome.ends_with(".rs") && !nome.starts_with("prove") && nome != "tests.rs" {
            out.push(p);
        }
    }
}

#[test]
fn nessuna_porta_in_ascolto_sui_due_pc() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut letti = 0;
    for c in SUI_DUE_PC {
        let mut file = Vec::new();
        sorgenti(&crates.join(c).join("src"), &mut file);
        assert!(!file.is_empty(), "{c}: nessun sorgente");
        for f in file {
            letti += 1;
            let testo = std::fs::read_to_string(&f).unwrap();
            for a in ASCOLTO {
                assert!(!testo.contains(a), "{}: apre una porta ({a})", f.display());
            }
        }
    }
    assert!(letti > 40, "letti solo {letti} file");
    // La stessa ricerca trova davvero le porte del server.
    let relay = std::fs::read_to_string(crates.join("transport/src/relay.rs")).unwrap();
    assert!(relay.contains("Endpoint::server") && relay.contains("TcpListener"));
}
