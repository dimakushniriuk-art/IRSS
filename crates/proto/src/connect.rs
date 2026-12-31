//! Codice monouso del nuovo collegamento, stati e firme di identità.
//!
//! Il codice non autorizza da solo e non entra mai in una chiave di cifratura.
//! Resta in memoria: `Debug` non ne stampa il valore.

use crate::ProtoError;
use crate::cert::{CertKind, Certificate, RevocationList, TrustAnchor};
use std::collections::HashMap;
use ters_industry_core_crypto::{Domain, PublicKey, Signer, random_bytes};
use zeroize::{Zeroize, Zeroizing};

/// Alfabeto senza 0, 1, I e O.
pub const ALPHABET: &[u8; 32] = b"23456789ABCDEFGHJKLMNPQRSTUVWXYZ";

/// Durata del codice: 1 ora.
pub const CODE_TTL_SECS: u64 = 3_600;
/// Prenotazione del tecnico e attesa del consenso.
pub const RESERVE_SECS: u64 = 120;
/// Validità di una sfida del server.
pub const CHALLENGE_SECS: u64 = 60;

/// Lunghezza e tempi del codice. I valori iniziali sono quelli della specifica.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CodePolicy {
    /// Caratteri di ogni parte: 6 oppure 8.
    pub part_len: usize,
    /// Durata massima dalla registrazione.
    pub ttl_secs: u64,
    /// Durata della prenotazione.
    pub reserve_secs: u64,
}

impl Default for CodePolicy {
    fn default() -> Self {
        Self {
            part_len: 8,
            ttl_secs: CODE_TTL_SECS,
            reserve_secs: RESERVE_SECS,
        }
    }
}

impl CodePolicy {
    /// Rifiuta lunghezze diverse da 6 e 8.
    pub fn check(self) -> Result<Self, ConnectError> {
        if self.part_len == 6 || self.part_len == 8 {
            Ok(self)
        } else {
            Err(ConnectError::BadLength)
        }
    }
}

/// Errori del codice e dell'identità. Al tecnico si mostra sempre lo stesso testo.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ConnectError {
    /// Lunghezza non ammessa.
    #[error("code length must be 6 or 8")]
    BadLength,
    /// Carattere fuori alfabeto o forma non valida.
    #[error("invalid code")]
    Invalid,
    /// Generatore casuale non disponibile.
    #[error("system random generator unavailable")]
    Random,
    /// Codice già presente in memoria.
    #[error("code already registered")]
    Duplicate,
    /// Transizione di stato non ammessa.
    #[error("invalid code state")]
    BadState,
    /// Tecnico diverso da quello che ha prenotato.
    #[error("code reserved for another technician")]
    WrongTech,
    /// Certificato, ruolo o firma non validi.
    #[error("identity rejected")]
    Identity,
    /// Sfida scaduta o già usata.
    #[error("challenge expired or already used")]
    Challenge,
}

/// Byte segreti che si azzerano e non si stampano.
#[derive(Clone)]
pub struct SecretBytes(Vec<u8>);

impl Drop for SecretBytes {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

impl SecretBytes {
    /// Conserva una copia dei byte.
    pub fn new(bytes: impl Into<Vec<u8>>) -> Self {
        Self(bytes.into())
    }

    /// Accesso interno. Non usare per log o Debug.
    pub fn expose(&self) -> &[u8] {
        &self.0
    }
}

impl std::fmt::Debug for SecretBytes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SecretBytes(..)")
    }
}

impl PartialEq for SecretBytes {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}
impl Eq for SecretBytes {}

/// Una parte del codice (cliente o tecnico).
#[derive(Clone)]
pub struct CodePart {
    chars: String,
}

impl Drop for CodePart {
    fn drop(&mut self) {
        self.chars.zeroize();
    }
}

