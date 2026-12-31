//! Archivio SQLite del centralino.
//!
//! Tiene macchine, tecnici, certificati, revoche, richieste, sessioni, blocchi,
//! indici dei registri di sessione e i codici QR già usati. I registri cifrati
//! restano file in `registri-sessione/`. Il registro eventi a catena resta
//! `registro.log`.

use crate::{AcceptedSession, Assistance, Broker, Request, RequestState};
use rusqlite::{Connection, OptionalExtension, params};
use std::path::{Path, PathBuf};
use ters_industry_proto::{Certificate, NonceStore, Profile, RevocationList};

/// Quante copie di sicurezza tenere in `backup/`.
const KEEP_BACKUPS: usize = 14;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS meta (
    chiave TEXT PRIMARY KEY,
    valore TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS macchine (
    soggetto TEXT PRIMARY KEY,
    cliente TEXT NOT NULL,
    seriale BLOB NOT NULL,
    certificato BLOB NOT NULL,
    aggiornato INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS tecnici (
    soggetto TEXT PRIMARY KEY,
    ruolo TEXT NOT NULL,
    seriale BLOB NOT NULL,
    certificato BLOB NOT NULL,
    aggiornato INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS certificati (
    seriale BLOB PRIMARY KEY,
    tipo TEXT NOT NULL,
    soggetto TEXT NOT NULL,
    certificato BLOB NOT NULL,
    scade INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS revoche (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    emesso INTEGER NOT NULL,
    prossimo INTEGER NOT NULL,
    elenco BLOB NOT NULL
);
CREATE TABLE IF NOT EXISTS richieste (
    id BLOB PRIMARY KEY,
    macchina TEXT NOT NULL,
    tecnico TEXT NOT NULL,
    tecnico_org TEXT NOT NULL,
    chiesto_vista INTEGER NOT NULL,
    chiesto_controllo INTEGER NOT NULL,
    chiesto_file INTEGER NOT NULL,
    answer_by INTEGER NOT NULL,
    stato TEXT NOT NULL,
    profilo_vista INTEGER,
    profilo_controllo INTEGER,
    profilo_file INTEGER,
    lingua TEXT,
    scade INTEGER NOT NULL,
    accettata_a INTEGER,
    entrato_macchina INTEGER NOT NULL,
    entrato_tecnico INTEGER NOT NULL,
    chiusa INTEGER NOT NULL,
    seriale_macchina BLOB NOT NULL,
    scade_macchina INTEGER NOT NULL,
    seriale_tecnico BLOB NOT NULL,
    scade_tecnico INTEGER NOT NULL,
    ultimo_battito INTEGER
);
CREATE TABLE IF NOT EXISTS sessioni (
    id BLOB PRIMARY KEY,
    macchina TEXT NOT NULL,
    tecnico TEXT NOT NULL,
    accettata_a INTEGER NOT NULL,
    registro_tecnico INTEGER NOT NULL,
    registro_macchina INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS blocchi (
    soggetto TEXT PRIMARY KEY,
    motivo TEXT NOT NULL,
    da INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS chiavi_ritirate (
    identita TEXT PRIMARY KEY,
    da INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS chiavi_riammesse (
    seriale BLOB PRIMARY KEY,
    identita TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS pc_approvati (
    ruolo TEXT NOT NULL,
    soggetto TEXT NOT NULL,
    seriale_chiave TEXT NOT NULL,
    installazione TEXT NOT NULL,
    chiave BLOB NOT NULL,
    approvato INTEGER NOT NULL,
    PRIMARY KEY (ruolo, soggetto, seriale_chiave, installazione)
);
CREATE TABLE IF NOT EXISTS assistenze (
    id BLOB PRIMARY KEY,
    tecnico TEXT NOT NULL,
    cliente TEXT NOT NULL,
    macchina TEXT NOT NULL,
    inizio INTEGER NOT NULL,
    fine INTEGER
);
CREATE TABLE IF NOT EXISTS registri (
    sessione BLOB NOT NULL,
    ruolo TEXT NOT NULL,
    sha256 BLOB NOT NULL,
    percorso TEXT NOT NULL,
    conservato_a INTEGER NOT NULL,
    PRIMARY KEY (sessione, ruolo)
);
CREATE TABLE IF NOT EXISTS codici_usati (
    nonce BLOB PRIMARY KEY,
    scade INTEGER NOT NULL
);
";

/// Connessione all'archivio `centralino.sqlite`.
pub struct Store {
    conn: Connection,
    dir: PathBuf,
}

impl Store {
    /// Apre o crea l'archivio e applica lo schema.
    pub fn open(path: &Path) -> Result<Self, String> {
        let dir = path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        let conn = Connection::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = FULL;
             PRAGMA foreign_keys = ON;",
        )
        .map_err(|e| format!("archivio: {e}"))?;
        conn.execute_batch(SCHEMA)
            .map_err(|e| format!("schema: {e}"))?;
        let _ = conn.execute("ALTER TABLE richieste ADD COLUMN stanza BLOB", []);
        let _ = conn.execute(
            "ALTER TABLE blocchi ADD COLUMN autore TEXT NOT NULL DEFAULT ''",
            [],
        );
        let _ = conn.execute("ALTER TABLE blocchi ADD COLUMN cambiato INTEGER", []);
        let _ = conn.execute(
            "ALTER TABLE richieste ADD COLUMN pulse_macchina INTEGER",
            [],
        );
        let _ = conn.execute("ALTER TABLE richieste ADD COLUMN pulse_tecnico INTEGER", []);
        Ok(Store { conn, dir })
    }

    /// Importa i file della fase 0 una sola volta.
    pub fn migrate_legacy(&mut self, dir: &Path, now: u64) -> Result<(), String> {
        if self.meta("migrato")?.as_deref() == Some("1") {
            return Ok(());
        }
        let nonce_path = dir.join("codici-usati.txt");
        if nonce_path.exists() {
            let loaded = NonceStore::persistent(&nonce_path, now)
                .map_err(|e| format!("migrazione codici: {e}"))?;
            let tx = self
                .conn
                .transaction()
                .map_err(|e| format!("migrazione: {e}"))?;
            {
                let mut ins = tx
                    .prepare("INSERT OR REPLACE INTO codici_usati (nonce, scade) VALUES (?1, ?2)")
                    .map_err(|e| format!("migrazione: {e}"))?;
                for (nonce, exp) in loaded.entries() {
                    ins.execute(params![nonce.as_slice(), exp as i64])
                        .map_err(|e| format!("migrazione: {e}"))?;
                }
            }
            tx.commit().map_err(|e| format!("migrazione: {e}"))?;
        }
        let logs = dir.join("registri-sessione");
        if logs.is_dir() {
            let entries =
                std::fs::read_dir(&logs).map_err(|e| format!("{}: {e}", logs.display()))?;
            for entry in entries {
                let entry = entry.map_err(|e| format!("migrazione registri: {e}"))?;
                let name = entry.file_name();
                let Some(name) = name.to_str() else {
                    continue;
                };
                let Some((session, role)) = parse_log_name(name) else {
                    continue;
                };
                let bytes = std::fs::read(entry.path())
                    .map_err(|e| format!("{}: {e}", entry.path().display()))?;
                let hash = ters_industry_core_crypto::sha256(&bytes);
                self.conn
                    .execute(
                        "INSERT OR IGNORE INTO registri
                         (sessione, ruolo, sha256, percorso, conservato_a)
                         VALUES (?1, ?2, ?3, ?4, ?5)",
                        params![
                            session.as_slice(),
                            role,
                            hash.as_slice(),
                            entry.path().display().to_string(),
                            now as i64
                        ],
                    )
                    .map_err(|e| format!("migrazione registri: {e}"))?;
            }
        }
        self.migrate_certs(dir, now)?;
        self.set_meta("migrato", "1")?;
        Ok(())
    }

    fn migrate_certs(&mut self, dir: &Path, now: u64) -> Result<(), String> {
        let mut files = Vec::new();
        let cert_dir = dir.join("certificati");
        if cert_dir.is_dir() {
            for entry in
                std::fs::read_dir(&cert_dir).map_err(|e| format!("{}: {e}", cert_dir.display()))?
            {
                let entry = entry.map_err(|e| format!("migrazione certificati: {e}"))?;
                if entry.path().is_file() {
                    files.push(entry.path());
                }
            }
        }
        if let Ok(rd) = std::fs::read_dir(dir) {
            for entry in rd.flatten() {
                let path = entry.path();
                if path.is_file()
                    && path
                        .extension()
                        .and_then(|e| e.to_str())
                        .is_some_and(|e| e == "cert")
                {
                    files.push(path);
                }
            }
        }
        for path in files {
            let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let Ok(cert) = Certificate::from_bytes(&bytes) else {
                continue;
            };
            let Ok(body) = cert.peek() else {
                continue;
            };
            match body.kind {
                ters_industry_proto::CertKind::Machine => {
                    self.conn
                        .execute(
                            "INSERT OR REPLACE INTO macchine
                             (soggetto, cliente, seriale, certificato, aggiornato)
                             VALUES (?1, ?2, ?3, ?4, ?5)",
                            params![
                                body.subject,
                                body.organization,
                                body.serial.as_slice(),
                                bytes,
                                now as i64
                            ],
                        )
                        .map_err(|e| format!("migrazione certificati: {e}"))?;
                }
                ters_industry_proto::CertKind::Technician
                | ters_industry_proto::CertKind::Administrator
                | ters_industry_proto::CertKind::Master => {
                    self.conn
                        .execute(
                            "INSERT OR REPLACE INTO tecnici
                             (soggetto, ruolo, seriale, certificato, aggiornato)
                             VALUES (?1, ?2, ?3, ?4, ?5)",
                            params![
                                body.subject,
                                body.organization,
                                body.serial.as_slice(),
                                bytes,
                                now as i64
                            ],
                        )
                        .map_err(|e| format!("migrazione certificati: {e}"))?;
                }
            }
            let tipo = match body.kind {
                ters_industry_proto::CertKind::Machine => "macchina",
                ters_industry_proto::CertKind::Technician => "tecnico",
                ters_industry_proto::CertKind::Administrator => "amministratore",
                ters_industry_proto::CertKind::Master => "master",
            };
            self.conn
                .execute(
                    "INSERT OR REPLACE INTO certificati
                     (seriale, tipo, soggetto, certificato, scade)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![
                        body.serial.as_slice(),
                        tipo,
                        body.subject,
                        bytes,
                        body.not_after as i64
                    ],
                )
                .map_err(|e| format!("migrazione certificati: {e}"))?;
        }
        Ok(())
    }

    /// Carica l'archivio nel centralino (login e sfide restano vuoti).
    pub fn load_into(&self, broker: &mut Broker, now: u64) -> Result<(), String> {
        broker.machines.clear();
        {
            let mut stmt = self
                .conn
                .prepare("SELECT certificato FROM macchine")
                .map_err(|e| format!("lettura macchine: {e}"))?;
            let rows = stmt
                .query_map([], |row| row.get::<_, Vec<u8>>(0))
                .map_err(|e| format!("lettura macchine: {e}"))?;
            for row in rows {
                let bytes = row.map_err(|e| format!("lettura macchine: {e}"))?;
                let cert = Certificate::from_bytes(&bytes)
                    .map_err(|e| format!("certificato macchina: {e}"))?;
                let body = cert
                    .peek()
                    .map_err(|e| format!("certificato macchina: {e}"))?;
                let key = if body.person_id.is_empty() {
                    body.subject
                } else {
                    body.person_id
                };
                broker.machines.insert(key, cert);
            }
        }
        broker.technicians.clear();
        {
            let mut stmt = self
                .conn
                .prepare("SELECT certificato FROM tecnici")
                .map_err(|e| format!("lettura tecnici: {e}"))?;
            let rows = stmt
                .query_map([], |row| row.get::<_, Vec<u8>>(0))
                .map_err(|e| format!("lettura tecnici: {e}"))?;
            for row in rows {
                let bytes = row.map_err(|e| format!("lettura tecnici: {e}"))?;
                let cert = Certificate::from_bytes(&bytes)
                    .map_err(|e| format!("certificato tecnico: {e}"))?;
                let body = cert
                    .peek()
                    .map_err(|e| format!("certificato tecnico: {e}"))?;
                let key = if body.person_id.is_empty() {
                    body.subject
                } else {
                    body.person_id
                };
                broker.technicians.insert(key, cert);
            }
        }
        let mut nonces = Vec::new();
        {
            let mut stmt = self
                .conn
                .prepare("SELECT nonce, scade FROM codici_usati WHERE scade >= ?1")
                .map_err(|e| format!("lettura codici: {e}"))?;
            let rows = stmt
                .query_map(params![now as i64], |row| {
                    Ok((row.get::<_, Vec<u8>>(0)?, row.get::<_, i64>(1)?))
                })
                .map_err(|e| format!("lettura codici: {e}"))?;
            for row in rows {
                let (nonce, exp) = row.map_err(|e| format!("lettura codici: {e}"))?;
                let nonce: [u8; 16] = nonce
                    .try_into()
                    .map_err(|_| "codice usato di lunghezza errata".to_string())?;
                nonces.push((nonce, exp as u64));
            }
        }
        broker.nonces = NonceStore::from_entries(nonces);
        broker.blocks.clear();
        {
            let mut stmt = self
                .conn
                .prepare("SELECT soggetto, motivo, da, autore, cambiato FROM blocchi")
                .map_err(|e| format!("lettura blocchi: {e}"))?;
            let rows = stmt
                .query_map([], |row| {
                    let da: i64 = row.get(2)?;
                    Ok((
                        row.get::<_, String>(0)?,
                        crate::stato::Blocco {
                            motivo: row.get(1)?,
                            // Le versioni vecchie salvavano zero.
                            da: (da > 0).then_some(da as u64),
                            autore: row.get(3)?,
                            cambiato: row.get::<_, Option<i64>>(4)?.map(|t| t as u64),
                        },
                    ))
                })
                .map_err(|e| format!("lettura blocchi: {e}"))?;
            for row in rows {
                let (subject, blocco) = row.map_err(|e| format!("lettura blocchi: {e}"))?;
                broker.blocks.insert(subject, blocco);
            }
        }
        broker.tagli.clear();
        broker.riammessi.clear();
        {
            let mut stmt = self
                .conn
                .prepare("SELECT identita, da FROM chiavi_ritirate")
                .map_err(|e| format!("lettura chiavi ritirate: {e}"))?;
            let rows = stmt
                .query_map([], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
                })
                .map_err(|e| format!("lettura chiavi ritirate: {e}"))?;
            for row in rows {
                let (identita, da) = row.map_err(|e| format!("lettura chiavi ritirate: {e}"))?;
                broker.tagli.insert(identita, da as u64);
            }
            let mut stmt = self
                .conn
                .prepare("SELECT seriale, identita FROM chiavi_riammesse")
                .map_err(|e| format!("lettura chiavi riammesse: {e}"))?;
            let rows = stmt
                .query_map([], |row| {
                    Ok((row.get::<_, [u8; 16]>(0)?, row.get::<_, String>(1)?))
                })
                .map_err(|e| format!("lettura chiavi riammesse: {e}"))?;
            for row in rows {
                let (seriale, identita) =
                    row.map_err(|e| format!("lettura chiavi riammesse: {e}"))?;
                broker.riammessi.insert(seriale, identita);
            }
        }
        {
            let mut stmt = self
                .conn
                .prepare(
                    "SELECT ruolo, soggetto, seriale_chiave, installazione, chiave, approvato
                     FROM pc_approvati",
                )
                .map_err(|e| format!("lettura PC approvati: {e}"))?;
            let rows = stmt
                .query_map([], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, Vec<u8>>(4)?,
                        r.get::<_, i64>(5)?,
                    ))
                })
                .map_err(|e| format!("lettura PC approvati: {e}"))?;
            for row in rows {
                let (role, subject, key_serial, install_id, chiave, quando) =
                    row.map_err(|e| format!("lettura PC approvati: {e}"))?;
                broker.assoc.approva(crate::assoc::Association {
                    role,
                    subject,
                    key_serial,
                    install_id,
                    install_key: ters_industry_core_crypto::PublicKey::from_sec1(&chiave)
                        .map_err(|e| format!("lettura PC approvati: {e}"))?,
                    approvata: Some(quando.max(0) as u64),
                });
            }
        }
        broker.requests.clear();
        {
            let mut stmt = self
                .conn
                .prepare(
                    "SELECT id, macchina, tecnico, tecnico_org,
                            chiesto_vista, chiesto_controllo, chiesto_file, answer_by,
                            stato, profilo_vista, profilo_controllo, profilo_file, lingua,
                            scade, accettata_a, entrato_macchina, entrato_tecnico, chiusa,
                            seriale_macchina, scade_macchina, seriale_tecnico, scade_tecnico,
                            ultimo_battito, stanza, pulse_macchina, pulse_tecnico
                     FROM richieste WHERE scade >= ?1",
                )
                .map_err(|e| format!("lettura richieste: {e}"))?;
            let rows = stmt
                .query_map(params![now as i64], read_request)
                .map_err(|e| format!("lettura richieste: {e}"))?;
            for row in rows {
                let (id, req) = row.map_err(|e| format!("lettura richieste: {e}"))?;
                broker.requests.insert(id, req);
            }
        }
        broker.accepted.clear();
        {
            let mut stmt = self
                .conn
                .prepare(
                    "SELECT id, macchina, tecnico, accettata_a, registro_tecnico, registro_macchina
                     FROM sessioni",
                )
                .map_err(|e| format!("lettura sessioni: {e}"))?;
            let rows = stmt
                .query_map([], |row| {
                    Ok((
                        row.get::<_, Vec<u8>>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, i64>(3)?,
                        row.get::<_, i64>(4)?,
                        row.get::<_, i64>(5)?,
                    ))
                })
                .map_err(|e| format!("lettura sessioni: {e}"))?;
            for row in rows {
                let (id, machine, technician, at, st, sm) =
                    row.map_err(|e| format!("lettura sessioni: {e}"))?;
                let id: [u8; 16] = id
                    .try_into()
                    .map_err(|_| "id sessione di lunghezza errata".to_string())?;
                broker.accepted.insert(
                    id,
                    AcceptedSession {
                        machine,
                        technician,
                        at: at as u64,
                        stored: [st != 0, sm != 0],
                    },
                );
            }
        }
        broker.assistances.clear();
        broker.assist_dirty.clear();
        {
            let mut stmt = self.conn.prepare(
                "SELECT id, tecnico, cliente, macchina, inizio, fine FROM assistenze WHERE fine IS NULL",
            )
                .map_err(|e| format!("lettura assistenze: {e}"))?;
            let rows = stmt
                .query_map([], |row| {
                    Ok((
                        row.get::<_, Vec<u8>>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, i64>(4)?,
                        row.get::<_, Option<i64>>(5)?,
                    ))
                })
                .map_err(|e| format!("lettura assistenze: {e}"))?;
            for row in rows {
                let (id, technician, customer, machine, started, ended) =
                    row.map_err(|e| format!("lettura assistenze: {e}"))?;
                let id: [u8; 16] = id
                    .try_into()
                    .map_err(|_| "id assistenza di lunghezza errata".to_string())?;
                broker.assistances.insert(
                    id,
                    Assistance {
                        technician,
                        customer,
                        machine,
                        started: started as u64,
                        ended: ended.map(|t| t as u64),
                    },
                );
            }
        }
        broker.rebuild_rooms();
        Ok(())
    }

    /// Elenco di revoca conservato nell'archivio.
    pub fn revocations(&self) -> Result<Option<RevocationList>, String> {
        let bytes: Option<Vec<u8>> = self
            .conn
            .query_row("SELECT elenco FROM revoche WHERE id = 1", [], |row| {
                row.get(0)
            })
            .optional()
            .map_err(|e| format!("lettura revoche: {e}"))?;
        Ok(bytes.and_then(|b| RevocationList::from_bytes(&b).ok()))
    }

    /// Aggiorna solo i battiti e la scadenza di una sessione.
    pub(crate) fn battito(&self, id: &crate::Id, r: &Request) -> Result<(), String> {
        let n = self
            .conn
            .execute(
                "UPDATE richieste SET ultimo_battito = ?2, pulse_macchina = ?3,
                 pulse_tecnico = ?4, scade = ?5 WHERE id = ?1",
                params![
                    id.as_slice(),
                    r.last_pulse.map(|t| t as i64),
                    r.pulse_machine.map(|t| t as i64),
                    r.pulse_tech.map(|t| t as i64),
                    r.expires as i64
                ],
            )
            .map_err(|e| format!("salvataggio battito: {e}"))?;
        if n == 1 {
            Ok(())
        } else {
            Err("sessione non ancora in archivio".into())
        }
    }

    /// Scrive lo stato durevole del centralino in una transazione.
    pub fn save(&mut self, broker: &Broker) -> Result<(), String> {
        let tx = self
            .conn
            .transaction()
            .map_err(|e| format!("salvataggio: {e}"))?;
        tx.execute_batch(
            "DELETE FROM macchine;
             DELETE FROM tecnici;
             DELETE FROM certificati;
             DELETE FROM richieste;
             DELETE FROM sessioni;
             DELETE FROM blocchi;
             DELETE FROM chiavi_ritirate;
             DELETE FROM chiavi_riammesse;
             DELETE FROM pc_approvati;
             DELETE FROM codici_usati;",
        )
        .map_err(|e| format!("salvataggio: {e}"))?;
        {
            let mut macchina = tx
                .prepare(
                    "INSERT INTO macchine (soggetto, cliente, seriale, certificato, aggiornato)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                )
                .map_err(|e| format!("salvataggio: {e}"))?;
            let mut cert = tx
                .prepare(
                    "INSERT OR REPLACE INTO certificati
                     (seriale, tipo, soggetto, certificato, scade)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                )
                .map_err(|e| format!("salvataggio: {e}"))?;
            for (subject, certificate) in &broker.machines {
                let body = certificate
                    .peek()
                    .map_err(|e| format!("certificato macchina: {e}"))?;
                let bytes = certificate
                    .to_bytes()
                    .map_err(|e| format!("certificato macchina: {e}"))?;
                macchina
                    .execute(params![
                        subject,
                        body.organization,
                        body.serial.as_slice(),
                        bytes,
                        body.not_after as i64
                    ])
                    .map_err(|e| format!("salvataggio macchine: {e}"))?;
                cert.execute(params![
                    body.serial.as_slice(),
                    "macchina",
                    body.subject,
                    bytes,
                    body.not_after as i64
                ])
                .map_err(|e| format!("salvataggio certificati: {e}"))?;
            }
        }
        {
            let mut tecnico = tx
                .prepare(
                    "INSERT INTO tecnici (soggetto, ruolo, seriale, certificato, aggiornato)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                )
                .map_err(|e| format!("salvataggio: {e}"))?;
            let mut cert = tx
                .prepare(
                    "INSERT OR REPLACE INTO certificati
                     (seriale, tipo, soggetto, certificato, scade)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                )
                .map_err(|e| format!("salvataggio: {e}"))?;
            for (subject, certificate) in &broker.technicians {
                let body = certificate
                    .peek()
                    .map_err(|e| format!("certificato tecnico: {e}"))?;
                let bytes = certificate
                    .to_bytes()
                    .map_err(|e| format!("certificato tecnico: {e}"))?;
                tecnico
                    .execute(params![
                        subject,
                        body.organization,
                        body.serial.as_slice(),
                        bytes,
                        body.not_after as i64
                    ])
                    .map_err(|e| format!("salvataggio tecnici: {e}"))?;
                cert.execute(params![
                    body.serial.as_slice(),
                    "tecnico",
                    body.subject,
                    bytes,
                    body.not_after as i64
                ])
                .map_err(|e| format!("salvataggio certificati: {e}"))?;
            }
        }
        {
            let crl = broker
                .crl
                .to_bytes()
                .map_err(|e| format!("elenco di revoca: {e}"))?;
            let (issued, next) = broker
                .crl
                .peek()
                .map(|b| (b.issued_at, b.next_update))
                .unwrap_or((0, 0));
            tx.execute(
                "INSERT OR REPLACE INTO revoche (id, emesso, prossimo, elenco)
                 VALUES (1, ?1, ?2, ?3)",
                params![issued as i64, next as i64, crl],
            )
            .map_err(|e| format!("salvataggio revoche: {e}"))?;
        }
        {
            let mut ins = tx
                .prepare(
                    "INSERT INTO richieste (
                        id, macchina, tecnico, tecnico_org,
                        chiesto_vista, chiesto_controllo, chiesto_file, answer_by,
                        stato, profilo_vista, profilo_controllo, profilo_file, lingua,
                        scade, accettata_a, entrato_macchina, entrato_tecnico, chiusa,
                        seriale_macchina, scade_macchina, seriale_tecnico, scade_tecnico,
                        ultimo_battito, stanza, pulse_macchina, pulse_tecnico
                     ) VALUES (
                        ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13,
                        ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24,
                        ?25, ?26
                     )",
                )
                .map_err(|e| format!("salvataggio: {e}"))?;
            for (id, req) in &broker.requests {
                let (stato, pv, pc, pf, lingua) = encode_state(&req.state);
                ins.execute(params![
                    id.as_slice(),
                    req.machine,
                    req.view.technician,
                    req.view.technician_org,
                    i64::from(req.view.requested.view),
                    i64::from(req.view.requested.control),
                    i64::from(req.view.requested.files),
                    req.view.answer_by as i64,
                    stato,
                    pv,
                    pc,
                    pf,
                    lingua,
                    req.expires as i64,
                    req.accepted_at.map(|t| t as i64),
                    i64::from(req.joined[0]),
                    i64::from(req.joined[1]),
                    i64::from(req.closed),
                    req.machine_serial.as_slice(),
                    req.machine_until as i64,
                    req.tech_serial.as_slice(),
                    req.tech_until as i64,
                    req.last_pulse.map(|t| t as i64),
                    req.room.as_ref().map(|r| r.as_slice()),
                    req.pulse_machine.map(|t| t as i64),
                    req.pulse_tech.map(|t| t as i64),
                ])
                .map_err(|e| format!("salvataggio richieste: {e}"))?;
            }
        }
        {
            let mut ins = tx
                .prepare(
                    "INSERT INTO sessioni
                     (id, macchina, tecnico, accettata_a, registro_tecnico, registro_macchina)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                )
                .map_err(|e| format!("salvataggio: {e}"))?;
            for (id, acc) in &broker.accepted {
                ins.execute(params![
                    id.as_slice(),
                    acc.machine,
                    acc.technician,
                    acc.at as i64,
                    i64::from(acc.stored[0]),
                    i64::from(acc.stored[1]),
                ])
                .map_err(|e| format!("salvataggio sessioni: {e}"))?;
            }
        }
        {
            let mut ins = tx
                .prepare(
                    "INSERT INTO blocchi (soggetto, motivo, da, autore, cambiato)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                )
                .map_err(|e| format!("salvataggio: {e}"))?;
            for (subject, b) in &broker.blocks {
                ins.execute(params![
                    subject,
                    b.motivo,
                    b.da.unwrap_or(0) as i64,
                    b.autore,
                    b.cambiato.map(|t| t as i64)
                ])
                .map_err(|e| format!("salvataggio blocchi: {e}"))?;
            }
        }
        for (identita, da) in &broker.tagli {
            tx.execute(
                "INSERT INTO chiavi_ritirate (identita, da) VALUES (?1, ?2)",
                params![identita, *da as i64],
            )
            .map_err(|e| format!("salvataggio chiavi ritirate: {e}"))?;
        }
        for a in broker.assoc.approvate() {
            tx.execute(
                "INSERT INTO pc_approvati
                 (ruolo, soggetto, seriale_chiave, installazione, chiave, approvato)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    a.role,
                    a.subject,
                    a.key_serial,
                    a.install_id,
                    a.install_key.to_sec1(),
                    a.approvata.unwrap_or(0) as i64
                ],
            )
            .map_err(|e| format!("salvataggio PC approvati: {e}"))?;
        }
        for (seriale, identita) in &broker.riammessi {
            tx.execute(
                "INSERT INTO chiavi_riammesse (seriale, identita) VALUES (?1, ?2)",
                params![seriale.as_slice(), identita],
            )
            .map_err(|e| format!("salvataggio chiavi riammesse: {e}"))?;
        }
        {
            let mut ins = tx
                .prepare("INSERT INTO codici_usati (nonce, scade) VALUES (?1, ?2)")
                .map_err(|e| format!("salvataggio: {e}"))?;
            for (nonce, exp) in broker.nonces.entries() {
                ins.execute(params![nonce.as_slice(), exp as i64])
                    .map_err(|e| format!("salvataggio codici: {e}"))?;
            }
        }
        {
            // Le assistenze non si cancellano: si scrivono solo le righe cambiate.
            let mut ins = tx
                .prepare(
                    "INSERT INTO assistenze (id, tecnico, cliente, macchina, inizio, fine)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                     ON CONFLICT(id) DO UPDATE SET fine = excluded.fine",
                )
                .map_err(|e| format!("salvataggio assistenze: {e}"))?;
            for id in &broker.assist_dirty {
                let Some(a) = broker.assistances.get(id) else {
                    continue;
                };
                ins.execute(params![
                    id.as_slice(),
                    a.technician,
                    a.customer,
                    a.machine,
                    a.started as i64,
                    a.ended.map(|t| t as i64),
                ])
                .map_err(|e| format!("salvataggio assistenze: {e}"))?;
            }
        }
        tx.commit().map_err(|e| format!("salvataggio: {e}"))?;
        Ok(())
    }

    /// Registra un registro di sessione già scritto su disco.
    pub fn remember_log(
        &mut self,
        session: &[u8; 16],
        role: &str,
        hash: &[u8; 32],
        path: &Path,
        now: u64,
    ) -> Result<(), String> {
        self.conn
            .execute(
                "INSERT OR REPLACE INTO registri
                 (sessione, ruolo, sha256, percorso, conservato_a)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    session.as_slice(),
                    role,
                    hash.as_slice(),
                    path.display().to_string(),
                    now as i64
                ],
            )
            .map_err(|e| format!("indice registro: {e}"))?;
        Ok(())
    }

    /// Copia di sicurezza con `VACUUM INTO`. Tiene le ultime 14.
    pub fn backup(&self, now: u64) -> Result<PathBuf, String> {
        let dir = self.dir.join("backup");
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let dest = dir.join(format!("centralino-{now}.sqlite"));
        if dest.exists() {
            std::fs::remove_file(&dest).map_err(|e| format!("{}: {e}", dest.display()))?;
        }
        let dest_sql = dest
            .to_str()
            .ok_or_else(|| "percorso di backup non valido".to_string())?
            .replace('\'', "''");
        self.conn
            .execute_batch(&format!("VACUUM INTO '{dest_sql}'"))
            .map_err(|e| format!("backup: {e}"))?;
        prune_backups(&dir)?;
        Ok(dest)
    }

    fn meta(&self, key: &str) -> Result<Option<String>, String> {
        self.conn
            .query_row(
                "SELECT valore FROM meta WHERE chiave = ?1",
                params![key],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| format!("meta: {e}"))
    }

    fn set_meta(&self, key: &str, value: &str) -> Result<(), String> {
        self.conn
            .execute(
                "INSERT OR REPLACE INTO meta (chiave, valore) VALUES (?1, ?2)",
                params![key, value],
            )
            .map_err(|e| format!("meta: {e}"))?;
        Ok(())
    }

    /// Un'assistenza, aperta o chiusa.
    pub fn assistance(&self, id: &crate::Id) -> Result<Option<crate::Assistance>, String> {
        self.conn
            .query_row(
                "SELECT tecnico, cliente, macchina, inizio, fine FROM assistenze WHERE id = ?1",
                params![id.as_slice()],
                |row| {
                    Ok(crate::Assistance {
                        technician: row.get(0)?,
                        customer: row.get(1)?,
                        machine: row.get(2)?,
                        started: row.get::<_, i64>(3)? as u64,
                        ended: row.get::<_, Option<i64>>(4)?.map(|t| t as u64),
                    })
                },
            )
            .optional()
            .map_err(|e| format!("lettura assistenza: {e}"))
    }

    /// Pagina delle assistenze chiuse, dalla più recente.
    pub fn assistances_closed_page(
        &self,
        page: usize,
        size: usize,
    ) -> Result<Vec<crate::Assistance>, String> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT tecnico, cliente, macchina, inizio, fine FROM assistenze
                 WHERE fine IS NOT NULL
                 ORDER BY inizio DESC, macchina ASC
                 LIMIT ?1 OFFSET ?2",
            )
            .map_err(|e| format!("lettura assistenze: {e}"))?;
        let rows = stmt
            .query_map(
                params![size as i64, page.saturating_mul(size) as i64],
                |row| {
                    Ok(crate::Assistance {
                        technician: row.get(0)?,
                        customer: row.get(1)?,
                        machine: row.get(2)?,
                        started: row.get::<_, i64>(3)? as u64,
                        ended: row.get::<_, Option<i64>>(4)?.map(|t| t as u64),
                    })
                },
            )
            .map_err(|e| format!("lettura assistenze: {e}"))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|e| format!("lettura assistenze: {e}"))?);
        }
        Ok(out)
    }

    /// Quante assistenze chiuse.
    pub fn assistances_closed_count(&self) -> Result<usize, String> {
        let n: i64 = self
            .conn
            .query_row(
                "SELECT COUNT(*) FROM assistenze WHERE fine IS NOT NULL",
                [],
                |row| row.get(0),
            )
            .map_err(|e| format!("lettura assistenze: {e}"))?;
        Ok(n as usize)
    }
}

