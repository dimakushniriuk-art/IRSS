//! Nuovo collegamento: codice in RAM, associazioni, limiti di tentativi.
//!
//! Il codice non entra nel registro. Al tecnico si risponde sempre allo stesso modo.

use crate::assoc::AssocBook;
use crate::{Broker, BrokerError, Id};
use ters_industry_core_crypto::PublicKey;
use ters_industry_proto::{CertBody, CertKind, CodePart, ConnectClaim, ConnectRole, SecretCode};

/// Tentativi errati ammessi nella finestra.
pub const MAX_CODE_FAILURES: u32 = 5;
/// Finestra dei tentativi e durata del blocco (secondi).
pub const CODE_LOCK_SECS: u64 = 15 * 60;
/// Messaggio unico verso il tecnico.
pub const INVALID_CODE: &str = "invalid code";

/// Contatore dei tentativi di una chiave tecnico.
#[derive(Debug, Clone)]
pub(crate) struct Attempt {
    pub(crate) window_start: u64,
    pub(crate) failures: u32,
    pub(crate) locked_until: u64,
}

/// Sfida del nuovo collegamento.
#[derive(Debug, Clone)]
pub(crate) struct ConnectNonce {
    token: Id,
    expires: u64,
}

impl Broker {
    /// Carica associazioni e autorizzazioni dal testo del file locale.
    pub fn load_associazioni(&mut self, text: &str) -> Result<(), String> {
        self.assoc = AssocBook::parse(text)?;
        Ok(())
    }

    /// Sfida monouso per RegisterCode / LookupCode / ConnectRequest.
    pub fn connect_challenge(&mut self, token: &Id, now: u64) -> Result<[u8; 32], BrokerError> {
        self.expire_connect(now);
        self.login_cert(token, now)?;
        let mut nonce = [0u8; 32];
        ters_industry_core_crypto::random_bytes(&mut nonce)?;
        self.connect_nonces.insert(
            nonce,
            ConnectNonce {
                token: *token,
                expires: now + ters_industry_proto::connect::CHALLENGE_SECS,
            },
        );
        Ok(nonce)
    }

    /// Il cliente registra la prima parte.
    #[allow(clippy::too_many_arguments)]
    pub fn register_code(
        &mut self,
        token: &Id,
        code: &SecretCode,
        install_id: &str,
        nonce: &[u8; 32],
        hw_sig: &[u8],
        install_sig: &[u8],
        now: u64,
    ) -> Result<u64, BrokerError> {
        self.codes.expire_due(now);
        let body = match self.who(token, CertKind::Machine, now) {
            Ok(b) => b,
            Err(e) => return self.fail(now, "registrazione codice", e),
        };
        if let Err(e) = self.recheck(&body, now) {
            return self.fail(now, "registrazione codice", e);
        }
        if self.blocked(&body.subject) {
            return self.fail(now, "registrazione codice", BrokerError::Blocked);
        }
        if let Err(e) = self.verify_connect(
            token,
            &body,
            ConnectRole::Customer,
            "RegisterCode",
            code.0.as_str(),
            "",
            install_id,
            nonce,
            hw_sig,
            install_sig,
            now,
        ) {
            return self.fail(now, "registrazione codice", e);
        }
        let first = match CodePart::parse(&code.0, self.codes.policy()) {
            Ok(p) => p,
            Err(_) => return self.fail(now, "registrazione codice", BrokerError::InvalidCode),
        };
        match self.codes.register(first.clone(), now) {
            Ok(()) => {
                self.code_owners
                    .insert(first.as_normalized().to_string(), body.subject.clone());
                self.record(now, format!("codice registrato: {}", body.subject));
                Ok(now + self.codes.policy().ttl_secs)
            }
            Err(ters_industry_proto::ConnectError::Duplicate) => {
                self.fail(now, "registrazione codice", BrokerError::CodeDuplicate)
            }
            Err(_) => self.fail(now, "registrazione codice", BrokerError::InvalidCode),
        }
    }

