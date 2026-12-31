//! Misura TERS Industry su rete scarsa (vedi `ters_industry_robustezza::misura`).
//!
//! `cargo run --release -p ters-industry-robustezza --example rete-scarsa [secondi]`
#![forbid(unsafe_code)]
#![allow(missing_docs)]

use ters_industry_robustezza::misura::{prova, stampa};
use ters_industry_robustezza::rete::Link;

#[tokio::main]
async fn main() {
    let secondi: u64 = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(20);
    println!("Schermo 1920x1080, finestra trascinata; rete scarsa tra macchina e relay.");
    println!(
        "Dopo: programma da ufficio fermo, si muove solo il mouse e ogni tanto cambia pagina."
    );
    let profili = [
        ("buona (50 Mbit/s, 10 ms)", Link::new(50_000_000, 10, 0.0)),
        (
            "Wi-Fi disturbato (20 Mbit/s, 1%)",
            Link::new(20_000_000, 8, 0.01),
        ),
        (
            "scarsa (1 Mbit/s, 150 ms, 1%)",
            Link::new(1_000_000, 150, 0.01),
        ),
        (
            "pessima (256 kbit/s, 300 ms, 3%)",
            Link::new(256_000, 300, 0.03),
        ),
    ];
    for (nome, link) in profili {
        let r = prova(1920, 1080, link, secondi, true).await;
        stampa(nome, &r);
        let r = prova(1920, 1080, link, secondi, false).await;
        stampa("  schermo fermo", &r);
    }
}