/// Attende che un centralino in chiusura lasci la cartella. A un riavvio del
/// servizio Windows fa partire quello nuovo mentre il vecchio sta ancora uscendo.
pub fn attendi_libera(dir: &Path, attesa: std::time::Duration) -> bool {
    let fine = std::time::Instant::now() + attesa;
    loop {
        // Se la cartella non si apre per un altro motivo, l'avvio lo dirà.
        if !dir.join("centralino.lock").is_file() || lock_dir(dir).is_ok() {
            return true;
        }
        if std::time::Instant::now() >= fine {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

/// Prende la cartella dati per un solo centralino. Due processi insieme
/// spezzerebbero la catena del registro e si cancellerebbero l'archivio a
/// vicenda. Il blocco cade da solo quando il file si chiude.
pub fn lock_dir(dir: &Path) -> Result<std::fs::File, String> {
    let path = dir.join("centralino.lock");
    let file = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(&path)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(std::fs::TryLockError::WouldBlock) => Err(format!(
            "TERS Industry: {} è già in uso da un centralino acceso. La seconda istanza non parte e non cambia l'archivio. / TERS Industry: {} is already used by a running broker. The second instance does not start and does not change the archive.",
            dir.display(),
            dir.display()
        )),
        Err(std::fs::TryLockError::Error(e)) => Err(format!("{}: {e}", path.display())),
    }
}

/// Se manca `centralino.sqlite`, o se il file c'è ma non è integro, ripristina
/// l'ultima copia e dice quale.
pub fn restore_if_missing(dir: &Path) -> Result<Option<PathBuf>, String> {
    let db = dir.join("centralino.sqlite");
    if db.exists() && sqlite_ok(&db) {
        return Ok(None);
    }
    if let Some(src) = latest_valid_backup(dir)? {
        if db.exists() {
            let broken = dir.join("centralino.sqlite.corrotto");
            let _ = std::fs::rename(&db, &broken);
            for extra in ["centralino.sqlite-wal", "centralino.sqlite-shm"] {
                let _ = std::fs::remove_file(dir.join(extra));
            }
        }
        std::fs::copy(&src, &db).map_err(|e| format!("ripristino: {e}"))?;
        return Ok(Some(src));
    }
    Ok(None)
}

fn sqlite_ok(path: &Path) -> bool {
    let Ok(conn) = Connection::open(path) else {
        return false;
    };
    conn.query_row("PRAGMA integrity_check", [], |row| row.get::<_, String>(0))
        .map(|s| s == "ok")
        .unwrap_or(false)
}

/// Ripristina l'archivio da una copia. Il centralino deve essere spento.
pub fn restore_from(dir: &Path, from: Option<&Path>) -> Result<PathBuf, String> {
    let src = match from {
        Some(p) => p.to_path_buf(),
        None => latest_backup(dir)?.ok_or_else(|| "nessuna copia di sicurezza".to_string())?,
    };
    if !src.exists() {
        return Err(format!("{}: file assente", src.display()));
    }
    if !sqlite_ok(&src) {
        return Err(
            "TERS Industry: la copia non è integra. Non si ripristina. / TERS Industry: the backup is not intact. Restore refused."
                .into(),
        );
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let _lock = lock_dir(dir)?;
    let db = dir.join("centralino.sqlite");
    for extra in ["centralino.sqlite-wal", "centralino.sqlite-shm"] {
        let p = dir.join(extra);
        if p.exists() {
            std::fs::remove_file(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        }
    }
    std::fs::copy(&src, &db).map_err(|e| format!("ripristino: {e}"))?;
    Ok(src)
}

/// Ultima copia integra in `DIR/backup`.
pub fn latest_valid_backup(dir: &Path) -> Result<Option<PathBuf>, String> {
    let backup = dir.join("backup");
    if !backup.is_dir() {
        return Ok(None);
    }
    let mut files: Vec<PathBuf> = std::fs::read_dir(&backup)
        .map_err(|e| format!("{}: {e}", backup.display()))?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("centralino-") && n.ends_with(".sqlite"))
                && sqlite_ok(p)
        })
        .collect();
    files.sort();
    Ok(files.pop())
}

/// Ultima copia in `DIR/backup`.
pub fn latest_backup(dir: &Path) -> Result<Option<PathBuf>, String> {
    let backup = dir.join("backup");
    if !backup.is_dir() {
        return Ok(None);
    }
    let mut files: Vec<PathBuf> = std::fs::read_dir(&backup)
        .map_err(|e| format!("{}: {e}", backup.display()))?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("centralino-") && n.ends_with(".sqlite"))
        })
        .collect();
    files.sort();
    Ok(files.pop())
}

