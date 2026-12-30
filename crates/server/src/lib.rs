//! TERS Industry - logica del centralino.
//!
//! Il centralino mette in contatto tecnico e macchina, ma **non può aprire
//! sessioni da solo**: servono il certificato del tecnico emesso dalla CA, il QR
//! firmato dalla chiave del cliente e la risposta «Accetta» firmata dalla stessa
//! chiave. Il relay fa entrare in una sessione solo i due capi autorizzati qui.
#![forbid(unsafe_code)]

pub mod assoc;
pub mod audit;
pub mod codici;
pub mod collegamento;
pub mod giorno;
pub mod it;
pub mod party;
pub mod pc;
pub mod stato;
pub mod store;
pub mod web;

use audit::AuditLog;
use std::collections::HashMap;
use std::path::Path;
use ters_industry_core_crypto::{Domain, NONCE_LEN, hex, random_nonce};
use ters_industry_proto::{
    ApiRequest, ApiResponse, ApiState, CertBody, CertKind, Certificate, NonceStore, PendingView,
    Profile, ProtoError, RevocationList, SignedDecision, SignedQr, TrustAnchor,
};

/// Validità di una sfida di login (secondi).
pub const LOGIN_CHALLENGE_TTL: u64 = 60;

/// Massimo di sfide di login aperte insieme: oltre, la più vecchia lascia il
/// posto alla nuova. Una raffica anonima non consuma memoria e non chiude fuori
/// chi ha una chiave.
pub const MAX_OPEN_CHALLENGES: usize = 10_000;
/// Validità di un login del tecnico (secondi).
pub const TECH_SESSION_TTL: u64 = 8 * 3600;
/// Validità di una richiesta di sessione sul server (secondi).
pub const REQUEST_TTL: u64 = 5 * 60;
/// Tempo concesso al cliente per rispondere, dopo il quale si rifiuta (secondi).
pub const DECISION_TIMEOUT: u64 = 2 * 60;
/// Tempo per entrare nel relay dopo l'«Accetta» (secondi).
pub const JOIN_WINDOW: u64 = 2 * 60;
/// Finestra usata per tenere login e richieste di una sessione ancora aperta.
/// Non chiude più la sessione per durata.
pub const SESSION_LIVE: u64 = 8 * 3600;
/// Valore storico dell'inattività. Da solo non chiude la sessione.
pub const SESSION_IDLE: u64 = 30 * 60;
/// Se mancano i battiti di entrambi i capi oltre questo tempo, la sessione si chiude.
pub const ABANDON_DEFAULT: u64 = 15 * 60;
/// Il minimo è sopra il massimo di `resume-secs` (600).
pub const ABANDON_MIN: u64 = 601;
/// Massimo di sessioni accettate e ancora aperte sul centralino.
pub const MAX_SESSIONS: usize = 100;
/// Quante assistenze chiuse legge una pagina.
pub const ASSIST_PAGE: usize = 50;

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
    Crypto(#[from] ters_industry_core_crypto::CryptoError),
    /// Sfida di login sconosciuta, già usata o scaduta.
    #[error("login challenge invalid or expired")]
    BadChallenge,
    /// Login del tecnico mancante o scaduto.
    #[error("technician not authenticated")]
    NotLoggedIn,
    /// Macchina non registrata.
    #[error("machine not registered")]
    UnknownMachine,
    /// Il tecnico non è abilitato per il cliente della macchina.
    #[error("technician not enabled for this customer")]
    NotAuthorized,
    /// Richiesta sconosciuta, chiusa o scaduta.
    #[error("session request missing or expired")]
    UnknownRequest,
    /// Il cliente ha concesso più di quanto richiesto.
    #[error("granted profile exceeds the requested profile")]
    ProfileEscalation,
    /// Risposta firmata da un'altra macchina.
    #[error("answer does not match the request")]
    DecisionMismatch,
    /// Login di tipo sbagliato per questa azione.
    #[error("action not allowed for this user type")]
    WrongRole,
    /// Ingresso nel relay non autorizzato.
    #[error("not authorized to join the session")]
    JoinDenied,
    /// Registro della sessione già consegnato da questo capo.
    #[error("session log already stored")]
    LogAlreadyStored,
    /// I registri completi di sessione non si conservano più sul centralino.
    #[error("session log is not kept on the broker")]
    LogNotKept,
    /// Registro della sessione non salvabile.
    #[error("session log not saved: {0}")]
    LogStorage(String),
    /// Il registro non si può scrivere: per sicurezza non si aprono sessioni.
    #[error("event log not writable: no new sessions")]
    AuditUnavailable,
    /// Codice errato, scaduto, usato, riservato o non autorizzato.
    #[error("invalid code")]
    InvalidCode,
    /// Codice già presente in memoria.
    #[error("code already registered")]
    CodeDuplicate,
    /// Chiave e PC non associati o non approvati.
    #[error("this computer is not authorized yet")]
    NotAssociated,
    /// Troppi tentativi sul codice.
    #[error("too many attempts")]
    TooManyAttempts,
    /// Macchina o tecnico bloccato dall'amministratore.
    #[error("subject blocked")]
    Blocked,
    /// Archivio del centralino non scrivibile.
    #[error("store not writable: no new sessions")]
    StoreUnavailable,
    /// Invito sconosciuto o scaduto.
    #[error("invite missing or expired")]
    BadInvite,
    /// Già 3 tecnici nella stanza.
    #[error("the session already has 3 technicians")]
    RoomFull,
    /// Chi chiama non è nella stanza.
    #[error("you are not in this session")]
    NotInRoom,
    /// Azione sul gettone non permessa.
    #[error("command action not allowed")]
    CommandDenied,
    /// Già 100 sessioni aperte.
    #[error("broker already has 100 open sessions")]
    TooManySessions,
}

/// Login riuscito (tecnico o macchina).
#[derive(Debug, Clone)]
struct LoginSession {
    cert: CertBody,
    /// Macchina aperta da questa sessione (uguale al soggetto, salvo master).
    machine: String,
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
    /// Annullata dal tecnico prima della risposta.
    Cancelled,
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
pub(crate) struct Request {
    pub(crate) view: RequestView,
    pub(crate) machine: String,
    pub(crate) state: RequestState,
    pub(crate) expires: u64,
    pub(crate) accepted_at: Option<u64>,
    pub(crate) joined: [bool; 2],
    /// Sessione chiusa da un capo: niente riconnessione.
    pub(crate) closed: bool,
    /// Seriale del certificato della macchina.
    pub(crate) machine_serial: [u8; 16],
    /// Scadenza del certificato della macchina.
    pub(crate) machine_until: u64,
    /// Seriale del certificato del tecnico.
    pub(crate) tech_serial: [u8; 16],
    /// Scadenza del certificato del tecnico.
    pub(crate) tech_until: u64,
    /// Ultimo battito di un capo (secondi Unix).
    pub(crate) last_pulse: Option<u64>,
    /// Ultimo battito della macchina.
    pub(crate) pulse_machine: Option<u64>,
    /// Ultimo battito del tecnico.
    pub(crate) pulse_tech: Option<u64>,
    /// Stanza se questa richiesta è l'ingresso di un collega invitato.
    pub(crate) room: Option<Id>,
}

/// Risposta quando un nome non basta a indicare una persona sola.
const OMONIMI: &str = "TERS Industry: più persone hanno questo nome. Indica l'identificativo stabile. / TERS Industry: several people share this name. Use the stable identifier.";

fn seriale_da_hex(s: &str) -> Option<[u8; 16]> {
    if s.len() != 32 || !s.is_ascii() {
        return None;
    }
    let mut out = [0u8; 16];
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(s.get(i * 2..i * 2 + 2)?, 16).ok()?;
    }
    Some(out)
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
    next_anchor: Option<TrustAnchor>,
    pub(crate) crl: RevocationList,
    pub(crate) nonces: NonceStore,
    pub(crate) machines: HashMap<String, Certificate>,
    challenges: HashMap<Id, u64>,
    logins: HashMap<Id, LoginSession>,
    pub(crate) requests: HashMap<Id, Request>,
    log: Vec<Event>,
    audit: AuditLog,
    audit_ok: bool,
    pub(crate) accepted: HashMap<Id, AcceptedSession>,
    logs_dir: Option<std::path::PathBuf>,
    /// Registri in arrivo a pezzi, per login: (dimensione totale, byte ricevuti).
    log_parts: HashMap<Id, (u64, Vec<u8>)>,
    /// Archivio SQLite, se il centralino ha una cartella dati.
    store: Option<store::Store>,
    /// Soggetti bloccati (macchina o tecnico).
    pub(crate) blocks: HashMap<String, stato::Blocco>,
    /// Chiavi tolte: ruolo e persona, con il momento. Un certificato nato prima
    /// non vale più, salvo riammissione.
    pub(crate) tagli: HashMap<String, u64>,
    /// Seriali riammessi dopo un taglio, con ruolo e persona.
    pub(crate) riammessi: HashMap<[u8; 16], String>,
    /// Stanze con più tecnici (chiave = sessione del primo).
    pub(crate) rooms: HashMap<Id, party::Room>,
    /// Cartella degli aggiornamenti firmati (`DIR/aggiornamenti`), se c'è.
    pub(crate) updates_dir: Option<std::path::PathBuf>,
    /// Ultimi certificati dei tecnici visti al login.
    pub(crate) technicians: HashMap<String, Certificate>,
    /// Certificati master caricati dall'IT.
    pub(crate) masters: HashMap<String, Certificate>,
    store_ok: bool,
    /// Ultimo elenco di revoca rifiutato: si registra una volta sola.
    crl_refused: Option<Vec<u8>>,
    /// Un solo centralino per cartella dati.
    _lock: Option<std::fs::File>,
    /// Assistenze: tecnico, cliente, macchina, inizio e fine. Non si cancellano.
    pub(crate) assistances: HashMap<Id, Assistance>,
    /// Righe di assistenza da scrivere al prossimo salvataggio.
    pub(crate) assist_dirty: std::collections::HashSet<Id>,
    /// Secondi senza battito di entrambi i capi prima di chiudere.
    abandon_secs: u64,
    /// Codici del nuovo collegamento: solo RAM.
    pub(crate) codes: ters_industry_proto::CodeBook,
    /// Prima parte → macchina che l'ha registrata.
    pub(crate) code_owners: HashMap<String, String>,
    /// Associazioni e autorizzazioni dal file locale.
    pub(crate) assoc: assoc::AssocBook,
    pub(crate) pc_in_attesa: Vec<pc::PcInAttesa>,
    /// Sfide del nuovo collegamento.
    pub(crate) connect_nonces: HashMap<[u8; 32], codici::ConnectNonce>,
    /// Tentativi errati per seriale della chiave tecnico.
    pub(crate) attempts: HashMap<String, codici::Attempt>,
    /// Richieste del nuovo collegamento: solo RAM.
    pub(crate) connects: HashMap<Id, collegamento::LiveConnect>,
    /// Manutenzione: niente nuove richieste. Chiusure e blocchi restano.
    manutenzione: bool,
    /// Lavori periodici: ultimo tentativo, ultimo riuscito, errore.
    lavori: std::collections::BTreeMap<&'static str, stato::Lavoro>,
    /// Righe sulla rete, dal relay.
    rete: Vec<(String, String)>,
    spazio: Option<stato::Spazio>,
    disco_pieno: bool,
    /// Ultimo contatto per ruolo e persona, da quando il server è acceso.
    visti: HashMap<String, u64>,
    avviato: u64,
}

