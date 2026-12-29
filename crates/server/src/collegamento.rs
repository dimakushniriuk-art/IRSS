//! Fase 3: inoltro della richiesta, consenso, sessione sul relay.
//!
//! Il codice da solo non apre il canale. Schermo e input partono solo dopo
//! che i due capi hanno verificato le identità sul canale cifrato.

use crate::{
    AcceptedSession, Broker, BrokerError, DECISION_TIMEOUT, Id, Request, RequestState, RequestView,
    SESSION_LIVE,
};
use std::collections::HashMap;
use ters_industry_core_crypto::{hex, sha256};
use ters_industry_proto::{
    CertKind, Certificate, CodePart, ConnectRole, ConnectWait, ConsentGrant, PendingConnectView,
    Profile, SecretCode,
};

/// Richiesta del nuovo collegamento, solo in RAM.
#[derive(Debug, Clone)]
pub(crate) struct LiveConnect {
    session_id: Id,
    first: CodePart,
    second: CodePart,
    machine: String,
    technician: String,
    technician_org: String,
    tech_cert: Vec<u8>,
    tech_ephemeral: [u8; 32],
    tech_nonce: [u8; 32],
    tech_hw_sig: Vec<u8>,
    tech_install_id: String,
    tech_key_serial: String,
    requested: Profile,
    answer_by: u64,
    state: WaitState,
    grant: Option<ConsentGrant>,
    profile: Option<Profile>,
    customer_cert: Vec<u8>,
    customer_ephemeral: [u8; 32],
    customer_nonce: [u8; 32],
    customer_hw_sig: Vec<u8>,
    customer_install_id: String,
    customer_key_serial: String,
}

impl LiveConnect {
    /// Seriale della chiave con cui il tecnico è entrato.
    pub(crate) fn chiave_tecnico(&self) -> &str {
        &self.tech_key_serial
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WaitState {
    Pending,
    Accepted,
    Rejected,
    TimedOut,
}

/// Dati firmati di `ConnectRequest`.
pub struct ConnectOffer<'a> {
    /// Token del tecnico.
    pub token: &'a Id,
    /// Prima parte.
    pub first: &'a SecretCode,
    /// Seconda parte.
    pub second: &'a SecretCode,
    /// Installazione.
    pub install_id: &'a str,
    /// Sfida.
    pub nonce: &'a [u8; 32],
    /// Firma hardware.
    pub hw_sig: &'a [u8],
    /// Firma installazione.
    pub install_sig: &'a [u8],
    /// Sessione scelta dal tecnico.
    pub session_id: Id,
    /// Certificato del tecnico.
    pub cert: &'a [u8],
    /// Dati effimeri.
    pub ephemeral: [u8; 32],
    /// Permessi chiesti per questo cliente.
    pub requested: Profile,
}

/// Dati firmati di `ConsentResponse`.
pub struct ConsentOffer<'a> {
    /// Token della macchina.
    pub token: &'a Id,
    /// Sessione.
    pub session_id: Id,
    /// Consenti o Rifiuta.
    pub accept: bool,
    /// Completo o parziale.
    pub grant: ConsentGrant,
    /// Certificato della macchina.
    pub cert: &'a [u8],
    /// Dati effimeri.
    pub ephemeral: [u8; 32],
    /// Installazione.
    pub install_id: &'a str,
    /// Sfida.
    pub nonce: &'a [u8; 32],
    /// Firma hardware.
    pub hw_sig: &'a [u8],
    /// Firma installazione.
    pub install_sig: &'a [u8],
}