    /// Il tecnico presenta la prima parte: prenota e restituisce cliente e macchina.
    #[allow(clippy::too_many_arguments)]
    pub fn lookup_code(
        &mut self,
        token: &Id,
        code: &SecretCode,
        install_id: &str,
        nonce: &[u8; 32],
        hw_sig: &[u8],
        install_sig: &[u8],
        now: u64,
    ) -> Result<(String, String, u64, bool), BrokerError> {
        self.expire(now);
        self.codes.release_stale(now);
        let tech = match self.tech(token, now) {
            Ok(t) => t,
            Err(e) => return self.fail(now, "lettura codice", e),
        };
        if self.locked_out(&tech.key_serial, now) {
            return self.fail(
                now,
                &format!("lettura di {}", tech.subject),
                BrokerError::TooManyAttempts,
            );
        }
        if let Err(e) = self.recheck(&tech, now) {
            return self.fail(now, &format!("lettura di {}", tech.subject), e);
        }
        if self.blocked(&tech.subject) {
            return Err(self.tech_fail(now, &tech, "bloccato"));
        }
        let checked = self.verify_connect(
            token,
            &tech,
            ConnectRole::Technician,
            "LookupCode",
            code.0.as_str(),
            "",
            install_id,
            nonce,
            hw_sig,
            install_sig,
            now,
        );
        if checked.is_err() {
            return Err(self.tech_fail(now, &tech, "firma"));
        }
        let first = match CodePart::parse(&code.0, self.codes.policy()) {
            Ok(p) => p,
            Err(_) => return Err(self.tech_fail(now, &tech, "forma")),
        };
        let Some(machine) = self.machine_for_code(&first) else {
            return Err(self.tech_fail(now, &tech, "sconosciuto"));
        };
        if self.blocked(&machine.subject) {
            return Err(self.tech_fail(now, &tech, "bloccato"));
        }
        if !self.assoc.allowed(&tech.subject, &machine.organization) {
            return Err(self.tech_fail(now, &tech, "non autorizzato"));
        }
        if self
            .codes
            .reserve_lookup(&first, &tech.subject, now)
            .is_err()
        {
            return Err(self.tech_fail(now, &tech, "stato"));
        }
        self.attempts.remove(&tech.key_serial);
        self.record(
            now,
            format!("codice prenotato: {} per {}", tech.subject, machine.subject),
        );
        let expires = self.codes.get(&first).map(|r| r.expires_at).unwrap_or(now);
        let colleague = self.requests.values().any(|r| {
            r.machine == machine.subject
                && matches!(r.state, crate::RequestState::Accepted { .. })
                && !r.closed
        });
        Ok((machine.organization, machine.subject, expires, colleague))
    }

    pub(crate) fn tech_fail(&mut self, now: u64, tech: &CertBody, why: &str) -> BrokerError {
        self.note_failure(&tech.key_serial, now);
        self.record(now, format!("RIFIUTO codice di {}: {why}", tech.subject));
        BrokerError::InvalidCode
    }

