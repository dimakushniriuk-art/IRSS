//! Cellulare del cliente: inoltro «cieco» di offerta, risposta e pacchetti
//! WebRTC tra il telefono e il tecnico.
//!
//! - Il tecnico apre una connessione QUIC verso il centralino (tipo `T`) con il
//!   proprio login, l'ID della sessione aperta e l'ID dell'invito.
//! - Il telefono manda l'offerta via HTTPS ([`PhoneHub::offerta`]): il
//!   centralino la passa al tecnico e restituisce la risposta, una volta sola.
//! - I pacchetti UDP del telefono arrivano alla porta media del centralino e
//!   vanno al tecnico dentro QUIC; quelli del tecnico tornano al telefono.
//!   Sono cifrati DTLS-SRTP da capo a capo: il centralino non li legge.
//!
//! Un pacchetto arriva al tecnico solo se proviene da un indirizzo che ha
//! mandato una richiesta STUN con il nome ICE del tecnico (scritto nella
//! risposta SDP). Il tecnico può spedire solo verso questi indirizzi.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use quinn::{Connection, RecvStream, SendStream};
use serde::{Deserialize, Serialize};
use tokio::net::UdpSocket;
use tokio::sync::{mpsc, oneshot};

use crate::TransportError;

/// Tipo di flusso QUIC del tunnel del telefono.
pub(crate) const KIND_PHONE: u8 = b'T';
/// Lunghezza del tunnel hello: sessione, login, invito.
pub(crate) const PHONE_LEN: usize = 48;
/// Validità di un invito non ancora usato.
pub const DURATA_INVITO: Duration = Duration::from_secs(120);
/// Attesa massima della risposta del tecnico a un'offerta.
pub const ATTESA_RISPOSTA: Duration = Duration::from_secs(15);
/// Messaggio massimo nel tunnel.
const MAX_MESSAGGIO: usize = 64 * 1024;
/// Pacchetto UDP massimo inoltrato.
pub const MAX_PACCHETTO: usize = 1500;
/// Indirizzi del telefono ammessi per invito (IPv4, IPv6, cambi di rete).
const MAX_INDIRIZZI: usize = 8;
/// Pacchetti in coda verso il tecnico prima di scartarli.
const CODA: usize = 512;

/// Messaggi del tunnel tra centralino e tecnico.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Tunnel {
    /// Centralino → tecnico: invito registrato, indirizzo media da dichiarare.
    Pronto {
        /// Indirizzo pubblico della porta media.
        media: SocketAddr,
        /// Indirizzo pubblico della pagina del telefono (`https://host`),
        /// vuoto se il centralino non lo conosce.
        pagina: String,
    },
    /// Centralino → tecnico: offerta del telefono.
    Offerta {
        /// SDP del telefono.
        sdp: String,
        /// Firma HMAC dell'impronta del telefono.
        #[serde(with = "serde_bytes")]
        mac: Vec<u8>,
    },
    /// Tecnico → centralino: risposta SDP.
    Risposta {
        /// SDP del tecnico.
        sdp: String,
    },
    /// Tecnico → centralino: offerta rifiutata.
    Rifiuto(String),
    /// Pacchetto UDP: verso il tecnico `indirizzo` è il mittente, verso il
    /// telefono è il destinatario.
    Pacchetto {
        /// Indirizzo del telefono.
        indirizzo: SocketAddr,
        /// Contenuto cifrato.
        #[serde(with = "serde_bytes")]
        dati: Vec<u8>,
    },
}

/// Errori visti dal telefono.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ErroreTelefono {
    /// Invito sconosciuto, scaduto o già usato.
    #[error("invalid or expired code")]
    Invito,
    /// Il tecnico non ha risposto o ha rifiutato.
    #[error("the technician did not accept: {0}")]
    Tecnico(String),
    /// Richiesta non valida.
    #[error("invalid request")]
    Richiesta,
}

struct Voce {
    verso_tecnico: mpsc::Sender<Tunnel>,
    attesa: Option<oneshot::Sender<Result<String, String>>>,
    usato: bool,
    scade: Instant,
    ufrag: Option<String>,
    indirizzi: Vec<SocketAddr>,
}

