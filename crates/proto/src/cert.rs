//! Certificati e elenchi di revoca emessi dalla CA TERS Industry offline.

use crate::signed::{Signed, from_cbor, to_cbor};
use crate::{FORMAT_VERSION, ProtoError};
use serde::{Deserialize, Serialize};
use ters_industry_core_crypto::{Domain, PublicKey, Signer};

/// Ambiente: una CA di sviluppo non può mai autorizzare nulla in produzione.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Env {
    /// Sviluppo e prove (chiavi simulate ammesse).
    Dev,
    /// Produzione (solo chiavi hardware).
    Prod,
}

/// Laboratorio se compilato per sviluppo; produzione nel rilascio.
/// Il profilo `prova` eredita lo sviluppo, quindi resta laboratorio.
pub fn ambiente_del_programma() -> Env {
    if cfg!(debug_assertions) {
        Env::Dev
    } else {
        Env::Prod
    }
}

/// Testo IT e EN quando laboratorio e produzione non coincidono.
pub fn testo_rifiuto_laboratorio() -> &'static str {
    "TERS Industry: in produzione si rifiutano certificati e chiavi di laboratorio. / TERS Industry: production refuses laboratory certificates and keys."
}

/// La radice deve essere dell'ambiente atteso.
pub fn radice_per_ambiente(anchor: &TrustAnchor, expected: Env) -> Result<(), ProtoError> {
    if anchor.env != expected {
        return Err(ProtoError::WrongEnv {
            found: anchor.env,
            expected,
        });
    }
    Ok(())
}

/// La radice deve essere dell'ambiente di questo programma.
pub fn radice_del_programma(anchor: &TrustAnchor) -> Result<(), ProtoError> {
    radice_per_ambiente(anchor, ambiente_del_programma())
}

/// Legge la radice e la accetta solo per l'ambiente di questo programma.
pub fn radice_da_bytes(bytes: &[u8]) -> Result<TrustAnchor, String> {
    let anchor = TrustAnchor::from_bytes(bytes).map_err(|e| e.to_string())?;
    radice_del_programma(&anchor).map_err(|_| testo_rifiuto_laboratorio().to_string())?;
    Ok(anchor)
}

/// Una chiave simulata vale solo in laboratorio.
pub fn chiave_di_prova_per_ambiente(simulated: bool, env: Env) -> Result<(), &'static str> {
    if simulated && env == Env::Prod {
        Err(testo_rifiuto_laboratorio())
    } else {
        Ok(())
    }
}

/// Una chiave simulata vale solo se questo programma è di laboratorio.
pub fn chiave_di_prova_ammessa(simulated: bool) -> Result<(), String> {
    chiave_di_prova_per_ambiente(simulated, ambiente_del_programma()).map_err(str::to_string)
}

/// Laboratorio e programmi di prova valgono solo fuori dalla produzione.
pub fn laboratorio_per_ambiente(env: Env) -> Result<(), &'static str> {
    if env == Env::Prod {
        Err(testo_rifiuto_laboratorio())
    } else {
        Ok(())
    }
}

/// Questo programma può usare strumenti e file di laboratorio.
pub fn laboratorio_ammesso() -> Result<(), String> {
    laboratorio_per_ambiente(ambiente_del_programma()).map_err(str::to_string)
}

/// Tipo di titolare del certificato.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CertKind {
    /// Macchina del cliente con la sua chiave PIV.
    Machine,
    /// Tecnico con la sua chiave FIDO2.
    Technician,
    /// Amministratore della console del centralino.
    Administrator,
    /// Chiave master del cliente: riserva su tutte le sue macchine.
    Master,
}

impl CertKind {
    /// Vero se la chiave può aprire il PC di una macchina.
    pub fn opens_machine(self) -> bool {
        matches!(self, Self::Machine | Self::Master)
    }
}

/// Radice di fiducia: l'unica chiave che i software conoscono in anticipo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrustAnchor {
    /// Ambiente della CA.
    pub env: Env,
    /// Chiave pubblica SEC1 compressa della CA.
    #[serde(with = "serde_bytes")]
    pub public_key: Vec<u8>,
}

impl TrustAnchor {
    /// Radice per la chiave di una CA.
    pub fn new(env: Env, key: &PublicKey) -> Self {
        TrustAnchor {
            env,
            public_key: key.to_sec1(),
        }
    }

