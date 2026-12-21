//! IRSS - strumento della CA offline.
//!
//! In fase 0 esiste solo la CA di **sviluppo**, con chiave in un file. La CA di
//! produzione userà una chiave hardware e una cerimonia a due persone.
#![forbid(unsafe_code)]

use irss_core_crypto::{Signer, SoftKey, hex};
use irss_proto::{Env, RevocationList, TrustAnchor};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const CA_KEY: &str = "ca-dev.key";
const ANCHOR: &str = "radice.anchor";
const REVOKED: &str = "revocati.txt";
const CRL: &str = "revoche.crl";
const CRL_DAYS: u64 = 7;
const DAY: u64 = 86_400;

const HELP: &str = "irss-ca-tool: CA IRSS di sviluppo

Comandi:
  init --ca DIR --dev                     crea la CA di sviluppo
  prepara-chiavetta --usb DIR --seriale S --pin P
                                          crea una chiave simulata sulla chiavetta (feature sim-usb)
  emetti-macchina --ca DIR --usb DIR --pin P --macchina ID --cliente NOME [--giorni N]
                                          firma il certificato della macchina e lo scrive sulla chiavetta
  emetti-tecnico --ca DIR --usb DIR --pin P --nome NOME --ruolo RUOLO --clienti \"A,B\" [--giorni N]
                                          firma il certificato del tecnico (chiave simulata al posto di FIDO2)
  revoca --ca DIR [--seriale HEX]         aggiunge un seriale revocato (opzionale) e riemette l'elenco di revoca
  chiave-aggiornamenti --dir DIR --dev    crea la chiave (di sviluppo) che firma gli aggiornamenti;
                                          la chiave pubblica va in aggiornamenti.pub
  firma-aggiornamento --dir DIR --cartella FILE_DIR --componente tecnico|cliente|centralino
                      --versione X.Y.Z [--giorni N] [--note TESTO] --uscita FILE
                                          firma il manifesto dei file di FILE_DIR (canale dev)
  chiave-registri --dir DIR --dev         crea la chiave (di sviluppo) che apre i registri di sessione;
                                          la chiave pubblica (registri.pub) va ai programmi
  leggi-registro --dir DIR --radice FILE --file REGISTRO.irsslog
                                          apre un registro di sessione e ne verifica la firma";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("errore: {e}");
            ExitCode::FAILURE
        }
    }
}