/// Sessione accettata: chi poteva consegnarne il registro (per 7 giorni).
#[derive(Debug, Clone)]
pub(crate) struct AcceptedSession {
    pub(crate) machine: String,
    pub(crate) technician: String,
    pub(crate) at: u64,
    pub(crate) stored: [bool; 2],
}

/// Ciò che resta di un'assistenza sul centralino.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Assistance {
    /// Nome del tecnico.
    pub technician: String,
    /// Cliente.
    pub customer: String,
    /// Macchina.
    pub machine: String,
    /// Inizio (secondi Unix).
    pub started: u64,
    /// Fine, se la sessione è chiusa.
    pub ended: Option<u64>,
}

/// Eventi tenuti in memoria (su disco restano tutti).
const MAX_EVENTS: usize = 20_000;

/// Per quanto tempo si accetta il registro di una sessione.
const LOG_WINDOW: u64 = 7 * 86_400;

impl Broker {
    /// Nuovo centralino con la radice di fiducia e l'elenco di revoca.
    pub fn new(anchor: TrustAnchor, crl: RevocationList) -> Self {
        Broker {
            anchor,
            next_anchor: None,
            crl,
            nonces: NonceStore::new(),
            machines: HashMap::new(),
            challenges: HashMap::new(),
            logins: HashMap::new(),
            log_parts: HashMap::new(),
            requests: HashMap::new(),
            log: Vec::new(),
            audit: AuditLog::memory(),
            audit_ok: true,
            accepted: HashMap::new(),
            assistances: HashMap::new(),
            assist_dirty: std::collections::HashSet::new(),
            abandon_secs: ABANDON_DEFAULT,
            logs_dir: None,
            store: None,
            blocks: HashMap::new(),
            tagli: HashMap::new(),
            lavori: Default::default(),
            rete: Vec::new(),
            spazio: None,
            disco_pieno: false,
            visti: HashMap::new(),
            avviato: 0,
            riammessi: HashMap::new(),
            rooms: HashMap::new(),
            updates_dir: None,
            technicians: HashMap::new(),
            masters: HashMap::new(),
            store_ok: true,
            crl_refused: None,
            _lock: None,
            codes: ters_industry_proto::CodeBook::new(ters_industry_proto::CodePolicy::default())
                .unwrap_or_default(),
            code_owners: HashMap::new(),
            assoc: assoc::AssocBook::default(),
            pc_in_attesa: Vec::new(),
            connect_nonces: HashMap::new(),
            attempts: HashMap::new(),
            connects: collegamento::empty_connects(),
            manutenzione: false,
        }
    }

    /// Accende o spegne la manutenzione. Le sessioni già aperte restano.
    pub fn set_manutenzione(&mut self, on: bool) {
        self.manutenzione = on;
    }

    /// Vero se non si accettano nuove richieste.
    pub fn in_manutenzione(&self) -> bool {
        self.manutenzione
    }

    /// Vero se registro e archivio si possono scrivere.
    pub fn disco_ok(&self) -> bool {
        self.audit_ok && self.store_ok && !self.disco_pieno
    }

    /// Segna il disco come non scrivibile. Solo per le prove.
    pub fn segna_disco_guasto(&mut self) {
        self.audit_ok = false;
    }

    /// Radice successiva, durante il passaggio. Quella attuale resta valida.
    pub fn set_next_anchor(&mut self, next: Option<TrustAnchor>) {
        self.next_anchor = next;
    }

    pub(crate) fn verify_cert(
        &self,
        cert: &Certificate,
        kind: CertKind,
        now: u64,
    ) -> Result<ters_industry_proto::CertBody, ProtoError> {
        let body = self.verify_firma(cert, kind, now)?;
        if self.tagliata(&body) {
            return Err(ProtoError::Revoked);
        }
        Ok(body)
    }

    /// Firma, ruolo, validità e revoche, senza guardare le chiavi tolte qui.
    fn verify_firma(
        &self,
        cert: &Certificate,
        kind: CertKind,
        now: u64,
    ) -> Result<ters_industry_proto::CertBody, ProtoError> {
        cert.verify_con_prossima(
            &self.anchor,
            self.next_anchor.as_ref(),
            kind,
            &self.crl,
            now,
        )
    }

    /// Ruolo e persona, la voce con cui si toglie una chiave.
    fn identita(body: &CertBody) -> String {
        let ruolo = match body.kind {
            CertKind::Machine => "macchina",
            CertKind::Technician => "tecnico",
            CertKind::Master => "master",
            CertKind::Administrator => "amministratore",
        };
        format!("{ruolo}:{}", Self::chiave_mappa(body))
    }

    /// Vero se la chiave è stata tolta o sostituita su questo server.
    fn tagliata(&self, body: &CertBody) -> bool {
        self.tagli
            .get(&Self::identita(body))
            .is_some_and(|da| body.not_before <= *da)
            && !self.riammessi.contains_key(&body.serial)
    }

    /// Radici accettate oggi: quella in uso e, durante un cambio, la prossima.
    pub(crate) fn radici(&self) -> impl Iterator<Item = &TrustAnchor> {
        std::iter::once(&self.anchor).chain(self.next_anchor.as_ref())
    }

    fn taglia(&mut self, identita: &str, now: u64) {
        self.record(now, format!("chiavi ritirate: {identita}"));
        self.applica_taglio(identita, now);
        self.logins
            .retain(|_, s| Self::identita(&s.cert) != identita);
    }

    fn applica_taglio(&mut self, identita: &str, at: u64) {
        self.tagli.insert(identita.to_owned(), at);
        self.riammessi.retain(|_, i| i != identita);
    }

    fn riammetti(&mut self, body: &CertBody, now: u64) {
        if !self.tagliata(body) {
            return;
        }
        let identita = Self::identita(body);
        self.record(
            now,
            format!("chiave riammessa: {} {identita}", hex(&body.serial)),
        );
        self.riammessi.insert(body.serial, identita);
    }

    /// Aggiunge una chiave firmata, anche se era stata tolta. Chi chiama ha già
    /// controllato la chiave madre.
    pub fn aggiungi_chiave(&mut self, cert: Certificate, now: u64) -> Result<String, BrokerError> {
        if !self.disco_ok() {
            return self.fail(now, "carico certificato", BrokerError::AuditUnavailable);
        }
        let kind = cert.peek()?.kind;
        let body = match self.verify_firma(&cert, kind, now) {
            Ok(b) => b,
            Err(e) => return self.fail(now, "carico certificato", e.into()),
        };
        if kind != CertKind::Administrator {
            self.riammetti(&body, now);
        }
        self.load_signed_cert(cert, now)
    }

    /// Mette una chiave nuova al posto delle precedenti della stessa persona o
    /// macchina. Le vecchie, riserva compresa, smettono di valere subito.
    pub fn sostituisci_chiave(
        &mut self,
        cert: Certificate,
        now: u64,
    ) -> Result<String, BrokerError> {
        if !self.disco_ok() {
            return self.fail(now, "sostituzione chiave", BrokerError::AuditUnavailable);
        }
        let kind = cert.peek()?.kind;
        let body = match self.verify_firma(&cert, kind, now) {
            Ok(b) => b,
            Err(e) => return self.fail(now, "sostituzione chiave", e.into()),
        };
        let chiave = Self::chiave_mappa(&body);
        let vecchia = match kind {
            CertKind::Machine => self.machines.get(&chiave),
            CertKind::Technician => self.technicians.get(&chiave),
            CertKind::Master => self.masters.get(&chiave),
            CertKind::Administrator => None,
        }
        .and_then(|c| c.peek().ok());
        let Some(vecchia) = vecchia else {
            return self.fail(
                now,
                "sostituzione chiave",
                BrokerError::Proto(ProtoError::Decode(
                    "nessuna chiave da sostituire per questa persona o macchina / no key to replace for this person or machine".into(),
                )),
            );
        };
        if vecchia.serial == body.serial {
            return self.fail(
                now,
                "sostituzione chiave",
                BrokerError::Proto(ProtoError::Decode(
                    "è la stessa chiave già in uso / this key is already in use".into(),
                )),
            );
        }
        self.close_sessions_of(&chiave, now, "chiave sostituita");
        self.taglia(&Self::identita(&body), now);
        self.riammetti(&body, now);
        self.load_signed_cert(cert, now)
    }

    fn verify_crl(
        &self,
        crl: &RevocationList,
        now: u64,
    ) -> Result<ters_industry_proto::RevocationBody, ProtoError> {
        crl.verify_con_prossima(&self.anchor, self.next_anchor.as_ref(), now)
    }

    /// Centralino con archivio SQLite in `DIR` (`centralino.sqlite`). Migra i
    /// file della fase 0 se ci sono. Il registro eventi a catena resta in
    /// `registro.log`. Se il registro è alterato il centralino non parte, e
    /// nemmeno se un altro centralino usa già la cartella.
    pub fn with_storage(
        anchor: TrustAnchor,
        crl: RevocationList,
        dir: &Path,
        now: u64,
    ) -> Result<Self, String> {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let lock = store::lock_dir(dir)?;
        let restored = store::restore_if_missing(dir)?;
        let mut store = store::Store::open(&dir.join("centralino.sqlite"))?;
        store.migrate_legacy(dir, now)?;
        let mut b = Broker::new(anchor, crl.clone());
        b._lock = Some(lock);
        b.avviato = now;
        let (audit, torn) = AuditLog::open(&dir.join("registro.log"))?;
        b.audit = audit;
        let seals = dir.join("registro.firme");
        let pub_path = dir.join("firme-registro.pub");
        if seals.exists() || pub_path.exists() {
            let public = if pub_path.exists() {
                Some(audit::load_seal_public(&pub_path)?)
            } else {
                None
            };
            audit::verify_with_seals(&dir.join("registro.log"), &seals, public.as_ref())?;
        }
        b.logs_dir = Some(dir.join("registri-sessione"));
        b.updates_dir = Some(dir.join("aggiornamenti"));
        store.load_into(&mut b, now)?;
        let restored_flag = dir.join("ripristinato").is_file();
        // L'elenco nell'archivio può essere più nuovo del file (caricato dalla
        // console): una revoca non torna indietro a un riavvio.
        let kept = store.revocations()?;
        b.store = Some(store);
        if let Some(torn) = torn {
            b.record(
                now,
                format!("riga incompleta scartata dal registro all'avvio: {torn}"),
            );
        }
        if restored.is_some() || restored_flag {
            b.riallinea_blocchi(dir)?;
        }
        if let Some(src) = restored {
            b.record(
                now,
                format!("archivio ripristinato dalla copia {}", src.display()),
            );
        }
        if let Some(kept) = kept {
            b.update_revocations(kept, now);
        }
        b.update_revocations(crl, now);
        // Le voci del file locale si aggiungono ai PC approvati nella finestra.
        let approvati: Vec<_> = b.assoc.approvate().cloned().collect();
        b.assoc = assoc::AssocBook::load(&dir.join(assoc::FILE_NAME))?;
        for a in approvati {
            b.assoc.approva(a);
        }
        b.load_masters(dir)?;
        b.rebuild_rooms();
        b.persist()?;
        let esito = b.backup(now).map(|_| ());
        b.esito(stato::COPIA, now, esito.clone());
        esito?;
        b.record(now, "centralino avviato");
        b.persist()?;
        Ok(b)
    }