impl CodePart {
    /// Crea una parte casuale con il generatore del sistema, senza distorsione.
    pub fn generate(policy: CodePolicy) -> Result<Self, ConnectError> {
        let policy = policy.check()?;
        let mut chars = String::with_capacity(policy.part_len);
        let mut buf = Zeroizing::new([0u8; 32]);
        while chars.len() < policy.part_len {
            random_bytes(buf.as_mut()).map_err(|_| ConnectError::Random)?;
            for b in buf.iter() {
                if chars.len() == policy.part_len {
                    break;
                }
                chars.push(ALPHABET[(b & 31) as usize] as char);
            }
        }
        Ok(Self { chars })
    }

    /// Legge una parte scritta a mano: minuscole, spazi e trattini sono ammessi.
    pub fn parse(input: &str, policy: CodePolicy) -> Result<Self, ConnectError> {
        let policy = policy.check()?;
        let mut chars = String::with_capacity(policy.part_len);
        for c in input.chars() {
            if c == '-' || c.is_whitespace() {
                continue;
            }
            let up = c.to_ascii_uppercase();
            if !ALPHABET.contains(&(up as u8)) {
                return Err(ConnectError::Invalid);
            }
            chars.push(up);
        }
        if chars.len() != policy.part_len {
            return Err(ConnectError::Invalid);
        }
        Ok(Self { chars })
    }

    /// Forma da mostrare: gruppi di 4, per esempio `K7M4-X9PR`.
    pub fn grouped(&self) -> String {
        let s = &self.chars;
        if s.len() == 8 {
            format!("{}-{}", &s[..4], &s[4..])
        } else if s.len() == 6 {
            format!("{}-{}", &s[..3], &s[3..])
        } else {
            s.clone()
        }
    }

    /// Valore normalizzato, solo per il confronto in memoria.
    pub fn as_normalized(&self) -> &str {
        &self.chars
    }
}

impl std::fmt::Debug for CodePart {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CodePart(..)")
    }
}

impl PartialEq for CodePart {
    fn eq(&self, other: &Self) -> bool {
        self.chars == other.chars
    }
}
impl Eq for CodePart {}

/// Ruolo sul collegamento.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectRole {
    /// PC della macchina.
    Customer,
    /// PC del tecnico.
    Technician,
}

impl ConnectRole {
    /// Tipo di certificato atteso.
    pub fn cert_kind(self) -> CertKind {
        match self {
            Self::Customer => CertKind::Machine,
            Self::Technician => CertKind::Technician,
        }
    }
}

/// Stati del codice sul server. `Consumed`, `Expired` e `Revoked` cancellano il record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeState {
    /// Registrato dal cliente, in attesa di un tecnico.
    Registered,
    /// Preso da un tecnico, in attesa del consenso.
    Reserved,
}

/// Record in RAM. Non si serializza su disco.
#[derive(Debug, Clone)]
pub struct CodeRecord {
    /// Prima parte.
    pub first: CodePart,
    /// Seconda parte, presente dopo la prenotazione.
    pub second: Option<CodePart>,
    /// Stato vivo.
    pub state: CodeState,
    /// Scadenza assoluta (orologio del server).
    pub expires_at: u64,
    /// Fine della prenotazione, se riservato.
    pub reserved_until: Option<u64>,
    /// Tecnico che ha prenotato.
    pub technician: Option<String>,
    /// Vero se i 2 minuti del consenso sono già partiti.
    pub consent_window_started: bool,
}

/// Archivio in sola memoria. Un riavvio lo svuota.
#[derive(Debug, Default)]
pub struct CodeBook {
    policy: CodePolicy,
    live: HashMap<String, CodeRecord>,
}

impl CodeBook {
    /// Nuovo archivio con la politica data.
    pub fn new(policy: CodePolicy) -> Result<Self, ConnectError> {
        Ok(Self {
            policy: policy.check()?,
            live: HashMap::new(),
        })
    }

    /// Politica in uso.
    pub fn policy(&self) -> CodePolicy {
        self.policy
    }

    /// Toglie i codici scaduti. Restituisce quanti ne ha cancellati.
    pub fn expire_due(&mut self, now: u64) -> usize {
        let before = self.live.len();
        self.live.retain(|_, r| now < r.expires_at);
        before - self.live.len()
    }

