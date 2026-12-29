//! TERS Industry - strumento della CA offline.
//!
//! In fase 0 esiste solo la CA di **sviluppo**, con chiave in un file. La CA di
//! produzione userà una chiave hardware e una cerimonia a due persone.
#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use ters_industry_core_crypto::{Domain, Signer, SoftKey, hex};
use ters_industry_proto::{Env, RevocationList, TrustAnchor, laboratorio_ammesso, radice_da_bytes};

const CA_KEY: &str = "ca-dev.key";
const MADRE_KEY: &str = "madre.key";
const ANCHOR: &str = "radice.anchor";
const REVOKED: &str = "revocati.txt";
const SOSTITUITI: &str = "sostituiti.txt";
const EMESSI: &str = "emessi";
const CRL: &str = "revoche.crl";
const STORICO: &str = "storico-revoche.txt";
const CRL_DAYS: u64 = 7;
#[cfg(feature = "sim-usb")]
const OVERLAP_DAYS: u64 = 7;
const DAY: u64 = 86_400;

const HELP: &str = "ters-industry-ca-tool: CA TERS Industry di sviluppo

Comandi:
  init --ca DIR --dev                     crea la CA di sviluppo
  prepara-chiavetta --usb DIR --seriale S
                                          crea una chiave simulata sulla chiavetta (feature sim-usb)
  emetti-macchina --ca DIR --usb DIR --macchina ID --cliente NOME [--giorni N]
                                          firma il certificato della macchina e lo scrive sulla chiavetta
  emetti-master --ca DIR --usb DIR --nome NOME --cliente NOME [--giorni N]
                                          firma il certificato master del cliente e lo scrive sulla chiavetta
  emetti-tecnico --ca DIR --usb DIR --nome NOME --ruolo RUOLO --clienti \"A,B\" [--azienda NOME] [--giorni N]
                                          firma il certificato del tecnico (chiave simulata al posto di FIDO2)
  inventario --ca DIR                     elenca titolare, tipo, dispositivo, certificato e stato
  inventario-servizio --ca DIR            elenca le chiavi di servizio, senza segreti
  anteprima --ca DIR --usb DIR            mostra i dati prima di firmare; serve --conferma per emettere
  catalogo-cliente --ca DIR --id ID --nome NOME
                                          aggiunge un cliente con identificativo stabile
  catalogo-rinomina --ca DIR --id ID --nome NOME
                                          cambia il nome, l'identificativo resta
  scadenza-elenco --ca DIR                mostra quando scade l'elenco di revoca
  incidente --ca DIR --id ID --seriali HEX,HEX
                                          scrive la ricevuta dell'incidente, senza segreti
  radice-prossima --ca DIR --file FILE    prepara la radice successiva, senza togliere quella attuale
  emetti-amministratore --ca DIR --usb DIR --nome NOME [--giorni N]
                                          firma il certificato dell'amministratore della console
  rinnova --ca DIR --usb DIR --conferma-diritti [--giorni N] [--clienti LISTA]
                                          riemette il certificato della stessa chiave, con i diritti confermati
  riserva --ca DIR --usb DIR --usb-riserva DIR [--giorni N]
                                          emette un secondo certificato per lo stesso soggetto, su un'altra chiave
  smarrita --ca DIR --seriale HEX --usb DIR [--giorni N]
                                          revoca la chiave persa e ne emette una nuova senza la chiave originale
  ritira --ca DIR --persona ID            revoca tutte le chiavi e i certificati di quella persona
  postazione --ca DIR --dev [--elenco]    menu della postazione CA (separata dal centralino)
  revoca --ca DIR [--seriale HEX]         aggiunge un seriale revocato (opzionale) e riemette l'elenco di revoca
  chiave-firme-registro --dir DIR --dev   crea la chiave (di sviluppo) che firma la catena del registro
  chiave-aggiornamenti --dir DIR --dev    crea la chiave (di sviluppo) che firma gli aggiornamenti;
                                          la chiave pubblica va in aggiornamenti.pub
  firma-aggiornamento --dir DIR --cartella FILE_DIR --componente tecnico|cliente|centralino
                      --versione X.Y.Z [--giorni N] [--note TESTO] --uscita FILE
                                          firma il manifesto dei file di FILE_DIR (canale dev)
  firma-modelli --dir DIR --pacchetto DIR  firma PACCHETTO.sha256 dei modelli (stessa chiave degli aggiornamenti)
  chiave-registri --dir DIR --dev         crea la chiave (di sviluppo) che apre i registri di sessione;
                                          la chiave pubblica (registri.pub) va ai programmi
  leggi-registro --dir DIR --radice FILE --file REGISTRO.terslog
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
    if args.iter().any(|a| a == "--pin") {
        return Err(
            "TERS Industry: nessun PIN su questo comando. Un eventuale PIN vale solo sulla postazione della chiave madre. / TERS Industry: this command takes no PIN. Any PIN applies only on the mother-key station."
                .into(),
        );
    }
    if args.iter().any(|a| a == "--dev") {
        laboratorio_ammesso()?;
    }
    match args.first().map(String::as_str) {
        Some("init") => init(args),
        #[cfg(feature = "sim-usb")]
        Some("prepara-chiavetta") => sim::provision(args),
        #[cfg(feature = "sim-usb")]
        Some("emetti-macchina") => sim::issue_machine(args),
        #[cfg(feature = "sim-usb")]
        Some("emetti-master") => sim::issue_master(args),
        #[cfg(feature = "sim-usb")]
        Some("emetti-tecnico") => sim::issue_technician(args),
        #[cfg(feature = "sim-usb")]
        Some("emetti-amministratore") => sim::issue_admin(args),
        #[cfg(feature = "sim-usb")]
        Some("rinnova") => sim::renew(args),
        #[cfg(feature = "sim-usb")]
        Some("riserva") => sim::spare(args),
        #[cfg(feature = "sim-usb")]
        Some("smarrita") => sim::lost(args),
        Some("ritira") => ritira(args),
        Some("inventario") => inventario(args),
        Some("inventario-servizio") => inventario_servizio(args),
        Some("catalogo-cliente") => catalogo_cliente(args),
        Some("catalogo-rinomina") => catalogo_rinomina(args),
        Some("scadenza-elenco") => scadenza_elenco(args),
        Some("incidente") => incidente(args),
        Some("radice-prossima") => radice_prossima(args),
        #[cfg(feature = "sim-usb")]
        Some("anteprima") => sim::anteprima(args),
        #[cfg(not(feature = "sim-usb"))]
        Some(
            "prepara-chiavetta"
            | "emetti-macchina"
            | "emetti-master"
            | "emetti-tecnico"
            | "emetti-amministratore"
            | "rinnova"
            | "riserva"
            | "smarrita",
        ) => Err("questo comando richiede la feature di sviluppo sim-usb".into()),
        Some("postazione") => station(args),
        Some("chiave-firme-registro") => seal_key(args),
        Some("revoca") => revoke(args),
        Some("chiave-aggiornamenti") => update_key(args),
        Some("firma-aggiornamento") => sign_update(args),
        Some("firma-modelli") => sign_models(args),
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
    ters_industry_core_crypto::write_secret_file(&dir.join(CA_KEY), &key.secret())
        .map_err(|e| e.to_string())?;
    ters_industry_core_crypto::write_secret_file(&dir.join(MADRE_KEY), &key.secret())
        .map_err(|e| e.to_string())?;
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
    let key_path = dir.join(CA_KEY);
    if !key_path.is_file() {
        return Err(format!("CA non trovata: {}", key_path.display()));
    }
    ters_industry_core_crypto::restrict_secret_file(&key_path).map_err(|e| e.to_string())?;
    let secret = zeroize::Zeroizing::new(
        std::fs::read(&key_path).map_err(|e| format!("CA non trovata: {e}"))?,
    );
    let key = SoftKey::from_secret(&secret).map_err(|e| e.to_string())?;
    let anchor = radice_da_bytes(&std::fs::read(dir.join(ANCHOR)).map_err(|e| e.to_string())?)?;
    if anchor.key().map_err(|e| e.to_string())? != key.public_key() {
        return Err("la radice non corrisponde alla CA".into());
    }
    Ok(key)
}

/// La chiave madre serve solo per aggiungere chiavi. Nessun PIN.
#[cfg(feature = "sim-usb")]
fn load_madre(dir: &Path) -> Result<SoftKey, String> {
    let key_path = dir.join(MADRE_KEY);
    if !key_path.is_file() && dir.join(CA_KEY).is_file() {
        // CA di laboratorio già creata: la chiave madre è la stessa chiave, in un file a parte.
        let ca = load_ca(dir)?;
        ters_industry_core_crypto::write_secret_file(&key_path, &ca.secret())
            .map_err(|e| e.to_string())?;
    }
    if !key_path.is_file() {
        return Err(
            "TERS Industry: per aggiungere una chiave serve la chiave madre. / TERS Industry: adding a key requires the mother key."
                .into(),
        );
    }
    ters_industry_core_crypto::restrict_secret_file(&key_path).map_err(|e| e.to_string())?;
    let secret = zeroize::Zeroizing::new(
        std::fs::read(&key_path).map_err(|e| format!("chiave madre non leggibile: {e}"))?,
    );
    let key = SoftKey::from_secret(&secret).map_err(|e| e.to_string())?;
    let ca = load_ca(dir)?;
    if key.public_key() != ca.public_key() {
        return Err("la chiave madre non corrisponde alla CA".into());
    }
    Ok(key)
}