    fn persist(&mut self) -> Result<(), String> {
        let Some(mut store) = self.store.take() else {
            return Ok(());
        };
        let result = store.save(self).and_then(|()| self.save_masters());
        self.store = Some(store);
        if let Err(e) = result {
            self.store_ok = false;
            return Err(e);
        }
        self.store_ok = true;
        self.assist_dirty.clear();
        if self.store.is_some() {
            self.assistances.retain(|_, a| a.ended.is_none());
        }
        Ok(())
    }

    /// Imposta dopo quanti secondi senza battito di entrambi si chiude.
    /// Sotto [`ABANDON_MIN`] si rifiuta.
    pub fn set_abandon_secs(&mut self, secs: u64) -> Result<(), String> {
        if secs < ABANDON_MIN {
            return Err(format!(
                "abbandono-secs: minimo {ABANDON_MIN}, sopra resume-secs"
            ));
        }
        self.abandon_secs = secs;
        Ok(())
    }

    /// Salva solo il battito di una sessione: non riscrive tutto l'archivio.
    fn persist_battito(&mut self, session: &Id) {
        if let (Some(store), Some(r)) = (self.store.as_ref(), self.requests.get(session))
            && store.battito(session, r).is_err()
        {
            self.persist_or_flag();
        }
    }

    pub(crate) fn persist_or_flag(&mut self) {
        if self.persist().is_err() {
            self.store_ok = false;
        }
    }

    /// Copia di sicurezza dell'archivio (tiene le ultime 14).
    pub fn backup(&mut self, now: u64) -> Result<std::path::PathBuf, String> {
        let Some(store) = self.store.as_ref() else {
            return Err("archivio assente".into());
        };
        store.backup(now)
    }

    /// Blocca una macchina o un tecnico: niente login né nuove sessioni.
    /// Le sessioni già aperte di quel soggetto si chiudono.
    pub fn block(&mut self, subject: &str, reason: &str, now: u64) -> Result<(), String> {
        self.block_da(subject, reason, "", now)
    }

    /// Come [`Self::block`], con il nome di chi lo fa.
    pub fn block_da(
        &mut self,
        subject: &str,
        reason: &str,
        autore: &str,
        now: u64,
    ) -> Result<(), String> {
        let ids = self.person_ids_named(subject);
        if ids.len() > 1 {
            return Err(OMONIMI.into());
        }
        let key = ids.first().cloned().unwrap_or_else(|| subject.to_owned());
        let prima = self.blocks.get(&key);
        let blocco = stato::Blocco {
            motivo: reason.to_owned(),
            autore: autore.to_owned(),
            da: prima.map_or(Some(now), |b| b.da),
            cambiato: prima.map(|_| now),
        };
        self.blocks.insert(key, blocco);
        self.record(now, format!("blocco: {subject} ({reason})"));
        let nomi = self.nomi_di(subject);
        for r in self.requests.values_mut() {
            if r.state == RequestState::Pending
                && (nomi.contains(&r.machine) || nomi.contains(&r.view.technician))
            {
                r.state = RequestState::Cancelled;
            }
        }
        self.close_sessions_of(subject, now, "soggetto bloccato");
        self.persist()
    }