#[derive(Default)]
struct Stato {
    voci: HashMap<[u8; 16], Voce>,
    per_indirizzo: HashMap<SocketAddr, [u8; 16]>,
    per_ufrag: HashMap<String, [u8; 16]>,
}

impl Stato {
    fn togli(&mut self, id: &[u8; 16]) {
        if let Some(v) = self.voci.remove(id) {
            for a in v.indirizzi {
                self.per_indirizzo.remove(&a);
            }
            if let Some(u) = v.ufrag {
                self.per_ufrag.remove(&u);
            }
        }
    }
}

/// Inoltro dei collegamenti dei telefoni sul centralino.
pub struct PhoneHub {
    stato: Mutex<Stato>,
    socket: Arc<UdpSocket>,
    pubblico: SocketAddr,
    pagina: Mutex<String>,
}

impl std::fmt::Debug for PhoneHub {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PhoneHub")
            .field("pubblico", &self.pubblico)
            .finish_non_exhaustive()
    }
}

impl PhoneHub {
    /// Apre la porta media UDP. `pubblico` è l'indirizzo dichiarato ai
    /// telefoni (se il centralino è dietro un NAT); senza, quello locale.
    pub async fn bind(
        addr: SocketAddr,
        pubblico: Option<SocketAddr>,
    ) -> Result<Arc<Self>, TransportError> {
        let mut last = None;
        let mut socket = None;
        for _ in 0..8 {
            match UdpSocket::bind(addr).await {
                Ok(s) => {
                    socket = Some(s);
                    break;
                }
                Err(e)
                    if e.kind() == std::io::ErrorKind::PermissionDenied
                        || e.kind() == std::io::ErrorKind::AddrInUse =>
                {
                    last = Some(e);
                }
                Err(e) => return Err(e.into()),
            }
        }
        let socket =
            Arc::new(socket.ok_or_else(|| {
                last.unwrap_or_else(|| std::io::Error::other("media bind failed"))
            })?);
        let locale = socket.local_addr()?;
        let hub = Arc::new(PhoneHub {
            stato: Mutex::new(Stato::default()),
            socket,
            pubblico: pubblico.unwrap_or(locale),
            pagina: Mutex::new(String::new()),
        });
        let h = hub.clone();
        tokio::spawn(async move { h.ricevi_udp().await });
        Ok(hub)
    }

    /// Indirizzo media dichiarato ai telefoni.
    pub fn indirizzo_media(&self) -> SocketAddr {
        self.pubblico
    }

    /// Solo prove: porta la scadenza dell'invito nel passato.
    #[doc(hidden)]
    pub fn scadi_invito_per_prova(&self, id: [u8; 16]) {
        if let Some(v) = self.stato().voci.get_mut(&id) {
            v.scade = Instant::now() - Duration::from_secs(1);
        }
    }

    /// Indirizzo pubblico della pagina del telefono (`https://host`), mandato
    /// al tecnico per comporre il QR.
    pub fn imposta_pagina(&self, pagina: &str) {
        if let Ok(mut p) = self.pagina.lock() {
            *p = pagina.trim_end_matches('/').to_string();
        }
    }

    /// Indirizzo della pagina del telefono (vuoto se non impostato).
    pub fn pagina(&self) -> String {
        self.pagina.lock().map(|p| p.clone()).unwrap_or_default()
    }

    /// Inviti attivi (per prove e statistiche).
    pub fn inviti(&self) -> usize {
        self.stato().voci.len()
    }

    fn stato(&self) -> std::sync::MutexGuard<'_, Stato> {
        self.stato.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Offerta del telefono per l'invito `id`: la passa al tecnico e restituisce
    /// la sua risposta. Ogni invito accetta una sola offerta.
    pub async fn offerta(
        &self,
        id: [u8; 16],
        sdp: String,
        mac: Vec<u8>,
    ) -> Result<String, ErroreTelefono> {
        if sdp.len() > MAX_MESSAGGIO / 2 || mac.len() != 32 {
            return Err(ErroreTelefono::Richiesta);
        }
        let (tx, rx) = oneshot::channel();
        {
            let mut s = self.stato();
            let v = s.voci.get_mut(&id).ok_or(ErroreTelefono::Invito)?;
            if v.usato || Instant::now() > v.scade {
                return Err(ErroreTelefono::Invito);
            }
            v.usato = true;
            v.attesa = Some(tx);
            v.verso_tecnico
                .try_send(Tunnel::Offerta { sdp, mac })
                .map_err(|_| ErroreTelefono::Tecnico("unreachable".into()))?;
        }
        match tokio::time::timeout(ATTESA_RISPOSTA, rx).await {
            Ok(Ok(Ok(sdp))) => Ok(sdp),
            Ok(Ok(Err(motivo))) => Err(ErroreTelefono::Tecnico(motivo)),
            _ => Err(ErroreTelefono::Tecnico("no response".into())),
        }
    }