    /// Chiave pubblica della CA.
    pub fn key(&self) -> Result<PublicKey, ProtoError> {
        Ok(PublicKey::from_sec1(&self.public_key)?)
    }

    /// Serializza in CBOR.
    pub fn to_bytes(&self) -> Result<Vec<u8>, ProtoError> {
        to_cbor(self)
    }

    /// Legge da CBOR.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, ProtoError> {
        from_cbor(bytes)
    }
}

/// Contenuto di un certificato.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CertBody {
    /// Versione del formato.
    pub v: u8,
    /// Ambiente della CA che lo emette.
    pub env: Env,
    /// Macchina o tecnico.
    pub kind: CertKind,
    /// Numero di serie casuale, usato per la revoca.
    pub serial: [u8; 16],
    /// ID macchina, oppure nome visibile del tecnico.
    pub subject: String,
    /// Identificativo stabile della persona, diverso dal nome visibile.
    #[serde(default)]
    pub person_id: String,
    /// Cliente proprietario della macchina, oppure ruolo del tecnico.
    pub organization: String,
    /// Azienda di appartenenza. Vuota se non ancora verificata. Non si deduce dal ruolo.
    #[serde(default)]
    pub company: String,
    /// Clienti che il tecnico può assistere (vuoto per le macchine).
    pub customers: Vec<String>,
    /// Numero di serie della chiave hardware.
    pub key_serial: String,
    /// Chiave pubblica SEC1 compressa del titolare.
    #[serde(with = "serde_bytes")]
    pub public_key: Vec<u8>,
    /// Inizio validità (secondi Unix).
    pub not_before: u64,
    /// Fine validità (secondi Unix).
    pub not_after: u64,
    /// Identificativo della chiave della CA.
    pub issuer: [u8; 8],
}

impl CertBody {
    /// Persona, dispositivo e certificato devono essere tre cose distinte.
    /// Il nome visibile non è l'identificativo.
    pub fn check_identity(&self) -> Result<(), ProtoError> {
        if self.person_id.is_empty()
            || self.key_serial.is_empty()
            || self.subject.is_empty()
            || self.person_id == self.subject
            || self.person_id == self.key_serial
            || self.serial == [0; 16]
        {
            return Err(ProtoError::BadIdentity);
        }
        Ok(())
    }
}

/// Certificato firmato dalla CA.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Certificate(Signed);

impl Certificate {
    /// La CA firma il certificato. Il campo `issuer` viene impostato qui.
    pub fn issue(mut body: CertBody, ca: &dyn Signer) -> Result<Self, ProtoError> {
        body.issuer = ca.public_key().key_id();
        body.check_identity()?;
        Ok(Certificate(Signed::seal(&body, Domain::Certificate, ca)?))
    }

    /// Verifica firma, ambiente, tipo, validità e revoca.
    pub fn verify(
        &self,
        anchor: &TrustAnchor,
        kind: CertKind,
        crl: &RevocationList,
        now: u64,
    ) -> Result<CertBody, ProtoError> {
        let ca = anchor.key()?;
        let unverified: CertBody = self.0.peek()?;
        if unverified.issuer != ca.key_id() {
            return Err(ProtoError::WrongIssuer);
        }
        let body: CertBody = self.0.open(Domain::Certificate, &ca)?;
        if body.v != FORMAT_VERSION {
            return Err(ProtoError::Version(body.v));
        }
        if body.env != anchor.env {
            return Err(ProtoError::WrongEnv {
                found: body.env,
                expected: anchor.env,
            });
        }
        if body.kind != kind {
            return Err(ProtoError::WrongKind);
        }
        body.check_identity()?;
        if now < body.not_before || now > body.not_after {
            return Err(ProtoError::CertExpired);
        }
        let revoked = crl.verify(anchor, now)?;
        if revoked.revoked.contains(&body.serial) {
            return Err(ProtoError::Revoked);
        }
        Ok(body)
    }

    /// Accetta la radice attuale oppure quella successiva, se c'è.
    pub fn verify_con_prossima(
        &self,
        anchor: &TrustAnchor,
        prossima: Option<&TrustAnchor>,
        kind: CertKind,
        crl: &RevocationList,
        now: u64,
    ) -> Result<CertBody, ProtoError> {
        match self.verify(anchor, kind, crl, now) {
            Ok(body) => Ok(body),
            Err(first) => {
                if let Some(next) = prossima {
                    self.verify(next, kind, crl, now)
                } else {
                    Err(first)
                }
            }
        }
    }

