//! Azioni IT sul PC del server. Aggiungere o sostituire una chiave chiede la
//! chiave madre. Bloccare e togliere: basta l'accesso al PC.
//!
//! La finestra e il servizio si parlano con [`Domanda`] e [`Risposta`]. Con il
//! server acceso nella finestra lo [`Sportello`] sta nello stesso programma; con
//! il servizio sta dietro un tubo locale aperto solo agli amministratori.

use std::io::{Read, Write};
use std::path::Path;
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use ters_industry_core_crypto::{Domain, Signer, random_nonce, sha256};
use ters_industry_proto::Certificate;

use crate::pc::{Id32, PcVista};
use crate::stato::{AssistenzaVista, ChiaveVista};
use crate::{Broker, Id};

const SERVE_MADRE: &str = "TERS Industry: per aggiungere una chiave inserisci la chiave madre. / TERS Industry: insert the mother key to add a key.";
const MADRE_SBAGLIATA: &str = "TERS Industry: questa non è la chiave madre di questo server. / TERS Industry: this is not the mother key of this server.";

/// Una domanda occupa al massimo questo.
const MAX_DOMANDA: usize = 64 * 1024;
/// Una risposta occupa al massimo questo.
const MAX_RISPOSTA: usize = 4 * 1024 * 1024;

/// Che cosa può chiedere la finestra dell'IT.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Domanda {
    /// Righe di stato del server.
    Stato,
    /// Chiavi il cui nome, cliente o identificativo contiene il testo.
    Elenco(String),
    /// Ultimi eventi.
    Registro,
    /// Numero casuale che la chiave madre deve firmare. Vale una volta.
    Sfida,
    /// Certificato nuovo, con la firma della chiave madre.
    Carica {
        /// Certificato firmato dalla CA.
        cert: Vec<u8>,
        /// Firma di [`firma_madre`].
        firma: Vec<u8>,
        /// Vero: le chiavi precedenti della stessa persona smettono di valere.
        sostituisci: bool,
    },
    /// Assistenze aperte.
    Assistenze,
    /// Blocca una chiave.
    Blocca {
        /// Identificativo.
        id: String,
        /// Perché.
        motivo: String,
        /// Chi lo fa.
        autore: String,
    },
    /// Toglie il blocco.
    Sblocca(String),
    /// Toglie la chiave dal server.
    Rimuovi(String),
    /// PC in attesa e approvati.
    Pc,
    /// Approva un PC in attesa, con la firma della chiave madre.
    ApprovaPc {
        /// Impronta della voce.
        impronta: Id32,
        /// Firma di [`firma_pc`].
        firma: Vec<u8>,
    },
    /// Toglie un PC approvato o rifiuta quello in attesa.
    TogliPc(Id32),
}

/// Che cosa risponde il server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Risposta {
    /// Righe di stato e guasti in corso.
    Stato {
        /// Voci.
        righe: Vec<(String, String)>,
        /// Guasti: vuoto = tutto bene.
        guasti: Vec<String>,
    },
    /// Assistenze aperte.
    Assistenze(Vec<AssistenzaVista>),
    /// Chiavi trovate.
    Elenco(Vec<ChiaveVista>),
    /// PC in attesa, poi quelli approvati.
    Pc(Vec<PcVista>),
    /// Eventi, dal più recente.
    Registro(Vec<String>),
    /// Sfida da firmare.
    Sfida(Id),
    /// Azione riuscita.
    Fatto(String),
    /// Azione rifiutata.
    Errore(String),
}

/// Risponde alla finestra dell'IT. Uno per collegamento: la sfida non passa
/// da un collegamento all'altro.
pub struct Sportello {
    broker: Arc<Mutex<Broker>>,
    sfida: Option<Id>,
}

impl Sportello {
    /// Sportello su un server acceso.
    pub fn new(broker: Arc<Mutex<Broker>>) -> Self {
        Self {
            broker,
            sfida: None,
        }
    }

