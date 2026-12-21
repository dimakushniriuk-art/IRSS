//! IRSS - logica del centralino.
//!
//! Il centralino mette in contatto tecnico e macchina, ma **non può aprire
//! sessioni da solo**: servono il certificato del tecnico emesso dalla CA, il QR
//! firmato dalla chiave del cliente e la risposta «Accetta» firmata dalla stessa
//! chiave. Fase 0: stato in memoria, nessuna rete.
#![forbid(unsafe_code)]

use irss_core_crypto::{Domain, NONCE_LEN, random_nonce};
use irss_proto::{
    CertBody, CertKind, Certificate, NonceStore, Profile, ProtoError, QrPolicy, RevocationList,
    SignedDecision, SignedQr, TrustAnchor,
};
use std::collections::HashMap;

/// Validità di una sfida di login (secondi).
pub const LOGIN_CHALLENGE_TTL: u64 = 60;
/// Validità di un login del tecnico (secondi).
pub const TECH_SESSION_TTL: u64 = 8 * 3600;
/// Validità di una richiesta di sessione sul server (secondi).
pub const REQUEST_TTL: u64 = 5 * 60;
/// Tempo concesso al cliente per rispondere, dopo il quale si rifiuta (secondi).
pub const DECISION_TIMEOUT: u64 = 2 * 60;

/// Identificativo casuale.
pub type Id = [u8; NONCE_LEN];

/// Errori del centralino. Ogni rifiuto viene anche registrato.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum BrokerError {
    /// Errore di formato o di verifica.
    #[error(transparent)]
    Proto(#[from] ProtoError),
    /// Errore crittografico.
    #[error(transparent)]
    Crypto(#[from] irss_core_crypto::CryptoError),
    /// Sfida di login sconosciuta, già usata o scaduta.
    #[error("sfida di login non valida o scaduta")]
    BadChallenge,
    /// Login del tecnico mancante o scaduto.
    #[error("tecnico non autenticato")]
    NotLoggedIn,
    /// Macchina non registrata.
    #[error("macchina non registrata")]
    UnknownMachine,
    /// Il tecnico non è abilitato per il cliente della macchina.
    #[error("tecnico non abilitato per questo cliente")]
    NotAuthorized,
    /// Richiesta sconosciuta, chiusa o scaduta.
    #[error("richiesta di sessione inesistente o scaduta")]
    UnknownRequest,
    /// Il cliente ha concesso più di quanto richiesto.
    #[error("il profilo concesso supera quello richiesto")]
    ProfileEscalation,
    /// Risposta firmata da un'altra macchina.
    #[error("risposta non corrispondente alla richiesta")]
    DecisionMismatch,
}

/// Login del tecnico riuscito.
#[derive(Debug, Clone)]
struct TechSession {
    cert: CertBody,
    expires: u64,
}

/// Stato di una richiesta di sessione.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RequestState {
    /// In attesa della risposta del cliente.
    Pending,
    /// Accettata con il profilo indicato.
    Accepted {
        /// Profilo concesso dal cliente.
        profile: Profile,
        /// Lingua del cliente.
        language: String,
    },
    /// Rifiutata dal cliente.
    Rejected,
    /// Nessuna risposta entro il tempo limite.
    TimedOut,
}

/// Richiesta come la vede il cliente nella finestra «Accetta».
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestView {
    /// Identificativo della richiesta.
    pub id: Id,
    /// Nome del tecnico (dal certificato verificato).
    pub technician: String,
    /// Ruolo o azienda del tecnico.
    pub technician_org: String,
    /// Profilo richiesto.
    pub requested: Profile,
    /// Entro quando rispondere (secondi Unix).
    pub answer_by: u64,
}

#[derive(Debug, Clone)]
struct Request {
    view: RequestView,
    machine: String,
    state: RequestState,
    expires: u64,
}

/// Evento del registro.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    /// Momento (secondi Unix).
    pub at: u64,
    /// Descrizione.
    pub what: String,
}

/// Centralino.
pub struct Broker {
    anchor: TrustAnchor,
    crl: RevocationList,
    policy: QrPolicy,
    nonces: NonceStore,
    machines: HashMap<String, Certificate>,
    challenges: HashMap<Id, u64>,
    techs: HashMap<Id, TechSession>,
    requests: HashMap<Id, Request>,
    log: Vec<Event>,
}

