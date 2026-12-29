//! Azioni IT sul PC del server. Aggiungere una chiave chiede la chiave madre.
//! Bloccare basta l'accesso al PC.

use std::path::Path;
use ters_industry_proto::Certificate;

use crate::Broker;

/// Vero se la chiave madre è inserita. Non si copia sul server.
pub fn madre_inserita(usb: &Path) -> bool {
    usb.join("madre.key").is_file()
        || usb
            .join(ters_industry_hwkey_name())
            .join("madre.key")
            .is_file()
}

fn ters_industry_hwkey_name() -> &'static str {
    "TERS-INDUSTRY-SIM"
}

/// Carica un certificato già firmato. Senza chiave madre si rifiuta.
pub fn aggiungi(
    broker: &mut Broker,
    cert: Certificate,
    madre: &Path,
    now: u64,
) -> Result<String, String> {
    if !madre_inserita(madre) {
        return Err(
            "TERS Industry: per aggiungere una chiave inserisci la chiave madre. / TERS Industry: insert the mother key to add a key."
                .into(),
        );
    }
    broker
        .load_signed_cert(cert, now)
        .map_err(|e| e.to_string())
}

/// Blocca e chiude le sessioni. Non serve la chiave madre.
pub fn blocca(broker: &mut Broker, subject: &str, now: u64) -> Result<(), String> {
    broker.block(subject, "IT", now)
}

/// Cerca macchine, master e tecnici il cui nome contiene `q`.
pub fn cerca(broker: &Broker, q: &str) -> Vec<(String, String, String, bool)> {
    let q = q.to_lowercase();
    let mut out = Vec::new();
    for (id, org, blocked) in broker.machines_view() {
        if q.is_empty() || id.to_lowercase().contains(&q) || org.to_lowercase().contains(&q) {
            out.push(("macchina".into(), id, org, blocked));
        }
    }
    for (id, org, blocked) in broker.masters_view() {
        if q.is_empty() || id.to_lowercase().contains(&q) || org.to_lowercase().contains(&q) {
            out.push(("master".into(), id, org, blocked));
        }
    }
    for (id, org, blocked) in broker.technicians_view() {
        if q.is_empty() || id.to_lowercase().contains(&q) || org.to_lowercase().contains(&q) {
            out.push(("tecnico".into(), id, org, blocked));
        }
    }
    out
}