fn prune_backups(dir: &Path) -> Result<(), String> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("centralino-") && n.ends_with(".sqlite"))
        })
        .collect();
    files.sort();
    while files.len() > KEEP_BACKUPS {
        let old = files.remove(0);
        std::fs::remove_file(&old).map_err(|e| format!("{}: {e}", old.display()))?;
    }
    Ok(())
}

fn parse_log_name(name: &str) -> Option<([u8; 16], &str)> {
    let name = name.strip_suffix(".terslog")?;
    let (hex_id, role) = name.rsplit_once('-')?;
    if hex_id.len() != 32 || (role != "tecnico" && role != "cliente") {
        return None;
    }
    let mut id = [0u8; 16];
    for (i, b) in id.iter_mut().enumerate() {
        *b = u8::from_str_radix(hex_id.get(2 * i..2 * i + 2)?, 16).ok()?;
    }
    Some((id, role))
}

fn encode_state(
    state: &RequestState,
) -> (
    &'static str,
    Option<i64>,
    Option<i64>,
    Option<i64>,
    Option<String>,
) {
    match state {
        RequestState::Pending => ("attesa", None, None, None, None),
        RequestState::Rejected => ("rifiutata", None, None, None, None),
        RequestState::TimedOut => ("scaduta", None, None, None, None),
        RequestState::Cancelled => ("annullata", None, None, None, None),
        RequestState::Accepted { profile, language } => (
            "accettata",
            Some(i64::from(profile.view)),
            Some(i64::from(profile.control)),
            Some(i64::from(profile.files)),
            Some(language.clone()),
        ),
    }
}