fn opt(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

fn req(args: &[String], name: &str) -> Result<String, String> {
    opt(args, name).ok_or_else(|| format!("manca {name}\n\n{HELP}"))
}

fn now() -> Result<u64, String> {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .map_err(|e| e.to_string())
}

fn run(args: &[String]) -> Result<(), String> {
    match args.first().map(String::as_str) {
        Some("init") => init(args),
        #[cfg(feature = "sim-usb")]
        Some("prepara-chiavetta") => sim::provision(args),
        #[cfg(feature = "sim-usb")]
        Some("emetti-macchina") => sim::issue_machine(args),
        #[cfg(feature = "sim-usb")]
        Some("emetti-tecnico") => sim::issue_technician(args),
        #[cfg(not(feature = "sim-usb"))]
        Some("prepara-chiavetta" | "emetti-macchina" | "emetti-tecnico") => {
            Err("questo comando richiede la feature di sviluppo sim-usb".into())
        }
        Some("revoca") => revoke(args),
        Some("chiave-aggiornamenti") => update_key(args),
        Some("firma-aggiornamento") => sign_update(args),
        Some("chiave-registri") => audit_key(args),
        Some("leggi-registro") => read_log(args),
        _ => Err(HELP.into()),
    }
}

fn init(args: &[String]) -> Result<(), String> {
    let dir = PathBuf::from(req(args, "--ca")?);
    if !args.iter().any(|a| a == "--dev") {
        return Err(
            "la CA di produzione richiede una chiave hardware e la cerimonia a due persone: \
             non è ancora disponibile. Usa --dev per la CA di sviluppo."
                .into(),
        );
    }
    if dir.join(CA_KEY).exists() {
        return Err(format!("{} contiene già una CA", dir.display()));
    }
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let key = SoftKey::generate().map_err(|e| e.to_string())?;
    std::fs::write(dir.join(CA_KEY), &*key.secret()).map_err(|e| e.to_string())?;
    let anchor = TrustAnchor::new(Env::Dev, &key.public_key());
    std::fs::write(
        dir.join(ANCHOR),
        anchor.to_bytes().map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    write_crl(&dir, &key)?;
    println!(
        "CA di sviluppo creata in {} (id {})",
        dir.display(),
        hex(&key.public_key().key_id())
    );
    println!(
        "Radice da distribuire ai software: {}",
        dir.join(ANCHOR).display()
    );
    Ok(())
}

fn load_ca(dir: &Path) -> Result<SoftKey, String> {
    let secret = zeroize::Zeroizing::new(
        std::fs::read(dir.join(CA_KEY)).map_err(|e| format!("CA non trovata: {e}"))?,
    );
    SoftKey::from_secret(&secret).map_err(|e| e.to_string())
}

fn read_revoked(dir: &Path) -> Result<Vec<[u8; 16]>, String> {
    let text = std::fs::read_to_string(dir.join(REVOKED)).unwrap_or_default();
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| parse_serial(l.trim()))
        .collect()
}

fn parse_serial(s: &str) -> Result<[u8; 16], String> {
    let bytes: Result<Vec<u8>, _> = (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(s.get(i..i + 2).unwrap_or("zz"), 16))
        .collect();
    bytes
        .ok()
        .and_then(|b| b.try_into().ok())
        .ok_or_else(|| format!("seriale non valido: {s} (servono 32 cifre esadecimali)"))
}

fn write_crl(dir: &Path, ca: &SoftKey) -> Result<(), String> {
    let now = now()?;
    let crl = RevocationList::issue(Env::Dev, read_revoked(dir)?, now, now + CRL_DAYS * DAY, ca)
        .map_err(|e| e.to_string())?;
    std::fs::write(dir.join(CRL), crl.to_bytes().map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())
}

fn revoke(args: &[String]) -> Result<(), String> {
    let dir = PathBuf::from(req(args, "--ca")?);
    let ca = load_ca(&dir)?;
    if let Some(s) = opt(args, "--seriale") {
        parse_serial(&s)?;
        let mut text = std::fs::read_to_string(dir.join(REVOKED)).unwrap_or_default();
        text.push_str(&s);
        text.push('\n');
        std::fs::write(dir.join(REVOKED), text).map_err(|e| e.to_string())?;
        println!("Seriale {s} revocato.");
    }
    write_crl(&dir, &ca)?;
    println!(
        "Elenco di revoca emesso, valido {CRL_DAYS} giorni: {}",
        dir.join(CRL).display()
    );
    Ok(())
}

#[cfg(feature = "sim-usb")]
mod sim {
    use super::*;
    use irss_hwkey_client::HwKey;
    use irss_hwkey_client::sim::SimUsbKey;
    use irss_proto::{CertBody, CertKind, Certificate, FORMAT_VERSION};

    pub fn provision(args: &[String]) -> Result<(), String> {
        let usb = PathBuf::from(req(args, "--usb")?);
        let k = SimUsbKey::provision(&usb, &req(args, "--seriale")?, &req(args, "--pin")?)
            .map_err(|e| e.to_string())?;
        println!(
            "Chiave SIMULATA creata su {} (seriale {}, id {}). Solo per sviluppo.",
            usb.display(),
            k.serial(),
            hex(&k.public_key().key_id())
        );
        Ok(())
    }

    pub fn issue_machine(args: &[String]) -> Result<(), String> {
        issue(
            args,
            CertKind::Machine,
            req(args, "--macchina")?,
            req(args, "--cliente")?,
            vec![],
            365,
        )
    }

    pub fn issue_technician(args: &[String]) -> Result<(), String> {
        let customers: Vec<String> = req(args, "--clienti")?
            .split(',')
            .map(|c| c.trim().to_owned())
            .filter(|c| !c.is_empty())
            .collect();
        if customers.is_empty() {
            return Err("--clienti: indicare almeno un cliente".into());
        }
        issue(
            args,
            CertKind::Technician,
            req(args, "--nome")?,
            req(args, "--ruolo")?,
            customers,
            90,
        )
    }

    fn issue(
        args: &[String],
        kind: CertKind,
        subject: String,
        organization: String,
        customers: Vec<String>,
        default_days: u64,
    ) -> Result<(), String> {
        let dir = PathBuf::from(req(args, "--ca")?);
        let ca = load_ca(&dir)?;
        let usb = PathBuf::from(req(args, "--usb")?);
        let key = SimUsbKey::open(&usb, &req(args, "--pin")?).map_err(|e| e.to_string())?;
        let days: u64 = opt(args, "--giorni")
            .map(|d| d.parse().map_err(|_| "--giorni non valido".to_string()))
            .transpose()?
            .unwrap_or(default_days);
        let now = now()?;
        let body = CertBody {
            v: FORMAT_VERSION,
            env: Env::Dev,
            kind,
            serial: irss_core_crypto::random_nonce().map_err(|e| e.to_string())?,
            subject,
            organization,
            customers,
            key_serial: key.serial().to_owned(),
            public_key: key.public_key().to_sec1(),
            not_before: now - 60,
            not_after: now + days * DAY,
            issuer: [0; 8],
        };
        let serial = body.serial;
        let cert = Certificate::issue(body, &ca).map_err(|e| e.to_string())?;
        let (path, what) = match kind {
            CertKind::Machine => (key.cert_path(), "macchina"),
            CertKind::Technician => (key.tech_cert_path(), "tecnico"),
        };
        std::fs::write(&path, cert.to_bytes().map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        println!(
            "Certificato {what} scritto in {} (seriale {}, valido {days} giorni)",
            path.display(),
            hex(&serial)
        );
        Ok(())
    }
}

const UPDATE_KEY: &str = "aggiornamenti-dev.key";
const UPDATE_PUB: &str = "aggiornamenti.pub";

/// Chiave degli aggiornamenti: separata dalla CA, così un furto dell'una non
/// permette di usare l'altra.
fn update_key(args: &[String]) -> Result<(), String> {
    let dir = PathBuf::from(req(args, "--dir")?);
    if !args.iter().any(|a| a == "--dev") {
        return Err(
            "la chiave di produzione degli aggiornamenti richiede una chiave hardware offline: \
             non è ancora disponibile. Usa --dev."
                .into(),
        );
    }
    if dir.join(UPDATE_KEY).exists() {
        return Err(format!("{} contiene già una chiave", dir.display()));
    }
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let key = SoftKey::generate().map_err(|e| e.to_string())?;
    std::fs::write(dir.join(UPDATE_KEY), &*key.secret()).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(UPDATE_PUB), key.public_key().to_sec1()).map_err(|e| e.to_string())?;
    println!(
        "Chiave degli aggiornamenti (sviluppo) creata in {} (id {}); pubblica: {}",
        dir.display(),
        hex(&key.public_key().key_id()),
        dir.join(UPDATE_PUB).display()
    );
    Ok(())
}

fn sign_update(args: &[String]) -> Result<(), String> {
    let dir = PathBuf::from(req(args, "--dir")?);
    let secret = std::fs::read(dir.join(UPDATE_KEY)).map_err(|e| e.to_string())?;
    let key = SoftKey::from_secret(&secret).map_err(|e| e.to_string())?;
    let version = req(args, "--versione")?
        .parse()
        .map_err(|e: irss_updater::UpdateError| e.to_string())?;
    let days = opt(args, "--giorni")
        .map(|d| {
            d.parse::<u64>()
                .map_err(|_| "--giorni non valido".to_string())
        })
        .transpose()?
        .unwrap_or(30);
    let m = irss_updater::Manifest::for_dir(
        Path::new(&req(args, "--cartella")?),
        &req(args, "--componente")?,
        "dev",
        version,
        now()?,
        days,
        &opt(args, "--note").unwrap_or_default(),
    )
    .map_err(|e| e.to_string())?;
    let out = req(args, "--uscita")?;
    std::fs::write(&out, m.sign(&key).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    println!(
        "Manifesto {} {} firmato: {} file, valido {} giorni -> {}",
        m.component,
        m.version,
        m.files.len(),
        days,
        out
    );
    Ok(())
}

const AUDIT_KEY: &str = "registri-dev.key";
const AUDIT_PUB: &str = "registri.pub";

/// Chiave dei registri: la pubblica cifra, la privata (offline) apre.
fn audit_key(args: &[String]) -> Result<(), String> {
    let dir = PathBuf::from(req(args, "--dir")?);
    if !args.iter().any(|a| a == "--dev") {
        return Err(
            "la chiave di produzione dei registri richiede una chiave hardware offline: \
             non è ancora disponibile. Usa --dev."
                .into(),
        );
    }
    if dir.join(AUDIT_KEY).exists() {
        return Err(format!(
            "{} contiene già una chiave dei registri",
            dir.display()
        ));
    }
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let key = SoftKey::generate().map_err(|e| e.to_string())?;
    std::fs::write(dir.join(AUDIT_KEY), &*key.secret()).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(AUDIT_PUB), key.public_key().to_sec1()).map_err(|e| e.to_string())?;
    println!(
        "Chiave dei registri (sviluppo) creata in {}; pubblica da dare ai programmi: {}",
        dir.display(),
        dir.join(AUDIT_PUB).display()
    );
    Ok(())
}

fn read_log(args: &[String]) -> Result<(), String> {
    let dir = PathBuf::from(req(args, "--dir")?);
    let key = SoftKey::from_secret(&std::fs::read(dir.join(AUDIT_KEY)).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let anchor =
        TrustAnchor::from_bytes(&std::fs::read(req(args, "--radice")?).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    let sealed = irss_proto::SealedLog::from_bytes(
        &std::fs::read(req(args, "--file")?).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let (log, cert) = sealed.open(&key, &anchor).map_err(|e| e.to_string())?;
    println!(
        "Registro della sessione {} - firma valida di {} ({}, {})",
        hex(&log.session),
        cert.subject,
        log.role,
        cert.organization
    );
    println!("Con: {}", log.peer);
    println!("Dalle {} alle {} (secondi Unix)", log.started, log.ended);
    for e in &log.events {
        println!("  {}  {}", e.at, e.text);
    }
    println!("Chiusura: {}", log.reason);
    Ok(())
}
