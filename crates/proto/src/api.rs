//! Messaggi tra i programmi (tecnico, cliente) e il centralino.
//! Viaggiano sullo stesso canale QUIC del relay, in CBOR.

use crate::ProtoError;
use crate::connect::ConsentGrant;
use crate::party::{PartyOp, PartyView};
use crate::session::Profile;
use crate::signed::{from_cbor, to_cbor};
use serde::{Deserialize, Serialize};

/// Dimensione massima di un pezzo di registro (sta in un messaggio API da 64 KiB).
pub const LOG_PART: usize = 48 * 1024;

/// Richiesta al centralino.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ApiRequest {
    /// Sfida per il login (e ora del server).
    Challenge,
    /// Login con il certificato (tecnico o macchina) e la firma della sfida.
    Login {
        /// Certificato CBOR.
        #[serde(with = "serde_bytes")]
        cert: Vec<u8>,
        /// Sfida ricevuta.
        challenge: [u8; 16],
        /// Firma della sfida.
        #[serde(with = "serde_bytes")]
        sig: Vec<u8>,
        /// Macchina da aprire. Obbligatoria per la chiave master.
        #[serde(default)]
        machine: Option<String>,
    },
    /// Il tecnico presenta il codice del cliente.
    RequestSession {
        /// Token di login.
        token: [u8; 16],
        /// Codice di assistenza (testo o base45).
        code: String,
        /// Profilo richiesto.
        profile: Profile,
    },
    /// Il tecnico chiede lo stato della sua richiesta.
    RequestState {
        /// Token di login.
        token: [u8; 16],
        /// Richiesta.
        id: [u8; 16],
    },
    /// La macchina chiede se c'è una richiesta in attesa.
    Pending {
        /// Token di login della macchina.
        token: [u8; 16],
    },
    /// Un capo consegna il registro della sessione, firmato e cifrato per la
    /// chiave dei registri (il centralino lo conserva senza poterlo leggere).
    UploadLog {
        /// Token di login.
        token: [u8; 16],
        /// Registro chiuso ([`crate::SealedLog`] in CBOR).
        #[serde(with = "serde_bytes")]
        log: Vec<u8>,
    },
    /// Come `UploadLog`, a pezzi, per i registri più grandi di un messaggio
    /// (sessioni lunghe con molta chat). I pezzi vanno inviati in ordine;
    /// all'ultimo il centralino controlla e conserva il registro intero.
    UploadLogPart {
        /// Token di login.
        token: [u8; 16],
        /// Posizione del pezzo nel registro.
        offset: u64,
        /// Dimensione totale del registro.
        total: u64,
        /// Pezzo (al massimo [`LOG_PART`] byte).
        #[serde(with = "serde_bytes")]
        data: Vec<u8>,
    },
    /// La macchina risponde «Accetta» / «Rifiuta» (risposta firmata).
    Decide {
        /// Token di login della macchina.
        token: [u8; 16],
        /// Risposta firmata, CBOR.
        #[serde(with = "serde_bytes")]
        decision: Vec<u8>,
    },
    /// Il tecnico annulla la propria richiesta ancora in attesa.
    CancelRequest {
        /// Token di login del tecnico.
        token: [u8; 16],
        /// Richiesta da annullare.
        id: [u8; 16],
    },
    /// Un capo dichiara chiusa la sessione già accettata: niente riconnessione.
    SessionClosed {
        /// Token di login.
        token: [u8; 16],
        /// Sessione.
        session_id: [u8; 16],
    },
    /// Battito a sessione aperta: revoca, durata massima e inattività.
    SessionPulse {
        /// Token di login.
        token: [u8; 16],
        /// Sessione.
        session_id: [u8; 16],
    },
    /// Un tecnico già in sessione crea un invito per un collega.
    CreateInvite {
        /// Token di login del tecnico.
        token: [u8; 16],
        /// Stanza (sessione del primo tecnico) o la propria sessione.
        session_id: [u8; 16],
    },
    /// Un collega presenta il codice di invito: serve un nuovo «Accetta».
    JoinInvite {
        /// Token di login del tecnico invitato.
        token: [u8; 16],
        /// Codice del vecchio invito.
        invite: String,
    },
    /// Elenco dei partecipanti della stanza.
    ListParty {
        /// Token di login (macchina o tecnico della stanza).
        token: [u8; 16],
        /// Stanza o sessione di un partecipante.
        session_id: [u8; 16],
    },
    /// Gettone, caccia, passaggio. La macchina (operatore) e i tecnici
    /// possono solo le azioni del proprio ruolo.
    PartyAction {
        /// Token di login.
        token: [u8; 16],
        /// Stanza o sessione di un partecipante.
        session_id: [u8; 16],
        /// Azione.
        op: PartyOp,
    },
    /// Manifesto firmato dell'aggiornamento, se il centralino ne ha uno.
    FetchUpdate {
        /// Componente: tecnico, cliente o centralino.
        component: String,
    },
    /// Un file dell'aggiornamento, a pezzi.
    FetchUpdateFile {
        /// Componente.
        component: String,
        /// Nome del file nel manifesto.
        name: String,
        /// Posizione.
        offset: u64,
    },
    /// Sfida per firmare un messaggio del nuovo collegamento.
    ConnectChallenge {
        /// Token di login.
        token: [u8; 16],
    },
    /// Il cliente registra la prima parte del codice.
    RegisterCode {
        /// Token di login della macchina.
        token: [u8; 16],
        /// Prima parte. Non va nei log.
        code: SecretCode,
        /// Identificativo dell'installazione.
        install_id: String,
        /// Numero casuale del server.
        nonce: [u8; 32],
        /// Firma della chiave hardware.
        #[serde(with = "serde_bytes")]
        hw_sig: Vec<u8>,
        /// Firma della chiave di installazione.
        #[serde(with = "serde_bytes")]
        install_sig: Vec<u8>,
    },
    /// Il tecnico presenta la prima parte.
    LookupCode {
        /// Token di login del tecnico.
        token: [u8; 16],
        /// Prima parte. Non va nei log.
        code: SecretCode,
        /// Identificativo dell'installazione.
        install_id: String,
        /// Numero casuale del server.
        nonce: [u8; 32],
        /// Firma della chiave hardware.
        #[serde(with = "serde_bytes")]
        hw_sig: Vec<u8>,
        /// Firma della chiave di installazione.
        #[serde(with = "serde_bytes")]
        install_sig: Vec<u8>,
    },
    /// Il tecnico preme Collegati con il codice completo.
    ConnectRequest {
        /// Token di login del tecnico.
        token: [u8; 16],
        /// Prima parte.
        first: SecretCode,
        /// Seconda parte, creata dal tecnico.
        second: SecretCode,
        /// Identificativo dell'installazione.
        install_id: String,
        /// Numero casuale del server.
        nonce: [u8; 32],
        /// Firma della chiave hardware.
        #[serde(with = "serde_bytes")]
        hw_sig: Vec<u8>,
        /// Firma della chiave di installazione.
        #[serde(with = "serde_bytes")]
        install_sig: Vec<u8>,
        /// Identificativo di sessione creato dal tecnico.
        session_id: [u8; 16],
        /// Certificato del tecnico, CBOR.
        #[serde(with = "serde_bytes")]
        cert: Vec<u8>,
        /// Dati effimeri del tecnico per il nuovo canale.
        ephemeral: [u8; 32],
        /// Permessi chiesti per questo cliente. Il valore predefinito è solo visione.
        requested: crate::Profile,
    },
    /// La macchina chiede se c'è una richiesta del nuovo collegamento.
    PendingConnect {
        /// Token di login della macchina.
        token: [u8; 16],
    },
    /// Il cliente consente o rifiuta, con firma di approvazione.
    ConsentResponse {
        /// Token di login della macchina.
        token: [u8; 16],
        /// Sessione.
        session_id: [u8; 16],
        /// Vero = Consenti.
        accept: bool,
        /// Completo o parziale.
        grant: ConsentGrant,
        /// Certificato della macchina, CBOR.
        #[serde(with = "serde_bytes")]
        cert: Vec<u8>,
        /// Dati effimeri del cliente.
        ephemeral: [u8; 32],
        /// Identificativo dell'installazione.
        install_id: String,
        /// Numero casuale del server.
        nonce: [u8; 32],
        /// Firma della chiave hardware.
        #[serde(with = "serde_bytes")]
        hw_sig: Vec<u8>,
        /// Firma della chiave di installazione.
        #[serde(with = "serde_bytes")]
        install_sig: Vec<u8>,
    },
    /// Il tecnico chiede l'esito del consenso.
    ConnectState {
        /// Token di login del tecnico.
        token: [u8; 16],
        /// Sessione.
        session_id: [u8; 16],
    },
    /// Il tecnico annulla la richiesta prima della risposta del cliente.
    ConnectCancel {
        /// Token di login del tecnico.
        token: [u8; 16],
        /// Sessione.
        session_id: [u8; 16],
    },
    /// Il cliente consente: il codice si brucia.
    ConsumeCode {
        /// Token di login della macchina.
        token: [u8; 16],
        /// Prima parte.
        first: SecretCode,
        /// Seconda parte.
        second: SecretCode,
        /// Nome del tecnico che ha prenotato.
        technician: String,
        /// Identificativo dell'installazione.
        install_id: String,
        /// Numero casuale del server.
        nonce: [u8; 32],
        /// Firma della chiave hardware.
        #[serde(with = "serde_bytes")]
        hw_sig: Vec<u8>,
        /// Firma della chiave di installazione.
        #[serde(with = "serde_bytes")]
        install_sig: Vec<u8>,
    },
    /// Questo PC chiede di essere approvato per la chiave appena entrata.
    AskInstall {
        /// Token di login.
        token: [u8; 16],
        /// Identificativo dell'installazione.
        install_id: String,
        /// Chiave pubblica dell'installazione, SEC1.
        #[serde(with = "serde_bytes")]
        install_key: Vec<u8>,
        /// Numero casuale del server.
        nonce: [u8; 32],
        /// Firma della chiave di installazione.
        #[serde(with = "serde_bytes")]
        install_sig: Vec<u8>,
    },
    /// Il cliente rifiuta, toglie la chiave o chiude: il codice si revoca.
    RevokeCode {
        /// Token di login della macchina.
        token: [u8; 16],
        /// Prima parte.
        code: SecretCode,
        /// Identificativo dell'installazione.
        install_id: String,
        /// Numero casuale del server.
        nonce: [u8; 32],
        /// Firma della chiave hardware.
        #[serde(with = "serde_bytes")]
        hw_sig: Vec<u8>,
        /// Firma della chiave di installazione.
        #[serde(with = "serde_bytes")]
        install_sig: Vec<u8>,
    },
}