    /// Verifica solo la firma della CA e l'ambiente (non scadenza né revoca):
    /// serve per controllare documenti firmati in passato, come i registri.
    pub fn verify_issued(&self, anchor: &TrustAnchor) -> Result<CertBody, ProtoError> {
        let ca = anchor.key()?;
        let body: CertBody = self.0.open(Domain::Certificate, &ca)?;
        if body.env != anchor.env {
            return Err(ProtoError::WrongEnv {
                found: body.env,
                expected: anchor.env,
            });
        }
        Ok(body)
    }

    /// Chiave pubblica del titolare, da usare solo dopo [`Certificate::verify`].
    pub fn subject_key(body: &CertBody) -> Result<PublicKey, ProtoError> {
        Ok(PublicKey::from_sec1(&body.public_key)?)
    }

    /// Contenuto non verificato, per mostrare informazioni (mai per decidere).
    pub fn peek(&self) -> Result<CertBody, ProtoError> {
        self.0.peek()
    }

    /// Serializza in CBOR.
    pub fn to_bytes(&self) -> Result<Vec<u8>, ProtoError> {
        to_cbor(&self.0)
    }

    /// Legge da CBOR.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, ProtoError> {
        Ok(Certificate(from_cbor(bytes)?))
    }
}

/// Contenuto di un elenco di revoca.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevocationBody {
    /// Versione del formato.
    pub v: u8,
    /// Ambiente della CA.
    pub env: Env,
    /// Emissione (secondi Unix).
    pub issued_at: u64,
    /// Dopo questo momento l'elenco non vale più e le sessioni non partono.
    pub next_update: u64,
    /// Numeri di serie revocati.
    pub revoked: Vec<[u8; 16]>,
    /// Identificativo della chiave della CA.
    pub issuer: [u8; 8],
}

/// Elenco di revoca firmato dalla CA.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RevocationList(Signed);

impl RevocationList {
    /// La CA firma l'elenco.
    pub fn issue(
        env: Env,
        revoked: Vec<[u8; 16]>,
        issued_at: u64,
        next_update: u64,
        ca: &dyn Signer,
    ) -> Result<Self, ProtoError> {
        let body = RevocationBody {
            v: FORMAT_VERSION,
            env,
            issued_at,
            next_update,
            revoked,
            issuer: ca.public_key().key_id(),
        };
        Ok(RevocationList(Signed::seal(
            &body,
            Domain::RevocationList,
            ca,
        )?))
    }

    /// Verifica firma, ambiente e freschezza.
    pub fn verify(&self, anchor: &TrustAnchor, now: u64) -> Result<RevocationBody, ProtoError> {
        let body: RevocationBody = self.0.open(Domain::RevocationList, &anchor.key()?)?;
        if body.v != FORMAT_VERSION {
            return Err(ProtoError::Version(body.v));
        }
        if body.env != anchor.env {
            return Err(ProtoError::WrongEnv {
                found: body.env,
                expected: anchor.env,
            });
        }
        if now < body.issued_at || now > body.next_update {
            return Err(ProtoError::StaleRevocationList);
        }
        Ok(body)
    }

    /// Accetta l'elenco firmato dalla radice attuale oppure da quella successiva.
    pub fn verify_con_prossima(
        &self,
        anchor: &TrustAnchor,
        prossima: Option<&TrustAnchor>,
        now: u64,
    ) -> Result<RevocationBody, ProtoError> {
        match self.verify(anchor, now) {
            Ok(body) => Ok(body),
            Err(first) => {
                if let Some(next) = prossima {
                    self.verify(next, now)
                } else {
                    Err(first)
                }
            }
        }
    }

    /// Contenuto non verificato, solo per l'archivio (mai per decidere).
    pub fn peek(&self) -> Result<RevocationBody, ProtoError> {
        self.0.peek()
    }

    /// Serializza in CBOR.
    pub fn to_bytes(&self) -> Result<Vec<u8>, ProtoError> {
        to_cbor(&self.0)
    }

    /// Legge da CBOR.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, ProtoError> {
        Ok(RevocationList(from_cbor(bytes)?))
    }
}