    async fn ricevi_udp(self: Arc<Self>) {
        let mut buf = vec![0u8; 2048];
        loop {
            let Ok((n, da)) = self.socket.recv_from(&mut buf).await else {
                tokio::time::sleep(Duration::from_millis(10)).await;
                continue;
            };
            if n > MAX_PACCHETTO {
                continue;
            }
            let dati = &buf[..n];
            let mut s = self.stato();
            let id = match s.per_indirizzo.get(&da) {
                Some(id) => Some(*id),
                None => nome_stun(dati)
                    .and_then(|u| s.per_ufrag.get(&u).copied())
                    .filter(|id| {
                        s.voci
                            .get(id)
                            .is_some_and(|v| v.indirizzi.len() < MAX_INDIRIZZI)
                    }),
            };
            let Some(id) = id else { continue };
            if let std::collections::hash_map::Entry::Vacant(e) = s.per_indirizzo.entry(da) {
                e.insert(id);
                if let Some(v) = s.voci.get_mut(&id) {
                    v.indirizzi.push(da);
                }
            }
            if let Some(v) = s.voci.get(&id) {
                // Coda piena: il pacchetto si perde, come su una rete congestionata.
                let _ = v.verso_tecnico.try_send(Tunnel::Pacchetto {
                    indirizzo: da,
                    dati: dati.to_vec(),
                });
            }
        }
    }

    /// Serve il tunnel di un tecnico già autorizzato.
    pub(crate) async fn servi(
        self: Arc<Self>,
        id: [u8; 16],
        conn: Connection,
        mut send: SendStream,
        mut recv: RecvStream,
    ) -> Result<(), TransportError> {
        let (tx, mut rx) = mpsc::channel(CODA);
        {
            let mut s = self.stato();
            if s.voci.contains_key(&id) {
                conn.close(7u32.into(), b"invito gia registrato");
                return Err(TransportError::Protocol("invite already registered".into()));
            }
            s.voci.insert(
                id,
                Voce {
                    verso_tecnico: tx,
                    attesa: None,
                    usato: false,
                    scade: Instant::now() + DURATA_INVITO,
                    ufrag: None,
                    indirizzi: Vec::new(),
                },
            );
        }
        let hub = self.clone();
        // La lettura del tunnel in un compito a parte: `read_exact` non si può
        // interrompere a metà, e dentro `select!` una scrittura verso il
        // tecnico la interromperebbe (il flusso perderebbe l'allineamento).
        let (in_tx, mut in_rx) = mpsc::channel::<Result<Tunnel, TransportError>>(CODA);
        let lettore = tokio::spawn(async move {
            loop {
                let m = leggi(&mut recv).await;
                let fine = m.is_err();
                if in_tx.send(m).await.is_err() || fine {
                    break;
                }
            }
        });
        let fine = async {
            scrivi(
                &mut send,
                &Tunnel::Pronto {
                    media: self.pubblico,
                    pagina: self.pagina(),
                },
            )
            .await?;
            loop {
                tokio::select! {
                    m = rx.recv() => match m {
                        Some(m) => scrivi(&mut send, &m).await?,
                        None => break,
                    },
                    m = in_rx.recv() => match m.unwrap_or(Err(TransportError::Protocol("tunnel closed".into())))? {
                        Tunnel::Risposta { sdp } => hub.risposta(&id, Ok(sdp)),
                        Tunnel::Rifiuto(motivo) => hub.risposta(&id, Err(motivo)),
                        Tunnel::Pacchetto { indirizzo, dati } => {
                            let ammesso = hub
                                .stato()
                                .voci
                                .get(&id)
                                .is_some_and(|v| v.indirizzi.contains(&indirizzo));
                            if ammesso && dati.len() <= MAX_PACCHETTO {
                                let _ = hub.socket.send_to(&dati, indirizzo).await;
                            }
                        }
                        _ => return Err(TransportError::Protocol("unexpected message".into())),
                    },
                }
            }
            Ok::<(), TransportError>(())
        };
        let esito = tokio::select! {
            r = fine => r,
            _ = conn.closed() => Ok(()),
        };
        lettore.abort();
        self.stato().togli(&id);
        conn.close(0u32.into(), b"fine");
        esito
    }