    fn corpi(&self) -> impl Iterator<Item = CertBody> + '_ {
        self.machines
            .values()
            .chain(self.technicians.values())
            .chain(self.masters.values())
            .filter_map(|c| c.peek().ok())
    }

    /// Il testo dato e i nomi che quella persona o macchina usa nelle sessioni.
    fn nomi_di(&self, subject: &str) -> Vec<String> {
        let mut nomi = vec![subject.to_owned()];
        nomi.extend(
            self.corpi()
                .filter(|b| b.person_id == subject)
                .map(|b| b.subject),
        );
        nomi
    }

    /// Con un identificativo, le chiavi degli omonimi: le loro sessioni restano.
    fn seriali_di_altri(&self, subject: &str) -> Vec<[u8; 16]> {
        if !self.corpi().any(|b| b.person_id == subject) {
            return Vec::new();
        }
        self.corpi()
            .filter(|b| b.person_id != subject && b.subject != subject)
            .map(|b| b.serial)
            .collect()
    }

    fn close_sessions_of(&mut self, subject: &str, now: u64, why: &str) {
        let nomi = self.nomi_di(subject);
        let altri = self.seriali_di_altri(subject);
        let suoi: Vec<_> = self
            .corpi()
            .filter(|b| b.person_id == subject || (b.subject == subject && altri.is_empty()))
            .map(|b| b.serial)
            .collect();
        self.close_where(now, |r| {
            // La master apre la macchina con il nome della macchina: conta la chiave.
            let sua = suoi.contains(&r.machine_serial) || suoi.contains(&r.tech_serial);
            let macchina = nomi.contains(&r.machine) && !altri.contains(&r.machine_serial);
            let tecnico = nomi.contains(&r.view.technician) && !altri.contains(&r.tech_serial);
            (sua || macchina || tecnico).then(|| why.to_owned())
        });
        self.persist_or_flag();
    }

    /// Chiude le sessioni aperte per cui `why` dà un motivo. Vero se ne ha chiuse.
    fn close_where(&mut self, now: u64, why: impl Fn(&Request) -> Option<String>) -> bool {
        let ids: Vec<(Id, String)> = self
            .requests
            .iter()
            .filter(|(_, r)| matches!(r.state, RequestState::Accepted { .. }) && !r.closed)
            .filter_map(|(id, r)| Some((*id, why(r)?)))
            .collect();
        for (id, why) in &ids {
            self.shut(id, now);
            self.record(
                now,
                format!("sessione {} chiusa dal centralino: {why}", hex(id)),
            );
        }
        !ids.is_empty()
    }

    /// Segna chiusa una sessione e sistema la stanza. Nel vecchio invito la
    /// sessione del primo tecnico tiene i colleghi. Nel nuovo collegamento
    /// esce solo chi chiude; la stanza resta finché c'è qualcuno.
    pub(crate) fn shut(&mut self, session: &Id, now: u64) {
        let Some(r) = self.requests.get_mut(session) else {
            return;
        };
        r.closed = true;
        let room = r.room;
        self.note_assistance_end(session, now);
        if let Some(room_id) = room {
            let empty = if let Some(room) = self.rooms.get_mut(&room_id) {
                room.members.retain(|m| m.session_id != *session);
                room.eredita(session);
                room.connect && room.members.is_empty()
            } else {
                false
            };
            if empty {
                self.rooms.remove(&room_id);
            }
            return;
        }
        let keep = self.rooms.get(session).is_some_and(|room| {
            room.connect && room.members.iter().any(|m| m.session_id != *session)
        });
        if keep {
            if let Some(room) = self.rooms.get_mut(session) {
                room.members.retain(|m| m.session_id != *session);
                room.eredita(session);
            }
            return;
        }
        let guests: Vec<Id> = self
            .requests
            .iter()
            .filter(|(_, r)| r.room == Some(*session))
            .map(|(id, _)| *id)
            .collect();
        for id in guests {
            if let Some(r) = self.requests.get_mut(&id) {
                r.closed = true;
                if r.state == RequestState::Pending {
                    r.state = RequestState::Cancelled;
                }
            }
            self.note_assistance_end(&id, now);
        }
        self.rooms.remove(session);
    }

    /// Sessioni accettate e non ancora chiuse.
    pub(crate) fn open_sessions(&self) -> usize {
        self.requests
            .values()
            .filter(|r| matches!(r.state, RequestState::Accepted { .. }) && !r.closed)
            .count()
    }

    /// Il blocco può essere salvato con il nome o con l'identificativo.
    fn togli_blocco(&mut self, subject: &str) {
        self.blocks.remove(subject);
        let ids = self.person_ids_named(subject);
        if let [id] = ids.as_slice() {
            self.blocks.remove(id);
            for nome in self.nomi_di(id) {
                if self.person_ids_named(&nome).len() <= 1 {
                    self.blocks.remove(&nome);
                }
            }
        }
    }

    /// Toglie un blocco.
    pub fn unblock(&mut self, subject: &str, now: u64) -> Result<(), String> {
        if self.person_ids_named(subject).len() > 1 && !self.blocks.contains_key(subject) {
            return Err(OMONIMI.into());
        }
        self.togli_blocco(subject);
        self.record(now, format!("sblocco: {subject}"));
        self.persist()
    }

    pub(crate) fn blocked(&self, subject: &str) -> bool {
        let ids = self.person_ids_named(subject);
        if ids.len() == 1 && self.blocks.contains_key(&ids[0]) {
            return true;
        }
        ids.len() <= 1 && self.blocks.contains_key(subject)
    }

    fn chiave_mappa(body: &CertBody) -> String {
        if body.person_id.is_empty() {
            body.subject.clone()
        } else {
            body.person_id.clone()
        }
    }

    fn cert_per_nome<'a>(
        map: &'a HashMap<String, Certificate>,
        nome: &str,
    ) -> Option<&'a Certificate> {
        if let Some(c) = map.get(nome) {
            return Some(c);
        }
        let mut found = map.values().filter(|c| {
            c.peek()
                .ok()
                .is_some_and(|b| b.subject == nome || b.person_id == nome)
        });
        let first = found.next()?;
        if found.next().is_some() {
            return None;
        }
        Some(first)
    }

    fn person_ids_named(&self, subject: &str) -> Vec<String> {
        let mut ids = Vec::new();
        for cert in self
            .machines
            .values()
            .chain(self.technicians.values())
            .chain(self.masters.values())
        {
            if let Ok(b) = cert.peek()
                && (b.subject == subject || b.person_id == subject)
                && !b.person_id.is_empty()
                && !ids.contains(&b.person_id)
            {
                ids.push(b.person_id);
            }
        }
        ids
    }

    pub(crate) fn macchina_cert(&self, nome: &str) -> Option<&Certificate> {
        Self::cert_per_nome(&self.machines, nome)
    }

    fn togli_nome(map: &mut HashMap<String, Certificate>, nome: &str) -> bool {
        if map.remove(nome).is_some() {
            return true;
        }
        let key = map.iter().find_map(|(k, c)| {
            c.peek()
                .ok()
                .filter(|b| b.subject == nome || b.person_id == nome)
                .map(|_| k.clone())
        });
        key.and_then(|k| map.remove(&k)).is_some()
    }

    /// Registro degli eventi.
    pub fn log(&self) -> &[Event] {
        &self.log
    }

    pub(crate) fn record(&mut self, at: u64, what: impl Into<String>) {
        let what = what.into();
        if self.audit.append(at, &what).is_err() {
            // Senza registro non si aprono nuove sessioni (vedi `request_session`).
            self.audit_ok = false;
        }
        if self.log.len() >= MAX_EVENTS {
            self.log.drain(..MAX_EVENTS / 2);
        }
        if let Some(dir) = self.logs_dir.as_ref().and_then(|p| p.parent())
            && giorno::scrivi(dir, at, &what).is_err()
        {
            self.audit_ok = false;
        }
        self.log.push(Event { at, what });
    }

    pub(crate) fn fail<T>(&mut self, at: u64, ctx: &str, e: BrokerError) -> Result<T, BrokerError> {
        self.record(at, format!("RIFIUTO {ctx}: {e}"));
        Err(e)
    }

    /// Sostituisce l'elenco di revoca e chiude subito le sessioni revocate.
    /// Un elenco non valido o più vecchio di quello in uso viene ignorato: una
    /// revoca non si annulla rimettendo un file vecchio.
    pub fn update_revocations(&mut self, crl: RevocationList, now: u64) {
        let (Ok(bytes), Ok(current)) = (crl.to_bytes(), self.crl.to_bytes()) else {
            return;
        };
        if bytes != current {
            let refused = match self.verify_crl(&crl, now) {
                Err(e) => Some(e.to_string()),
                Ok(new) => self
                    .authentic_crl(now)
                    .is_some_and(|c| new.issued_at < c.issued_at)
                    .then(|| "più vecchio di quello in uso".to_owned()),
            };
            if let Some(why) = refused {
                if self.crl_refused.as_ref() != Some(&bytes) {
                    self.record(now, format!("RIFIUTO elenco di revoca: {why}"));
                    self.crl_refused = Some(bytes);
                }
                return;
            }
            self.crl = crl;
            self.crl_refused = None;
        }
        let mut changed = bytes != current;
        if let Ok(list) = self.verify_crl(&self.crl, now) {
            changed |= self.close_where(now, |r| {
                (list.revoked.contains(&r.machine_serial) || list.revoked.contains(&r.tech_serial))
                    .then(|| "certificate revoked".to_owned())
            });
        }
        if changed {
            self.persist_or_flag();
        }
    }

    /// Come [`Self::update_revocations`], ma dice se l'elenco è stato rifiutato.
    pub fn carica_revoche(&mut self, crl: RevocationList, now: u64) -> Result<(), String> {
        self.update_revocations(crl, now);
        if self.crl_refused.is_some() {
            Err("l'elenco nuovo è rifiutato, resta in uso quello di prima".into())
        } else {
            Ok(())
        }
    }

    /// Elenco in uso se la firma è della CA, anche quando è scaduto.
    fn authentic_crl(&self, now: u64) -> Option<ters_industry_proto::RevocationBody> {
        match self.verify_crl(&self.crl, now) {
            Ok(b) => Some(b),
            Err(ProtoError::StaleRevocationList) => self.crl.peek().ok(),
            Err(_) => None,
        }
    }

    /// Registra una macchina dopo averne verificato il certificato.
    pub fn register_machine(&mut self, cert: Certificate, now: u64) -> Result<String, BrokerError> {
        match self.verify_cert(&cert, CertKind::Machine, now) {
            Ok(body) => {
                self.record(now, format!("macchina registrata: {}", body.subject));
                self.machines.insert(Self::chiave_mappa(&body), cert);
                self.persist_or_flag();
                Ok(body.subject)
            }
            Err(e) => self.fail(now, "registrazione macchina", e.into()),
        }
    }

    /// Sfida casuale per il login del tecnico, valida 60 secondi, usabile una volta.
    pub fn login_challenge(&mut self, now: u64) -> Result<Id, BrokerError> {
        self.challenges.retain(|_, exp| *exp >= now);
        if self.challenges.len() >= MAX_OPEN_CHALLENGES
            && let Some(oldest) = self
                .challenges
                .iter()
                .min_by_key(|(_, exp)| **exp)
                .map(|(c, _)| *c)
        {
            self.challenges.remove(&oldest);
        }
        let c = random_nonce()?;
        self.challenges.insert(c, now + LOGIN_CHALLENGE_TTL);
        Ok(c)
    }

    /// Login del tecnico (in produzione FIDO2) o della macchina (chiave PIV):
    /// firma della sfida con la propria chiave. Una macchina che fa login viene
    /// anche registrata.
    pub fn login(
        &mut self,
        cert: &Certificate,
        challenge: Id,
        signature: &[u8],
        now: u64,
    ) -> Result<Id, BrokerError> {
        self.login_for(cert, challenge, signature, None, now)
    }

    /// Login con la macchina da aprire. La master la richiede; le altre chiavi no.
    pub fn login_for(
        &mut self,
        cert: &Certificate,
        challenge: Id,
        signature: &[u8],
        machine: Option<&str>,
        now: u64,
    ) -> Result<Id, BrokerError> {
        match self.challenges.remove(&challenge) {
            Some(exp) if exp >= now => {}
            _ => return self.fail(now, "login", BrokerError::BadChallenge),
        }
        let kind = match cert.peek() {
            Ok(b) => b.kind,
            Err(e) => return self.fail(now, "login", e.into()),
        };
        let body = match self.verify_cert(cert, kind, now) {
            Ok(b) => b,
            Err(e) => return self.fail(now, "login", e.into()),
        };
        let key = Certificate::subject_key(&body)?;
        if let Err(e) = key.verify(Domain::TechLogin, &challenge, signature) {
            return self.fail(now, &format!("login di {}", body.subject), e.into());
        }
        if self.blocks.contains_key(&body.person_id) || self.blocked(&body.subject) {
            return self.fail(
                now,
                &format!("login di {}", body.subject),
                BrokerError::Blocked,
            );
        }
        self.visti.insert(Self::identita(&body), now);
        let token = random_nonce()?;
        let (who, machine_id) = match kind {
            CertKind::Technician => {
                self.technicians
                    .insert(Self::chiave_mappa(&body), cert.clone());
                ("tecnico", body.subject.clone())
            }
            CertKind::Machine => {
                self.machines
                    .insert(Self::chiave_mappa(&body), cert.clone());
                ("macchina", body.subject.clone())
            }
            CertKind::Master => {
                let Some(machine_id) = machine.filter(|m| !m.is_empty()) else {
                    return self.fail(now, "login master", BrokerError::WrongRole);
                };
                let Some(machine_cert) = self.macchina_cert(machine_id) else {
                    return self.fail(now, "login master", BrokerError::UnknownMachine);
                };
                let machine_body = match self.verify_cert(machine_cert, CertKind::Machine, now) {
                    Ok(b) => b,
                    Err(e) => return self.fail(now, "login master", e.into()),
                };
                if machine_body.organization != body.organization {
                    return self.fail(now, "login master", BrokerError::WrongRole);
                }
                if self.blocked(machine_id) {
                    return self.fail(now, "login master", BrokerError::Blocked);
                }
                ("MASTER", machine_id.to_string())
            }
            CertKind::Administrator => {
                return self.fail(now, "login", BrokerError::WrongRole);
            }
        };
        if kind == CertKind::Master {
            self.record(
                now,
                format!(
                    "USO MASTER: {} sulla macchina {machine_id} del cliente {}",
                    body.subject, body.organization
                ),
            );
        } else {
            self.record(now, format!("login {who}: {}", body.subject));
        }
        self.persist_or_flag();
        self.logins.insert(
            token,
            LoginSession {
                cert: body,
                machine: machine_id,
                expires: now + TECH_SESSION_TTL,
            },
        );
        Ok(token)
    }

    pub(crate) fn who(
        &self,
        token: &Id,
        kind: CertKind,
        now: u64,
    ) -> Result<CertBody, BrokerError> {
        let s = self
            .logins
            .get(token)
            .filter(|s| s.expires >= now)
            .ok_or(BrokerError::NotLoggedIn)?;
        if s.cert.kind == kind {
            let mut body = s.cert.clone();
            if kind.opens_machine() {
                body.subject = s.machine.clone();
            }
            return Ok(body);
        }
        if kind == CertKind::Machine && s.cert.kind == CertKind::Master {
            let mut body = s.cert.clone();
            body.subject = s.machine.clone();
            return Ok(body);
        }
        Err(BrokerError::WrongRole)
    }

    pub(crate) fn tech(&self, token: &Id, now: u64) -> Result<CertBody, BrokerError> {
        // Il certificato viene ricontrollato a ogni azione: una revoca vale subito.
        self.who(token, CertKind::Technician, now)
    }

    /// Il tecnico chiede una sessione presentando il codice ricevuto dal cliente.
    pub fn request_session(
        &mut self,
        token: &Id,
        qr: &SignedQr,
        requested: Profile,
        now: u64,
    ) -> Result<Id, BrokerError> {
        let _ = (token, qr, requested, now);
        Err(BrokerError::Proto(ProtoError::Decode(
            "old code refused".into(),
        )))
    }

    pub(crate) fn recheck(&self, tech: &CertBody, now: u64) -> Result<(), BrokerError> {
        let crl = self.verify_crl(&self.crl, now)?;
        if crl.revoked.contains(&tech.serial) || self.tagliata(tech) {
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
        let mut changed = !timed_out.is_empty();
        for t in timed_out {
            self.record(now, t);
        }
        // Niente chiusura per durata. Si chiude se entrambi i capi non battono
        // più a lungo di `abbandono-secs`, oltre al certificato scaduto.
        let abandon = self.abandon_secs;
        changed |= self.close_where(now, |r| overdue(r, now, abandon).map(str::to_owned));
        let before = self.requests.len() + self.accepted.len();
        self.requests.retain(|_, r| {
            r.expires >= now || (matches!(r.state, RequestState::Accepted { .. }) && !r.closed)
        });
        self.accepted.retain(|_, a| a.at + LOG_WINDOW >= now);
        changed |= before != self.requests.len() + self.accepted.len();
        let requests = &self.requests;
        self.rooms.retain(|id, _| requests.contains_key(id));
        // Login di una sessione ancora aperta: resta finché la sessione resta.
        let open: Vec<String> = self
            .requests
            .values()
            .filter(|r| matches!(r.state, RequestState::Accepted { .. }) && !r.closed)
            .flat_map(|r| [r.machine.clone(), r.view.technician.clone()])
            .collect();
        self.logins.retain(|_, s| {
            s.expires + SESSION_LIVE >= now || open.iter().any(|who| who == &s.cert.subject)
        });
        let logins = &self.logins;
        self.log_parts
            .retain(|k, _| logins.get(k).is_some_and(|s| s.expires >= now));
        self.expire_connects(now);
        if changed || !self.store_ok {
            self.persist_or_flag();
        }
    }

    /// Un registro nuovo non si conserva. Il centralino controlla solo chi
    /// lo consegna; i registri già sul disco restano.
    pub fn store_log(
        &mut self,
        token: &Id,
        bytes: &[u8],
        now: u64,
    ) -> Result<[u8; 32], BrokerError> {
        self.expire(now);
        let r = self.store_log_inner(token, bytes, now);
        match r {
            Ok(h) => Ok(h),
            Err(e) => self.fail(now, "registro di sessione", e),
        }
    }

    /// Riceve un pezzo di registro. All'ultimo pezzo conserva il registro
    /// come [`Broker::store_log`] (`Ok(Ok(sha256))`); altrimenti indica da
    /// dove continuare (`Ok(Err(posizione))`). Un pezzo fuori ordine o oltre
    /// il limite annulla la consegna in corso.
    pub fn store_log_part(
        &mut self,
        token: &Id,
        offset: u64,
        total: u64,
        data: &[u8],
        now: u64,
    ) -> Result<Result<[u8; 32], u64>, BrokerError> {
        self.expire(now);
        if !self.logins.get(token).is_some_and(|s| s.expires >= now) {
            self.log_parts.remove(token);
            return self.fail(now, "registro di sessione", BrokerError::NotLoggedIn);
        }
        let max = (ters_industry_proto::session_log::MAX_SEALED + 256) as u64;
        let (t, buf) = self
            .log_parts
            .entry(*token)
            .or_insert_with(|| (total, Vec::new()));
        let ok = total <= max
            && *t == total
            && offset == buf.len() as u64
            && data.len() <= ters_industry_proto::api::LOG_PART
            && offset + data.len() as u64 <= total
            && (!data.is_empty() || offset == total);
        if !ok {
            self.log_parts.remove(token);
            return self.fail(
                now,
                "registro di sessione",
                BrokerError::Proto(ters_industry_proto::ProtoError::Decode(
                    "pezzo di registro non valido".into(),
                )),
            );
        }
        buf.extend_from_slice(data);
        if (buf.len() as u64) < total {
            return Ok(Err(buf.len() as u64));
        }
        let Some((_, all)) = self.log_parts.remove(token) else {
            return Ok(Err(0));
        };
        self.store_log(token, &all, now).map(Ok)
    }

    fn store_log_inner(
        &mut self,
        token: &Id,
        bytes: &[u8],
        now: u64,
    ) -> Result<[u8; 32], BrokerError> {
        let me = self
            .logins
            .get(token)
            .filter(|s| s.expires >= now)
            .map(|s| s.cert.clone())
            .ok_or(BrokerError::NotLoggedIn)?;
        let sealed = ters_industry_proto::SealedLog::from_bytes(bytes)?;
        let acc = self
            .accepted
            .get(&sealed.session)
            .ok_or(BrokerError::UnknownRequest)?;
        let (owner,) = match (me.kind, sealed.role.as_str()) {
            (CertKind::Technician, "tecnico") => (&acc.technician,),
            (CertKind::Machine | CertKind::Master, "cliente") => (&acc.machine,),
            _ => return Err(BrokerError::WrongRole),
        };
        if *owner != me.subject {
            return Err(BrokerError::NotAuthorized);
        }
        let _ = (bytes, now);
        // I registri già sul disco restano. Quelli nuovi non si scrivono.
        Err(BrokerError::LogNotKept)
    }

    /// Registra l'inizio di un'assistenza. Non sovrascrive una riga già chiusa.
    pub(crate) fn note_assistance_start(
        &mut self,
        session: Id,
        machine: &str,
        technician: &str,
        now: u64,
    ) {
        if self.assistances.contains_key(&session) {
            return;
        }
        let customer = self.cliente_della_macchina(machine);
        self.assistances.insert(
            session,
            Assistance {
                technician: technician.to_owned(),
                customer: customer.clone(),
                machine: machine.to_owned(),
                started: now,
                ended: None,
            },
        );
        self.assist_dirty.insert(session);
        self.record(
            now,
            format!(
                "collegamento inizio cliente={customer} tecnico={technician} macchina={machine} inizio={now}"
            ),
        );
    }

    fn cliente_della_macchina(&self, machine: &str) -> String {
        Self::cert_per_nome(&self.machines, machine)
            .and_then(|c| c.peek().ok())
            .map(|b| {
                if b.organization.is_empty() {
                    b.customers.first().cloned().unwrap_or_default()
                } else {
                    b.organization.clone()
                }
            })
            .unwrap_or_default()
    }

    fn note_assistance_end(&mut self, session: &Id, now: u64) {
        if let Some(a) = self.assistances.get_mut(session)
            && a.ended.is_none()
        {
            a.ended = Some(now);
            let customer = a.customer.clone();
            let technician = a.technician.clone();
            let machine = a.machine.clone();
            let started = a.started;
            self.assist_dirty.insert(*session);
            self.record(
                now,
                format!(
                    "collegamento fine cliente={customer} tecnico={technician} macchina={machine} inizio={started} fine={now}"
                ),
            );
        }
    }

    /// Assistenze in memoria. Con archivio restano solo quelle aperte.
    pub fn assistances_view(&self) -> Vec<Assistance> {
        let mut v: Vec<_> = self.assistances.values().cloned().collect();
        v.sort_by(|a, b| a.started.cmp(&b.started).then(a.machine.cmp(&b.machine)));
        v
    }

    /// Un'assistenza, anche chiusa: prima la memoria, poi l'archivio.
    pub fn assistance_lookup(&self, id: &Id) -> Option<Assistance> {
        if let Some(a) = self.assistances.get(id) {
            return Some(a.clone());
        }
        self.store.as_ref()?.assistance(id).ok().flatten()
    }

    /// Pagina delle assistenze chiuse. `page` parte da 0.
    pub fn assistances_closed_page(&self, page: usize) -> Vec<Assistance> {
        if let Some(store) = &self.store {
            return store
                .assistances_closed_page(page, ASSIST_PAGE)
                .unwrap_or_default();
        }
        let mut v: Vec<_> = self
            .assistances
            .values()
            .filter(|a| a.ended.is_some())
            .cloned()
            .collect();
        v.sort_by(|a, b| b.started.cmp(&a.started).then(a.machine.cmp(&b.machine)));
        v.into_iter()
            .skip(page.saturating_mul(ASSIST_PAGE))
            .take(ASSIST_PAGE)
            .collect()
    }

    /// Quante assistenze chiuse ci sono.
    pub fn assistances_closed_count(&self) -> usize {
        if let Some(store) = &self.store {
            return store.assistances_closed_count().unwrap_or(0);
        }
        self.assistances
            .values()
            .filter(|a| a.ended.is_some())
            .count()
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
        let Some(cert) = self.macchina_cert(&hint).cloned() else {
            return self.fail(now, "risposta del cliente", BrokerError::UnknownMachine);
        };
        let body = self
            .verify_cert(&cert, CertKind::Machine, now)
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
        if body.accept
            && let Err(e) = self.can_open(&req)
        {
            if let Some(r) = self.requests.get_mut(&body.request_id) {
                r.state = RequestState::Cancelled;
            }
            self.persist_or_flag();
            return self.fail(now, "risposta del cliente", e);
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
            if matches!(state, RequestState::Accepted { .. }) {
                r.accepted_at = Some(now);
                r.expires = r.expires.max(now + SESSION_LIVE);
                self.accepted.insert(
                    body.request_id,
                    AcceptedSession {
                        machine: r.machine.clone(),
                        technician: r.view.technician.clone(),
                        at: now,
                        stored: [false; 2],
                    },
                );
                let machine = r.machine.clone();
                let technician = r.view.technician.clone();
                self.note_assistance_start(body.request_id, &machine, &technician, now);
            }
        }
        self.persist_or_flag();
        if matches!(state, RequestState::Accepted { .. }) {
            self.on_accepted(&body.request_id, now);
        }
        Ok(state)
    }

    /// Tra la richiesta e l'«Accetta» possono essere cambiati blocchi e posti.
    fn can_open(&self, req: &Request) -> Result<(), BrokerError> {
        if self.blocked(&req.machine) || self.blocked(&req.view.technician) {
            return Err(BrokerError::Blocked);
        }
        if self.open_sessions() >= MAX_SESSIONS {
            return Err(BrokerError::TooManySessions);
        }
        if let Some(room) = req.room {
            let room = self.rooms.get(&room).ok_or(BrokerError::UnknownRequest)?;
            let max = if room.connect {
                ters_industry_proto::MAX_CONNECT_TECHS
            } else {
                ters_industry_proto::MAX_TECHS
            };
            if room.members.len() >= max {
                return Err(BrokerError::RoomFull);
            }
        }
        Ok(())
    }

    /// Richiesta in attesa per la macchina che ha fatto login.
    pub fn pending_for_login(
        &mut self,
        token: &Id,
        now: u64,
    ) -> Result<Option<RequestView>, BrokerError> {
        let m = self.who(token, CertKind::Machine, now)?;
        self.recheck(&m, now)?;
        Ok(self.pending_for(&m.subject, now))
    }

    /// Risposta del cliente arrivata con il login della macchina.
    pub fn decide_with_login(
        &mut self,
        token: &Id,
        decision: &SignedDecision,
        now: u64,
    ) -> Result<RequestState, BrokerError> {
        let m = self.who(token, CertKind::Machine, now)?;
        if decision.machine_hint()? != m.subject {
            return self.fail(now, "risposta del cliente", BrokerError::DecisionMismatch);
        }
        self.decide(decision, now)
    }

    /// Il relay chiede se un capo può entrare nella sessione. Ogni ruolo entra
    /// una sola volta, entro 2 minuti dall'«Accetta», con il login giusto.
    pub fn authorize_join(
        &mut self,
        session: &Id,
        role: u8,
        token: &Id,
        now: u64,
    ) -> Result<(), BrokerError> {
        let res = self.check_join(session, role, token, now);
        let who = self
            .logins
            .get(token)
            .map(|s| s.cert.subject.clone())
            .unwrap_or_else(|| "sconosciuto".into());
        match &res {
            Ok(()) => self.record(now, format!("ingresso nel relay: {who} (ruolo {role})")),
            Err(e) => self.record(now, format!("RIFIUTO ingresso nel relay di {who}: {e}")),
        }
        res
    }

    fn check_join(
        &mut self,
        session: &Id,
        role: u8,
        token: &Id,
        now: u64,
    ) -> Result<(), BrokerError> {
        let kind = match role {
            1 => CertKind::Machine,
            2 => CertKind::Technician,
            _ => return Err(BrokerError::JoinDenied),
        };
        let who = self.who(token, kind, now)?;
        self.recheck(&who, now)?;
        if self.blocked(&who.subject) {
            return Err(BrokerError::Blocked);
        }
        {
            let r = self
                .requests
                .get_mut(session)
                .ok_or(BrokerError::JoinDenied)?;
            let ok_state = matches!(r.state, RequestState::Accepted { .. });
            let first = r.accepted_at.is_some_and(|t| now <= t + JOIN_WINDOW);
            let live = r.accepted_at.is_some() && !r.closed;
            let right_person = match kind {
                CertKind::Machine | CertKind::Master => r.machine == who.subject,
                CertKind::Technician => r.view.technician == who.subject,
                CertKind::Administrator => false,
            };
            let slot = usize::from(role - 1);
            // Prima ingresso: una sola volta, entro 2 minuti. Poi, sulla stessa
            // sessione già accettata, lo stesso capo può rientrare se la rete cade.
            let reopen = r.joined[slot] && live;
            if !ok_state || !right_person || r.closed || !(first || reopen) {
                return Err(BrokerError::JoinDenied);
            }
            r.joined[slot] = true;
            note_pulse(r, kind.opens_machine(), now);
        }
        self.persist_or_flag();
        Ok(())
    }

    /// Battito a sessione aperta: ricontrolla revoca, blocco e scadenza dei
    /// certificati. Durata e inattività non chiudono la sessione.
    pub fn session_pulse(
        &mut self,
        token: &Id,
        session: &Id,
        now: u64,
    ) -> Result<(bool, String), BrokerError> {
        // Il login può scadere insieme alla durata massima: il battito deve
        // comunque poter chiudere la sessione già aperta.
        let who = self
            .logins
            .get(token)
            .map(|s| s.cert.clone())
            .ok_or(BrokerError::NotLoggedIn)?;
        if let Some(login) = self.logins.get_mut(token) {
            login.expires = login.expires.max(now + TECH_SESSION_TTL);
        }
        self.recheck(&who, now)?;
        self.visti.insert(Self::identita(&who), now);
        let revoked_serials = self.verify_crl(&self.crl, now)?.revoked;
        let blocked = self.requests.get(session).is_some_and(|r| {
            self.blocks.contains_key(&r.machine) || self.blocks.contains_key(&r.view.technician)
        });
        let (close, save) = {
            let Some(r) = self.requests.get_mut(session) else {
                return Err(BrokerError::UnknownRequest);
            };
            let right = r.machine == who.subject || r.view.technician == who.subject;
            if !right || !matches!(r.state, RequestState::Accepted { .. }) {
                return Err(BrokerError::JoinDenied);
            }
            let revoked = revoked_serials.contains(&r.machine_serial)
                || revoked_serials.contains(&r.tech_serial);
            if r.closed {
                if revoked {
                    return Ok((false, "certificate revoked".into()));
                }
                return Ok((false, "session closed".into()));
            }
            // Il battito di questo capo conta subito: manca solo chi non batte.
            note_pulse(r, r.machine == who.subject, now);
            let why = if blocked {
                Some("subject blocked")
            } else if revoked {
                Some("certificate revoked")
            } else {
                overdue(r, now, self.abandon_secs)
            };
            // Su disco basta un battito al minuto per sessione.
            let save = r.last_pulse.is_none_or(|t| t / 60 != now / 60);
            if why.is_none() {
                r.expires = r.expires.max(now + SESSION_LIVE);
            }
            (why, save)
        };
        if let Some(why) = close {
            self.shut(session, now);
            self.record(
                now,
                format!("sessione {} chiusa dal centralino: {why}", hex(session)),
            );
            self.persist_or_flag();
            return Ok((false, why.into()));
        }
        if !self.store_ok {
            self.persist_or_flag();
        } else if save {
            self.persist_battito(session);
        }
        Ok((true, String::new()))
    }

    /// Il tecnico annulla la richiesta ancora in attesa: il cliente non la vede più.
    pub fn cancel_request(&mut self, token: &Id, id: &Id, now: u64) -> Result<(), BrokerError> {
        let tech = self.tech(token, now)?;
        self.recheck(&tech, now)?;
        self.expire(now);
        {
            let Some(r) = self.requests.get_mut(id) else {
                return self.fail(now, "annulla richiesta", BrokerError::UnknownRequest);
            };
            if r.view.technician != tech.subject {
                return self.fail(now, "annulla richiesta", BrokerError::UnknownRequest);
            }
            let accepted_not_joined =
                matches!(r.state, RequestState::Accepted { .. }) && !r.joined[1] && !r.closed;
            if r.state != RequestState::Pending && !accepted_not_joined {
                return self.fail(now, "annulla richiesta", BrokerError::UnknownRequest);
            }
            r.state = RequestState::Cancelled;
            if accepted_not_joined {
                r.closed = true;
            }
        }
        if self
            .requests
            .get(id)
            .is_some_and(|r| r.closed && r.state == RequestState::Cancelled)
        {
            self.accepted.remove(id);
            self.note_assistance_end(id, now);
        }
        let who = tech.subject.clone();
        self.record(now, format!("{who} ha ANNULLATO la richiesta"));
        self.persist_or_flag();
        Ok(())
    }

    /// Chiude la sessione accettata: i due capi non possono più rientrare.
    pub fn close_session(&mut self, token: &Id, session: &Id, now: u64) -> Result<(), BrokerError> {
        let who = self.who_any(token, now)?;
        self.recheck(&who, now)?;
        let room = {
            let Some(r) = self.requests.get(session) else {
                return Err(BrokerError::UnknownRequest);
            };
            let right = r.machine == who.subject || r.view.technician == who.subject;
            if !right || !matches!(r.state, RequestState::Accepted { .. }) {
                return Err(BrokerError::JoinDenied);
            }
            r.room.unwrap_or(*session)
        };
        // La macchina chiude tutta la stanza. Un tecnico chiude solo il suo
        // collegamento; nel vecchio invito il primo tecnico chiude i colleghi.
        if who.kind.opens_machine() {
            self.shut(&room, now);
        }
        self.shut(session, now);
        self.close_connect_wait(session);
        self.record(
            now,
            format!("sessione {} chiusa da {}", hex(session), who.subject),
        );
        self.persist_or_flag();
        Ok(())
    }

    pub(crate) fn who_any(&self, token: &Id, now: u64) -> Result<CertBody, BrokerError> {
        let s = self.logins.get(token).ok_or(BrokerError::NotLoggedIn)?;
        if s.expires < now {
            return Err(BrokerError::NotLoggedIn);
        }
        let mut body = s.cert.clone();
        if body.kind.opens_machine() {
            body.subject = s.machine.clone();
        }
        Ok(body)
    }

    /// Il tecnico chiede di collegare il cellulare del cliente: solo il
    /// tecnico di quella sessione, già entrato nel relay, con il login valido.
    pub fn authorize_phone(
        &mut self,
        session: &Id,
        token: &Id,
        now: u64,
    ) -> Result<(), BrokerError> {
        let res = self.check_phone(session, token, now);
        let who = self
            .logins
            .get(token)
            .map(|s| s.cert.subject.clone())
            .unwrap_or_else(|| "sconosciuto".into());
        match &res {
            Ok(()) => self.record(
                now,
                format!("cellulare del cliente: invito del tecnico {who}"),
            ),
            Err(e) => self.record(now, format!("RIFIUTO cellulare per {who}: {e}")),
        }
        res
    }

    fn check_phone(&mut self, session: &Id, token: &Id, now: u64) -> Result<(), BrokerError> {
        let who = self.tech(token, now)?;
        self.recheck(&who, now)?;
        let r = self.requests.get(session).ok_or(BrokerError::JoinDenied)?;
        let ok = matches!(r.state, RequestState::Accepted { .. })
            && r.view.technician == who.subject
            && r.joined[1]
            && !r.closed
            && overdue(r, now, self.abandon_secs).is_none();
        if !ok {
            return Err(BrokerError::JoinDenied);
        }
        Ok(())
    }

    /// Risponde a una richiesta arrivata dalla rete.
    pub fn handle_api(&mut self, req: ApiRequest, now: u64) -> ApiResponse {
        let err = |e: BrokerError| ApiResponse::Error(e.to_string());
        if self.manutenzione
            && matches!(
                req,
                ApiRequest::Login { .. }
                    | ApiRequest::RegisterCode { .. }
                    | ApiRequest::LookupCode { .. }
                    | ApiRequest::ConnectRequest { .. }
            )
        {
            return ApiResponse::Error(
                "TERS Industry: manutenzione. Nessuna nuova assistenza. / TERS Industry: maintenance. No new assistance."
                    .into(),
            );
        }
        if (!self.audit_ok || !self.store_ok)
            && matches!(
                req,
                ApiRequest::Login { .. }
                    | ApiRequest::RegisterCode { .. }
                    | ApiRequest::LookupCode { .. }
                    | ApiRequest::ConnectRequest { .. }
            )
        {
            return ApiResponse::Error(
                "TERS Industry: disco non scrivibile. Nessuna nuova assistenza. Chiusure e blocchi restano. / TERS Industry: disk not writable. No new assistance. Close and block still work."
                    .into(),
            );
        }
        match req {
            ApiRequest::Challenge => match self.login_challenge(now) {
                Ok(c) => ApiResponse::Challenge {
                    challenge: c,
                    server_time: now,
                },
                Err(e) => err(e),
            },
            ApiRequest::Login {
                cert,
                challenge,
                sig,
                machine,
            } => {
                let cert = match Certificate::from_bytes(&cert) {
                    Ok(c) => c,
                    Err(e) => return err(e.into()),
                };
                match self.login_for(&cert, challenge, &sig, machine.as_deref(), now) {
                    Ok(token) => {
                        let subject = self
                            .logins
                            .get(&token)
                            .map(|s| s.machine.clone())
                            .unwrap_or_default();
                        ApiResponse::LoggedIn { token, subject }
                    }
                    Err(e) => err(e),
                }
            }
            ApiRequest::RequestSession {
                token,
                code,
                profile,
            } => {
                let qr = match SignedQr::parse(&code) {
                    Ok(q) => q,
                    Err(e) => return err(e.into()),
                };
                match self.request_session(&token, &qr, profile, now) {
                    Ok(id) => ApiResponse::RequestCreated {
                        id,
                        machine: self
                            .requests
                            .get(&id)
                            .map(|r| r.machine.clone())
                            .unwrap_or_default(),
                    },
                    Err(e) => err(e),
                }
            }
            ApiRequest::RequestState { token, id } => match self.request_state(&token, &id, now) {
                Ok(state) => ApiResponse::State(self.api_state(&id, state)),
                Err(e) => err(e),
            },
            ApiRequest::Pending { token } => match self.pending_for_login(&token, now) {
                Ok(v) => ApiResponse::Pending(v.map(|v| PendingView {
                    id: v.id,
                    technician: v.technician,
                    technician_org: v.technician_org,
                    requested: v.requested,
                    answer_by: v.answer_by,
                })),
                Err(e) => err(e),
            },
            ApiRequest::UploadLog { token, log } => match self.store_log(&token, &log, now) {
                Ok(h) => ApiResponse::LogStored(h),
                Err(e) => err(e),
            },
            ApiRequest::UploadLogPart {
                token,
                offset,
                total,
                data,
            } => match self.store_log_part(&token, offset, total, &data, now) {
                Ok(Ok(h)) => ApiResponse::LogStored(h),
                Ok(Err(next)) => ApiResponse::LogPart(next),
                Err(e) => err(e),
            },
            ApiRequest::Decide { token, decision } => {
                let d = match SignedDecision::from_bytes(&decision) {
                    Ok(d) => d,
                    Err(e) => return err(e.into()),
                };
                match self.decide_with_login(&token, &d, now) {
                    Ok(state) => ApiResponse::State(self.api_state(&d_id(&d), state)),
                    Err(e) => err(e),
                }
            }
            ApiRequest::CancelRequest { token, id } => {
                match self.cancel_request(&token, &id, now) {
                    Ok(()) => ApiResponse::Done,
                    Err(e) => err(e),
                }
            }
            ApiRequest::SessionClosed { token, session_id } => {
                match self.close_session(&token, &session_id, now) {
                    Ok(()) => ApiResponse::Done,
                    Err(e) => err(e),
                }
            }
            ApiRequest::SessionPulse { token, session_id } => {
                match self.session_pulse(&token, &session_id, now) {
                    Ok((open, reason)) => ApiResponse::SessionPulse { open, reason },
                    Err(e) => err(e),
                }
            }
            ApiRequest::CreateInvite { token, session_id } => {
                match self.create_invite(&token, &session_id, now) {
                    Ok((invite, expires)) => ApiResponse::InviteCreated { invite, expires },
                    Err(e) => err(e),
                }
            }
            ApiRequest::JoinInvite { token, invite } => {
                match self.join_invite(&token, &invite, now) {
                    Ok(id) => ApiResponse::RequestCreated {
                        id,
                        machine: self
                            .requests
                            .get(&id)
                            .map(|r| r.machine.clone())
                            .unwrap_or_default(),
                    },
                    Err(e) => err(e),
                }
            }
            ApiRequest::ListParty { token, session_id } => {
                match self.list_party(&token, &session_id, now) {
                    Ok(p) => ApiResponse::Party(p),
                    Err(e) => err(e),
                }
            }
            ApiRequest::PartyAction {
                token,
                session_id,
                op,
            } => match self.party_action(&token, &session_id, op, now) {
                Ok(p) => ApiResponse::Party(p),
                Err(e) => err(e),
            },
            ApiRequest::FetchUpdate { component } => match self.fetch_update_manifest(&component) {
                Ok(m) => ApiResponse::UpdateManifest(m),
                Err(e) => err(e),
            },
            ApiRequest::FetchUpdateFile {
                component,
                name,
                offset,
            } => match self.fetch_update_file(&component, &name, offset) {
                Ok((data, last)) => ApiResponse::UpdateChunk { data, last },
                Err(e) => err(e),
            },
            ApiRequest::ConnectChallenge { token } => match self.connect_challenge(&token, now) {
                Ok(nonce) => ApiResponse::ConnectChallenge {
                    nonce,
                    expires: now + ters_industry_proto::connect::CHALLENGE_SECS,
                },
                Err(e) => err(e),
            },
            ApiRequest::AskInstall {
                token,
                install_id,
                install_key,
                nonce,
                install_sig,
            } => match self.chiedi_pc(&token, &install_id, &install_key, &nonce, &install_sig, now)
            {
                Ok(approved) => ApiResponse::Install { approved },
                Err(e) => err(e),
            },
            ApiRequest::RegisterCode {
                token,
                code,
                install_id,
                nonce,
                hw_sig,
                install_sig,
            } => match self.register_code(
                &token,
                &code,
                &install_id,
                &nonce,
                &hw_sig,
                &install_sig,
                now,
            ) {
                Ok(expires) => ApiResponse::CodeRegistered { expires },
                Err(e) => err(e),
            },
            ApiRequest::LookupCode {
                token,
                code,
                install_id,
                nonce,
                hw_sig,
                install_sig,
            } => match self.lookup_code(
                &token,
                &code,
                &install_id,
                &nonce,
                &hw_sig,
                &install_sig,
                now,
            ) {
                Ok((customer, machine, expires, colleague)) => ApiResponse::LookupResult {
                    customer,
                    machine,
                    expires,
                    colleague,
                },
                Err(BrokerError::TooManyAttempts) => err(BrokerError::TooManyAttempts),
                Err(_) => ApiResponse::Error(codici::INVALID_CODE.into()),
            },
            ApiRequest::ConnectRequest {
                token,
                first,
                second,
                install_id,
                nonce,
                hw_sig,
                install_sig,
                session_id,
                cert,
                ephemeral,
                requested,
            } => match self.connect_request(
                collegamento::ConnectOffer {
                    token: &token,
                    first: &first,
                    second: &second,
                    install_id: &install_id,
                    nonce: &nonce,
                    hw_sig: &hw_sig,
                    install_sig: &install_sig,
                    session_id,
                    cert: &cert,
                    ephemeral,
                    requested,
                },
                now,
            ) {
                Ok(session_id) => ApiResponse::ConnectOffered { session_id },
                Err(BrokerError::TooManyAttempts) => err(BrokerError::TooManyAttempts),
                Err(_) => ApiResponse::Error(codici::INVALID_CODE.into()),
            },
            ApiRequest::PendingConnect { token } => match self.pending_connect(&token, now) {
                Ok(view) => ApiResponse::PendingConnect(view),
                Err(e) => err(e),
            },
            ApiRequest::ConsentResponse {
                token,
                session_id,
                accept,
                grant,
                cert,
                ephemeral,
                install_id,
                nonce,
                hw_sig,
                install_sig,
            } => match self.consent_response(
                collegamento::ConsentOffer {
                    token: &token,
                    session_id,
                    accept,
                    grant,
                    cert: &cert,
                    ephemeral,
                    install_id: &install_id,
                    nonce: &nonce,
                    hw_sig: &hw_sig,
                    install_sig: &install_sig,
                },
                now,
            ) {
                Ok(_) => ApiResponse::Done,
                Err(e) => err(e),
            },
            ApiRequest::ConnectCancel { token, session_id } => {
                match self.connect_cancel(&token, &session_id, now) {
                    Ok(()) => ApiResponse::Done,
                    Err(e) => err(e),
                }
            }
            ApiRequest::ConnectState { token, session_id } => {
                match self.connect_state(&token, &session_id, now) {
                    Ok(wait) => ApiResponse::ConnectWait(wait),
                    Err(e) => err(e),
                }
            }
            ApiRequest::ConsumeCode {
                token,
                first,
                second,
                technician,
                install_id,
                nonce,
                hw_sig,
                install_sig,
            } => match self.consume_code(
                &token,
                &first,
                &second,
                &technician,
                &install_id,
                &nonce,
                &hw_sig,
                &install_sig,
                now,
            ) {
                Ok(()) => ApiResponse::Done,
                Err(e) => err(e),
            },
            ApiRequest::RevokeCode {
                token,
                code,
                install_id,
                nonce,
                hw_sig,
                install_sig,
            } => match self.revoke_code(
                &token,
                &code,
                &install_id,
                &nonce,
                &hw_sig,
                &install_sig,
                now,
            ) {
                Ok(()) => ApiResponse::Done,
                Err(e) => err(e),
            },
        }
    }

    fn api_state(&self, id: &Id, state: RequestState) -> ApiState {
        match state {
            RequestState::Pending => ApiState::Pending,
            RequestState::Rejected => ApiState::Rejected,
            RequestState::TimedOut => ApiState::TimedOut,
            RequestState::Cancelled => ApiState::Cancelled,
            RequestState::Accepted { profile, language } => {
                let r = self.requests.get(id);
                ApiState::Accepted {
                    profile,
                    language,
                    session_id: *id,
                    machine: r.map(|r| r.machine.clone()).unwrap_or_default(),
                    technician: r.map(|r| r.view.technician.clone()).unwrap_or_default(),
                }
            }
        }
    }

    /// Numero di codici già usati ricordati.
    pub fn used_codes(&self) -> usize {
        self.nonces.len()
    }

    /// Sfide di login ancora aperte.
    pub fn open_challenges(&self) -> usize {
        self.challenges.len()
    }

    /// Vero se il soggetto è bloccato.
    pub fn is_blocked(&self, subject: &str) -> bool {
        self.blocked(subject)
    }

    /// Ripristina l'archivio da una copia. Il centralino deve essere spento.
    pub fn restore_storage(dir: &Path, from: Option<&Path>) -> Result<std::path::PathBuf, String> {
        let src = store::restore_from(dir, from)?;
        std::fs::write(dir.join("ripristinato"), b"1").map_err(|e| e.to_string())?;
        Ok(src)
    }

    fn riallinea_blocchi(&mut self, dir: &Path) -> Result<(), String> {
        let entries = audit::entries(&dir.join("registro.log"))?;
        for e in entries {
            if let Some(rest) = e.what.strip_prefix("blocco: ") {
                let subject = rest.split(" (").next().unwrap_or("").trim();
                if !subject.is_empty() {
                    let motivo = rest
                        .split_once(" (")
                        .map_or("", |(_, m)| m.trim_end_matches(')'));
                    self.blocks.insert(
                        subject.to_string(),
                        stato::Blocco {
                            motivo: motivo.to_owned(),
                            autore: String::new(),
                            da: Some(e.at),
                            cambiato: None,
                        },
                    );
                }
            } else if let Some(subject) = e.what.strip_prefix("sblocco: ") {
                self.togli_blocco(subject.trim());
            } else if let Some(voce) = e.what.strip_prefix(pc::TOLTO) {
                let voce = voce.split(' ').next().unwrap_or("");
                let da_togliere: Vec<_> = self
                    .assoc
                    .approvate()
                    .map(assoc::Association::impronta)
                    .filter(|i| ters_industry_core_crypto::hex(i) == voce)
                    .collect();
                for i in da_togliere {
                    self.assoc.togli(&i);
                }
            } else if let Some(identita) = e.what.strip_prefix("chiavi ritirate: ") {
                self.applica_taglio(identita.trim(), e.at);
            } else if let Some(rest) = e.what.strip_prefix("chiave riammessa: ")
                && let Some((seriale, identita)) = rest.split_once(' ')
                && let Some(seriale) = seriale_da_hex(seriale)
            {
                self.riammessi.insert(seriale, identita.trim().to_owned());
            }
        }
        let _ = std::fs::remove_file(dir.join("ripristinato"));
        self.persist_or_flag();
        Ok(())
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

    /// Registra un'azione della console: chi, cosa, quando.
    pub fn record_console(&mut self, now: u64, who: &str, what: &str) {
        self.record(now, format!("console: {who}: {what}"));
        self.persist_or_flag();
    }

    /// Carica un certificato già firmato dalla CA (macchina o tecnico).
    pub fn load_signed_cert(&mut self, cert: Certificate, now: u64) -> Result<String, BrokerError> {
        if !self.disco_ok() {
            return self.fail(now, "carico certificato", BrokerError::AuditUnavailable);
        }
        let kind = cert.peek()?.kind;
        match kind {
            CertKind::Machine => self.register_machine(cert, now),
            CertKind::Master => match self.verify_cert(&cert, CertKind::Master, now) {
                Ok(body) => {
                    self.record(
                        now,
                        format!(
                            "USO MASTER: certificato caricato {} del cliente {}",
                            body.subject, body.organization
                        ),
                    );
                    self.masters.insert(Self::chiave_mappa(&body), cert);
                    self.persist_or_flag();
                    Ok(body.subject)
                }
                Err(e) => self.fail(now, "carico master", e.into()),
            },
            CertKind::Technician => match self.verify_cert(&cert, CertKind::Technician, now) {
                Ok(body) => {
                    self.record(now, format!("tecnico caricato: {}", body.subject));
                    self.technicians.insert(Self::chiave_mappa(&body), cert);
                    self.persist_or_flag();
                    Ok(body.subject)
                }
                Err(e) => self.fail(now, "carico tecnico", e.into()),
            },
            CertKind::Administrator => self.fail(now, "carico certificato", BrokerError::WrongRole),
        }
    }

    /// Sostituisce l'elenco di revoca solo se è firmato, fresco e non più vecchio
    /// di quello già in uso.
    pub fn load_signed_crl(&mut self, crl: RevocationList, now: u64) -> Result<(), BrokerError> {
        let incoming = self.verify_crl(&crl, now)?;
        if let Ok(current) = self.crl.peek()
            && incoming.issued_at < current.issued_at
        {
            return self.fail(
                now,
                "carico revoche",
                BrokerError::Proto(ProtoError::Decode(
                    "elenco di revoca più vecchio di quello in uso".into(),
                )),
            );
        }
        self.update_revocations(crl, now);
        self.record(
            now,
            format!(
                "elenco di revoca caricato: {} seriali, emesso {}",
                incoming.revoked.len(),
                incoming.issued_at
            ),
        );
        if self.persist().is_err() {
            return self.fail(now, "carico revoche", BrokerError::AuditUnavailable);
        }
        Ok(())
    }

    /// Chiude una sessione dalla console. I due capi non possono più rientrare.
    pub fn admin_close_session(&mut self, session: &Id, now: u64) -> Result<(), BrokerError> {
        let Some(r) = self.requests.get(session) else {
            return Err(BrokerError::UnknownRequest);
        };
        if !matches!(r.state, RequestState::Accepted { .. }) {
            return Err(BrokerError::UnknownRequest);
        }
        let room = r.room.unwrap_or(*session);
        let membri: Vec<Id> = self
            .rooms
            .get(&room)
            .map(|room| room.members.iter().map(|m| m.session_id).collect())
            .unwrap_or_else(|| vec![*session]);
        for id in membri {
            self.shut(&id, now);
        }
        self.shut(&room, now);
        self.record(
            now,
            format!("sessione {} chiusa dalla console", hex(session)),
        );
        self.persist_or_flag();
        Ok(())
    }

    /// Macchine note al centralino.
    pub fn machines_view(&self) -> Vec<(String, String, bool)> {
        let mut v: Vec<_> = self
            .machines
            .values()
            .filter_map(|cert| {
                let body = cert.peek().ok()?;
                Some((
                    body.subject.clone(),
                    body.organization,
                    self.blocks.contains_key(&body.person_id) || self.blocked(&body.subject),
                ))
            })
            .collect();
        v.sort_by(|a, b| a.0.cmp(&b.0));
        v
    }

    /// Tecnici visti almeno una volta o caricati da certificato firmato.
    pub fn technicians_view(&self) -> Vec<(String, String, bool)> {
        let mut v: Vec<_> = self
            .technicians
            .values()
            .filter_map(|cert| {
                let body = cert.peek().ok()?;
                Some((
                    body.subject.clone(),
                    body.organization,
                    self.blocks.contains_key(&body.person_id) || self.blocked(&body.subject),
                ))
            })
            .collect();
        v.sort_by(|a, b| a.0.cmp(&b.0));
        v
    }

    /// Sessioni accettate ancora aperte.
    pub fn sessions_view(&self) -> Vec<(Id, String, String, u64)> {
        let mut v: Vec<_> = self
            .requests
            .iter()
            .filter(|(_, r)| matches!(r.state, RequestState::Accepted { .. }) && !r.closed)
            .map(|(id, r)| {
                (
                    *id,
                    r.machine.clone(),
                    r.view.technician.clone(),
                    r.accepted_at.unwrap_or(0),
                )
            })
            .collect();
        v.sort_by_key(|b| std::cmp::Reverse(b.3));
        v
    }

    /// Richieste ancora in archivio.
    pub fn requests_view(&self) -> Vec<(Id, String, String, String)> {
        let mut v: Vec<_> = self
            .requests
            .iter()
            .map(|(id, r)| {
                let state = match &r.state {
                    RequestState::Pending => "in attesa",
                    RequestState::Accepted { .. } => "accettata",
                    RequestState::Rejected => "rifiutata",
                    RequestState::TimedOut => "scaduta",
                    RequestState::Cancelled => "annullata",
                };
                (
                    *id,
                    r.machine.clone(),
                    r.view.technician.clone(),
                    state.into(),
                )
            })
            .collect();
        v.sort_by(|a, b| a.2.cmp(&b.2));
        v
    }

    /// Master caricati.
    pub fn masters_view(&self) -> Vec<(String, String, bool)> {
        let mut v: Vec<_> = self
            .masters
            .values()
            .filter_map(|cert| {
                let body = cert.peek().ok()?;
                Some((
                    body.subject.clone(),
                    body.organization,
                    self.blocks.contains_key(&body.person_id) || self.blocked(&body.subject),
                ))
            })
            .collect();
        v.sort_by(|a, b| a.0.cmp(&b.0));
        v
    }

    /// Toglie una chiave dal centralino e chiude le sue sessioni. Non rientra
    /// da sola: per usarla ancora va aggiunta di nuovo con la chiave madre.
    pub fn remove_key(&mut self, subject: &str, now: u64) -> Result<(), String> {
        if !self.disco_ok() {
            return Err(BrokerError::AuditUnavailable.to_string());
        }
        if self.person_ids_named(subject).len() > 1 {
            return Err(OMONIMI.into());
        }
        let mut identita: Vec<String> = self
            .corpi()
            .filter(|b| b.subject == subject || b.person_id == subject)
            .map(|b| Self::identita(&b))
            .collect();
        identita.sort();
        identita.dedup();
        if identita.is_empty() {
            return Err(
                "TERS Industry: chiave non trovata. / TERS Industry: key not found.".into(),
            );
        }
        self.record(now, format!("chiave rimossa: {subject}"));
        self.close_sessions_of(subject, now, "chiave rimossa");
        for i in &identita {
            self.taglia(i, now);
        }
        Self::togli_nome(&mut self.machines, subject);
        Self::togli_nome(&mut self.technicians, subject);
        Self::togli_nome(&mut self.masters, subject);
        self.persist()
    }

    /// Soggetti bloccati.
    pub fn blocks_view(&self) -> Vec<(String, String)> {
        let mut v: Vec<_> = self
            .blocks
            .iter()
            .map(|(s, r)| (s.clone(), r.motivo.clone()))
            .collect();
        v.sort_by(|a, b| a.0.cmp(&b.0));
        v
    }

    /// Seriali revocati nell'elenco attuale (solo dopo verifica).
    pub fn revocations_view(&self, now: u64) -> Result<Vec<[u8; 16]>, BrokerError> {
        Ok(self.verify_crl(&self.crl, now)?.revoked)
    }

    fn master_dir(&self) -> Option<std::path::PathBuf> {
        self.logs_dir
            .as_ref()
            .and_then(|p| p.parent().map(|d| d.join("master")))
    }

    fn load_masters(&mut self, dir: &Path) -> Result<(), String> {
        let folder = dir.join("master");
        if !folder.is_dir() {
            return Ok(());
        }
        for e in std::fs::read_dir(&folder).map_err(|e| e.to_string())? {
            let e = e.map_err(|e| e.to_string())?;
            if e.path().extension().and_then(|s| s.to_str()) != Some("cert") {
                continue;
            }
            let cert =
                Certificate::from_bytes(&std::fs::read(e.path()).map_err(|e| e.to_string())?)
                    .map_err(|e| e.to_string())?;
            let body = cert.peek().map_err(|e| e.to_string())?;
            let key = if body.person_id.is_empty() {
                body.subject
            } else {
                body.person_id
            };
            self.masters.insert(key, cert);
        }
        Ok(())
    }

    fn save_masters(&self) -> Result<(), String> {
        let Some(folder) = self.master_dir() else {
            return Ok(());
        };
        std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        if let Ok(rd) = std::fs::read_dir(&folder) {
            for e in rd.flatten() {
                let keep = e
                    .path()
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .is_some_and(|s| {
                        self.masters
                            .values()
                            .any(|c| c.peek().ok().is_some_and(|b| b.subject == s))
                    });
                if !keep {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
        for cert in self.masters.values() {
            let body = cert.peek().map_err(|e| e.to_string())?;
            let bytes = cert.to_bytes().map_err(|e| e.to_string())?;
            std::fs::write(folder.join(format!("{}.cert", body.subject)), bytes)
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    /// Cartella dei dati, se il centralino ha un archivio.
    pub fn logs_dir(&self) -> Option<&Path> {
        self.logs_dir.as_deref()
    }

    /// Cartella dati, se c'è un archivio.
    pub fn cartella_dati(&self) -> Option<std::path::PathBuf> {
        self.logs_dir
            .as_ref()
            .and_then(|p| p.parent())
            .map(Path::to_path_buf)
    }

    /// Fin dove è scritto il registro: serve a firmarlo senza fermare il server.
    pub fn punto_registro(&self) -> audit::Punto {
        self.audit.punto()
    }

    /// Firma periodica della catena, se il registro è su disco.
    pub fn seal_audit(
        &mut self,
        key: &dyn ters_industry_core_crypto::Signer,
        now: u64,
    ) -> Result<(), String> {
        let Some(dir) = self.cartella_dati() else {
            return Ok(());
        };
        let esito = audit::seal(&dir, &self.punto_registro(), key, now);
        self.firmato(now, esito.map(|_| ()))
    }

    /// Registra l'esito di una firma fatta fuori dal centralino.
    pub fn firmato(&mut self, now: u64, esito: Result<(), String>) -> Result<(), String> {
        if esito.is_ok() {
            self.record(now, "firma periodica del registro");
        }
        self.esito(stato::FIRMA, now, esito.clone());
        esito
    }
}

/// Perché una sessione aperta va chiusa per il solo passare del tempo.
/// Una sessione collegata ma ferma non si chiude. Si chiude se mancano i
/// battiti di entrambi i capi oltre `abandon`, o se un certificato è scaduto.
fn overdue(r: &Request, now: u64, abandon: u64) -> Option<&'static str> {
    if now > r.machine_until || now > r.tech_until {
        Some("certificate expired")
    } else if matches!(r.state, RequestState::Accepted { .. })
        && !r.closed
        && side_missed(r.pulse_machine, r.accepted_at, now, abandon)
        && side_missed(r.pulse_tech, r.accepted_at, now, abandon)
    {
        Some("both sides silent")
    } else {
        None
    }
}

fn side_missed(pulse: Option<u64>, accepted_at: Option<u64>, now: u64, abandon: u64) -> bool {
    let Some(start) = pulse.or(accepted_at) else {
        return false;
    };
    now.saturating_sub(start) > abandon
}

fn note_pulse(r: &mut Request, machine: bool, now: u64) {
    if machine {
        r.pulse_machine = Some(now);
    } else {
        r.pulse_tech = Some(now);
    }
    r.last_pulse = Some(now);
}

fn d_id(d: &SignedDecision) -> Id {
    d.request_id_hint().unwrap_or([0; 16])
}