impl Broker {
    /// Nuovo centralino con la radice di fiducia e l'elenco di revoca.
    pub fn new(anchor: TrustAnchor, crl: RevocationList) -> Self {
        Broker {
            anchor,
            crl,
            policy: QrPolicy::default(),
            nonces: NonceStore::new(),
            machines: HashMap::new(),
            challenges: HashMap::new(),
            techs: HashMap::new(),
            requests: HashMap::new(),
            log: Vec::new(),
        }
    }

    /// Registro degli eventi.
    pub fn log(&self) -> &[Event] {
        &self.log
    }

    fn record(&mut self, at: u64, what: impl Into<String>) {
        self.log.push(Event {
            at,
            what: what.into(),
        });
    }

    fn fail<T>(&mut self, at: u64, ctx: &str, e: BrokerError) -> Result<T, BrokerError> {
        self.record(at, format!("RIFIUTO {ctx}: {e}"));
        Err(e)
    }

    /// Sostituisce l'elenco di revoca (vale subito per i nuovi controlli).
    pub fn update_revocations(&mut self, crl: RevocationList) {
        self.crl = crl;
    }

    /// Registra una macchina dopo averne verificato il certificato.
    pub fn register_machine(&mut self, cert: Certificate, now: u64) -> Result<String, BrokerError> {
        match cert.verify(&self.anchor, CertKind::Machine, &self.crl, now) {
            Ok(body) => {
                self.record(now, format!("macchina registrata: {}", body.subject));
                self.machines.insert(body.subject.clone(), cert);
                Ok(body.subject)
            }
            Err(e) => self.fail(now, "registrazione macchina", e.into()),
        }
    }

    /// Sfida casuale per il login del tecnico, valida 60 secondi, usabile una volta.
    pub fn login_challenge(&mut self, now: u64) -> Result<Id, BrokerError> {
        self.challenges.retain(|_, exp| *exp >= now);
        let c = random_nonce()?;
        self.challenges.insert(c, now + LOGIN_CHALLENGE_TTL);
        Ok(c)
    }

    /// Login del tecnico: firma della sfida con la sua chiave (in produzione FIDO2).
    pub fn login(
        &mut self,
        cert: &Certificate,
        challenge: Id,
        signature: &[u8],
        now: u64,
    ) -> Result<Id, BrokerError> {
        match self.challenges.remove(&challenge) {
            Some(exp) if exp >= now => {}
            _ => return self.fail(now, "login tecnico", BrokerError::BadChallenge),
        }
        let body = match cert.verify(&self.anchor, CertKind::Technician, &self.crl, now) {
            Ok(b) => b,
            Err(e) => return self.fail(now, "login tecnico", e.into()),
        };
        let key = Certificate::subject_key(&body)?;
        if let Err(e) = key.verify(Domain::TechLogin, &challenge, signature) {
            return self.fail(now, &format!("login di {}", body.subject), e.into());
        }
        let token = random_nonce()?;
        self.record(now, format!("login tecnico: {}", body.subject));
        self.techs.insert(
            token,
            TechSession {
                cert: body,
                expires: now + TECH_SESSION_TTL,
            },
        );
        Ok(token)
    }

    fn tech(&self, token: &Id, now: u64) -> Result<CertBody, BrokerError> {
        let s = self
            .techs
            .get(token)
            .filter(|s| s.expires >= now)
            .ok_or(BrokerError::NotLoggedIn)?;
        // Il certificato viene ricontrollato a ogni azione: una revoca vale subito.
        Ok(s.cert.clone())
    }

    /// Il tecnico chiede una sessione presentando il codice ricevuto dal cliente.
    pub fn request_session(
        &mut self,
        token: &Id,
        qr: &SignedQr,
        requested: Profile,
        now: u64,
    ) -> Result<Id, BrokerError> {
        let tech = match self.tech(token, now) {
            Ok(t) => t,
            Err(e) => return self.fail(now, "richiesta di sessione", e),
        };
        if let Err(e) = self.recheck_tech(&tech, now) {
            return self.fail(now, &format!("richiesta di {}", tech.subject), e);
        }
        let hint = qr.machine_hint()?;
        let Some(machine_cert) = self.machines.get(&hint).cloned() else {
            return self.fail(
                now,
                &format!("richiesta di {}", tech.subject),
                BrokerError::UnknownMachine,
            );
        };
        let verified = match qr.verify(
            &machine_cert,
            &self.anchor,
            &self.crl,
            now,
            self.policy,
            &mut self.nonces,
        ) {
            Ok(v) => v,
            Err(e) => {
                return self.fail(now, &format!("QR presentato da {}", tech.subject), e.into());
            }
        };
        if !tech
            .customers
            .iter()
            .any(|c| c == &verified.machine.organization)
        {
            return self.fail(
                now,
                &format!("{} per {}", tech.subject, verified.machine.organization),
                BrokerError::NotAuthorized,
            );
        }
        let id = random_nonce()?;
        let view = RequestView {
            id,
            technician: tech.subject.clone(),
            technician_org: tech.organization.clone(),
            requested,
            answer_by: now + DECISION_TIMEOUT,
        };
        self.requests.insert(
            id,
            Request {
                view,
                machine: verified.machine.subject.clone(),
                state: RequestState::Pending,
                expires: now + REQUEST_TTL,
            },
        );
        self.record(
            now,
            format!(
                "richiesta di sessione: {} → {} ({})",
                tech.subject,
                verified.machine.subject,
                requested.describe()
            ),
        );
        Ok(id)
    }