/// Solo un file che non c'è vale «nessun revocato». Un errore di lettura
/// preso per elenco vuoto firmerebbe una lista che riabilita tutti.
fn revoked_text(dir: &Path) -> Result<String, String> {
    match std::fs::read_to_string(dir.join(REVOKED)) {
        Ok(t) => Ok(t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(format!("{REVOKED} non leggibile: {e}")),
    }
}

/// Scrive accanto e poi rinomina: un'interruzione non lascia un file a metà.
fn write_whole(path: &Path, data: &[u8]) -> Result<(), String> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, data)
        .and_then(|()| std::fs::rename(&tmp, path))
        .map_err(|e| format!("{}: {e}", path.display()))
}

/// Fine validità a `days` giorni da `now`.
fn valid_until(now: u64, days: u64) -> Result<u64, String> {
    days.checked_mul(DAY)
        .and_then(|d| now.checked_add(d))
        .filter(|_| days > 0)
        .ok_or_else(|| "--giorni non valido".into())
}

fn read_revoked(dir: &Path) -> Result<Vec<[u8; 16]>, String> {
    revoked_text(dir)?
        .lines()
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
    write_whole(&dir.join(CRL), &crl.to_bytes().map_err(|e| e.to_string())?)
}

/// Dopo il periodo di sovrapposizione il certificato vecchio entra nell'elenco di revoca.
fn chiudi_sostituiti(dir: &Path, ca: &SoftKey) -> Result<(), String> {
    let now = now()?;
    let text = match std::fs::read_to_string(dir.join(SOSTITUITI)) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(format!("{SOSTITUITI} non leggibile: {e}")),
    };
    let mut keep = String::new();
    let mut closed = false;
    let mut revoked = revoked_text(dir)?;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Some((serial, until)) = line.split_once(' ') else {
            return Err(format!("{SOSTITUITI}: riga non valida"));
        };
        parse_serial(serial)?;
        let until: u64 = until
            .parse()
            .map_err(|_| format!("{SOSTITUITI}: scadenza non valida"))?;
        if now > until {
            if !revoked.is_empty() && !revoked.ends_with('\n') {
                revoked.push('\n');
            }
            revoked.push_str(serial);
            revoked.push('\n');
            closed = true;
        } else {
            keep.push_str(serial);
            keep.push(' ');
            keep.push_str(&until.to_string());
            keep.push('\n');
        }
    }
    write_whole(&dir.join(SOSTITUITI), keep.as_bytes())?;
    if closed {
        write_whole(&dir.join(REVOKED), revoked.as_bytes())?;
        write_crl(dir, ca)?;
    }
    Ok(())
}

#[cfg(feature = "sim-usb")]
fn registra_sostituito(dir: &Path, serial: &[u8; 16]) -> Result<(), String> {
    let until = now()?
        .checked_add(OVERLAP_DAYS * DAY)
        .ok_or("sovrapposizione non valida")?;
    let mut text = match std::fs::read_to_string(dir.join(SOSTITUITI)) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("{SOSTITUITI} non leggibile: {e}")),
    };
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(&hex(serial));
    text.push(' ');
    text.push_str(&until.to_string());
    text.push('\n');
    write_whole(&dir.join(SOSTITUITI), text.as_bytes())
}

/// Fine incarico: revoca ogni certificato emesso per quella persona.
fn ritira(args: &[String]) -> Result<(), String> {
    let dir = PathBuf::from(req(args, "--ca")?);
    let ca = load_ca(&dir)?;
    let persona = req(args, "--persona")?;
    if persona.trim().is_empty() {
        return Err(
            "TERS Industry: manca la persona da ritirare. / TERS Industry: the person to withdraw is missing."
                .into(),
        );
    }
    let emessi = dir.join(EMESSI);
    let mut serials = Vec::new();
    let entries = match std::fs::read_dir(&emessi) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(
                "TERS Industry: nessun certificato emesso per questa persona. / TERS Industry: no issued certificate for this person."
                    .into(),
            );
        }
        Err(e) => return Err(format!("{EMESSI} non leggibile: {e}")),
    };
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("cert") {
            continue;
        }
        let cert = ters_industry_proto::Certificate::from_bytes(
            &std::fs::read(&path).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        let body = cert
            .verify_issued(&TrustAnchor::new(Env::Dev, &ca.public_key()))
            .map_err(|e| format!("certificato emesso non valido: {e}"))?;
        if body.person_id == persona {
            serials.push(body.serial);
        }
    }
    if serials.is_empty() {
        return Err(
            "TERS Industry: nessun certificato emesso per questa persona. / TERS Industry: no issued certificate for this person."
                .into(),
        );
    }
    let mut text = revoked_text(&dir)?;
    for serial in &serials {
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(&hex(serial));
        text.push('\n');
    }
    write_whole(&dir.join(REVOKED), text.as_bytes())?;
    write_crl(&dir, &ca)?;
    for serial in &serials {
        conferma_revoca(&dir, serial)?;
    }
    println!(
        "Ritirati {} certificati della persona. Revoca confermata sull'elenco.",
        serials.len()
    );
    Ok(())
}

/// La revoca è confermata solo se il seriale è nell'elenco firmato. Lo storico resta.
fn conferma_revoca(dir: &Path, serial: &[u8; 16]) -> Result<(), String> {
    let ca = load_ca(dir)?;
    let anchor = TrustAnchor::new(Env::Dev, &ca.public_key());
    let crl = RevocationList::from_bytes(&std::fs::read(dir.join(CRL)).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let body = crl.verify(&anchor, now()?).map_err(|e| e.to_string())?;
    if !body.revoked.contains(serial) {
        return Err(
            "TERS Industry: la revoca non è confermata: il seriale non è nell'elenco applicato. / TERS Industry: revocation is not confirmed: the serial is not on the applied list."
                .into(),
        );
    }
    let mut text = match std::fs::read_to_string(dir.join(STORICO)) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("{STORICO} non leggibile: {e}")),
    };
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(&format!("{} {}\n", now()?, hex(serial)));
    write_whole(&dir.join(STORICO), text.as_bytes())?;
    Ok(())
}

fn revoke(args: &[String]) -> Result<(), String> {
    let dir = PathBuf::from(req(args, "--ca")?);
    let ca = load_ca(&dir)?;
    chiudi_sostituiti(&dir, &ca)?;
    if let Some(s) = opt(args, "--seriale") {
        parse_serial(&s)?;
        let mut text = revoked_text(&dir)?;
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(&s);
        text.push('\n');
        write_whole(&dir.join(REVOKED), text.as_bytes())?;
    }
    write_crl(&dir, &ca)?;
    if let Some(s) = opt(args, "--seriale") {
        conferma_revoca(&dir, &parse_serial(&s)?)?;
        println!("Seriale {s} revocato. Revoca confermata sull'elenco.");
    }
    println!(
        "Elenco di revoca emesso, valido {CRL_DAYS} giorni: {}",
        dir.join(CRL).display()
    );
    Ok(())
}

#[cfg(feature = "sim-usb")]
mod sim {
    use super::*;
    use ters_industry_core_crypto::Signer;
    use ters_industry_hwkey_client::HardwareKey;
    use ters_industry_hwkey_client::HwKey;
    use ters_industry_hwkey_client::sim::SimUsbKey;
    use ters_industry_proto::{CertBody, CertKind, Certificate, FORMAT_VERSION};