impl Broker {
    /// Il tecnico preme Collegati: verifica, prenota e inoltra al cliente.
    pub fn connect_request(
        &mut self,
        offer: ConnectOffer<'_>,
        now: u64,
    ) -> Result<Id, BrokerError> {
        self.expire_connects(now);
        if !self.disco_ok() {
            return self.fail(now, "collegamento", BrokerError::AuditUnavailable);
        }
        let tech = match self.tech(offer.token, now) {
            Ok(t) => t,
            Err(e) => return self.fail(now, "collegamento", e),
        };
        if self.locked_out(&tech.key_serial, now) {
            return self.fail(
                now,
                &format!("collegamento di {}", tech.subject),
                BrokerError::TooManyAttempts,
            );
        }
        if let Err(e) = self.recheck(&tech, now) {
            return self.fail(now, &format!("collegamento di {}", tech.subject), e);
        }
        if self.blocked(&tech.subject) {
            return Err(self.tech_fail(now, &tech, "bloccato"));
        }
        let cert = match Certificate::from_bytes(offer.cert) {
            Ok(c) => c,
            Err(_) => return Err(self.tech_fail(now, &tech, "certificato")),
        };
        let presented = match self.verify_cert(&cert, CertKind::Technician, now) {
            Ok(b) => b,
            Err(_) => return Err(self.tech_fail(now, &tech, "certificato")),
        };
        if presented.subject != tech.subject || presented.public_key != tech.public_key {
            return Err(self.tech_fail(now, &tech, "certificato"));
        }
        let session = hex(&offer.session_id);
        let fields = connect_fields(
            offer.first,
            offer.second,
            offer.cert,
            &offer.ephemeral,
            offer.requested,
        );
        if self
            .verify_connect_fields(
                offer.token,
                &tech,
                ConnectRole::Technician,
                "ConnectRequest",
                &session,
                &fields,
                offer.install_id,
                offer.nonce,
                offer.hw_sig,
                offer.install_sig,
                now,
            )
            .is_err()
        {
            return Err(self.tech_fail(now, &tech, "firma"));
        }
        let first_part = match CodePart::parse(&offer.first.0, self.codes.policy()) {
            Ok(p) => p,
            Err(_) => return Err(self.tech_fail(now, &tech, "forma")),
        };
        let second_part = match CodePart::parse(&offer.second.0, self.codes.policy()) {
            Ok(p) => p,
            Err(_) => return Err(self.tech_fail(now, &tech, "forma")),
        };
        if self.requests.contains_key(&offer.session_id)
            || self.connects.contains_key(&offer.session_id)
        {
            return Err(self.tech_fail(now, &tech, "sessione"));
        }
        let Some(machine) = self.machine_for_connect(&first_part) else {
            return Err(self.tech_fail(now, &tech, "sconosciuto"));
        };
        if self.blocked(&machine.subject) {
            return Err(self.tech_fail(now, &tech, "bloccato"));
        }
        if !self.assoc.allowed(&tech.subject, &machine.organization) {
            return Err(self.tech_fail(now, &tech, "non autorizzato"));
        }
        let room = self.live_connect_room(&machine.subject);
        if room.is_some_and(|(_, n)| n >= ters_industry_proto::MAX_CONNECT_TECHS) {
            return Err(self.tech_fail(now, &tech, "stanza piena"));
        }
        if self
            .codes
            .attach_second(&first_part, &tech.subject, second_part.clone(), now)
            .is_err()
            || self
                .codes
                .start_consent(&first_part, &tech.subject, now)
                .is_err()
        {
            return Err(self.tech_fail(now, &tech, "stato"));
        }
        let answer_by = now + DECISION_TIMEOUT;
        self.requests.insert(
            offer.session_id,
            Request {
                view: RequestView {
                    id: offer.session_id,
                    technician: tech.subject.clone(),
                    technician_org: tech.organization.clone(),
                    requested: offer.requested,
                    answer_by,
                },
                machine: machine.subject.clone(),
                state: RequestState::Pending,
                expires: now + SESSION_LIVE,
                accepted_at: None,
                joined: [false, false],
                closed: false,
                machine_serial: machine.serial,
                machine_until: machine.not_after,
                tech_serial: tech.serial,
                tech_until: tech.not_after,
                last_pulse: None,
                pulse_machine: None,
                pulse_tech: None,
                room: room.map(|(id, _)| id),
            },
        );
        self.connects.insert(
            offer.session_id,
            LiveConnect {
                session_id: offer.session_id,
                first: first_part,
                second: second_part,
                machine: machine.subject.clone(),
                technician: tech.subject.clone(),
                technician_org: tech.organization.clone(),
                tech_cert: offer.cert.to_vec(),
                tech_ephemeral: offer.ephemeral,
                tech_nonce: *offer.nonce,
                tech_hw_sig: offer.hw_sig.to_vec(),
                tech_install_id: offer.install_id.to_string(),
                tech_key_serial: tech.key_serial.clone(),
                requested: offer.requested,
                answer_by,
                state: WaitState::Pending,
                grant: None,
                profile: None,
                customer_cert: Vec::new(),
                customer_ephemeral: [0; 32],
                customer_nonce: [0; 32],
                customer_hw_sig: Vec::new(),
                customer_install_id: String::new(),
                customer_key_serial: String::new(),
            },
        );
        self.record(
            now,
            format!(
                "richiesta di collegamento: {} verso {}",
                tech.subject, machine.subject
            ),
        );
        Ok(offer.session_id)
    }

