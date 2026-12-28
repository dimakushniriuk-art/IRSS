//! Prova contro i peggioramenti: su una rete scarsa la sessione resta in
//! piedi, la prima immagine arriva presto e il mouse resta reattivo.
//! (Misura completa a 1920×1080: `examples/rete-scarsa.rs`.)
#![allow(clippy::unwrap_used, missing_docs)]

use ters_industry_robustezza::misura::{prova, stampa};
use ters_industry_robustezza::rete::Link;
use std::time::Duration;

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