    fn recheck_tech(&self, tech: &CertBody, now: u64) -> Result<(), BrokerError> {
        let crl = self.crl.verify(&self.anchor, now)?;
        if crl.revoked.contains(&tech.serial) {
            return Err(ProtoError::Revoked.into());
        }
        if now > tech.not_after {
            return Err(ProtoError::CertExpired.into());
        }
        Ok(())
    }

    fn expire(&mut self, now: u64) {
        let mut timed_out = vec![];
        for r in self.requests.values_mut() {
            if r.state == RequestState::Pending && now > r.view.answer_by {
                r.state = RequestState::TimedOut;
                timed_out.push(format!(
                    "nessuna risposta entro 2 minuti: richiesta di {} rifiutata",
                    r.view.technician
                ));
            }
        }
        for t in timed_out {
            self.record(now, t);
        }
        self.requests.retain(|_, r| r.expires >= now);
    }

    /// Richiesta in attesa per una macchina (la mostra la finestra «Accetta»).
    pub fn pending_for(&mut self, machine: &str, now: u64) -> Option<RequestView> {
        self.expire(now);
        self.requests
            .values()
            .find(|r| r.machine == machine && r.state == RequestState::Pending)
            .map(|r| r.view.clone())
    }

    /// Risposta del cliente, firmata dalla chiave della macchina.
    pub fn decide(
        &mut self,
        decision: &SignedDecision,
        now: u64,
    ) -> Result<RequestState, BrokerError> {
        self.expire(now);
        let hint = decision.machine_hint()?;
        let Some(cert) = self.machines.get(&hint).cloned() else {
            return self.fail(now, "risposta del cliente", BrokerError::UnknownMachine);
        };
        let body = cert
            .verify(&self.anchor, CertKind::Machine, &self.crl, now)
            .map_err(BrokerError::from)
            .and_then(|m| Ok(decision.verify(&Certificate::subject_key(&m)?)?));
        let body = match body {
            Ok(b) => b,
            Err(e) => return self.fail(now, "risposta del cliente", e),
        };
        let Some(req) = self.requests.get(&body.request_id).cloned() else {
            return self.fail(now, "risposta del cliente", BrokerError::UnknownRequest);
        };
        if req.machine != body.machine {
            return self.fail(now, "risposta del cliente", BrokerError::DecisionMismatch);
        }
        if req.state != RequestState::Pending {
            return self.fail(now, "risposta del cliente", BrokerError::UnknownRequest);
        }
        let state = if body.accept {
            if !body.profile.is_within(&req.view.requested) || !body.profile.view {
                return self.fail(now, "risposta del cliente", BrokerError::ProfileEscalation);
            }
            RequestState::Accepted {
                profile: body.profile,
                language: body.language.clone(),
            }
        } else {
            RequestState::Rejected
        };
        let what = match &state {
            RequestState::Accepted { profile, .. } => format!(
                "{} ha ACCETTATO {} ({})",
                body.machine,
                req.view.technician,
                profile.describe()
            ),
            _ => format!("{} ha RIFIUTATO {}", body.machine, req.view.technician),
        };
        self.record(now, what);
        if let Some(r) = self.requests.get_mut(&body.request_id) {
            r.state = state.clone();
        }
        Ok(state)
    }

    /// Stato di una richiesta, per il tecnico che l'ha fatta.
    pub fn request_state(
        &mut self,
        token: &Id,
        id: &Id,
        now: u64,
    ) -> Result<RequestState, BrokerError> {
        let tech = self.tech(token, now)?;
        self.expire(now);
        let r = self.requests.get(id).ok_or(BrokerError::UnknownRequest)?;
        if r.view.technician != tech.subject {
            return Err(BrokerError::UnknownRequest);
        }
        Ok(r.state.clone())
    }
}
