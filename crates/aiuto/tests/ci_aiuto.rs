//! Prova dell'aiuto vero su Windows di GitHub. Gira come SYSTEM, avviata da
//! `scripts/ci-servizi-windows.ps1`: l'aiuto accetta solo SYSTEM e la rete.
#![allow(clippy::unwrap_used, clippy::expect_used)]

#[cfg(windows)]
#[test]
fn l_aiuto_manda_lo_schermo_e_si_chiude_con_la_rete() {
    use std::time::{Duration, Instant};
    use ters_industry_input::{InputEvent, KeyCode, NamedKey};
    use ters_industry_sessione_nt::{
        AssemblaTubo, Identita, MSG_COMANDO, MSG_FATTO, MSG_MONITOR, MSG_SCHERMO, MSG_VAI,
        TUBO_AIUTO, connetti_tubo, identita_corrente, incornicia_aiuto,
    };
    if std::env::var("TERS_CI_AIUTO").ok().as_deref() != Some("1") {
        return;
    }
    assert_eq!(identita_corrente().expect("identità"), Identita::System);
    let fine = Instant::now() + Duration::from_secs(30);
    let tubo = loop {
        match connetti_tubo(TUBO_AIUTO) {
            Ok(t) => break t,
            Err(e) => assert!(Instant::now() < fine, "tubo dell'aiuto non aperto: {e}"),
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    let manda = |ev: InputEvent| {
        let f = incornicia_aiuto(MSG_COMANDO, &ev.to_bytes()).expect("comando");
        tubo.scrivi(&f).expect("scrittura");
    };
    // Maiusc resta premuto: lo deve alzare l'aiuto quando il tubo si chiude.
    manda(InputEvent::Key {
        key: KeyCode::Named(NamedKey::Shift),
        down: true,
    });
    // Senza ordine l'aiuto non manda immagini.
    std::thread::sleep(Duration::from_millis(700));
    let chiedi = |intera: bool| {
        let v = ters_industry_aiuto::vai(intera, 2_000_000, 256 * 1024);
        tubo.scrivi(&incornicia_aiuto(MSG_VAI, &v).expect("ordine"))
            .expect("scrittura");
    };
    chiedi(true);
    let (mut elenchi, mut giri) = (0, 0);
    let mut asm = AssemblaTubo::aiuto();
    let mut schermate = 0;
    let mut x = 9000;
    while schermate < 3 {
        assert!(Instant::now() < fine, "schermate arrivate: {schermate}");
        // Il mouse si muove, così lo schermo cambia.
        x += 50;
        manda(InputEvent::MouseMove { x, y: x });
        std::thread::sleep(Duration::from_millis(30));
        while tubo.disponibili().expect("tubo vivo") > 0 {
            let mut buf = vec![0u8; 16 * 1024];
            let n = tubo.leggi(&mut buf).expect("lettura");
            asm.push(&buf[..n]);
            while let Some((tipo, dati)) = asm.prossimo().expect("messaggio") {
                match tipo {
                    MSG_MONITOR => elenchi += 1,
                    MSG_FATTO => {
                        giri += 1;
                        chiedi(false);
                    }
                    t => {
                        assert_eq!(t, MSG_SCHERMO);
                        assert!(!dati.is_empty());
                        schermate += 1;
                    }
                }
            }
        }
    }
    assert!(elenchi >= 1 && giri >= 1);
    println!("schermate: {schermate}, elenchi: {elenchi}, giri: {giri}");
}