    /// Registra la prima parte. Se è già in uso, il chiamante ne crea un'altra.
    pub fn register(&mut self, first: CodePart, now: u64) -> Result<(), ConnectError> {
        self.expire_due(now);
        let key = first.as_normalized().to_string();
        if self.live.contains_key(&key) {
            return Err(ConnectError::Duplicate);
        }
        self.live.insert(
            key,
            CodeRecord {
                first,
                second: None,
                state: CodeState::Registered,
                expires_at: now.saturating_add(self.policy.ttl_secs),
                reserved_until: None,
                technician: None,
                consent_window_started: false,
            },
        );
        Ok(())
    }

    /// Il tecnico inserisce la prima parte: passa a Reserved.
    /// La seconda parte può arrivare dopo, quando preme Collegati.
    pub fn reserve(
        &mut self,
        first: &CodePart,
        technician: &str,
        second: CodePart,
        now: u64,
    ) -> Result<CodeRecord, ConnectError> {
        self.reserve_lookup(first, technician, now)?;
        self.attach_second(first, technician, second, now)
    }

    /// Prenota la prima parte, senza ancora la seconda.
    pub fn reserve_lookup(
        &mut self,
        first: &CodePart,
        technician: &str,
        now: u64,
    ) -> Result<CodeRecord, ConnectError> {
        self.expire_due(now);
        let rec = self
            .live
            .get_mut(first.as_normalized())
            .ok_or(ConnectError::Invalid)?;
        if rec.state != CodeState::Registered {
            return Err(ConnectError::BadState);
        }
        rec.state = CodeState::Reserved;
        rec.second = None;
        rec.technician = Some(technician.to_string());
        rec.reserved_until = Some(
            now.saturating_add(self.policy.reserve_secs)
                .min(rec.expires_at),
        );
        rec.consent_window_started = false;
        Ok(rec.clone())
    }

    /// Il tecnico consegna la seconda parte, prima di Collegati.
    pub fn attach_second(
        &mut self,
        first: &CodePart,
        technician: &str,
        second: CodePart,
        now: u64,
    ) -> Result<CodeRecord, ConnectError> {
        self.release_stale(now);
        let rec = self
            .live
            .get_mut(first.as_normalized())
            .ok_or(ConnectError::Invalid)?;
        if rec.state != CodeState::Reserved {
            return Err(ConnectError::BadState);
        }
        if rec.technician.as_deref() != Some(technician) {
            return Err(ConnectError::WrongTech);
        }
        if rec.second.is_some() {
            return Err(ConnectError::BadState);
        }
        rec.second = Some(second);
        Ok(rec.clone())
    }

    /// Il tecnico preme Collegati: i 2 minuti ripartono una sola volta.
    pub fn start_consent(
        &mut self,
        first: &CodePart,
        technician: &str,
        now: u64,
    ) -> Result<(), ConnectError> {
        self.release_stale(now);
        let rec = self
            .live
            .get_mut(first.as_normalized())
            .ok_or(ConnectError::Invalid)?;
        if rec.state != CodeState::Reserved {
            return Err(ConnectError::BadState);
        }
        if rec.technician.as_deref() != Some(technician) {
            return Err(ConnectError::WrongTech);
        }
        if rec.consent_window_started {
            return Err(ConnectError::BadState);
        }
        rec.consent_window_started = true;
        rec.reserved_until = Some(
            now.saturating_add(self.policy.reserve_secs)
                .min(rec.expires_at),
        );
        Ok(())
    }

    /// Prenotazione scaduta: torna Registered, senza allungare l'ora.
    pub fn release_stale(&mut self, now: u64) {
        self.expire_due(now);
        for rec in self.live.values_mut() {
            if rec.state == CodeState::Reserved
                && rec.reserved_until.is_some_and(|until| now >= until)
            {
                rec.state = CodeState::Registered;
                rec.second = None;
                rec.technician = None;
                rec.reserved_until = None;
                rec.consent_window_started = false;
            }
        }
    }