fn decode_state(
    stato: &str,
    pv: Option<i64>,
    pc: Option<i64>,
    pf: Option<i64>,
    lingua: Option<String>,
) -> Result<RequestState, rusqlite::Error> {
    Ok(match stato {
        "attesa" => RequestState::Pending,
        "rifiutata" => RequestState::Rejected,
        "scaduta" => RequestState::TimedOut,
        "annullata" => RequestState::Cancelled,
        "accettata" => RequestState::Accepted {
            profile: Profile {
                view: pv.unwrap_or(1) != 0,
                control: pc.unwrap_or(0) != 0,
                files: pf.unwrap_or(0) != 0,
            },
            language: lingua.unwrap_or_default(),
        },
        other => {
            return Err(rusqlite::Error::FromSqlConversionFailure(
                0,
                rusqlite::types::Type::Text,
                format!("stato sconosciuto: {other}").into(),
            ));
        }
    })
}

fn blob16(bytes: Vec<u8>) -> Result<[u8; 16], rusqlite::Error> {
    bytes.try_into().map_err(|_| {
        rusqlite::Error::FromSqlConversionFailure(
            0,
            rusqlite::types::Type::Blob,
            "blob di lunghezza errata".into(),
        )
    })
}

fn read_request(row: &rusqlite::Row<'_>) -> Result<([u8; 16], Request), rusqlite::Error> {
    let id = blob16(row.get(0)?)?;
    let requested = Profile {
        view: row.get::<_, i64>(4)? != 0,
        control: row.get::<_, i64>(5)? != 0,
        files: row.get::<_, i64>(6)? != 0,
    };
    let state = decode_state(
        &row.get::<_, String>(8)?,
        row.get(9)?,
        row.get(10)?,
        row.get(11)?,
        row.get(12)?,
    )?;
    let req = Request {
        view: crate::RequestView {
            id,
            technician: row.get(2)?,
            technician_org: row.get(3)?,
            requested,
            answer_by: row.get::<_, i64>(7)? as u64,
        },
        machine: row.get(1)?,
        state,
        expires: row.get::<_, i64>(13)? as u64,
        accepted_at: row.get::<_, Option<i64>>(14)?.map(|t| t as u64),
        joined: [row.get::<_, i64>(15)? != 0, row.get::<_, i64>(16)? != 0],
        closed: row.get::<_, i64>(17)? != 0,
        machine_serial: blob16(row.get(18)?)?,
        machine_until: row.get::<_, i64>(19)? as u64,
        tech_serial: blob16(row.get(20)?)?,
        tech_until: row.get::<_, i64>(21)? as u64,
        last_pulse: row.get::<_, Option<i64>>(22)?.map(|t| t as u64),
        pulse_machine: row
            .get::<_, Option<i64>>(24)?
            .map(|t| t as u64)
            .or_else(|| {
                (row.get::<_, i64>(15).ok()? != 0)
                    .then(|| row.get::<_, Option<i64>>(22).ok().flatten())
                    .flatten()
                    .map(|t| t as u64)
            }),
        pulse_tech: row
            .get::<_, Option<i64>>(25)?
            .map(|t| t as u64)
            .or_else(|| {
                (row.get::<_, i64>(16).ok()? != 0)
                    .then(|| row.get::<_, Option<i64>>(22).ok().flatten())
                    .flatten()
                    .map(|t| t as u64)
            }),
        room: match row.get::<_, Option<Vec<u8>>>(23)? {
            Some(b) => Some(blob16(b)?),
            None => None,
        },
    };
    Ok((id, req))
}

/// Copia di sicurezza su un collegamento a parte: il server continua a lavorare.
pub fn copia(dir: &Path, now: u64) -> Result<PathBuf, String> {
    Store::open(&dir.join("centralino.sqlite"))?.backup(now)
}
