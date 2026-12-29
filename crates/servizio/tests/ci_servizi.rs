//! Prove CI con servizi installati. Si saltano fuori dalla CI.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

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
fn tubo_aiuto_assente_senza_consenso() {
    if !attivo() {
        return;
    }
    let aperto = ters_industry_sessione_nt::connetti_tubo(ters_industry_sessione_nt::TUBO_AIUTO);
    assert!(
        aperto.is_err(),
        "senza Consenti completo l'aiuto resta spento: {aperto:?}"
    );
}

#[cfg(windows)]
#[test]
fn tubo_ferma_client_muto_non_blocca() {
    if !attivo() {
        return;
    }
    let _muto = ters_industry_sessione_nt::connetti_tubo(ters_industry_sessione_nt::TUBO_FERMA)
        .expect("client muto collegato");
    let inizio = std::time::Instant::now();
    let tubo = loop {
        match ters_industry_sessione_nt::connetti_tubo(ters_industry_sessione_nt::TUBO_FERMA) {
            Ok(t) => break t,
            Err(_) if inizio.elapsed() < std::time::Duration::from_secs(3) => {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            Err(e) => panic!("un client muto non deve bloccare Ferma: {e:?}"),
        }
    };
    tubo.scrivi(b"FERMA").expect("scrivi Ferma");
    let mut buf = [0u8; 8];
    let n = tubo
        .leggi_entro(&mut buf, std::time::Duration::from_secs(1))
        .expect("risposta");
    assert!(buf[..n].starts_with(b"OK"), "risposta {:?}", &buf[..n]);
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

/// Un utente normale non legge, non scrive e non toglie i dati dei servizi.
#[cfg(windows)]
#[test]
fn cartelle_dati_chiuse_all_utente() {
    if !attivo() || std::env::var("TERS_CI_UTENTE").ok().as_deref() != Some("1") {
        return;
    }
    let base = ters_industry_sessione_nt::base_programdata();
    for dir in [
        ters_industry_sessione_nt::radice_dati(&base),
        ters_industry_sessione_nt::dati_servizio(&base),
        ters_industry_sessione_nt::dati_rete(&base),
    ] {
        let negato = |esito: std::io::Result<()>, che: &str| {
            let e = esito.expect_err(&format!("{che} riuscito su {}", dir.display()));
            assert_eq!(
                e.kind(),
                std::io::ErrorKind::PermissionDenied,
                "{che} su {}: {e}",
                dir.display()
            );
        };
        negato(std::fs::write(dir.join("intruso.bin"), b"x"), "scrittura");
        negato(std::fs::read_dir(&dir).map(|_| ()), "lettura");
        negato(
            std::fs::rename(&dir, dir.with_extension("tolta")),
            "sostituzione",
        );
    }
}

#[cfg(windows)]
#[test]
fn processo_rete_non_apribile() {
    if !attivo() || std::env::var("TERS_CI_UTENTE").ok().as_deref() != Some("1") {
        return;
    }
    let _ = ters_industry_sessione_nt::manda_avvia();
    let inizio = std::time::Instant::now();
    loop {
        let q = std::process::Command::new("sc")
            .args(["query", "ters-industry-rete"])
            .output()
            .expect("sc query");
        let t = String::from_utf8_lossy(&q.stdout);
        if t.contains("RUNNING") {
            println!(
                "rete in esecuzione dopo {} ms",
                inizio.elapsed().as_millis()
            );
            break;
        }
        // Il primo avvio dell'account virtuale è lento: misurati 13-15 s sul runner.
        if inizio.elapsed() > std::time::Duration::from_secs(60) {
            let extra = std::process::Command::new("sc")
                .args(["queryex", "ters-industry-rete"])
                .output()
                .expect("sc queryex");
            panic!(
                "rete non avviata su richiesta: {t} {}",
                String::from_utf8_lossy(&extra.stdout)
            );
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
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
    // Si chiede a Windows ogni permesso pericoloso: `Get-Process .Handle` non
    // basta, perché PowerShell può nascondere l'errore di accesso.
    let script = std::env::temp_dir().join("apri-processo.ps1");
    std::fs::write(&script, APRI_PROCESSO).expect("scrivi script");
    let prova = |pid: u32| {
        let out = std::process::Command::new("powershell")
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
            .arg(&script)
            .arg(pid.to_string())
            .output()
            .expect("OpenProcess");
        format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    };
    // Controllo della prova stessa: il proprio processo si apre.
    let mio = prova(std::process::id());
    assert_eq!(
        mio.matches("=aperto").count(),
        PERMESSI,
        "prova non valida: {mio}"
    );
    let rete = prova(pid);
    println!("processo di rete: {}", rete.replace(['\r', '\n'], " "));
    // 5 = accesso negato. Ogni altro errore non dimostra nulla.
    assert_eq!(
        rete.matches("=5").count(),
        PERMESSI,
        "un utente normale non apre il processo di rete: {rete}"
    );
}

/// Quanti permessi chiede lo script.
#[cfg(windows)]
const PERMESSI: usize = 8;

/// Termina, crea thread, memoria (3), copia handle, cambia DACL, tutto.
#[cfg(windows)]
const APRI_PROCESSO: &str = r#"param([uint32]$Id)
Add-Type -Namespace N -Name K -MemberDefinition @"
[System.Runtime.InteropServices.DllImport("kernel32.dll", SetLastError=true)]
public static extern System.IntPtr OpenProcess(uint a, bool b, uint c);
[System.Runtime.InteropServices.DllImport("kernel32.dll")]
public static extern bool CloseHandle(System.IntPtr h);
"@
foreach ($m in 0x1, 0x2, 0x8, 0x10, 0x20, 0x40, 0x40000, 0x1FFFFF) {
    $h = [N.K]::OpenProcess([uint32]$m, $false, $Id)
    $e = [System.Runtime.InteropServices.Marshal]::GetLastWin32Error()
    if ($h -ne [System.IntPtr]::Zero) {
        [void][N.K]::CloseHandle($h)
        "{0:X}=aperto" -f $m
    } else {
        "{0:X}={1}" -f $m, $e
    }
}
"#;