    /// Esegue una domanda.
    pub fn rispondi(&mut self, domanda: Domanda, now: u64) -> Risposta {
        let Ok(mut b) = self.broker.lock() else {
            return Risposta::Errore(
                "TERS Industry: centralino occupato. / TERS Industry: server busy.".into(),
            );
        };
        let esito = match domanda {
            Domanda::Stato => {
                return Risposta::Stato {
                    righe: b.health_view(now),
                    guasti: b.guasti(now),
                };
            }
            Domanda::Assistenze => return Risposta::Assistenze(b.assistenze_aperte(now)),
            Domanda::Elenco(q) => return Risposta::Elenco(cerca(&b, &q, now)),
            Domanda::Registro => {
                return Risposta::Registro(
                    b.log()
                        .iter()
                        .rev()
                        .take(12)
                        .map(|e| format!("{} {}", crate::giorno::data_ora(e.at), e.what))
                        .collect(),
                );
            }
            Domanda::Sfida => match random_nonce() {
                Ok(s) => {
                    self.sfida = Some(s);
                    return Risposta::Sfida(s);
                }
                Err(e) => Err(e.to_string()),
            },
            Domanda::Carica {
                cert,
                firma,
                sostituisci,
            } => match self.sfida.take() {
                Some(sfida) => carica(&mut b, &sfida, &cert, &firma, sostituisci, now),
                None => Err(MADRE_SBAGLIATA.into()),
            },
            Domanda::Blocca { id, motivo, autore } => b
                .block_da(&id, &riga(&motivo), &riga(&autore), now)
                .map(|()| format!("Bloccata: {id}")),
            Domanda::Sblocca(id) => b.unblock(&id, now).map(|()| {
                let resta = b.ancora_fuori(&id, now).unwrap_or_default();
                format!("Sbloccata: {id}. {resta}").trim_end().to_owned()
            }),
            Domanda::Pc => return Risposta::Pc(b.pc_view(now)),
            Domanda::ApprovaPc { impronta, firma } => match self.sfida.take() {
                Some(sfida) if firmato(&b, &messaggio_pc(&sfida, &impronta), &firma) => {
                    b.approva_pc(&impronta, now)
                }
                _ => Err(MADRE_SBAGLIATA.into()),
            },
            Domanda::TogliPc(impronta) => b.togli_pc(&impronta, now),
            Domanda::Rimuovi(id) => b.remove_key(&id, now).map(|()| format!("Rimossa: {id}")),
        };
        match esito {
            Ok(t) => Risposta::Fatto(t),
            Err(e) => Risposta::Errore(e),
        }
    }
}

/// La firma vale per questa sfida, questo certificato e questa azione.
fn messaggio_madre(sfida: &Id, cert: &[u8], sostituisci: bool) -> Vec<u8> {
    let mut m = sfida.to_vec();
    m.push(u8::from(sostituisci));
    m.extend_from_slice(&sha256(cert));
    m
}

/// Per un PC: il 2 lo distingue da aggiunta (0) e sostituzione (1).
fn messaggio_pc(sfida: &Id, impronta: &Id32) -> Vec<u8> {
    let mut m = sfida.to_vec();
    m.push(2);
    m.extend_from_slice(impronta);
    m
}

/// Vero se ha firmato la chiave madre di questo server.
fn firmato(broker: &Broker, messaggio: &[u8], firma: &[u8]) -> bool {
    broker.radici().any(|r| {
        r.key()
            .is_ok_and(|k| k.verify(Domain::MotherPresence, messaggio, firma).is_ok())
    })
}

/// Approva un PC con la chiave madre inserita sul PC del server.
pub fn firma_pc_con(madre: &dyn Signer, sfida: &Id, impronta: &Id32) -> Result<Vec<u8>, String> {
    madre
        .sign(Domain::MotherPresence, &messaggio_pc(sfida, impronta))
        .map_err(|_| MADRE_SBAGLIATA.to_owned())
}

/// Come [`firma_pc_con`], leggendo la chiave madre dalla chiavetta indicata.
pub fn firma_pc(usb: &Path, sfida: &Id, impronta: &Id32) -> Result<Vec<u8>, String> {
    firma_pc_con(&apri_madre(usb)?, sfida, impronta)
}

/// Firma con la chiave madre inserita sul PC del server.
pub fn firma_con(
    madre: &dyn Signer,
    sfida: &Id,
    cert: &[u8],
    sostituisci: bool,
) -> Result<Vec<u8>, String> {
    madre
        .sign(
            Domain::MotherPresence,
            &messaggio_madre(sfida, cert, sostituisci),
        )
        .map_err(|_| MADRE_SBAGLIATA.to_owned())
}

/// Come [`firma_con`], leggendo la chiave madre dalla chiavetta indicata.
pub fn firma_madre(
    usb: &Path,
    sfida: &Id,
    cert: &[u8],
    sostituisci: bool,
) -> Result<Vec<u8>, String> {
    firma_con(&apri_madre(usb)?, sfida, cert, sostituisci)
}

