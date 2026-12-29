//! Prove CI con servizi installati. Si saltano fuori dalla CI.
#![allow(clippy::unwrap_used, clippy::expect_used)]

#[cfg(windows)]
fn attivo() -> bool {
    std::env::var("TERS_CI_SERVIZI").ok().as_deref() == Some("1")
}

#[cfg(windows)]
#[test]
fn tubo_comandi_rifiuta_utente() {
    if !attivo() {
        return;
    }
    let aperto = ters_industry_sessione_nt::connetti_tubo(ters_industry_sessione_nt::TUBO_COMANDI);
    assert!(
        aperto.is_err(),
        "un utente normale non apre il tubo comandi: {aperto:?}"
    );
}

#[cfg(windows)]
#[test]
fn tubo_ferma_accetta_cliente() {
    if !attivo() {
        return;
    }
    let tubo = ters_industry_sessione_nt::connetti_tubo(ters_industry_sessione_nt::TUBO_FERMA)
        .expect("Ferma deve accettare il cliente");
    tubo.scrivi(b"FERMA").expect("scrivi Ferma");
    let mut buf = [0u8; 8];
    let n = tubo.leggi(&mut buf).expect("risposta");
    assert!(buf[..n].starts_with(b"OK"), "risposta {:?}", &buf[..n]);
}

#[cfg(windows)]
#[test]
fn processo_rete_non_apribile() {
    if !attivo() || std::env::var("TERS_CI_UTENTE").ok().as_deref() != Some("1") {
        return;
    }
    let out = std::process::Command::new("sc")
        .args(["queryex", "ters-industry-rete"])
        .output()
        .expect("sc queryex");
    let testo = String::from_utf8_lossy(&out.stdout);
    let pid = testo
        .lines()
        .find(|l| l.contains("PID"))
        .and_then(|l| l.split(':').nth(1))
        .and_then(|s| s.trim().parse::<u32>().ok())
        .expect("PID rete");
    assert!(pid > 0, "rete deve essere in esecuzione");
    let aperto = std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-Command",
            &format!(
                "$p = Get-Process -Id {pid} -ErrorAction SilentlyContinue; if ($p) {{ try {{ $null = $p.Handle; 'aperto' }} catch {{ 'negato' }} }} else {{ 'assente' }}"
            ),
        ])
        .output()
        .expect("handle");
    let s = String::from_utf8_lossy(&aperto.stdout);
    assert!(
        s.contains("negato") && !s.contains("aperto"),
        "un utente normale non apre il processo di rete: {s}"
    );
}
