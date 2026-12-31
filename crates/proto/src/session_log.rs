//! Registro di una sessione scritto da ciascun capo (tecnico e cliente).
//!
//! Il registro è **firmato** dalla chiave di chi lo scrive e **cifrato** per la
//! chiave dei registri di TERS Industry: il centralino lo riceve e lo conserva, ma non
//! può leggerlo né cambiarlo senza che si scopra. Solo chi ha la chiave privata
//! dei registri (offline) può aprirlo, e verifica chi l'ha firmato.

use crate::signed::{Signed, from_cbor, to_cbor};
use crate::{CertKind, Certificate, ProtoError, TrustAnchor};
use serde::{Deserialize, Serialize};
use ters_industry_core_crypto::{Domain, PublicKey, Signer, SoftKey, open_sealed, seal_to};

/// Massimo numero di eventi.
pub const MAX_EVENTS: usize = 100_000;
/// Massima lunghezza di un evento (caratteri): un messaggio di chat intero
/// (10 000 caratteri) con il nome di chi l'ha scritto.
pub const MAX_EVENT_TEXT: usize = 10_300;
/// Massima dimensione del registro cifrato.
pub const MAX_SEALED: usize = 8 << 20;

/// Un evento.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogEvent {
    /// Quando (secondi Unix).
    pub at: u64,
    /// Cosa è successo.
    pub text: String,
}

/// Registro di una sessione.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionLog {
    /// Formato.
    pub v: u8,
    /// ID della sessione.
    pub session: [u8; 16],
    /// `tecnico` o `cliente`.
    pub role: String,
    /// Chi scrive (dal suo certificato).
    pub subject: String,
    /// L'altro capo.
    pub peer: String,
    /// Inizio e fine.
    pub started: u64,
    /// Fine.
    pub ended: u64,
    /// Motivo della chiusura.
    pub reason: String,
    /// Eventi in ordine.
    pub events: Vec<LogEvent>,
}

impl SessionLog {
    /// Nuovo registro vuoto.
    pub fn new(session: [u8; 16], role: &str, subject: &str, peer: &str, started: u64) -> Self {
        SessionLog {
            v: 1,
            session,
            role: role.into(),
            subject: subject.into(),
            peer: peer.into(),
            started,
            ended: started,
            reason: String::new(),
            events: Vec::new(),
        }
    }

    /// Aggiunge un evento (oltre il limite l'ultimo evento lo segnala).
    pub fn push(&mut self, at: u64, text: &str) {
        if self.events.len() >= MAX_EVENTS {
            return;
        }
        let text: String = text.chars().take(MAX_EVENT_TEXT).collect();
        let text = if self.events.len() + 1 == MAX_EVENTS {
            "registro pieno: eventi successivi non registrati".to_owned()
        } else {
            text
        };
        self.events.push(LogEvent { at, text });
    }

    fn check(&self) -> Result<(), ProtoError> {
        let ok = self.v == 1
            && matches!(self.role.as_str(), "tecnico" | "cliente")
            && self.events.len() <= MAX_EVENTS
            && self
                .events
                .iter()
                .all(|e| e.text.chars().count() <= MAX_EVENT_TEXT)
            && self.ended >= self.started;
        if ok {
            Ok(())
        } else {
            Err(ProtoError::Decode("registro di sessione non valido".into()))
        }
    }
}

/// Registro chiuso: ID sessione e ruolo in chiaro (servono al centralino),
/// contenuto cifrato.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SealedLog {
    /// ID della sessione.
    pub session: [u8; 16],
    /// `tecnico` o `cliente`.
    pub role: String,
    /// Contenuto firmato e cifrato.
    #[serde(with = "serde_bytes")]
    pub blob: Vec<u8>,
}

#[derive(Serialize, Deserialize)]
struct Inner(Signed, #[serde(with = "serde_bytes")] Vec<u8>);

fn aad(session: &[u8; 16], role: &str) -> Vec<u8> {
    let mut a = b"TERS-INDUSTRY/v2/session-log/".to_vec();
    a.extend_from_slice(session);
    a.extend_from_slice(role.as_bytes());
    a
}

impl SealedLog {
    /// Firma con la chiave di chi scrive e cifra per la chiave dei registri.
    pub fn seal(
        log: &SessionLog,
        signer: &dyn Signer,
        cert: &Certificate,
        audit: &PublicKey,
    ) -> Result<Self, ProtoError> {
        log.check()?;
        let inner = Inner(
            Signed::seal(log, Domain::SessionLog, signer)?,
            cert.to_bytes()?,
        );
        let blob = seal_to(audit, &aad(&log.session, &log.role), &to_cbor(&inner)?)?;
        if blob.len() > MAX_SEALED {
            return Err(ProtoError::Encode("registro troppo grande".into()));
        }
        Ok(SealedLog {
            session: log.session,
            role: log.role.clone(),
            blob,
        })
    }

    /// Apre con la chiave privata dei registri e verifica firma e certificato
    /// (emesso dalla CA indicata; scadenza e revoca non contano per i registri
    /// passati). Restituisce il registro e il certificato di chi l'ha scritto.
    pub fn open(
        &self,
        audit: &SoftKey,
        anchor: &TrustAnchor,
    ) -> Result<(SessionLog, crate::CertBody), ProtoError> {
        let plain = open_sealed(audit, &aad(&self.session, &self.role), &self.blob)?;
        let Inner(signed, cert) = from_cbor(&plain)?;
        let cert = Certificate::from_bytes(&cert)?.verify_issued(anchor)?;
        let expected = if self.role == "tecnico" {
            cert.kind == CertKind::Technician
        } else {
            cert.kind.opens_machine()
        };
        if !expected {
            return Err(ProtoError::WrongKind);
        }
        let log: SessionLog = signed.open(Domain::SessionLog, &Certificate::subject_key(&cert)?)?;
        log.check()?;
        if log.session != self.session || log.role != self.role || log.subject != cert.subject {
            return Err(ProtoError::Decode(
                "registro non coerente con la busta".into(),
            ));
        }
        Ok((log, cert))
    }

    /// Serializza.
    pub fn to_bytes(&self) -> Result<Vec<u8>, ProtoError> {
        to_cbor(self)
    }

    /// Legge.
    pub fn from_bytes(b: &[u8]) -> Result<Self, ProtoError> {
        if b.len() > MAX_SEALED + 256 {
            return Err(ProtoError::Decode("troppo grande".into()));
        }
        let s: SealedLog = from_cbor(b)?;
        if !matches!(s.role.as_str(), "tecnico" | "cliente") {
            return Err(ProtoError::Decode("ruolo".into()));
        }
        Ok(s)
    }
}