/// Codice in transito. In `Debug` non compare il valore.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecretCode(pub String);

impl std::fmt::Debug for SecretCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SecretCode(..)")
    }
}

/// Richiesta in attesa vista dal cliente.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingView {
    /// Identificativo della richiesta (diventa l'ID della sessione).
    pub id: [u8; 16],
    /// Nome del tecnico, dal certificato verificato dal centralino.
    pub technician: String,
    /// Ruolo o azienda del tecnico.
    pub technician_org: String,
    /// Profilo richiesto.
    pub requested: Profile,
    /// Entro quando rispondere (secondi Unix, ora del server).
    pub answer_by: u64,
}

/// Stato di una richiesta.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ApiState {
    /// In attesa del cliente.
    Pending,
    /// Accettata: si può aprire il canale con questo ID di sessione.
    Accepted {
        /// Profilo concesso.
        profile: Profile,
        /// Lingua del cliente.
        language: String,
        /// ID della sessione per il relay.
        session_id: [u8; 16],
        /// Macchina.
        machine: String,
        /// Tecnico.
        technician: String,
    },
    /// Rifiutata dal cliente.
    Rejected,
    /// Nessuna risposta in tempo.
    TimedOut,
    /// Annullata dal tecnico prima della risposta del cliente.
    Cancelled,
}

