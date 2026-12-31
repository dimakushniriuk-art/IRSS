//! Prova contro i peggioramenti: su una rete scarsa la sessione resta in
//! piedi, la prima immagine arriva presto e il mouse resta reattivo.
//! (Misura completa a 1920×1080: `examples/rete-scarsa.rs`.)
#![allow(clippy::unwrap_used, missing_docs)]

use std::time::Duration;
use ters_industry_robustezza::misura::{prova, stampa};
use ters_industry_robustezza::rete::Link;

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn rete_scarsa_sessione_reattiva() {
    let r = prova(640, 360, Link::new(1_000_000, 150, 0.01), 10, true).await;
    stampa("scarsa (1 Mbit/s, 150 ms, 1%)", &r);
    assert!(r.caduta.is_none(), "sessione caduta: {:?}", r.caduta);
    assert!(
        r.prima < Duration::from_secs(5),
        "prima immagine: {:?}",
        r.prima
    );
    assert!(r.latenze.len() >= 5, "movimenti visti: {}", r.latenze.len());
    // Andata e ritorno 300 ms: la mediana deve restare sotto i 1,5 s.
    let med = r.quantile(0.5).unwrap();
    assert!(med < Duration::from_millis(1500), "mediana {med:?}");
}

/// Su un Wi-Fi disturbato muovere il mouse non deve toccare un solo punto
/// dell'immagine, e una pagina nuova deve diventare identica in fretta.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn muovere_il_mouse_non_rovina_lo_schermo() {
    let r = prova(1280, 720, Link::new(20_000_000, 8, 0.01), 10, false).await;
    stampa("Wi-Fi disturbato, schermo fermo", &r);
    assert!(r.caduta.is_none(), "sessione caduta: {:?}", r.caduta);
    let q = &r.qualita;
    assert!(q.sporco.len() >= 5, "movimenti: {}", q.sporco.len());
    assert!(
        q.sporco.iter().all(|s| *s == 0.0),
        "punti diversi: {:?}",
        q.sporco
    );
    assert_eq!(q.mancate, 0);
    assert!(
        q.pagine.iter().all(|t| *t < Duration::from_secs(3)),
        "pagine: {:?}",
        q.pagine
    );
}