    pub fn provision(args: &[String]) -> Result<(), String> {
        let usb = PathBuf::from(req(args, "--usb")?);
        let k =
            SimUsbKey::provision(&usb, &req(args, "--seriale")?, "").map_err(|e| e.to_string())?;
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

    pub fn issue_master(args: &[String]) -> Result<(), String> {
        issue(
            args,
            CertKind::Master,
            req(args, "--nome")?,
            req(args, "--cliente")?,
            vec![],
            365,
        )
    }

    pub fn issue_admin(args: &[String]) -> Result<(), String> {
        issue(
            args,
            CertKind::Administrator,
            req(args, "--nome")?,
            "amministratore".into(),
            vec![],
            90,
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
        let dir = PathBuf::from(req(args, "--ca")?);
        controlla_catalogo(&dir, &customers)?;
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
        let ca = load_madre(&dir)?;
        let usb = PathBuf::from(req(args, "--usb")?);
        let key = SimUsbKey::open_without_pin(&usb).map_err(|e| e.to_string())?;
        let days: u64 = opt(args, "--giorni")
            .map(|d| d.parse().map_err(|_| "--giorni non valido".to_string()))
            .transpose()?
            .unwrap_or(default_days);
        let now = now()?;
        let person_id = if let Some(p) = opt(args, "--persona") {
            p
        } else {
            let mut raw = [0u8; 16];
            ters_industry_core_crypto::random_bytes(&mut raw).map_err(|e| e.to_string())?;
            format!("prs-{}", hex(&raw))
        };
        let body = CertBody {
            v: FORMAT_VERSION,
            env: Env::Dev,
            kind,
            serial: ters_industry_core_crypto::random_nonce().map_err(|e| e.to_string())?,
            subject,
            person_id,
            organization,
            company: opt(args, "--azienda").unwrap_or_default(),
            customers,
            key_serial: key.serial().to_owned(),
            public_key: key.public_key().to_sec1(),
            not_before: now - 60,
            not_after: valid_until(now, days)?,
            issuer: [0; 8],
        };
        let serial = body.serial;
        chiudi_sostituiti(&dir, &ca)?;
        let cert = Certificate::issue(body, &ca).map_err(|e| e.to_string())?;
        let (path, what) = match kind {
            CertKind::Machine => (key.cert_path(), "macchina"),
            CertKind::Master => (key.master_cert_path(), "master"),
            CertKind::Technician => (key.tech_cert_path(), "tecnico"),
            CertKind::Administrator => (key.admin_cert_path(), "amministratore"),
        };
        std::fs::write(&path, cert.to_bytes().map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        if let Err(e) = prova_chiave_consegnata(&dir, &ca, &usb, kind, &path) {
            let _ = std::fs::remove_file(&path);
            return Err(e);
        }
        let emessi = dir.join(EMESSI);
        std::fs::create_dir_all(&emessi).map_err(|e| e.to_string())?;
        std::fs::write(
            emessi.join(format!("{}.cert", hex(&serial))),
            cert.to_bytes().map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        println!(
            "Certificato {what} scritto in {} (seriale {}, valido {days} giorni). Prova della chiave riuscita.",
            path.display(),
            hex(&serial)
        );
        Ok(())
    }

    /// L'emissione è completa solo se la chiave consegnata firma una prova.
    pub(crate) fn prova_chiave_consegnata(
        dir: &Path,
        ca: &SoftKey,
        usb: &Path,
        kind: CertKind,
        cert_path: &Path,
    ) -> Result<(), String> {
        let key = SimUsbKey::open_without_pin(usb).map_err(|e| e.to_string())?;
        if !key.is_present() {
            return Err(
                "TERS Industry: la chiave consegnata non è presente. / TERS Industry: the delivered key is not present."
                    .into(),
            );
        }
        let cert = Certificate::from_bytes(&std::fs::read(cert_path).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        let anchor = TrustAnchor::new(Env::Dev, &ca.public_key());
        let crl =
            RevocationList::from_bytes(&std::fs::read(dir.join(CRL)).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
        let body = cert.verify(&anchor, kind, &crl, now()?).map_err(|e| {
            format!(
                "TERS Industry: la prova della chiave consegnata è fallita. / TERS Industry: the delivered key proof failed. {e}"
            )
        })?;
        if body.public_key != key.public_key().to_sec1() {
            return Err(
                "TERS Industry: il certificato non appartiene alla chiave consegnata. / TERS Industry: the certificate does not belong to the delivered key."
                    .into(),
            );
        }
        let mut challenge = [0u8; 32];
        ters_industry_core_crypto::random_bytes(&mut challenge).map_err(|e| e.to_string())?;
        let sig = key.sign_presence(&challenge).map_err(|e| e.to_string())?;
        key.public_key()
            .verify(
                ters_industry_core_crypto::Domain::PresenceChallenge,
                &challenge,
                &sig,
            )
            .map_err(|_| {
                "TERS Industry: la chiave consegnata non ha firmato la prova. / TERS Industry: the delivered key did not sign the proof."
                    .to_string()
            })?;
        Ok(())
    }

    /// Il certificato da rinnovare. La chiavetta è in mano al titolare, che può
    /// scriverci quello che vuole: nome, clienti e tipo si riprendono solo da un
    /// certificato firmato da questa CA, di questa chiave e non revocato. Uno
    /// scaduto si può rinnovare.
    fn read_any_cert(
        dir: &Path,
        ca: &SoftKey,
        key: &SimUsbKey,
    ) -> Result<(CertKind, ters_industry_proto::CertBody), String> {
        let (kind, cert) = stored_cert(key)?;
        let body = cert
            .verify_issued(&TrustAnchor::new(Env::Dev, &ca.public_key()))
            .map_err(|e| format!("il certificato sulla chiavetta non è di questa CA: {e}"))?;
        if body.kind != kind {
            return Err("il certificato sulla chiavetta è di un altro tipo".into());
        }
        if body.public_key != key.public_key().to_sec1() {
            return Err("il certificato non appartiene a questa chiave".into());
        }
        if read_revoked(dir)?.contains(&body.serial) {
            return Err("il certificato è revocato: va emesso da capo, non rinnovato".into());
        }
        Ok((kind, body))
    }

    fn stored_cert(key: &SimUsbKey) -> Result<(CertKind, Certificate), String> {
        let mut found = Vec::new();
        for (path, kind) in [
            (key.cert_path(), CertKind::Machine),
            (key.master_cert_path(), CertKind::Master),
            (key.tech_cert_path(), CertKind::Technician),
            (key.admin_cert_path(), CertKind::Administrator),
        ] {
            if path.exists() {
                let cert =
                    Certificate::from_bytes(&std::fs::read(&path).map_err(|e| e.to_string())?)
                        .map_err(|e| e.to_string())?;
                found.push((kind, cert));
            }
        }
        match found.len() {
            0 => Err("sulla chiavetta non c'è un certificato da rinnovare".into()),
            1 => found.pop().ok_or_else(|| "certificato assente".into()),
            _ => Err(
                "TERS Industry: sulla chiavetta ci sono più certificati. Scegliere il tipo in modo esplicito. / TERS Industry: the key holds more than one certificate. Choose the type explicitly."
                    .into(),
            ),
        }
    }

    pub fn renew(args: &[String]) -> Result<(), String> {
        if !args.iter().any(|a| a == "--conferma-diritti") {
            return Err(
                "TERS Industry: il rinnovo chiede --conferma-diritti con i diritti attuali. / TERS Industry: renewal requires --conferma-diritti with the current rights."
                    .into(),
            );
        }
        let usb = PathBuf::from(req(args, "--usb")?);
        let key = SimUsbKey::open_without_pin(&usb).map_err(|e| e.to_string())?;
        let dir = PathBuf::from(req(args, "--ca")?);
        let madre = load_madre(&dir)?;
        let (kind, body) = read_any_cert(&dir, &madre, &key)?;
        let old_serial = body.serial;
        let old_path = match kind {
            CertKind::Machine => key.cert_path(),
            CertKind::Master => key.master_cert_path(),
            CertKind::Technician => key.tech_cert_path(),
            CertKind::Administrator => key.admin_cert_path(),
        };
        let old_bytes = std::fs::read(&old_path).map_err(|e| e.to_string())?;
        let days = opt(args, "--giorni").unwrap_or_else(|| {
            if kind == CertKind::Machine || kind == CertKind::Master {
                "365".into()
            } else {
                "90".into()
            }
        });
        let mut forwarded = args.to_vec();
        if opt(args, "--giorni").is_none() {
            forwarded.push("--giorni".into());
            forwarded.push(days);
        }
        forwarded.push("--persona".into());
        forwarded.push(body.person_id.clone());
        let issued = match kind {
            CertKind::Machine => {
                forwarded.push("--macchina".into());
                forwarded.push(body.subject);
                forwarded.push("--cliente".into());
                forwarded.push(body.organization);
                issue_machine(&forwarded)
            }
            CertKind::Master => {
                forwarded.push("--nome".into());
                forwarded.push(body.subject);
                forwarded.push("--cliente".into());
                forwarded.push(body.organization);
                issue_master(&forwarded)
            }
            CertKind::Technician => {
                forwarded.push("--nome".into());
                forwarded.push(body.subject);
                forwarded.push("--ruolo".into());
                forwarded.push(body.organization);
                if !body.company.is_empty() && opt(args, "--azienda").is_none() {
                    forwarded.push("--azienda".into());
                    forwarded.push(body.company.clone());
                }
                let clienti = if let Some(c) = opt(args, "--clienti") {
                    c
                } else {
                    body.customers.join(",")
                };
                forwarded.push("--clienti".into());
                forwarded.push(clienti);
                issue_technician(&forwarded)
            }
            CertKind::Administrator => {
                forwarded.push("--nome".into());
                forwarded.push(body.subject);
                issue_admin(&forwarded)
            }
        };
        issued?;
        let prev = old_path.with_extension("prev.cert");
        std::fs::write(&prev, old_bytes).map_err(|e| e.to_string())?;
        registra_sostituito(&dir, &old_serial)?;
        println!(
            "Certificato precedente tenuto per {OVERLAP_DAYS} giorni, poi vale solo il nuovo."
        );
        Ok(())
    }

    pub fn spare(args: &[String]) -> Result<(), String> {
        let usb = PathBuf::from(req(args, "--usb")?);
        let key = SimUsbKey::open_without_pin(&usb).map_err(|e| e.to_string())?;
        let dir = PathBuf::from(req(args, "--ca")?);
        let (kind, body) = read_any_cert(&dir, &load_madre(&dir)?, &key)?;
        let spare_usb = req(args, "--usb-riserva")?;
        let mut forwarded = vec![
            "riserva".into(),
            "--ca".into(),
            req(args, "--ca")?,
            "--usb".into(),
            spare_usb,
        ];
        if let Some(d) = opt(args, "--giorni") {
            forwarded.push("--giorni".into());
            forwarded.push(d);
        }
        forwarded.push("--persona".into());
        forwarded.push(body.person_id.clone());
        match kind {
            CertKind::Machine => {
                forwarded.push("--macchina".into());
                forwarded.push(body.subject);
                forwarded.push("--cliente".into());
                forwarded.push(body.organization);
                issue_machine(&forwarded)
            }
            CertKind::Master => {
                forwarded.push("--nome".into());
                forwarded.push(body.subject);
                forwarded.push("--cliente".into());
                forwarded.push(body.organization);
                issue_master(&forwarded)
            }
            CertKind::Technician => {
                forwarded.push("--nome".into());
                forwarded.push(body.subject);
                forwarded.push("--ruolo".into());
                forwarded.push(body.organization);
                forwarded.push("--clienti".into());
                forwarded.push(body.customers.join(","));
                issue_technician(&forwarded)
            }
            CertKind::Administrator => {
                forwarded.push("--nome".into());
                forwarded.push(body.subject);
                issue_admin(&forwarded)
            }
        }
    }

    /// Smarrimento: la chiave originale non serve. Si revoca il seriale e si emette su una chiave nuova.
    pub fn anteprima(args: &[String]) -> Result<(), String> {
        let usb = PathBuf::from(req(args, "--usb")?);
        let key = SimUsbKey::open_without_pin(&usb).map_err(|e| e.to_string())?;
        println!("Ambiente: laboratorio");
        println!("Dispositivo: {}", key.serial());
        if let Some(n) = opt(args, "--nome") {
            println!("Nome: {n}");
        }
        if let Some(r) = opt(args, "--ruolo") {
            println!("Ruolo: {r}");
        }
        if let Some(a) = opt(args, "--azienda") {
            println!("Azienda: {a}");
        } else {
            println!("Azienda: non verificata");
        }
        if let Some(c) = opt(args, "--clienti") {
            println!("Clienti: {c}");
        }
        let dir = PathBuf::from(req(args, "--ca")?);
        let stamp = anteprima_stamp(args);
        let path = dir.join("anteprima.txt");
        if !args.iter().any(|a| a == "--conferma") {
            write_whole(&path, stamp.as_bytes())?;
            return Err(
                "TERS Industry: anteprima pronta. Per firmare serve --conferma. / TERS Industry: preview ready. Signing requires --conferma."
                    .into(),
            );
        }
        let previous = std::fs::read_to_string(&path).unwrap_or_default();
        if previous != stamp {
            write_whole(&path, stamp.as_bytes())?;
            return Err(
                "TERS Industry: i dati sono cambiati dopo l'anteprima. Confermare di nuovo. / TERS Industry: the data changed after the preview. Confirm again."
                    .into(),
            );
        }
        if opt(args, "--clienti").is_some() {
            issue_technician(args)
        } else if opt(args, "--macchina").is_some() {
            issue_machine(args)
        } else {
            Err("anteprima: indicare --clienti oppure --macchina".into())
        }
    }

    pub fn lost(args: &[String]) -> Result<(), String> {
        let dir = PathBuf::from(req(args, "--ca")?);
        let madre = load_madre(&dir)?;
        let serial = parse_serial(&req(args, "--seriale")?)?;
        let path = dir.join(EMESSI).join(format!("{}.cert", hex(&serial)));
        let cert = Certificate::from_bytes(
            &std::fs::read(&path).map_err(|_| {
                "TERS Industry: certificato della chiave persa non trovato. / TERS Industry: lost key certificate not found."
                    .to_string()
            })?,
        )
        .map_err(|e| e.to_string())?;
        let body = cert
            .verify_issued(&TrustAnchor::new(Env::Dev, &madre.public_key()))
            .map_err(|e| format!("il certificato salvato non è di questa CA: {e}"))?;
        if body.serial != serial {
            return Err("il certificato salvato non corrisponde al seriale".into());
        }
        revoke(&[
            "revoca".into(),
            "--ca".into(),
            req(args, "--ca")?,
            "--seriale".into(),
            hex(&serial),
        ])?;
        let spare_usb = req(args, "--usb")?;
        let mut forwarded = vec![
            "smarrita".into(),
            "--ca".into(),
            req(args, "--ca")?,
            "--usb".into(),
            spare_usb,
            "--persona".into(),
            body.person_id.clone(),
        ];
        if let Some(d) = opt(args, "--giorni") {
            forwarded.push("--giorni".into());
            forwarded.push(d);
        }
        match body.kind {
            CertKind::Machine => {
                forwarded.push("--macchina".into());
                forwarded.push(body.subject);
                forwarded.push("--cliente".into());
                forwarded.push(body.organization);
                issue_machine(&forwarded)
            }
            CertKind::Master => {
                forwarded.push("--nome".into());
                forwarded.push(body.subject);
                forwarded.push("--cliente".into());
                forwarded.push(body.organization);
                issue_master(&forwarded)
            }
            CertKind::Technician => {
                forwarded.push("--nome".into());
                forwarded.push(body.subject);
                forwarded.push("--ruolo".into());
                forwarded.push(body.organization);
                forwarded.push("--clienti".into());
                forwarded.push(body.customers.join(","));
                issue_technician(&forwarded)
            }
            CertKind::Administrator => {
                forwarded.push("--nome".into());
                forwarded.push(body.subject);
                issue_admin(&forwarded)
            }
        }
    }
}

#[cfg(feature = "sim-usb")]
fn anteprima_stamp(args: &[String]) -> String {
    let mut parts: Vec<String> = args
        .iter()
        .filter(|a| *a != "--conferma")
        .cloned()
        .collect();
    parts.sort();
    parts.join("\n")
}

const CATALOGO: &str = "clienti.txt";
const PROSSIMA: &str = "radice-prossima.anchor";

fn catalogo(dir: &Path) -> Result<Vec<(String, String)>, String> {
    let text = match std::fs::read_to_string(dir.join(CATALOGO)) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("{CATALOGO} non leggibile: {e}")),
    };
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Some((id, nome)) = line.split_once('|') else {
            return Err(format!("{CATALOGO}: riga non valida"));
        };
        out.push((id.to_owned(), nome.to_owned()));
    }
    Ok(out)
}

#[cfg(feature = "sim-usb")]
fn controlla_catalogo(dir: &Path, customers: &[String]) -> Result<(), String> {
    let cat = catalogo(dir)?;
    if cat.is_empty() {
        return Ok(());
    }
    for c in customers {
        if !cat.iter().any(|(_, nome)| nome == c) {
            return Err(format!(
                "TERS Industry: il cliente «{c}» non è nel catalogo. / TERS Industry: customer «{c}» is not in the catalog."
            ));
        }
    }
    Ok(())
}

fn catalogo_cliente(args: &[String]) -> Result<(), String> {
    let dir = PathBuf::from(req(args, "--ca")?);
    let id = req(args, "--id")?;
    let nome = req(args, "--nome")?;
    if id.trim().is_empty() || nome.trim().is_empty() {
        return Err("id e nome del cliente sono obbligatori".into());
    }
    let mut cat = catalogo(&dir)?;
    if cat.iter().any(|(i, _)| i == &id) {
        return Err("questo identificativo cliente esiste già".into());
    }
    cat.push((id, nome));
    let mut text = String::new();
    for (i, n) in cat {
        text.push_str(&i);
        text.push('|');
        text.push_str(&n);
        text.push('\n');
    }
    write_whole(&dir.join(CATALOGO), text.as_bytes())?;
    println!("Cliente aggiunto al catalogo.");
    Ok(())
}

fn catalogo_rinomina(args: &[String]) -> Result<(), String> {
    let dir = PathBuf::from(req(args, "--ca")?);
    let id = req(args, "--id")?;
    let nome = req(args, "--nome")?;
    let mut cat = catalogo(&dir)?;
    let Some(row) = cat.iter_mut().find(|(i, _)| i == &id) else {
        return Err("identificativo cliente sconosciuto".into());
    };
    row.1 = nome;
    let mut text = String::new();
    for (i, n) in cat {
        text.push_str(&i);
        text.push('|');
        text.push_str(&n);
        text.push('\n');
    }
    write_whole(&dir.join(CATALOGO), text.as_bytes())?;
    println!("Nome del cliente aggiornato. L'identificativo resta {id}.");
    Ok(())
}

fn inventario(args: &[String]) -> Result<(), String> {
    let dir = PathBuf::from(req(args, "--ca")?);
    let filtro_persona = opt(args, "--persona");
    let filtro_seriale = opt(args, "--seriale");
    let ca = load_ca(&dir)?;
    let anchor = TrustAnchor::new(Env::Dev, &ca.public_key());
    let revoked = read_revoked(&dir)?;
    let emessi = dir.join(EMESSI);
    let entries = match std::fs::read_dir(&emessi) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            println!("Inventario vuoto.");
            return Ok(());
        }
        Err(e) => return Err(format!("{EMESSI} non leggibile: {e}")),
    };
    for entry in entries {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.extension().and_then(|e| e.to_str()) != Some("cert") {
            continue;
        }
        let cert = ters_industry_proto::Certificate::from_bytes(
            &std::fs::read(&path).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        let body = cert
            .verify_issued(&anchor)
            .map_err(|e| format!("certificato emesso non valido: {e}"))?;
        if filtro_persona
            .as_ref()
            .is_some_and(|p| p != &body.person_id)
        {
            continue;
        }
        if let Some(s) = &filtro_seriale
            && body.key_serial != *s
            && hex(&body.serial) != *s
        {
            continue;
        }
        let stato = if revoked.contains(&body.serial) {
            "revocato"
        } else {
            "attivo"
        };
        println!(
            "{} | {:?} | {} | {} | {} | {} | {}",
            body.person_id,
            body.kind,
            body.subject,
            body.key_serial,
            hex(&body.serial),
            stato,
            body.not_after
        );
    }
    Ok(())
}

fn inventario_servizio(args: &[String]) -> Result<(), String> {
    let dir = PathBuf::from(req(args, "--ca")?);
    for (nome, file, uso) in [
        (
            "firme-registro",
            "firme-registro.pub",
            "firma del registro eventi",
        ),
        (
            "aggiornamenti",
            "aggiornamenti.pub",
            "firma aggiornamenti e modelli",
        ),
        (
            "registri",
            "registri.pub",
            "apertura dei registri di sessione",
        ),
        ("radice", ANCHOR, "fiducia attuale"),
        ("radice-prossima", PROSSIMA, "fiducia successiva"),
    ] {
        let stato = if dir.join(file).is_file() {
            "presente"
        } else {
            "assente"
        };
        println!("{nome}: {stato}; uso: {uso}; custode: postazione CA");
    }
    println!("Le chiavi private di servizio non si stampano.");
    Ok(())
}

fn scadenza_elenco(args: &[String]) -> Result<(), String> {
    let dir = PathBuf::from(req(args, "--ca")?);
    let ca = load_ca(&dir)?;
    let crl = RevocationList::from_bytes(&std::fs::read(dir.join(CRL)).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let body = crl
        .verify(&TrustAnchor::new(Env::Dev, &ca.public_key()), now()?)
        .map_err(|e| e.to_string())?;
    println!(
        "Elenco emesso a {}, scade a {} (secondi Unix).",
        body.issued_at, body.next_update
    );
    Ok(())
}

fn incidente(args: &[String]) -> Result<(), String> {
    let dir = PathBuf::from(req(args, "--ca")?);
    let id = req(args, "--id")?;
    let seriali = req(args, "--seriali")?;
    let ca = load_ca(&dir)?;
    let crl = RevocationList::from_bytes(&std::fs::read(dir.join(CRL)).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let body = crl
        .verify(&TrustAnchor::new(Env::Dev, &ca.public_key()), now()?)
        .map_err(|e| e.to_string())?;
    let mut text = format!(
        "TERS Industry incidente {id}\nUTC {}\nElenco emesso {} scade {}\nSeriali {seriali}\n",
        now()?,
        body.issued_at,
        body.next_update
    );
    for s in seriali.split(',') {
        let serial = parse_serial(s.trim())?;
        let stato = if body.revoked.contains(&serial) {
            "revoca applicata"
        } else {
            "revoca non ancora applicata"
        };
        text.push_str(&format!("{} {stato}\n", hex(&serial)));
    }
    let incompleto = seriali.split(',').any(|s| {
        parse_serial(s.trim())
            .ok()
            .is_some_and(|serial| !body.revoked.contains(&serial))
    }) || args.iter().any(|a| a == "--sede-offline");
    if incompleto {
        text.push_str("Stato: Parzialmente verificato\n");
    } else {
        text.push_str("Stato: verificato\n");
    }
    let path = dir.join(format!("incidente-{id}.txt"));
    write_whole(&path, text.as_bytes())?;
    println!("Ricevuta scritta in {}", path.display());
    Ok(())
}

fn radice_prossima(args: &[String]) -> Result<(), String> {
    let dir = PathBuf::from(req(args, "--ca")?);
    let file = PathBuf::from(req(args, "--file")?);
    let bytes = std::fs::read(&file).map_err(|e| e.to_string())?;
    radice_da_bytes(&bytes)?;
    write_whole(&dir.join(PROSSIMA), &bytes)?;
    println!("Radice successiva pronta. Quella attuale resta valida finché non viene sostituita.");
    Ok(())
}

fn station(args: &[String]) -> Result<(), String> {
    if !args.iter().any(|a| a == "--dev") {
        return Err(
            "la postazione di produzione richiede hardware e cerimonia a due persone. Usa --dev."
                .into(),
        );
    }
    let dir = PathBuf::from(req(args, "--ca")?);
    if !dir.join(CA_KEY).exists() {
        return Err("CA di sviluppo non trovata: prima `init --ca DIR --dev`".into());
    }
    println!("Postazione CA di sviluppo in {}.", dir.display());
    println!("Separata dal centralino: qui si firmano i file, sul server si caricano già firmati.");
    println!("La CA di sviluppo resta solo per laboratorio.");
    println!("PIV e FIDO2: interfaccia pronta; oggi si usano le chiavette simulate.");
    if args.iter().any(|a| a == "--elenco") {
        println!(
            "Comandi: emetti-macchina, emetti-tecnico, emetti-amministratore, rinnova, riserva, revoca."
        );
        return Ok(());
    }
    loop {
        println!();
        println!("1 emetti macchina");
        println!("2 emetti tecnico");
        println!("3 emetti amministratore");
        println!("4 rinnova");
        println!("5 chiave di riserva");
        println!("6 revoca");
        println!("0 esci");
        print!("scelta: ");
        let _ = std::io::Write::flush(&mut std::io::stdout());
        let mut line = String::new();
        if std::io::stdin()
            .read_line(&mut line)
            .map_err(|e| e.to_string())?
            == 0
        {
            break;
        }
        let scelta = line.trim();
        if scelta == "0" || scelta.eq_ignore_ascii_case("esci") {
            break;
        }
        let mut cmd = vec![
            "postazione".into(),
            "--ca".into(),
            dir.display().to_string(),
        ];
        let ask = |etichetta: &str| -> Result<String, String> {
            print!("{etichetta}: ");
            let _ = std::io::Write::flush(&mut std::io::stdout());
            let mut v = String::new();
            std::io::stdin()
                .read_line(&mut v)
                .map_err(|e| e.to_string())?;
            Ok(v.trim().to_owned())
        };
        let esito = match scelta {
            "1" => {
                cmd[0] = "emetti-macchina".into();
                cmd.extend([
                    "--usb".into(),
                    ask("chiavetta")?,
                    "--macchina".into(),
                    ask("macchina")?,
                    "--cliente".into(),
                    ask("cliente")?,
                ]);
                run(&cmd)
            }
            "2" => {
                cmd[0] = "emetti-tecnico".into();
                cmd.extend([
                    "--usb".into(),
                    ask("chiavetta")?,
                    "--nome".into(),
                    ask("nome")?,
                    "--ruolo".into(),
                    ask("ruolo")?,
                    "--clienti".into(),
                    ask("clienti")?,
                ]);
                run(&cmd)
            }
            "3" => {
                cmd[0] = "emetti-amministratore".into();
                cmd.extend([
                    "--usb".into(),
                    ask("chiavetta")?,
                    "--nome".into(),
                    ask("nome")?,
                ]);
                run(&cmd)
            }
            "4" => {
                cmd[0] = "rinnova".into();
                cmd.extend([
                    "--usb".into(),
                    ask("chiavetta")?,
                    "--conferma-diritti".into(),
                ]);
                run(&cmd)
            }
            "5" => {
                cmd[0] = "riserva".into();
                cmd.extend([
                    "--usb".into(),
                    ask("chiavetta attuale")?,
                    "--usb-riserva".into(),
                    ask("chiavetta di riserva")?,
                ]);
                run(&cmd)
            }
            "6" => {
                cmd[0] = "revoca".into();
                let seriale = ask("seriale (vuoto = solo riemetti l'elenco)")?;
                if !seriale.is_empty() {
                    cmd.extend(["--seriale".into(), seriale]);
                }
                run(&cmd)
            }
            _ => Err("scelta non valida".into()),
        };
        if let Err(e) = esito {
            eprintln!("errore: {e}");
        }
    }
    Ok(())
}

const SEAL_KEY: &str = "firme-registro-dev.key";
const SEAL_PUB: &str = "firme-registro.pub";

fn seal_key(args: &[String]) -> Result<(), String> {
    let dir = PathBuf::from(req(args, "--dir")?);
    if !args.iter().any(|a| a == "--dev") {
        return Err(
            "la chiave di produzione delle firme del registro richiede hardware offline. Usa --dev."
                .into(),
        );
    }
    if dir.join(SEAL_KEY).exists() {
        return Err(format!("{} contiene già una chiave", dir.display()));
    }
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let key = SoftKey::generate().map_err(|e| e.to_string())?;
    ters_industry_core_crypto::write_secret_file(&dir.join(SEAL_KEY), &key.secret())
        .map_err(|e| e.to_string())?;
    std::fs::write(dir.join(SEAL_PUB), key.public_key().to_sec1()).map_err(|e| e.to_string())?;
    println!(
        "Chiave delle firme del registro (sviluppo) creata in {}; pubblica: {}",
        dir.display(),
        dir.join(SEAL_PUB).display()
    );
    Ok(())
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
    ters_industry_core_crypto::write_secret_file(&dir.join(UPDATE_KEY), &key.secret())
        .map_err(|e| e.to_string())?;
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
    let key_path = dir.join(UPDATE_KEY);
    ters_industry_core_crypto::restrict_secret_file(&key_path).map_err(|e| e.to_string())?;
    let secret = std::fs::read(&key_path).map_err(|e| e.to_string())?;
    let key = SoftKey::from_secret(&secret).map_err(|e| e.to_string())?;
    let version = req(args, "--versione")?
        .parse()
        .map_err(|e: ters_industry_updater::UpdateError| e.to_string())?;
    let days = opt(args, "--giorni")
        .map(|d| {
            d.parse::<u64>()
                .map_err(|_| "--giorni non valido".to_string())
        })
        .transpose()?
        .unwrap_or(30);
    valid_until(now()?, days)?;
    let m = ters_industry_updater::Manifest::for_dir(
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

fn sign_models(args: &[String]) -> Result<(), String> {
    let dir = PathBuf::from(req(args, "--dir")?);
    let pack = PathBuf::from(req(args, "--pacchetto")?);
    let key_path = dir.join(UPDATE_KEY);
    ters_industry_core_crypto::restrict_secret_file(&key_path).map_err(|e| e.to_string())?;
    let secret = std::fs::read(&key_path).map_err(|e| e.to_string())?;
    let key = SoftKey::from_secret(&secret).map_err(|e| e.to_string())?;
    let manifesto = pack.join("PACCHETTO.sha256");
    let bytes = std::fs::read(&manifesto).map_err(|e| format!("{}: {e}", manifesto.display()))?;
    let sig = key
        .sign(Domain::ModelPackage, &bytes)
        .map_err(|e| e.to_string())?;
    let out = pack.join("PACCHETTO.sig");
    std::fs::write(&out, sig).map_err(|e| e.to_string())?;
    println!("Pacchetto modelli firmato: {}", out.display());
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
    ters_industry_core_crypto::write_secret_file(&dir.join(AUDIT_KEY), &key.secret())
        .map_err(|e| e.to_string())?;
    std::fs::write(dir.join(AUDIT_PUB), key.public_key().to_sec1()).map_err(|e| e.to_string())?;
    println!(
        "Chiave dei registri (sviluppo) creata in {}; pubblica da dare ai programmi: {}",
        dir.display(),
        dir.join(AUDIT_PUB).display()
    );
    Ok(())
}

/// Nomi e testi li ha scritti chi era in sessione: un «a capo» o una sequenza
/// di controllo del terminale farebbe apparire righe mai registrate.
fn plain(s: &str) -> String {
    s.chars()
        .map(|c| {
            let hidden = matches!(c, '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
            if c.is_control() || hidden { '\u{fffd}' } else { c }
        })
        .collect()
}

fn read_log(args: &[String]) -> Result<(), String> {
    let dir = PathBuf::from(req(args, "--dir")?);
    let key_path = dir.join(AUDIT_KEY);
    ters_industry_core_crypto::restrict_secret_file(&key_path).map_err(|e| e.to_string())?;
    let key = SoftKey::from_secret(&std::fs::read(&key_path).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let anchor =
        radice_da_bytes(&std::fs::read(req(args, "--radice")?).map_err(|e| e.to_string())?)?;
    let sealed = ters_industry_proto::SealedLog::from_bytes(
        &std::fs::read(req(args, "--file")?).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let (log, cert) = sealed.open(&key, &anchor).map_err(|e| e.to_string())?;
    println!(
        "Registro della sessione {} - firma valida di {} ({}, {})",
        hex(&log.session),
        plain(&cert.subject),
        plain(&log.role),
        plain(&cert.organization)
    );
    println!("Con: {}", plain(&log.peer));
    println!("Dalle {} alle {} (secondi Unix)", log.started, log.ended);
    for e in &log.events {
        println!("  {}  {}", e.at, plain(&e.text));
    }
    println!("Chiusura: {}", plain(&log.reason));
    Ok(())
}

#[cfg(all(test, feature = "sim-usb"))]
#[allow(clippy::unwrap_used)]
mod prove {
    use super::*;
    use ters_industry_core_crypto::Signer;
    use ters_industry_hwkey_client::sim::SimUsbKey;
    use ters_industry_proto::Certificate;

    struct Banco {
        dir: PathBuf,
    }

    impl Banco {
        fn new(nome: &str) -> Self {
            let d = std::env::temp_dir()
                .join(format!("ters-industry-ca-{nome}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            let b = Banco { dir: d };
            b.run("init --ca CA --dev").unwrap();
            b
        }

        /// `CA`, `USB` e `USB2` diventano cartelle del banco.
        fn run(&self, riga: &str) -> Result<(), String> {
            let args: Vec<String> = riga
                .split(' ')
                .map(|a| match a {
                    "CA" | "USB" | "USB2" | "ALTRA" => self.dir.join(a).display().to_string(),
                    a => a.replace('_', " "),
                })
                .collect();
            run(&args)
        }

        fn chiavetta(&self, usb: &str) {
            std::fs::create_dir_all(self.dir.join(usb)).unwrap();
            self.run(&format!("prepara-chiavetta --usb {usb} --seriale {usb}"))
                .unwrap();
        }

        fn chiave(&self, usb: &str) -> SimUsbKey {
            SimUsbKey::open_without_pin(&self.dir.join(usb)).unwrap()
        }

        fn tecnico(&self) -> ters_industry_proto::CertBody {
            Certificate::from_bytes(&std::fs::read(self.chiave("USB").tech_cert_path()).unwrap())
                .unwrap()
                .peek()
                .unwrap()
        }

        fn emetti(&self) -> String {
            "emetti-tecnico --ca CA --usb USB --nome Mario --ruolo t --clienti Alfa".into()
        }

        fn rinnova(&self) -> String {
            "rinnova --ca CA --usb USB --clienti Alfa --conferma-diritti".into()
        }

        fn riserva(&self) -> String {
            "riserva --ca CA --usb USB --usb-riserva USB2".into()
        }
    }

    impl Drop for Banco {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    #[test]
    fn rinnovo_e_riserva_di_un_certificato_buono() {
        let b = Banco::new("buono");
        b.chiavetta("USB");
        b.chiavetta("USB2");
        b.run(&b.emetti()).unwrap();
        let prima = b.tecnico();
        b.run(&b.rinnova()).unwrap();
        let dopo = b.tecnico();
        assert_ne!(prima.serial, dopo.serial);
        assert_eq!(prima.customers, dopo.customers);
        b.run(&b.riserva()).unwrap();
        assert!(b.chiave("USB2").tech_cert_path().exists());
    }

    #[test]
    fn rinnovo_tiene_il_vecchio_poi_vale_solo_il_nuovo() {
        let b = Banco::new("overlap");
        b.chiavetta("USB");
        b.run(&b.emetti()).unwrap();
        let old_bytes = std::fs::read(b.chiave("USB").tech_cert_path()).unwrap();
        let old = Certificate::from_bytes(&old_bytes).unwrap();
        b.run(&b.rinnova()).unwrap();
        let prev = b.chiave("USB").tech_cert_path().with_extension("prev.cert");
        assert!(prev.is_file());
        let ca = super::load_ca(&b.dir.join("CA")).unwrap();
        let anchor = TrustAnchor::new(Env::Dev, &ca.public_key());
        let crl = RevocationList::from_bytes(
            &std::fs::read(b.dir.join("CA").join("revoche.crl")).unwrap(),
        )
        .unwrap();
        let now = super::now().unwrap();
        old.verify(
            &anchor,
            ters_industry_proto::CertKind::Technician,
            &crl,
            now,
        )
        .unwrap();
        let serial = hex(&old.peek().unwrap().serial);
        std::fs::write(
            b.dir.join("CA").join("sostituiti.txt"),
            format!("{serial} 1\n"),
        )
        .unwrap();
        b.run("revoca --ca CA").unwrap();
        let crl = RevocationList::from_bytes(
            &std::fs::read(b.dir.join("CA").join("revoche.crl")).unwrap(),
        )
        .unwrap();
        assert!(
            old.verify(
                &anchor,
                ters_industry_proto::CertKind::Technician,
                &crl,
                now
            )
            .is_err()
        );
        let new =
            Certificate::from_bytes(&std::fs::read(b.chiave("USB").tech_cert_path()).unwrap())
                .unwrap();
        new.verify(
            &anchor,
            ters_industry_proto::CertKind::Technician,
            &crl,
            now,
        )
        .unwrap();
    }

    #[test]
    fn smarrita_senza_chiave_originale() {
        let b = Banco::new("smarrita");
        b.chiavetta("USB");
        b.chiavetta("USB2");
        b.run("emetti-macchina --ca CA --usb USB --macchina MAC-1 --cliente Alfa")
            .unwrap();
        let old = Certificate::from_bytes(&std::fs::read(b.chiave("USB").cert_path()).unwrap())
            .unwrap()
            .peek()
            .unwrap();
        std::fs::remove_dir_all(b.dir.join("USB")).unwrap();
        b.run(&format!(
            "smarrita --ca CA --seriale {} --usb USB2",
            hex(&old.serial)
        ))
        .unwrap();
        let new = Certificate::from_bytes(&std::fs::read(b.chiave("USB2").cert_path()).unwrap())
            .unwrap()
            .peek()
            .unwrap();
        assert_eq!(new.person_id, old.person_id);
        assert_eq!(new.subject, old.subject);
        assert_ne!(new.serial, old.serial);
        let ca = super::load_ca(&b.dir.join("CA")).unwrap();
        let anchor = TrustAnchor::new(Env::Dev, &ca.public_key());
        let crl = RevocationList::from_bytes(
            &std::fs::read(b.dir.join("CA").join("revoche.crl")).unwrap(),
        )
        .unwrap();
        let now = super::now().unwrap();
        let old_cert = Certificate::from_bytes(
            &std::fs::read(
                b.dir
                    .join("CA")
                    .join("emessi")
                    .join(format!("{}.cert", hex(&old.serial))),
            )
            .unwrap(),
        )
        .unwrap();
        assert!(
            old_cert
                .verify(&anchor, ters_industry_proto::CertKind::Machine, &crl, now)
                .is_err()
        );
    }

    #[test]
    fn smarrita_seriale_sconosciuto_si_rifiuta() {
        let b = Banco::new("smarrita-no");
        b.chiavetta("USB2");
        let err = b
            .run("smarrita --ca CA --seriale 00000000000000000000000000000001 --usb USB2")
            .unwrap_err();
        assert!(err.contains("TERS Industry"), "{err}");
    }

    #[test]
    fn riserva_macchina_provata() {
        let b = Banco::new("riserva-mac");
        b.chiavetta("USB");
        b.chiavetta("USB2");
        b.run("emetti-macchina --ca CA --usb USB --macchina MAC-1 --cliente Alfa")
            .unwrap();
        b.run(&b.riserva()).unwrap();
        let a = Certificate::from_bytes(&std::fs::read(b.chiave("USB").cert_path()).unwrap())
            .unwrap()
            .peek()
            .unwrap();
        let spare = Certificate::from_bytes(&std::fs::read(b.chiave("USB2").cert_path()).unwrap())
            .unwrap()
            .peek()
            .unwrap();
        assert_eq!(a.person_id, spare.person_id);
        assert_eq!(a.subject, spare.subject);
        assert_ne!(a.key_serial, spare.key_serial);
        let ca = super::load_ca(&b.dir.join("CA")).unwrap();
        super::sim::prova_chiave_consegnata(
            &b.dir.join("CA"),
            &ca,
            &b.dir.join("USB2"),
            ters_industry_proto::CertKind::Machine,
            &b.chiave("USB2").cert_path(),
        )
        .unwrap();
    }

    #[test]
    fn ritiro_revoca_tutte_le_chiavi_della_persona() {
        let b = Banco::new("ritiro");
        b.chiavetta("USB");
        b.chiavetta("USB2");
        b.run("emetti-macchina --ca CA --usb USB --macchina MAC-1 --cliente Alfa")
            .unwrap();
        let first = Certificate::from_bytes(&std::fs::read(b.chiave("USB").cert_path()).unwrap())
            .unwrap()
            .peek()
            .unwrap();
        b.run(&format!(
            "riserva --ca CA --usb USB --usb-riserva USB2 --persona {}",
            first.person_id
        ))
        .unwrap();
        b.chiavetta("ALTRA");
        b.run("emetti-tecnico --ca CA --usb ALTRA --nome Luca --ruolo t --clienti Alfa")
            .unwrap();
        let other =
            Certificate::from_bytes(&std::fs::read(b.chiave("ALTRA").tech_cert_path()).unwrap())
                .unwrap()
                .peek()
                .unwrap();
        b.run(&format!("ritira --ca CA --persona {}", first.person_id))
            .unwrap();
        let ca = super::load_ca(&b.dir.join("CA")).unwrap();
        let anchor = TrustAnchor::new(Env::Dev, &ca.public_key());
        let crl = RevocationList::from_bytes(
            &std::fs::read(b.dir.join("CA").join("revoche.crl")).unwrap(),
        )
        .unwrap();
        let now = super::now().unwrap();
        let machine =
            Certificate::from_bytes(&std::fs::read(b.chiave("USB").cert_path()).unwrap()).unwrap();
        let spare =
            Certificate::from_bytes(&std::fs::read(b.chiave("USB2").cert_path()).unwrap()).unwrap();
        assert!(
            machine
                .verify(&anchor, ters_industry_proto::CertKind::Machine, &crl, now)
                .is_err()
        );
        assert!(
            spare
                .verify(&anchor, ters_industry_proto::CertKind::Machine, &crl, now)
                .is_err()
        );
        let tech =
            Certificate::from_bytes(&std::fs::read(b.chiave("ALTRA").tech_cert_path()).unwrap())
                .unwrap();
        tech.verify(
            &anchor,
            ters_industry_proto::CertKind::Technician,
            &crl,
            now,
        )
        .unwrap();
        assert_ne!(other.person_id, first.person_id);
    }

    #[test]
    fn azienda_ruolo_e_clienti_restano_distinti() {
        let b = Banco::new("azienda");
        b.chiavetta("USB");
        b.run("emetti-tecnico --ca CA --usb USB --nome Mario --ruolo tecnico --azienda ACME --clienti Alfa")
            .unwrap();
        let body = b.tecnico();
        assert_eq!(body.organization, "tecnico");
        assert_eq!(body.company, "ACME");
        assert_eq!(body.customers, vec!["Alfa".to_string()]);
        assert_ne!(body.company, body.organization);
    }

    #[test]
    fn inventario_e_catalogo_e_incidente() {
        let b = Banco::new("inv");
        b.chiavetta("USB");
        b.run("catalogo-cliente --ca CA --id cli-alfa --nome Alfa")
            .unwrap();
        b.run(&b.emetti()).unwrap();
        b.run("inventario --ca CA").unwrap();
        b.run("inventario-servizio --ca CA").unwrap();
        b.run("scadenza-elenco --ca CA").unwrap();
        let serial = hex(&b.tecnico().serial);
        b.run(&format!("revoca --ca CA --seriale {serial}"))
            .unwrap();
        b.run(&format!("incidente --ca CA --id INC1 --seriali {serial}"))
            .unwrap();
        let text = std::fs::read_to_string(b.dir.join("CA").join("incidente-INC1.txt")).unwrap();
        assert!(text.contains("TERS Industry"), "{text}");
        assert!(text.contains("revoca applicata"), "{text}");
        assert!(!text.to_lowercase().contains("pin"), "{text}");
    }

    #[test]
    fn catalogo_rifiuta_cliente_sconosciuto() {
        let b = Banco::new("cat");
        b.chiavetta("USB");
        b.run("catalogo-cliente --ca CA --id cli-alfa --nome Alfa")
            .unwrap();
        let err = b
            .run("emetti-tecnico --ca CA --usb USB --nome Mario --ruolo t --clienti Beta")
            .unwrap_err();
        assert!(err.contains("TERS Industry"), "{err}");
    }

    #[test]
    fn anteprima_senza_conferma_non_firma() {
        let b = Banco::new("ante");
        b.chiavetta("USB");
        let err = b
            .run("anteprima --ca CA --usb USB --nome Mario --ruolo t --clienti Alfa")
            .unwrap_err();
        assert!(err.contains("TERS Industry"), "{err}");
        assert!(!b.chiave("USB").tech_cert_path().is_file());
        b.run("anteprima --ca CA --usb USB --nome Mario --ruolo t --clienti Alfa --conferma")
            .unwrap();
        assert!(b.chiave("USB").tech_cert_path().is_file());
    }

    #[test]
    fn piu_certificati_non_si_scelgono_da_soli() {
        let b = Banco::new("multi");
        b.chiavetta("USB");
        b.run(&b.emetti()).unwrap();
        b.run("emetti-macchina --ca CA --usb USB --macchina MAC-1 --cliente Alfa")
            .unwrap();
        let err = b.run(&b.rinnova()).unwrap_err();
        assert!(err.contains("TERS Industry"), "{err}");
    }

    #[test]
    fn ritiro_persona_sconosciuta_si_rifiuta() {
        let b = Banco::new("ritiro-no");
        let err = b.run("ritira --ca CA --persona prs-nessuno").unwrap_err();
        assert!(err.contains("TERS Industry"), "{err}");
    }

    /// Il titolare scrive sulla chiavetta un certificato con più clienti, firmato
    /// da una CA qualsiasi: il rinnovo non deve trasformarlo in uno vero.
    #[test]
    fn un_certificato_falso_non_si_rinnova() {
        let b = Banco::new("falso");
        b.chiavetta("USB");
        b.chiavetta("USB2");
        b.run(&b.emetti()).unwrap();
        let mut body = b.tecnico();
        body.customers = vec!["Alfa".into(), "Beta".into()];
        let falsa = SoftKey::generate().unwrap();
        let cert = Certificate::issue(body, &falsa).unwrap();
        std::fs::write(b.chiave("USB").tech_cert_path(), cert.to_bytes().unwrap()).unwrap();
        assert!(b.run(&b.rinnova()).is_err());
        assert!(b.run(&b.riserva()).is_err());
        assert!(!b.chiave("USB2").tech_cert_path().exists());
    }

    #[test]
    fn un_certificato_revocato_non_si_rinnova() {
        let b = Banco::new("revocato");
        b.chiavetta("USB");
        b.run(&b.emetti()).unwrap();
        let s = hex(&b.tecnico().serial);
        b.run(&format!("revoca --ca CA --seriale {s}")).unwrap();
        assert!(b.run(&b.rinnova()).is_err());
    }

    /// Elenco illeggibile: nessuna lista nuova, che riabiliterebbe i revocati.
    #[test]
    fn elenco_illeggibile_ferma_la_revoca() {
        let b = Banco::new("elenco");
        let ca = b.dir.join("CA");
        let prima = std::fs::read(ca.join(CRL)).unwrap();
        std::fs::write(ca.join(REVOKED), [0xff, 0xfe, 0x00]).unwrap();
        assert!(b.run("revoca --ca CA").is_err());
        assert_eq!(std::fs::read(ca.join(CRL)).unwrap(), prima);
    }

    /// Un elenco modificato a mano senza l'ultimo «a capo».
    #[test]
    fn i_seriali_non_si_attaccano() {
        let b = Banco::new("seriali");
        let ca = b.dir.join("CA");
        std::fs::write(ca.join(REVOKED), "11".repeat(16)).unwrap();
        b.run(&format!("revoca --ca CA --seriale {}", "22".repeat(16)))
            .unwrap();
        assert_eq!(read_revoked(&ca).unwrap(), vec![[0x11; 16], [0x22; 16]]);
    }

    #[test]
    fn giorni_fuori_misura_rifiutati() {
        let b = Banco::new("giorni");
        b.chiavetta("USB");
        assert!(
            b.run(&format!("{} --giorni {}", b.emetti(), u64::MAX))
                .is_err()
        );
        assert!(b.run(&format!("{} --giorni 0", b.emetti())).is_err());
    }

    #[test]
    fn il_registro_stampato_resta_su_una_riga() {
        assert_eq!(
            plain("a\nb\u{1b}[2Jc\u{202e}d"),
            "a\u{fffd}b\u{fffd}[2Jc\u{fffd}d"
        );
        assert_eq!(plain("perché 中文 è"), "perché 中文 è");
    }

    #[test]
    fn laboratorio_accetta_dev_e_produzione_lo_rifiuta() {
        let b = Banco::new("lab-prod");
        assert!(b.dir.join("CA").join("radice.anchor").is_file());
        assert!(ters_industry_proto::laboratorio_ammesso().is_ok());
        assert_eq!(
            ters_industry_proto::laboratorio_per_ambiente(ters_industry_proto::Env::Prod),
            Err(ters_industry_proto::testo_rifiuto_laboratorio())
        );
        let prod = TrustAnchor::new(Env::Prod, &SoftKey::generate().unwrap().public_key());
        assert!(radice_da_bytes(&prod.to_bytes().unwrap()).is_err());
    }

    #[test]
    fn rinnovo_tiene_la_persona_e_cambia_il_certificato() {
        let b = Banco::new("persona");
        b.chiavetta("USB");
        b.run(&b.emetti()).unwrap();
        let first = b.tecnico();
        assert_ne!(first.person_id, first.subject);
        assert_ne!(first.person_id, first.key_serial);
        b.run(&b.rinnova()).unwrap();
        let second = b.tecnico();
        assert_eq!(second.person_id, first.person_id);
        assert_eq!(second.subject, first.subject);
        assert_ne!(second.serial, first.serial);
        assert_eq!(second.key_serial, first.key_serial);
    }

    #[test]
    fn senza_chiave_madre_non_si_aggiunge() {
        let b = Banco::new("madre");
        b.chiavetta("USB");
        std::fs::remove_file(b.dir.join("CA").join("madre.key")).unwrap();
        std::fs::remove_file(b.dir.join("CA").join("ca-dev.key")).unwrap();
        let err = b.run(&b.emetti()).unwrap_err();
        assert!(err.contains("TERS Industry"), "{err}");
        assert!(
            err.contains("chiave madre") || err.contains("mother key"),
            "{err}"
        );
    }

    #[test]
    fn chiave_madre_diversa_non_aggiunge() {
        let b = Banco::new("madre-altra");
        b.chiavetta("USB");
        let altra = SoftKey::generate().unwrap();
        ters_industry_core_crypto::write_secret_file(
            &b.dir.join("CA").join("madre.key"),
            &altra.secret(),
        )
        .unwrap();
        let err = b.run(&b.emetti()).unwrap_err();
        assert!(err.contains("chiave madre"), "{err}");
    }

    #[test]
    fn con_chiave_madre_si_aggiunge() {
        let b = Banco::new("madre-ok");
        b.chiavetta("USB");
        b.run(&b.emetti()).unwrap();
        assert!(!b.tecnico().person_id.is_empty());
    }

    #[test]
    fn revoca_non_chiede_la_chiave_madre() {
        let b = Banco::new("madre-revoca");
        b.chiavetta("USB");
        b.run(&b.emetti()).unwrap();
        std::fs::remove_file(b.dir.join("CA").join("madre.key")).unwrap();
        b.run("revoca --ca CA").unwrap();
        assert!(b.dir.join("CA").join("revoche.crl").is_file());
    }

    #[test]
    fn revoca_confermata_solo_se_applicata_e_storico_resta() {
        let b = Banco::new("revoca-ok");
        b.chiavetta("USB");
        b.run(&b.emetti()).unwrap();
        let serial = hex(&b.tecnico().serial);
        b.run(&format!("revoca --ca CA --seriale {serial}"))
            .unwrap();
        let crl = RevocationList::from_bytes(
            &std::fs::read(b.dir.join("CA").join("revoche.crl")).unwrap(),
        )
        .unwrap();
        let ca = super::load_ca(&b.dir.join("CA")).unwrap();
        let body = crl
            .verify(
                &TrustAnchor::new(Env::Dev, &ca.public_key()),
                super::now().unwrap(),
            )
            .unwrap();
        assert!(body.revoked.contains(&b.tecnico().serial));
        let storico =
            std::fs::read_to_string(b.dir.join("CA").join("storico-revoche.txt")).unwrap();
        assert!(storico.contains(&serial), "{storico}");
        b.run("revoca --ca CA").unwrap();
        let storico2 =
            std::fs::read_to_string(b.dir.join("CA").join("storico-revoche.txt")).unwrap();
        assert!(storico2.contains(&serial), "{storico2}");
    }

    #[test]
    fn emissione_completa_solo_dopo_prova() {
        let b = Banco::new("prova-ok");
        b.chiavetta("USB");
        b.run(&b.emetti()).unwrap();
        let ca = super::load_ca(&b.dir.join("CA")).unwrap();
        let path = b.chiave("USB").tech_cert_path();
        super::sim::prova_chiave_consegnata(
            &b.dir.join("CA"),
            &ca,
            &b.dir.join("USB"),
            ters_industry_proto::CertKind::Technician,
            &path,
        )
        .unwrap();
    }

    #[test]
    fn prova_rifiuta_certificato_di_un_altra_chiave() {
        let b = Banco::new("prova-altra");
        b.chiavetta("USB");
        b.chiavetta("USB2");
        b.run(&b.emetti()).unwrap();
        b.run("emetti-tecnico --ca CA --usb USB2 --nome Luca --ruolo t --clienti Alfa")
            .unwrap();
        let other = std::fs::read(b.chiave("USB2").tech_cert_path()).unwrap();
        std::fs::write(b.chiave("USB").tech_cert_path(), other).unwrap();
        let ca = super::load_ca(&b.dir.join("CA")).unwrap();
        let err = super::sim::prova_chiave_consegnata(
            &b.dir.join("CA"),
            &ca,
            &b.dir.join("USB"),
            ters_industry_proto::CertKind::Technician,
            &b.chiave("USB").tech_cert_path(),
        )
        .unwrap_err();
        assert!(err.contains("TERS Industry"), "{err}");
    }

    #[test]
    fn pin_rifiutato_fuori_dalla_postazione_madre() {
        let b = Banco::new("madre-pin");
        let err = b
            .run("emetti-tecnico --ca CA --usb USB --nome Mario --ruolo t --clienti Alfa --pin x")
            .unwrap_err();
        assert!(err.contains("TERS Industry"), "{err}");
        assert!(err.contains("PIN"), "{err}");
    }

    #[test]
    fn rinnovo_senza_conferma_diritti_si_rifiuta() {
        let b = Banco::new("diritti");
        b.chiavetta("USB");
        b.run(&b.emetti()).unwrap();
        let err = b
            .run("rinnova --ca CA --usb USB --clienti Alfa")
            .unwrap_err();
        assert!(err.contains("TERS Industry"), "{err}");
        b.run(&b.rinnova()).unwrap();
    }

    #[test]
    fn rinnovo_con_clienti_ridotti() {
        let b = Banco::new("ridotti");
        b.chiavetta("USB");
        b.run("catalogo-cliente --ca CA --id cli-alfa --nome Alfa")
            .unwrap();
        b.run("catalogo-cliente --ca CA --id cli-beta --nome Beta")
            .unwrap();
        b.run("emetti-tecnico --ca CA --usb USB --nome Mario --ruolo t --clienti Alfa,Beta")
            .unwrap();
        b.run("catalogo-rinomina --ca CA --id cli-alfa --nome AlfaNuova")
            .unwrap();
        b.run("rinnova --ca CA --usb USB --clienti AlfaNuova --conferma-diritti")
            .unwrap();
        let body = b.tecnico();
        assert_eq!(body.customers, vec!["AlfaNuova".to_string()]);
        assert!(!body.customers.iter().any(|c| c == "Beta"));
    }

    #[test]
    fn anteprima_cambiata_chiede_nuova_conferma() {
        let b = Banco::new("ante2");
        b.chiavetta("USB");
        let _ = b.run("anteprima --ca CA --usb USB --nome Mario --ruolo t --clienti Alfa");
        let err = b
            .run("anteprima --ca CA --usb USB --nome Luca --ruolo t --clienti Alfa --conferma")
            .unwrap_err();
        assert!(err.contains("TERS Industry"), "{err}");
        assert!(!b.chiave("USB").tech_cert_path().is_file());
    }

    #[test]
    fn incidente_resta_parziale_se_sede_offline() {
        let b = Banco::new("inc2");
        b.chiavetta("USB");
        b.run(&b.emetti()).unwrap();
        let serial = hex(&b.tecnico().serial);
        b.run(&format!("revoca --ca CA --seriale {serial}"))
            .unwrap();
        b.run(&format!(
            "incidente --ca CA --id INC2 --seriali {serial} --sede-offline"
        ))
        .unwrap();
        let text = std::fs::read_to_string(b.dir.join("CA").join("incidente-INC2.txt")).unwrap();
        assert!(text.contains("Parzialmente verificato"), "{text}");
        assert!(text.contains("TERS Industry"), "{text}");
    }
}