    /// Il tecnico annulla: torna Registered.
    pub fn cancel_reserve(
        &mut self,
        first: &CodePart,
        technician: &str,
        now: u64,
    ) -> Result<(), ConnectError> {
        self.release_stale(now);
        let rec = self
            .live
            .get_mut(first.as_normalized())
            .ok_or(ConnectError::Invalid)?;
        if rec.state != CodeState::Reserved {
            return Err(ConnectError::BadState);
        }
        if rec.technician.as_deref() != Some(technician) {
            return Err(ConnectError::WrongTech);
        }
        rec.state = CodeState::Registered;
        rec.second = None;
        rec.technician = None;
        rec.reserved_until = None;
        rec.consent_window_started = false;
        Ok(())
    }

    /// Consenso del cliente: cancella il codice. Un secondo tentativo fallisce.
    pub fn consume(
        &mut self,
        first: &CodePart,
        second: &CodePart,
        technician: &str,
        now: u64,
    ) -> Result<(), ConnectError> {
        self.release_stale(now);
        let key = first.as_normalized().to_string();
        let rec = self.live.get(&key).ok_or(ConnectError::Invalid)?;
        if rec.state != CodeState::Reserved {
            return Err(ConnectError::BadState);
        }
        if rec.technician.as_deref() != Some(technician) {
            return Err(ConnectError::WrongTech);
        }
        if rec.second.as_ref() != Some(second) {
            return Err(ConnectError::Invalid);
        }
        self.live.remove(&key);
        Ok(())
    }

    /// Rifiuto, chiave tolta o programma chiuso: cancella il codice.
    pub fn revoke(&mut self, first: &CodePart, now: u64) -> Result<(), ConnectError> {
        self.expire_due(now);
        self.live
            .remove(first.as_normalized())
            .map(|_| ())
            .ok_or(ConnectError::Invalid)
    }

    /// Record vivo, se c'è.
    pub fn get(&self, first: &CodePart) -> Option<&CodeRecord> {
        self.live.get(first.as_normalized())
    }

    /// Quanti codici sono ancora in memoria.
    pub fn len(&self) -> usize {
        self.live.len()
    }

    /// Vero se non resta nessun codice.
    pub fn is_empty(&self) -> bool {
        self.live.is_empty()
    }
}

/// Nome del messaggio con cui un PC chiede di essere approvato.
pub const ASK_INSTALL: &str = "AskInstall";

/// Codice del PC, uguale sul PC e nella finestra del server: l'IT li confronta.
pub fn codice_pc(install_key: &[u8]) -> String {
    let h = ters_industry_core_crypto::sha256(install_key);
    h.iter()
        .take(6)
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .chunks(2)
        .map(<[String]>::concat)
        .collect::<Vec<_>>()
        .join("-")
}

/// Messaggio firmato per il collegamento. Codifica deterministica: campi in ordine fisso.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectClaim {
    /// Nome del messaggio.
    pub message: String,
    /// Versione.
    pub version: u8,
    /// Ruolo di chi firma.
    pub role: ConnectRole,
    /// Seriale della chiave.
    pub key_serial: String,
    /// Identificativo dell'installazione.
    pub install_id: String,
    /// Identificativo di sessione o di richiesta.
    pub session: String,
    /// Numero casuale del server.
    pub nonce: [u8; 32],
    /// Campi aggiuntivi, già in ordine.
    pub fields: Vec<String>,
}

impl ConnectClaim {
    /// Byte da firmare. Stesso input, stessi byte.
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        push_str(&mut out, &self.message);
        out.push(self.version);
        out.push(match self.role {
            ConnectRole::Customer => 1,
            ConnectRole::Technician => 2,
        });
        push_str(&mut out, &self.key_serial);
        push_str(&mut out, &self.install_id);
        push_str(&mut out, &self.session);
        out.extend_from_slice(&self.nonce);
        out.extend_from_slice(&(self.fields.len() as u16).to_be_bytes());
        for f in &self.fields {
            push_str(&mut out, f);
        }
        out
    }

    /// Firma nel dominio `Connect`.
    pub fn sign(&self, key: &dyn Signer) -> Result<Vec<u8>, ProtoError> {
        Ok(key.sign(Domain::Connect, &self.encode())?)
    }

    /// Verifica la firma.
    pub fn verify(&self, key: &PublicKey, sig: &[u8]) -> Result<(), ProtoError> {
        Ok(key.verify(Domain::Connect, &self.encode(), sig)?)
    }

    /// Verifica la firma di presenza (consenso automatico dei tecnici successivi).
    pub fn verify_presence(&self, key: &PublicKey, sig: &[u8]) -> Result<(), ProtoError> {
        Ok(key.verify(Domain::PresenceChallenge, &self.encode(), sig)?)
    }
}