/// Risposta del centralino.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ApiResponse {
    /// Sfida e ora del server.
    Challenge {
        /// Sfida monouso.
        challenge: [u8; 16],
        /// Ora del server (secondi Unix).
        server_time: u64,
    },
    /// Login riuscito.
    LoggedIn {
        /// Token da usare nelle richieste.
        token: [u8; 16],
        /// Nome verificato (tecnico o macchina).
        subject: String,
    },
    /// Richiesta creata.
    RequestCreated {
        /// Identificativo.
        id: [u8; 16],
        /// Macchina verificata dal QR.
        machine: String,
    },
    /// Stato di una richiesta.
    State(ApiState),
    /// Richiesta in attesa per la macchina, se c'è.
    Pending(Option<PendingView>),
    /// Registro conservato; SHA-256 del registro cifrato.
    LogStored([u8; 32]),
    /// Pezzo di registro ricevuto: inviare il successivo da questa posizione.
    LogPart(u64),
    /// Errore, con il motivo.
    Error(String),
    /// Richiesta annullata o sessione chiusa.
    Done,
    /// Esito del battito di sessione.
    SessionPulse {
        /// `true` se la sessione può continuare.
        open: bool,
        /// Motivo se la sessione è chiusa.
        reason: String,
    },
    /// Invito creato.
    InviteCreated {
        /// Codice da dare al collega.
        invite: String,
        /// Scadenza (secondi Unix).
        expires: u64,
    },
    /// Elenco della stanza.
    Party(PartyView),
    /// Manifesto firmato, oppure nessuno.
    UpdateManifest(
        /// Manifesto CBOR firmato.
        #[serde(with = "serde_bytes_opt")]
        Option<Vec<u8>>,
    ),
    /// Pezzo di file dell'aggiornamento.
    UpdateChunk {
        /// Byte.
        #[serde(with = "serde_bytes")]
        data: Vec<u8>,
        /// Fine del file.
        last: bool,
    },
    /// Sfida per il nuovo collegamento.
    ConnectChallenge {
        /// Numero casuale monouso.
        nonce: [u8; 32],
        /// Scadenza (secondi Unix, ora del server).
        expires: u64,
    },
    /// Codice registrato.
    CodeRegistered {
        /// Scadenza (secondi Unix, ora del server).
        expires: u64,
    },
    /// Prima parte accettata: nome cliente e macchina dal certificato.
    LookupResult {
        /// Cliente (organizzazione della macchina).
        customer: String,
        /// Macchina.
        machine: String,
        /// Scadenza del codice (secondi Unix, ora del server).
        expires: u64,
        /// Vero se la macchina ha già una sessione aperta: è l'invito di un collega.
        colleague: bool,
    },
    /// Richiesta di collegamento inoltrata, con sessione.
    ConnectOffered {
        /// Sessione.
        session_id: [u8; 16],
    },
    /// Richiesta in attesa per la macchina, se c'è.
    PendingConnect(Option<PendingConnectView>),
    /// Esito del consenso, visto dal tecnico.
    ConnectWait(ConnectWait),
    /// Risposta a `AskInstall`.
    Install {
        /// Vero se questo PC è approvato per la chiave. Falso: decide l'IT.
        approved: bool,
    },
}