    /// Richiesta in attesa per la macchina, con i dati da verificare da sola.
    pub fn pending_connect(
        &mut self,
        token: &Id,
        now: u64,
    ) -> Result<Option<PendingConnectView>, BrokerError> {
        self.expire_connects(now);
        let machine = self.who(token, CertKind::Machine, now)?;
        self.recheck(&machine, now)?;
        Ok(self
            .connects
            .values()
            .find(|c| {
                c.machine == machine.subject && c.state == WaitState::Pending && now <= c.answer_by
            })
            .map(|c| PendingConnectView {
                session_id: c.session_id,
                first: SecretCode(c.first.as_normalized().to_string()),
                second: SecretCode(c.second.as_normalized().to_string()),
                cert: c.tech_cert.clone(),
                ephemeral: c.tech_ephemeral,
                nonce: c.tech_nonce,
                hw_sig: c.tech_hw_sig.clone(),
                install_id: c.tech_install_id.clone(),
                key_serial: c.tech_key_serial.clone(),
                technician: c.technician.clone(),
                technician_org: c.technician_org.clone(),
                answer_by: c.answer_by,
                requested: c.requested,
            }))
    }

    /// Consenso o rifiuto del cliente. Se consente, il codice si brucia e il
    /// relay può aprire il canale.
    pub fn consent_response(
        &mut self,
        offer: ConsentOffer<'_>,
        now: u64,
    ) -> Result<ConnectWait, BrokerError> {
        self.expire_connects(now);
        if offer.accept && !self.disco_ok() {
            return self.fail(now, "consenso", BrokerError::AuditUnavailable);
        }
        let machine = match self.who(offer.token, CertKind::Machine, now) {
            Ok(b) => b,
            Err(e) => return self.fail(now, "consenso", e),
        };
        if let Err(e) = self.recheck(&machine, now) {
            return self.fail(now, "consenso", e);
        }
        if self.blocked(&machine.subject) {
            return self.fail(now, "consenso", BrokerError::Blocked);
        }
        let cert = Certificate::from_bytes(offer.cert).map_err(|_| BrokerError::InvalidCode)?;
        let presented = self
            .verify_cert(&cert, machine.kind, now)
            .map_err(|_| BrokerError::InvalidCode)?;
        if presented.public_key != machine.public_key
            || (machine.kind == CertKind::Machine && presented.subject != machine.subject)
            || (machine.kind == CertKind::Master && presented.organization != machine.organization)
        {
            return self.fail(now, "consenso", BrokerError::InvalidCode);
        }
        let Some(live) = self.connects.get(&offer.session_id).cloned() else {
            return self.fail(now, "consenso", BrokerError::UnknownRequest);
        };
        if live.machine != machine.subject {
            return self.fail(now, "consenso", BrokerError::DecisionMismatch);
        }
        if live.state != WaitState::Pending || now > live.answer_by {
            return self.fail(now, "consenso", BrokerError::UnknownRequest);
        }
        let session = hex(&offer.session_id);
        let mut fields = vec![
            if offer.accept { "1".into() } else { "0".into() },
            hex(&live.tech_ephemeral),
            hex(&offer.ephemeral),
            hex(&sha256(offer.cert)),
        ];
        fields.extend(offer.grant.fields());
        if let Err(e) = self.verify_connect_fields(
            offer.token,
            &machine,
            ConnectRole::Customer,
            "ConsentResponse",
            &session,
            &fields,
            offer.install_id,
            offer.nonce,
            offer.hw_sig,
            offer.install_sig,
            now,
        ) {
            return self.fail(now, "consenso", e);
        }
        if offer.accept {
            if let Some(req) = self.requests.get(&offer.session_id)
                && let Err(e) = self.can_open(req)
            {
                self.finish_connect(&offer.session_id, WaitState::Rejected, now, true);
                return self.fail(now, "consenso", e);
            }
            if self
                .codes
                .consume(&live.first, &live.second, &live.technician, now)
                .is_err()
            {
                return self.fail(now, "consenso", BrokerError::InvalidCode);
            }
            self.code_owners.remove(live.first.as_normalized());
            let profile = offer.grant.profile();
            if !profile.is_within(&live.requested) {
                return self.fail(now, "consenso", BrokerError::DecisionMismatch);
            }
            if let Some(r) = self.requests.get_mut(&offer.session_id) {
                r.state = RequestState::Accepted {
                    profile,
                    language: "en".into(),
                };
                r.accepted_at = Some(now);
                r.expires = r.expires.max(now + SESSION_LIVE);
            }
            self.accepted.insert(
                offer.session_id,
                AcceptedSession {
                    machine: live.machine.clone(),
                    technician: live.technician.clone(),
                    at: now,
                    stored: [false; 2],
                },
            );
            self.note_assistance_start(offer.session_id, &live.machine, &live.technician, now);
            if let Some(c) = self.connects.get_mut(&offer.session_id) {
                c.state = WaitState::Accepted;
                c.grant = Some(offer.grant);
                c.profile = Some(profile);
                c.customer_cert = offer.cert.to_vec();
                c.customer_ephemeral = offer.ephemeral;
                c.customer_nonce = *offer.nonce;
                c.customer_hw_sig = offer.hw_sig.to_vec();
                c.customer_install_id = offer.install_id.to_string();
                c.customer_key_serial = machine.key_serial.clone();
            }
            let cliente = if machine.organization.is_empty() {
                machine.customers.first().cloned().unwrap_or_default()
            } else {
                machine.organization.clone()
            };
            self.record(
                now,
                format!(
                    "consenso dato cliente={cliente} tecnico={} macchina={} ({})",
                    live.technician,
                    machine.subject,
                    profile.describe()
                ),
            );
            self.on_accepted(&offer.session_id, now);
            if self.persist().is_err() || !self.disco_ok() {
                self.shut(&offer.session_id, now);
                return self.fail(now, "consenso", BrokerError::AuditUnavailable);
            }
            Ok(self.wait_of(&offer.session_id))
        } else {
            let _ = self.codes.revoke(&live.first, now);
            self.code_owners.remove(live.first.as_normalized());
            if let Some(r) = self.requests.get_mut(&offer.session_id) {
                r.state = RequestState::Rejected;
            }
            if let Some(c) = self.connects.get_mut(&offer.session_id) {
                c.state = WaitState::Rejected;
            }
            self.record(
                now,
                format!("{} ha RIFIUTATO {}", machine.subject, live.technician),
            );
            Ok(ConnectWait::Rejected)
        }
    }