    fn risposta(&self, id: &[u8; 16], esito: Result<String, String>) {
        let mut s = self.stato();
        let ufrag = esito.as_ref().ok().and_then(|sdp| ufrag_sdp(sdp));
        let Some(v) = s.voci.get_mut(id) else { return };
        let Some(attesa) = v.attesa.take() else {
            return;
        };
        if let Some(u) = &ufrag {
            v.ufrag = Some(u.clone());
        }
        let _ = attesa.send(esito);
        if let Some(u) = ufrag {
            s.per_ufrag.insert(u, *id);
        }
    }
}

/// Nome ICE locale (`a=ice-ufrag`) di un SDP.
pub fn ufrag_sdp(sdp: &str) -> Option<String> {
    sdp.lines()
        .find_map(|l| l.trim().strip_prefix("a=ice-ufrag:"))
        .map(|u| u.trim().to_string())
        .filter(|u| !u.is_empty() && u.len() <= 256)
}

/// Prima parte (prima di `:`) dell'attributo USERNAME di una richiesta STUN.
pub fn nome_stun(p: &[u8]) -> Option<String> {
    // Intestazione STUN: tipo (richiesta di binding 0x0001), length,
    // «magic cookie» 0x2112A442, ID della transazione (RFC 8489).
    if p.len() < 20 || p[0..2] != [0x00, 0x01] || p[4..8] != [0x21, 0x12, 0xA4, 0x42] {
        return None;
    }
    let len = u16::from_be_bytes([p[2], p[3]]) as usize;
    let corpo = p.get(20..20 + len)?;
    let mut i = 0;
    while i + 4 <= corpo.len() {
        let tipo = u16::from_be_bytes([corpo[i], corpo[i + 1]]);
        let l = u16::from_be_bytes([corpo[i + 2], corpo[i + 3]]) as usize;
        let v = corpo.get(i + 4..i + 4 + l)?;
        if tipo == 0x0006 {
            let s = std::str::from_utf8(v).ok()?;
            return s.split(':').next().map(str::to_string);
        }
        i += 4 + l.div_ceil(4) * 4;
    }
    None
}

async fn scrivi(s: &mut SendStream, m: &Tunnel) -> Result<(), TransportError> {
    let mut corpo = Vec::new();
    ciborium::into_writer(m, &mut corpo).map_err(|e| TransportError::Protocol(e.to_string()))?;
    if corpo.len() > MAX_MESSAGGIO {
        return Err(TransportError::Protocol("message too large".into()));
    }
    let len = u32::try_from(corpo.len()).map_err(|_| TransportError::Protocol("length".into()))?;
    s.write_all(&len.to_be_bytes())
        .await
        .map_err(|e| TransportError::Quic(e.to_string()))?;
    s.write_all(&corpo)
        .await
        .map_err(|e| TransportError::Quic(e.to_string()))?;
    Ok(())
}

async fn leggi(r: &mut RecvStream) -> Result<Tunnel, TransportError> {
    let mut len = [0u8; 4];
    r.read_exact(&mut len)
        .await
        .map_err(|e| TransportError::Quic(e.to_string()))?;
    let len = u32::from_be_bytes(len) as usize;
    if len > MAX_MESSAGGIO {
        return Err(TransportError::Protocol("message too large".into()));
    }
    let mut corpo = vec![0u8; len];
    r.read_exact(&mut corpo)
        .await
        .map_err(|e| TransportError::Quic(e.to_string()))?;
    ciborium::from_reader(&corpo[..]).map_err(|e| TransportError::Protocol(e.to_string()))
}