fn push_str(out: &mut Vec<u8>, s: &str) {
    let b = s.as_bytes();
    out.extend_from_slice(&(b.len() as u16).to_be_bytes());
    out.extend_from_slice(b);
}

/// Consenso del cliente: completo, oppure parziale.
///
/// Il video è sempre concesso e non è una scelta. Mouse e tastiera restano
/// distinti: la macchina lascia passare solo il dispositivo concesso.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ConsentGrant {
    /// Accesso completo: mouse, tastiera e file.
    pub complete: bool,
    /// Mouse, se il consenso è parziale.
    pub mouse: bool,
    /// Tastiera, se il consenso è parziale.
    pub keyboard: bool,
    /// Trasferimento file, se il consenso è parziale.
    pub files: bool,
}

impl ConsentGrant {
    /// Accesso completo.
    pub const COMPLETE: Self = Self {
        complete: true,
        mouse: true,
        keyboard: true,
        files: true,
    };

    /// Solo video.
    pub const VIEW_ONLY: Self = Self {
        complete: false,
        mouse: false,
        keyboard: false,
        files: false,
    };

    /// Profilo della sessione già esistente.
    pub fn profile(self) -> crate::session::Profile {
        if self.complete {
            crate::session::Profile::FULL
        } else {
            crate::session::Profile {
                view: true,
                control: self.mouse || self.keyboard,
                files: self.files,
            }
        }
    }

    /// Mouse e tastiera concessi. Il consenso completo li include entrambi.
    pub fn devices(self) -> (bool, bool) {
        if self.complete {
            (true, true)
        } else {
            (self.mouse, self.keyboard)
        }
    }

    /// Consenso ricavato dal profilo del vecchio collegamento, dove mouse e
    /// tastiera viaggiano ancora insieme.
    pub fn from_profile(profile: crate::session::Profile) -> Self {
        if profile.control && profile.files {
            Self::COMPLETE
        } else {
            Self {
                complete: false,
                mouse: profile.control,
                keyboard: profile.control,
                files: profile.files,
            }
        }
    }

    /// Campi firmati, in ordine fisso.
    pub fn fields(self) -> [String; 4] {
        [
            bit(self.complete),
            bit(self.mouse),
            bit(self.keyboard),
            bit(self.files),
        ]
    }
}

fn bit(v: bool) -> String {
    if v { "1".into() } else { "0".into() }
}

/// Dati del controllo locale di identità.
pub struct LocalCheck<'a> {
    /// Certificato da verificare.
    pub cert: &'a Certificate,
    /// Chiave madre pubblica.
    pub anchor: &'a TrustAnchor,
    /// Ruolo atteso.
    pub role: ConnectRole,
    /// Elenco di revoca.
    pub crl: &'a RevocationList,
    /// Ora del controllo.
    pub now: u64,
    /// Sfida casuale.
    pub challenge: &'a [u8],
    /// Firma della sfida.
    pub signature: &'a [u8],
    /// Chiave pubblica dichiarata dal dispositivo.
    pub public: &'a PublicKey,
}

