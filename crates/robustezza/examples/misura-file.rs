//! Velocità dei file nei due sensi (vedi `ters_industry_robustezza::misura_file`).
//!
//! `cargo run --release -p ters-industry-robustezza --example misura-file [MB] [casuale]`
//!
//! Senza `casuale` il file è per metà testo (comprimibile) e per metà casuale;
//! con `casuale` è tutto casuale: il caso peggiore, niente da comprimere.
#![forbid(unsafe_code)]
#![allow(missing_docs, clippy::unwrap_used)]

use ters_industry_robustezza::misura_file::{file_di_prova, prova, stampa};
use ters_industry_robustezza::rete::Link;
use std::time::Duration;

#[tokio::main]
async fn main() {
    let mb: u64 = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(200);
    let casuale = std::env::args().nth(2).as_deref() == Some("casuale");
    let size = mb * 1_000_000;
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("prova.bin");
    file_di_prova(&file, size, casuale);
    let tipo = if casuale {
        "tutto casuale, non comprimibile"
    } else {
        "metà casuale, metà testo"
    };
    println!("File di {mb} MB ({tipo}), relay e canale cifrato veri.");
    let profili = [
        ("stesso PC (senza limiti)", Link::PERFECT, size),
        (
            "fibra (1 Gbit/s, 5 ms)",
            Link::new(1_000_000_000, 5, 0.0),
            size,
        ),
        (
            "ufficio (100 Mbit/s, 20 ms)",
            Link::new(100_000_000, 20, 0.0),
            size,
        ),
        (
            "4G (20 Mbit/s, 40 ms, 0,5%)",
            Link::new(20_000_000, 40, 0.005),
            size.min(50_000_000),
        ),
    ];
    for (nome, link, n) in profili {
        let f = if n == size {
            file.clone()
        } else {
            let p = dir.path().join("piccolo.bin");
            file_di_prova(&p, n, casuale);
            p
        };
        let t = prova(link, &f, Duration::from_secs(600)).await;
        stampa(&format!("{nome}, {} MB", n / 1_000_000), n, &t);
    }
}