    /// Il tecnico annulla la propria richiesta.
    /// Se Consenti e Annulla arrivano insieme, vince l'annullamento:
    /// un consenso già dato si chiude finché il tecnico non è entrato.
    /// In attesa il codice del cliente non si brucia: una richiesta nuova può usarlo.
    pub fn connect_cancel(
        &mut self,
        token: &Id,
        session_id: &Id,
        now: u64,
    ) -> Result<(), BrokerError> {
        self.expire_connects(now);
        let tech = self.tech(token, now)?;
        let Some(live) = self.connects.get(session_id).cloned() else {
            return Err(BrokerError::UnknownRequest);
        };
        if live.technician != tech.subject {
            return Err(BrokerError::UnknownRequest);
        }
        match live.state {
            WaitState::Pending => {
                if let Some(c) = self.connects.get_mut(session_id) {
                    c.state = WaitState::Rejected;
                }
                if let Some(r) = self.requests.get_mut(session_id) {
                    r.state = RequestState::Rejected;
                }
                let _ = self
                    .codes
                    .cancel_reserve(&live.first, &live.technician, now);
            }
            WaitState::Accepted => {
                let joined_tech = self
                    .requests
                    .get(session_id)
                    .is_some_and(|r| r.joined[1] || r.closed);
                if joined_tech {
                    return Err(BrokerError::UnknownRequest);
                }
                if let Some(c) = self.connects.get_mut(session_id) {
                    c.state = WaitState::Rejected;
                }
                if let Some(r) = self.requests.get_mut(session_id) {
                    r.state = RequestState::Rejected;
                    r.closed = true;
                }
                self.accepted.remove(session_id);
                self.note_assistance_end(session_id, now);
            }
            WaitState::Rejected | WaitState::TimedOut => {
                return Err(BrokerError::UnknownRequest);
            }
        }
        self.record(
            now,
            format!("richiesta di collegamento annullata da {}", tech.subject),
        );
        Ok(())
    }

    /// Chiude l'attesa del nuovo collegamento quando un capo chiude la sessione.
    pub(crate) fn close_connect_wait(&mut self, session_id: &Id) {
        if let Some(c) = self.connects.get_mut(session_id)
            && c.state == WaitState::Accepted
        {
            c.state = WaitState::Rejected;
        }
    }