/// Controllo locale: certificato, ruolo, sfida firmata dalla chiave.
pub fn local_challenge_ok(check: LocalCheck<'_>) -> Result<(), ConnectError> {
    let LocalCheck {
        cert,
        anchor,
        role,
        crl,
        now,
        challenge,
        signature,
        public,
    } = check;
    let peeked = cert.peek().map_err(|_| ConnectError::Identity)?;
    let kind = if role == ConnectRole::Customer && peeked.kind.opens_machine() {
        peeked.kind
    } else {
        role.cert_kind()
    };
    let body = cert
        .verify(anchor, kind, crl, now)
        .map_err(|_| ConnectError::Identity)?;
    let expected = Certificate::subject_key(&body).map_err(|_| ConnectError::Identity)?;
    if expected != *public {
        return Err(ConnectError::Identity);
    }
    public
        .verify(Domain::PresenceChallenge, challenge, signature)
        .map_err(|_| ConnectError::Identity)?;
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::FORMAT_VERSION;
    use crate::cert::{CertBody, Env};
    use ters_industry_core_crypto::SoftKey;

    const NOW: u64 = 1_800_000_000;
    const DAY: u64 = 86_400;

    #[test]
    fn genera_e_normalizza() {
        let p = CodePolicy::default();
        let a = CodePart::generate(p).unwrap();
        assert_eq!(a.as_normalized().len(), 8);
        assert!(a.grouped().contains('-'));
        let typed = format!(" {} ", a.grouped().to_lowercase());
        let b = CodePart::parse(&typed, p).unwrap();
        assert_eq!(a, b);
        assert!(CodePart::parse("K7M4-X9P0", p).is_err());
        assert!(CodePart::parse("SHORT", p).is_err());
        let six = CodePolicy { part_len: 6, ..p };
        let c = CodePart::generate(six).unwrap();
        assert_eq!(c.as_normalized().len(), 6);
        assert!(CodePolicy { part_len: 7, ..p }.check().is_err());
    }

    #[test]
    fn debug_non_stampa_il_codice() {
        let a = CodePart::parse("K7M4X9PR", CodePolicy::default()).unwrap();
        let d = format!("{a:?}");
        assert!(!d.contains("K7M4"));
        assert!(!d.contains("X9PR"));
    }

    #[test]
    fn stati_e_scadenza_con_orologio_finto() {
        let mut book = CodeBook::new(CodePolicy::default()).unwrap();
        let first = CodePart::parse("K7M4X9PR", CodePolicy::default()).unwrap();
        book.register(first.clone(), NOW).unwrap();
        assert!(book.register(first.clone(), NOW).is_err());
        let second = CodePart::parse("ABCDEFGH", CodePolicy::default()).unwrap();
        book.reserve(&first, "tech-1", second.clone(), NOW + 10)
            .unwrap();
        assert!(
            book.reserve(&first, "tech-2", second.clone(), NOW + 11)
                .is_err()
        );
        book.start_consent(&first, "tech-1", NOW + 20).unwrap();
        assert!(book.start_consent(&first, "tech-1", NOW + 21).is_err());
        book.consume(&first, &second, "tech-1", NOW + 30).unwrap();
        assert!(book.get(&first).is_none());
        assert!(book.consume(&first, &second, "tech-1", NOW + 31).is_err());

        let again = CodePart::parse("MNPQRSTU", CodePolicy::default()).unwrap();
        book.register(again.clone(), NOW).unwrap();
        book.expire_due(NOW + CODE_TTL_SECS);
        assert!(book.get(&again).is_none());

        let third = CodePart::parse("23456789", CodePolicy::default()).unwrap();
        book.register(third.clone(), NOW).unwrap();
        let s2 = CodePart::parse("HJKLMNPQ", CodePolicy::default()).unwrap();
        book.reserve(&third, "tech-1", s2, NOW).unwrap();
        book.release_stale(NOW + RESERVE_SECS);
        assert_eq!(book.get(&third).unwrap().state, CodeState::Registered);
        book.revoke(&third, NOW + RESERVE_SECS + 1).unwrap();
        assert!(book.get(&third).is_none());
    }

    #[test]
    fn prenotazione_non_allunga_l_ora() {
        let mut book = CodeBook::new(CodePolicy::default()).unwrap();
        let first = CodePart::parse("K7M4X9PR", CodePolicy::default()).unwrap();
        book.register(first.clone(), NOW).unwrap();
        let second = CodePart::parse("ABCDEFGH", CodePolicy::default()).unwrap();
        let rec = book
            .reserve(&first, "tech-1", second, NOW + CODE_TTL_SECS - 30)
            .unwrap();
        assert_eq!(rec.reserved_until, Some(NOW + CODE_TTL_SECS));
        book.expire_due(NOW + CODE_TTL_SECS);
        assert!(book.is_empty());
    }

    fn mondo() -> (SoftKey, TrustAnchor, SoftKey, Certificate, RevocationList) {
        let ca = SoftKey::generate().unwrap();
        let anchor = TrustAnchor::new(Env::Dev, &ca.public_key());
        let cliente = SoftKey::generate().unwrap();
        let body = CertBody {
            v: FORMAT_VERSION,
            env: Env::Dev,
            kind: CertKind::Machine,
            serial: [7; 16],
            subject: "MAC-0001".into(),
            person_id: "prs-mac-0001".into(),
            organization: "Cliente Srl".into(),
            company: String::new(),
            customers: vec![],
            key_serial: "SIM-1".into(),
            public_key: cliente.public_key().to_sec1(),
            not_before: NOW - DAY,
            not_after: NOW + 365 * DAY,
            issuer: [0; 8],
        };
        let cert = Certificate::issue(body, &ca).unwrap();
        let crl = RevocationList::issue(Env::Dev, vec![], NOW - 60, NOW + DAY, &ca).unwrap();
        (ca, anchor, cliente, cert, crl)
    }

    #[test]
    fn identita_locale_e_ruolo() {
        let (_ca, anchor, cliente, cert, crl) = mondo();
        let challenge = [9u8; 32];
        let sig = cliente.sign(Domain::PresenceChallenge, &challenge).unwrap();
        local_challenge_ok(LocalCheck {
            cert: &cert,
            anchor: &anchor,
            role: ConnectRole::Customer,
            crl: &crl,
            now: NOW,
            challenge: &challenge,
            signature: &sig,
            public: &cliente.public_key(),
        })
        .unwrap();
        assert!(
            local_challenge_ok(LocalCheck {
                cert: &cert,
                anchor: &anchor,
                role: ConnectRole::Technician,
                crl: &crl,
                now: NOW,
                challenge: &challenge,
                signature: &sig,
                public: &cliente.public_key(),
            })
            .is_err()
        );
        let other = SoftKey::generate().unwrap();
        assert!(
            local_challenge_ok(LocalCheck {
                cert: &cert,
                anchor: &anchor,
                role: ConnectRole::Customer,
                crl: &crl,
                now: NOW,
                challenge: &challenge,
                signature: &sig,
                public: &other.public_key(),
            })
            .is_err()
        );
    }

    #[test]
    fn firma_collegamento_rifiuta_campo_cambiato() {
        let key = SoftKey::generate().unwrap();
        let claim = ConnectClaim {
            message: "AuthResponse".into(),
            version: 1,
            role: ConnectRole::Customer,
            key_serial: "SIM-1".into(),
            install_id: "inst-1".into(),
            session: "s1".into(),
            nonce: [3u8; 32],
            fields: vec!["MAC-0001".into()],
        };
        let sig = claim.sign(&key).unwrap();
        claim.verify(&key.public_key(), &sig).unwrap();
        let mut other = claim.clone();
        other.fields[0] = "MAC-0002".into();
        assert!(other.verify(&key.public_key(), &sig).is_err());
        assert_eq!(claim.encode(), claim.encode());
    }

    #[test]
    fn consenso_completo_e_parziale() {
        assert_eq!(ConsentGrant::COMPLETE.profile(), crate::Profile::FULL);
        let partial = ConsentGrant {
            complete: false,
            mouse: true,
            keyboard: false,
            files: true,
        };
        let p = partial.profile();
        assert!(p.view && p.control && p.files);
        assert_eq!(
            partial.fields(),
            [
                "0".to_string(),
                "1".to_string(),
                "0".to_string(),
                "1".to_string()
            ]
        );
        assert_eq!(ConsentGrant::VIEW_ONLY.profile(), crate::Profile::VIEW_ONLY);
    }
}
