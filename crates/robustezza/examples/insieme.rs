//! Schermo, file e telefono insieme, poi più tecnici e più macchine sullo stesso relay.
//!
//! `cargo run --release -p ters-industry-robustezza --example insieme [secondi]`
#![forbid(unsafe_code)]
#![allow(missing_docs, clippy::unwrap_used)]

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use ters_industry_robustezza::misura::{Risultato, Sede, prova_in_sede, stampa};
use ters_industry_robustezza::misura_file::file_di_prova;
use ters_industry_robustezza::rete::Link;

/// Video del telefono: circa quanto manda un telefono in 720p.
const TELEFONO: u64 = 1_500_000;

fn riga(nome: &str, r: &Risultato) {
    stampa(nome, r);
    if r.byte_file > 0 {
        let mbit = r.byte_file as f64 * 8.0 / r.secondi / 1e6;
        println!("    file arrivati: {mbit:.1} Mbit/s");
    }
}

#[tokio::main]
async fn main() {
    let secondi: u64 = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(15);
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("prova.bin");
    file_di_prova(&file, 2_000_000, true);

    println!("Una macchina, schermo 1920x1080 in movimento.");
    for (linea, link) in [
        ("ufficio 50 Mbit/s", Link::new(50_000_000, 10, 0.0)),
        ("ADSL 10 Mbit/s", Link::new(10_000_000, 25, 0.0)),
        ("4G debole 4 Mbit/s", Link::new(4_000_000, 60, 0.005)),
    ] {
        for (cosa, con_file, con_telefono) in [
            ("solo schermo", false, false),
            ("schermo e file", true, false),
            ("schermo, file e telefono", true, true),
        ] {
            let sede = Sede::apri(link).await;
            let stop = Arc::new(AtomicBool::new(false));
            let prova = prova_in_sede(
                &sede,
                [7; 16],
                (1920, 1080),
                secondi,
                true,
                con_file.then(|| file.clone()),
            );
            let misura = async {
                let r = prova.await;
                stop.store(true, Ordering::Relaxed);
                r
            };
            let r = if con_telefono {
                tokio::join!(misura, sede.telefono(TELEFONO, stop.clone())).0
            } else {
                misura.await
            };
            riga(&format!("{linea}, {cosa}"), &r);
        }
    }

    println!("Più sessioni insieme, 1280x720, stessa linea da 50 Mbit/s.");
    for quante in [1u8, 2, 3, 6] {
        let sede = Arc::new(Sede::apri(Link::new(50_000_000, 10, 0.0)).await);
        let tutte: Vec<_> = (0..quante)
            .map(|i| {
                let sede = sede.clone();
                tokio::spawn(async move {
                    prova_in_sede(&sede, [i + 1; 16], (1280, 720), secondi, true, None).await
                })
            })
            .collect();
        for (i, t) in tutte.into_iter().enumerate() {
            riga(
                &format!("{quante} insieme, sessione {}", i + 1),
                &t.await.unwrap(),
            );
        }
    }
}
