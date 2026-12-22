//! Messaggi tra i programmi (tecnico, cliente) e il centralino.
//! Viaggiano sullo stesso canale QUIC del relay, in CBOR.

use crate::ProtoError;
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
