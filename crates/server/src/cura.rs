//! Lavori periodici del server: scadenze, copie, firma del registro, misure.
//! Uno solo per volta, fuori dai fili che rispondono ai PC. Le letture lunghe
//! si fanno senza tenere fermo il centralino.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use ters_industry_server::{audit, stato, store};
use ters_industry_transport::RelayHealth;

use crate::{Central, now};

const GIRO: Duration = Duration::from_secs(5);
const COPIA: Duration = Duration::from_secs(3600);
const FIRMA: Duration = Duration::from_secs(audit::SEAL_EVERY);
const MISURA: Duration = Duration::from_secs(300);

/// Fa partire il giro dei lavori. Finisce con il programma.
pub fn avvia(central: Arc<Central>, chiave: PathBuf, rete: RelayHealth) -> Result<(), String> {
    std::thread::Builder::new()
        .name("cura".into())
        .spawn(move || {
            let inizio = Instant::now();
            let mut copia = inizio;
            // La prima firma è già fatta all'avvio, la prima copia anche.
            let mut firma = inizio;
            let mut misura: Option<Instant> = None;
            let mut byte = (inizio, rete.stato().byte);
            loop {
                let t = now().unwrap_or(0);
                byte = righe_rete(&central, &rete, byte);
                central.broker().giro(t);
                if misura.is_none_or(|m| m.elapsed() >= MISURA) {
                    misura = Some(Instant::now());
                    let s = stato::misura(&central.dati, t);
                    central.broker().segna_spazio(s);
                }
                if copia.elapsed() >= COPIA {
                    copia = Instant::now();
                    let esito = store::copia(&central.dati, t).map(|_| ());
                    central.broker().esito(stato::COPIA, t, esito);
                }
                if firma.elapsed() >= FIRMA {
                    firma = Instant::now();
                    let esito = firma_registro(&central, &chiave, t);
                    let _ = central.broker().firmato(t, esito);
                }
                std::thread::sleep(GIRO);
            }
        })
        .map(|_| ())
        .map_err(|e| e.to_string())
}

fn firma_registro(central: &Central, chiave: &Path, t: u64) -> Result<(), String> {
    let key = audit::load_seal_key(chiave)?;
    let punto = central.broker().punto_registro();
    audit::seal(&central.dati, &punto, &key, t).map(|_| ())
}

fn righe_rete(
    central: &Central,
    rete: &RelayHealth,
    (prima, byte_prima): (Instant, u64),
) -> (Instant, u64) {
    let s = rete.stato();
    let adesso = Instant::now();
    let secondi = adesso.duration_since(prima).as_secs_f64().max(0.1);
    let kbit = (s.byte.saturating_sub(byte_prima) as f64 * 8.0 / 1000.0 / secondi).round();
    let [pieno, sede, raffica] = s.recenti;
    let rifiuti = if s.recenti == [0; 3] {
        "nessuna".to_owned()
    } else {
        format!("server pieno {pieno}, troppe dalla stessa sede {sede}, troppe insieme {raffica}")
    };
    central.broker().segna_rete(vec![
        (
            "connessioni di rete".into(),
            format!(
                "{} aperte, {} QUIC e {} TCP",
                s.aperte,
                s.aperte.saturating_sub(s.tcp),
                s.tcp
            ),
        ),
        (
            "connessioni respinte negli ultimi 10 minuti".into(),
            rifiuti,
        ),
        (
            "dati inoltrati adesso".into(),
            format!("{kbit} kbit/s, in tutto {} MB", s.byte / 1_000_000),
        ),
    ]);
    (adesso, s.byte)
}