/// Chiave madre simulata su chiavetta. Solo laboratorio.
#[cfg(feature = "sim-usb")]
fn apri_madre(usb: &Path) -> Result<ters_industry_core_crypto::SoftKey, String> {
    let file = [
        usb.join("madre.key"),
        usb.join("TERS-INDUSTRY-SIM").join("madre.key"),
    ]
    .into_iter()
    .find(|p| p.is_file())
    .ok_or(SERVE_MADRE)?;
    let segreto = zeroize::Zeroizing::new(std::fs::read(file).map_err(|_| SERVE_MADRE.to_owned())?);
    ters_industry_core_crypto::SoftKey::from_secret(&segreto).map_err(|_| MADRE_SBAGLIATA.into())
}

/// Con le chiavi vere un file non vale mai come chiave madre. Finché la chiave
/// hardware non è collegata al server, aggiungere si rifiuta.
#[cfg(not(feature = "sim-usb"))]
fn apri_madre(_usb: &Path) -> Result<ters_industry_core_crypto::SoftKey, String> {
    Err(SERVE_MADRE.into())
}

/// Carica un certificato solo se la chiave madre ha firmato: la firma deve
/// valere per la radice del server. Un file con il nome giusto non basta.
fn carica(
    broker: &mut Broker,
    sfida: &Id,
    cert: &[u8],
    firma: &[u8],
    sostituisci: bool,
    now: u64,
) -> Result<String, String> {
    if !firmato(broker, &messaggio_madre(sfida, cert, sostituisci), firma) {
        return Err(MADRE_SBAGLIATA.into());
    }
    let cert = Certificate::from_bytes(cert).map_err(|_| {
        "TERS Industry: certificato non valido. / TERS Industry: invalid certificate.".to_owned()
    })?;
    if sostituisci {
        broker
            .sostituisci_chiave(cert, now)
            .map(|id| format!("Chiave sostituita: {id}. Le precedenti non valgono più."))
    } else {
        broker
            .aggiungi_chiave(cert, now)
            .map(|id| format!("Chiave aggiunta: {id}"))
    }
    .map_err(|e| e.to_string())
}

/// Testo scritto a mano: una riga sola, senza parentesi, non troppo lungo. Il
/// registro si rilegge riga per riga dopo un ripristino.
fn riga(t: &str) -> String {
    t.chars()
        .filter(|c| !c.is_control() && !matches!(c, '(' | ')'))
        .take(120)
        .collect::<String>()
        .trim()
        .to_owned()
}

/// Cerca macchine, master e tecnici per nome, organizzazione o identificativo.
pub fn cerca(broker: &Broker, q: &str, now: u64) -> Vec<ChiaveVista> {
    let q = q.to_lowercase();
    broker
        .chiavi_view(now)
        .into_iter()
        .filter(|c| {
            q.is_empty()
                || [&c.nome, &c.organizzazione, &c.id]
                    .iter()
                    .any(|s| s.to_lowercase().contains(&q))
        })
        .collect()
}

fn scrivi<T: Serialize>(w: &mut impl Write, v: &T, max: usize) -> Result<(), String> {
    let corpo = serde_json::to_vec(v).map_err(|e| e.to_string())?;
    if corpo.len() > max {
        return Err("messaggio troppo lungo".into());
    }
    let mut frame = (corpo.len() as u32).to_le_bytes().to_vec();
    frame.extend_from_slice(&corpo);
    w.write_all(&frame).map_err(|e| e.to_string())
}

fn leggi<T: for<'a> Deserialize<'a>>(r: &mut impl Read, max: usize) -> Result<T, String> {
    let mut n = [0u8; 4];
    r.read_exact(&mut n).map_err(|e| e.to_string())?;
    let n = u32::from_le_bytes(n) as usize;
    if n > max {
        return Err("messaggio troppo lungo".into());
    }
    let mut corpo = vec![0u8; n];
    r.read_exact(&mut corpo).map_err(|e| e.to_string())?;
    serde_json::from_slice(&corpo).map_err(|e| e.to_string())
}

/// Manda una domanda e legge la risposta.
pub fn chiedi(canale: &mut (impl Read + Write), domanda: &Domanda) -> Result<Risposta, String> {
    scrivi(canale, domanda, MAX_DOMANDA)?;
    leggi(canale, MAX_RISPOSTA)
}

/// Serve un collegamento finché l'altro capo non chiude o manda dati non validi.
pub fn servi(canale: &mut (impl Read + Write), sportello: &mut Sportello, ora: impl Fn() -> u64) {
    while let Ok(d) = leggi::<Domanda>(canale, MAX_DOMANDA) {
        let r = sportello.rispondi(d, ora());
        if scrivi(canale, &r, MAX_RISPOSTA).is_err() {
            return;
        }
    }
}