    /// Il tecnico preme Collegati: seconda parte e finestra del consenso.
    #[allow(clippy::too_many_arguments)]
    pub fn connect_code(
        &mut self,
        token: &Id,
        first: &SecretCode,
        second: &SecretCode,
        install_id: &str,
        nonce: &[u8; 32],
        hw_sig: &[u8],
        install_sig: &[u8],
        now: u64,
    ) -> Result<(), BrokerError> {
        self.codes.release_stale(now);
        let tech = match self.tech(token, now) {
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
        if self
            .verify_connect(
                token,
                &tech,
                ConnectRole::Technician,
                "ConnectRequest",
                first.0.as_str(),
                second.0.as_str(),
                install_id,
                nonce,
                hw_sig,
                install_sig,
                now,
            )
            .is_err()
        {
            return Err(self.tech_fail(now, &tech, "firma"));
        }
        let first_part = match CodePart::parse(&first.0, self.codes.policy()) {
            Ok(p) => p,
            Err(_) => return Err(self.tech_fail(now, &tech, "forma")),
        };
        let second_part = match CodePart::parse(&second.0, self.codes.policy()) {
            Ok(p) => p,
            Err(_) => return Err(self.tech_fail(now, &tech, "forma")),
        };
        if self
            .codes
            .attach_second(&first_part, &tech.subject, second_part, now)
            .is_err()
            || self
                .codes
                .start_consent(&first_part, &tech.subject, now)
                .is_err()
        {
            return Err(self.tech_fail(now, &tech, "stato"));
        }
        self.record(now, format!("consenso chiesto da {}", tech.subject));
        Ok(())
    }

    /// Il cliente consente: consumo atomico.
    #[allow(clippy::too_many_arguments)]
    pub fn consume_code(
        &mut self,
        token: &Id,
        first: &SecretCode,
        second: &SecretCode,
        technician: &str,
        install_id: &str,
        nonce: &[u8; 32],
        hw_sig: &[u8],
        install_sig: &[u8],
        now: u64,
    ) -> Result<(), BrokerError> {
        self.codes.release_stale(now);
        let body = match self.who(token, CertKind::Machine, now) {
            Ok(b) => b,
            Err(e) => return self.fail(now, "consumo codice", e),
        };
        if let Err(e) = self.recheck(&body, now) {
            return self.fail(now, "consumo codice", e);
        }
        if self.blocked(&body.subject) {
            return self.fail(now, "consumo codice", BrokerError::Blocked);
        }
        if let Err(e) = self.verify_connect(
            token,
            &body,
            ConnectRole::Customer,
            "ConsumeCode",
            first.0.as_str(),
            second.0.as_str(),
            install_id,
            nonce,
            hw_sig,
            install_sig,
            now,
        ) {
            return self.fail(now, "consumo codice", e);
        }
        let first_part =
            CodePart::parse(&first.0, self.codes.policy()).map_err(|_| BrokerError::InvalidCode)?;
        let second_part = CodePart::parse(&second.0, self.codes.policy())
            .map_err(|_| BrokerError::InvalidCode)?;
        if !self.owns_code(&first_part, &body.subject) {
            return self.fail(now, "consumo codice", BrokerError::InvalidCode);
        }
        let Some(reserved) = self
            .codes
            .get(&first_part)
            .and_then(|r| r.technician.clone())
        else {
            return self.fail(now, "consumo codice", BrokerError::InvalidCode);
        };
        if reserved != technician {
            return self.fail(now, "consumo codice", BrokerError::InvalidCode);
        }
        match self
            .codes
            .consume(&first_part, &second_part, &reserved, now)
        {
            Ok(()) => {
                self.code_owners.remove(first_part.as_normalized());
                self.record(now, format!("codice consumato: {}", body.subject));
                Ok(())
            }
            Err(_) => self.fail(now, "consumo codice", BrokerError::InvalidCode),
        }
    }

    /// Rifiuto, chiave tolta o chiusura: il codice sparisce.
    #[allow(clippy::too_many_arguments)]
    pub fn revoke_code(
        &mut self,
        token: &Id,
        code: &SecretCode,
        install_id: &str,
        nonce: &[u8; 32],
        hw_sig: &[u8],
        install_sig: &[u8],
        now: u64,
    ) -> Result<(), BrokerError> {
        let body = match self.who(token, CertKind::Machine, now) {
            Ok(b) => b,
            Err(e) => return self.fail(now, "revoca codice", e),
        };
        if let Err(e) = self.recheck(&body, now) {
            return self.fail(now, "revoca codice", e);
        }
        if self.blocked(&body.subject) {
            return self.fail(now, "revoca codice", BrokerError::Blocked);
        }
        if let Err(e) = self.verify_connect(
            token,
            &body,
            ConnectRole::Customer,
            "RevokeCode",
            code.0.as_str(),
            "",
            install_id,
            nonce,
            hw_sig,
            install_sig,
            now,
        ) {
            return self.fail(now, "revoca codice", e);
        }
        let first =
            CodePart::parse(&code.0, self.codes.policy()).map_err(|_| BrokerError::InvalidCode)?;
        if !self.owns_code(&first, &body.subject) {
            return self.fail(now, "revoca codice", BrokerError::InvalidCode);
        }
        match self.codes.revoke(&first, now) {
            Ok(()) => {
                self.code_owners.remove(first.as_normalized());
                self.record(now, format!("codice revocato: {}", body.subject));
                Ok(())
            }
            Err(_) => self.fail(now, "revoca codice", BrokerError::InvalidCode),
        }
    }

    /// Codici ancora in RAM. Dopo un riavvio è zero.
    pub fn live_codes(&self) -> usize {
        self.codes.len()
    }

    fn login_cert(&self, token: &Id, now: u64) -> Result<CertBody, BrokerError> {
        self.who(token, CertKind::Machine, now)
            .or_else(|_| self.who(token, CertKind::Technician, now))
    }

    fn expire_connect(&mut self, now: u64) {
        self.connect_nonces.retain(|_, n| n.expires >= now);
        self.codes.expire_due(now);
        self.code_owners.retain(|first, _| {
            CodePart::parse(first, self.codes.policy())
                .ok()
                .is_some_and(|p| self.codes.get(&p).is_some())
        });
    }

    pub(crate) fn locked_out(&self, key_serial: &str, now: u64) -> bool {
        self.attempts
            .get(key_serial)
            .is_some_and(|a| a.locked_until > now)
    }

    pub(crate) fn note_failure(&mut self, key_serial: &str, now: u64) {
        let slot = self
            .attempts
            .entry(key_serial.to_string())
            .or_insert(Attempt {
                window_start: now,
                failures: 0,
                locked_until: 0,
            });
        if now >= slot.window_start + CODE_LOCK_SECS {
            slot.window_start = now;
            slot.failures = 0;
        }
        slot.failures += 1;
        if slot.failures >= MAX_CODE_FAILURES {
            slot.locked_until = now + CODE_LOCK_SECS;
        }
    }

    fn machine_for_code(&self, first: &CodePart) -> Option<CertBody> {
        self.codes.get(first)?;
        self.code_owners
            .get(first.as_normalized())
            .and_then(|subject| self.macchina_cert(subject).and_then(|c| c.peek().ok()))
    }

    fn owns_code(&self, first: &CodePart, machine: &str) -> bool {
        self.code_owners
            .get(first.as_normalized())
            .is_some_and(|owner| owner == machine)
    }

    #[allow(clippy::too_many_arguments)]
    fn verify_connect(
        &mut self,
        token: &Id,
        body: &CertBody,
        role: ConnectRole,
        message: &str,
        first: &str,
        second: &str,
        install_id: &str,
        nonce: &[u8; 32],
        hw_sig: &[u8],
        install_sig: &[u8],
        now: u64,
    ) -> Result<(), BrokerError> {
        self.verify_connect_fields(
            token,
            body,
            role,
            message,
            "",
            &[first.to_string(), second.to_string()],
            install_id,
            nonce,
            hw_sig,
            install_sig,
            now,
        )
    }

    /// Come [`Self::verify_connect`], con sessione e campi aggiuntivi.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn verify_connect_fields(
        &mut self,
        token: &Id,
        body: &CertBody,
        role: ConnectRole,
        message: &str,
        session: &str,
        fields: &[String],
        install_id: &str,
        nonce: &[u8; 32],
        hw_sig: &[u8],
        install_sig: &[u8],
        now: u64,
    ) -> Result<(), BrokerError> {
        self.expire_connect(now);
        let Some(challenge) = self.connect_nonces.remove(nonce) else {
            return Err(BrokerError::BadChallenge);
        };
        if challenge.token != *token || challenge.expires < now {
            return Err(BrokerError::BadChallenge);
        }
        let (role_name, assoc_subject) = match (role, body.kind) {
            (ConnectRole::Customer, CertKind::Master) => ("master", body.organization.as_str()),
            (ConnectRole::Customer, _) => ("macchina", body.subject.as_str()),
            (ConnectRole::Technician, _) => ("tecnico", body.subject.as_str()),
        };
        let Some(assoc) = self
            .assoc
            .find(role_name, assoc_subject, &body.key_serial, install_id)
        else {
            return Err(BrokerError::NotAssociated);
        };
        let claim = ConnectClaim {
            message: message.into(),
            version: 1,
            role,
            key_serial: body.key_serial.clone(),
            install_id: install_id.into(),
            session: session.into(),
            nonce: *nonce,
            fields: fields.to_vec(),
        };
        let hw = PublicKey::from_sec1(&body.public_key).map_err(|_| BrokerError::InvalidCode)?;
        let hw_ok = claim.verify(&hw, hw_sig).is_ok()
            || (message == "ConsentResponse"
                && self.live_connect_room(&body.subject).is_some()
                && claim.verify_presence(&hw, hw_sig).is_ok());
        if !hw_ok {
            return Err(BrokerError::InvalidCode);
        }
        claim
            .verify(&assoc.install_key, install_sig)
            .map_err(|_| BrokerError::InvalidCode)?;
        Ok(())
    }
}
