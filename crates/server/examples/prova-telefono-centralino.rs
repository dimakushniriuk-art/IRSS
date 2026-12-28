//! Prova del cellulare attraverso il centralino vero (relay QUIC, porta media,
//! pagina web) con un tecnico in rete. L'autorizzazione del centralino è
//! sostituita da `OpenRelay` (accetta tutto): il resto è il codice di prodotto.
//!
//! ```text
//! cargo run -p ters-industry-server --example prova-telefono-centralino -- [secondi]
//! node scripts/prova-telefono.mjs <INDIRIZZO stampato>
//! ```
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;
use std::time::{Duration, Instant};

use ters_industry_phone::g711;
use ters_industry_phone::tecnico::{self, Notizia};
use ters_industry_transport::{OpenRelay, PhoneHub, RelayClient, RelayServer};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let secondi: u64 = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(20);
    // Porta media: di norma 127.0.0.1; `MEDIA_IP` per usare un'interfaccia
    // vera (Firefox non usa 127.0.0.1 per ICE).
    let ip = std::env::var("MEDIA_IP").unwrap_or_else(|_| "127.0.0.1".into());
    let hub = PhoneHub::bind(format!("{ip}:0").parse()?, None).await?;
    let relay = RelayServer::bind("127.0.0.1:0".parse()?)?.with_phone(hub.clone());
    let relay_addr = relay.local_addr()?;
    let cert = relay.certificate_der();
    tokio::spawn(relay.serve(Arc::new(OpenRelay)));
    let web = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let web_addr = web.local_addr()?;
    tokio::spawn(ters_industry_server::web::serve(web, None, hub.clone()));
    hub.imposta_pagina(&format!("http://{web_addr}"));

    let client = RelayClient::new(relay_addr, &cert)?;
    let mut cel = tecnico::avvia(&client, [1; 16], [2; 16]).await?;
    println!(
        "INDIRIZZO {}",
        cel.indirizzo()
            .ok_or("il centralino non dichiara la pagina")?
    );

    let fine = Instant::now() + Duration::from_secs(secondi);
    let (mut immagini, mut audio, mut dim) = (0u64, 0usize, (0, 0));
    let mut fase = 0f64;
    let mut tono = tokio::time::interval(Duration::from_millis(20));
    let motivo = loop {
        tokio::select! {
            _ = tokio::time::sleep_until(fine.into()) => break "tempo finito".to_string(),
            _ = tono.tick() => {
                let pcm: Vec<i16> = (0..g711::CAMPIONI_20MS)
                    .map(|_| {
                        fase += 2.0 * std::f64::consts::PI * 440.0 / g711::FREQUENZA as f64;
                        (fase.sin() * 8000.0) as i16
                    })
                    .collect();
                let _ = cel.microfono.try_send(pcm);
            }
            n = cel.notizie.recv() => match n {
                Some(Notizia::Offerta) => println!("OFFERTA"),
                Some(Notizia::Collegato) => println!("COLLEGATO"),
                Some(Notizia::Immagine(f)) => { immagini += 1; dim = (f.width, f.height); }
                Some(Notizia::Audio(p)) => audio += p.len(),
                Some(Notizia::Chiuso(m)) => break m,
                None => break "fine".into(),
            },
        }
    };
    drop(cel);
    tokio::time::sleep(Duration::from_millis(500)).await;
    println!(
        "RISULTATO immagini={immagini} dimensioni={}x{} audio_campioni={audio} pacchetti_audio={} motivo={motivo} inviti_rimasti={}",
        dim.0,
        dim.1,
        audio / g711::CAMPIONI_20MS,
        hub.inviti()
    );
    Ok(())
}