/// Richiesta del nuovo collegamento vista dal cliente.
/// Il cliente verifica da solo certificato e firma: non si fida del server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingConnectView {
    /// Sessione.
    pub session_id: [u8; 16],
    /// Prima parte.
    pub first: SecretCode,
    /// Seconda parte.
    pub second: SecretCode,
    /// Certificato del tecnico.
    #[serde(with = "serde_bytes")]
    pub cert: Vec<u8>,
    /// Dati effimeri del tecnico.
    pub ephemeral: [u8; 32],
    /// Numero casuale firmato dal tecnico.
    pub nonce: [u8; 32],
    /// Firma hardware del tecnico.
    #[serde(with = "serde_bytes")]
    pub hw_sig: Vec<u8>,
    /// Installazione del tecnico.
    pub install_id: String,
    /// Seriale della chiave del tecnico.
    pub key_serial: String,
    /// Nome del tecnico, dal certificato verificato dal centralino.
    pub technician: String,
    /// Ruolo o azienda.
    pub technician_org: String,
    /// Entro quando rispondere.
    pub answer_by: u64,
    /// Permessi chiesti dal tecnico, firmati nella richiesta.
    pub requested: crate::Profile,
}

/// Stato della richiesta di collegamento, visto dal tecnico.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConnectWait {
    /// In attesa del cliente.
    Pending,
    /// Il cliente ha consentito.
    Accepted {
        /// Consenso firmato.
        grant: ConsentGrant,
        /// Profilo della sessione.
        profile: Profile,
        /// Certificato della macchina.
        #[serde(with = "serde_bytes")]
        cert: Vec<u8>,
        /// Dati effimeri del cliente.
        ephemeral: [u8; 32],
        /// Numero casuale firmato dal cliente.
        nonce: [u8; 32],
        /// Firma hardware del cliente.
        #[serde(with = "serde_bytes")]
        hw_sig: Vec<u8>,
        /// Installazione del cliente.
        install_id: String,
        /// Seriale della chiave del cliente.
        key_serial: String,
        /// Macchina.
        machine: String,
    },
    /// Il cliente ha rifiutato.
    Rejected,
    /// Nessuna risposta in tempo.
    TimedOut,
}

/// `Option<Vec<u8>>` come byte CBOR.
mod serde_bytes_opt {
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(v: &Option<Vec<u8>>, s: S) -> Result<S::Ok, S::Error> {
        match v {
            Some(b) => s.serialize_some(&serde_bytes::Bytes::new(b)),
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Vec<u8>>, D::Error> {
        let v: Option<serde_bytes::ByteBuf> = Option::deserialize(d)?;
        Ok(v.map(|b| b.into_vec()))
    }
}

impl ApiRequest {
    /// Serializza.
    pub fn to_bytes(&self) -> Result<Vec<u8>, ProtoError> {
        to_cbor(self)
    }
    /// Legge.
    pub fn from_bytes(b: &[u8]) -> Result<Self, ProtoError> {
        from_cbor(b)
    }
}

impl ApiResponse {
    /// Serializza.
    pub fn to_bytes(&self) -> Result<Vec<u8>, ProtoError> {
        to_cbor(self)
    }
    /// Legge.
    pub fn from_bytes(b: &[u8]) -> Result<Self, ProtoError> {
        from_cbor(b)
    }
}