    /// Esito visto dal tecnico.
    pub fn connect_state(
        &mut self,
        token: &Id,
        session_id: &Id,
        now: u64,
    ) -> Result<ConnectWait, BrokerError> {
        self.expire_connects(now);
        let tech = self.tech(token, now)?;
        let Some(live) = self.connects.get(session_id) else {
            return Err(BrokerError::UnknownRequest);
        };
        if live.technician != tech.subject {
            return Err(BrokerError::UnknownRequest);
        }
        Ok(self.wait_of(session_id))
    }

    /// Toglie le richieste scadute. Il codice torna disponibile, senza allungare l'ora.
    pub(crate) fn expire_connects(&mut self, now: u64) {
        self.codes.release_stale(now);
        let due: Vec<Id> = self
            .connects
            .iter()
            .filter(|(_, c)| c.state == WaitState::Pending && now > c.answer_by)
            .map(|(id, _)| *id)
            .collect();
        for id in due {
            if let Some(c) = self.connects.get_mut(&id) {
                c.state = WaitState::TimedOut;
            }
            if let Some(r) = self.requests.get_mut(&id)
                && r.state == RequestState::Pending
            {
                r.state = RequestState::TimedOut;
            }
            self.record(
                now,
                "nessuna risposta entro 2 minuti: collegamento annullato",
            );
        }
        self.connects.retain(|_, c| {
            c.state == WaitState::Pending
                || c.state == WaitState::Accepted
                || now <= c.answer_by + SESSION_LIVE
        });
    }

    fn wait_of(&self, session_id: &Id) -> ConnectWait {
        let Some(c) = self.connects.get(session_id) else {
            return ConnectWait::TimedOut;
        };
        match c.state {
            WaitState::Pending => ConnectWait::Pending,
            WaitState::Rejected => ConnectWait::Rejected,
            WaitState::TimedOut => ConnectWait::TimedOut,
            WaitState::Accepted => ConnectWait::Accepted {
                grant: c.grant.unwrap_or(ConsentGrant::VIEW_ONLY),
                profile: c.profile.unwrap_or(Profile::VIEW_ONLY),
                cert: c.customer_cert.clone(),
                ephemeral: c.customer_ephemeral,
                nonce: c.customer_nonce,
                hw_sig: c.customer_hw_sig.clone(),
                install_id: c.customer_install_id.clone(),
                key_serial: c.customer_key_serial.clone(),
                machine: c.machine.clone(),
            },
        }
    }

    fn finish_connect(&mut self, session_id: &Id, state: WaitState, now: u64, revoke: bool) {
        if let Some(c) = self.connects.get(session_id).cloned() {
            if revoke {
                let _ = self.codes.revoke(&c.first, now);
                self.code_owners.remove(c.first.as_normalized());
            }
            if let Some(live) = self.connects.get_mut(session_id) {
                live.state = state;
            }
        }
        if let Some(r) = self.requests.get_mut(session_id) {
            r.state = match state {
                WaitState::Rejected => RequestState::Rejected,
                WaitState::TimedOut => RequestState::TimedOut,
                _ => r.state.clone(),
            };
        }
    }

    fn machine_for_connect(&self, first: &CodePart) -> Option<ters_industry_proto::CertBody> {
        self.codes.get(first)?;
        self.code_owners
            .get(first.as_normalized())
            .and_then(|subject| self.macchina_cert(subject).and_then(|c| c.peek().ok()))
    }
}

/// Campi firmati di `ConnectRequest`.
pub fn connect_fields(
    first: &SecretCode,
    second: &SecretCode,
    cert: &[u8],
    ephemeral: &[u8; 32],
    requested: Profile,
) -> Vec<String> {
    vec![
        first.0.clone(),
        second.0.clone(),
        hex(&sha256(cert)),
        hex(ephemeral),
        requested.claim_field(),
    ]
}

/// Campi firmati di `ConsentResponse`.
pub fn consent_fields(
    accept: bool,
    tech_ephemeral: &[u8; 32],
    ephemeral: &[u8; 32],
    cert: &[u8],
    grant: ConsentGrant,
) -> Vec<String> {
    let mut fields = vec![
        if accept { "1".into() } else { "0".into() },
        hex(tech_ephemeral),
        hex(ephemeral),
        hex(&sha256(cert)),
    ];
    fields.extend(grant.fields());
    fields
}

/// Mappa vuota, usata all'avvio del centralino.
pub(crate) fn empty_connects() -> HashMap<Id, LiveConnect> {
    HashMap::new()
}