/// Tunnel del tecnico verso il centralino (lato tecnico).
pub struct TunnelTecnico {
    /// Indirizzo media del centralino da dichiarare al telefono.
    pub media: SocketAddr,
    /// Indirizzo della pagina del telefono (vuoto se il centralino non lo sa).
    pub pagina: String,
    /// Metà in uscita.
    pub uscita: TunnelUscita,
    /// Metà in entrata.
    pub entrata: TunnelEntrata,
}

/// Metà in uscita del tunnel.
pub struct TunnelUscita {
    send: SendStream,
    conn: Connection,
    _endpoint: quinn::Endpoint,
}

/// Metà in entrata del tunnel.
pub struct TunnelEntrata {
    recv: RecvStream,
}

impl TunnelUscita {
    /// Invia un messaggio al centralino.
    pub async fn invia(&mut self, m: &Tunnel) -> Result<(), TransportError> {
        scrivi(&mut self.send, m).await
    }

    /// Chiude il tunnel: il centralino dimentica l'invito.
    pub fn chiudi(&self) {
        self.conn.close(0u32.into(), b"fine");
    }
}

impl TunnelEntrata {
    /// Prossimo messaggio dal centralino.
    pub async fn ricevi(&mut self) -> Result<Tunnel, TransportError> {
        leggi(&mut self.recv).await
    }
}

pub(crate) async fn apri(
    conn: Connection,
    mut send: SendStream,
    mut recv: RecvStream,
    endpoint: quinn::Endpoint,
    saluto: [u8; PHONE_LEN],
) -> Result<TunnelTecnico, TransportError> {
    send.write_all(&saluto)
        .await
        .map_err(|e| TransportError::Quic(e.to_string()))?;
    let mut stato = [0u8; 1];
    recv.read_exact(&mut stato)
        .await
        .map_err(|e| TransportError::Quic(e.to_string()))?;
    if stato[0] != 0 {
        let motivo = recv.read_to_end(1024).await.unwrap_or_default();
        return Err(TransportError::PeerRejected(format!(
            "the broker does not authorize the phone: {}",
            String::from_utf8_lossy(&motivo)
        )));
    }
    let (media, pagina) = match leggi(&mut recv).await? {
        Tunnel::Pronto { media, pagina } => (media, pagina),
        _ => return Err(TransportError::Protocol("tunnel hello".into())),
    };
    Ok(TunnelTecnico {
        media,
        pagina,
        uscita: TunnelUscita {
            send,
            conn,
            _endpoint: endpoint,
        },
        entrata: TunnelEntrata { recv },
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod prove {
    use super::*;

    fn stun(username: &str) -> Vec<u8> {
        let u = username.as_bytes();
        let pad = u.len().div_ceil(4) * 4;
        let mut p = vec![0x00, 0x01];
        p.extend_from_slice(&((4 + pad + 8) as u16).to_be_bytes());
        p.extend_from_slice(&[0x21, 0x12, 0xA4, 0x42]);
        p.extend_from_slice(&[7; 12]);
        // Un attributo qualunque prima di USERNAME.
        p.extend_from_slice(&[0x80, 0x29, 0x00, 0x04, 1, 2, 3, 4]);
        p.extend_from_slice(&[0x00, 0x06]);
        p.extend_from_slice(&(u.len() as u16).to_be_bytes());
        p.extend_from_slice(u);
        p.resize(p.len() + pad - u.len(), 0);
        p
    }

    #[test]
    fn nome_dalla_richiesta_stun() {
        assert_eq!(nome_stun(&stun("tec1:tel")).as_deref(), Some("tec1"));
        assert_eq!(nome_stun(&stun("abc")).as_deref(), Some("abc"));
        let mut risposta = stun("tec1:tel");
        risposta[1] = 0x01; // tipo diverso: non è una richiesta
        risposta[0] = 0x01;
        assert_eq!(nome_stun(&risposta), None);
        let corto = stun("tec1:tel");
        assert_eq!(nome_stun(&corto[..corto.len() - 3]), None);
        assert_eq!(nome_stun(&[0x80; 40]), None);
    }

    #[test]
    fn ufrag() {
        let sdp = "v=0\r\nm=audio 9\r\na=ice-ufrag:AbCd\r\na=ice-pwd:x\r\n";
        assert_eq!(ufrag_sdp(sdp).as_deref(), Some("AbCd"));
        assert_eq!(ufrag_sdp("v=0\r\n"), None);
    }
}
