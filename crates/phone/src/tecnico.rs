//! Lato tecnico in rete: apre il tunnel verso il centralino, aspetta l'offerta
//! del telefono e guida il [`Collegamento`].

use std::time::Instant;

use ters_industry_screen::Frame;
use ters_industry_transport::telefono::{Tunnel, TunnelUscita};
use ters_industry_transport::{RelayClient, TransportError};
use tokio::sync::mpsc;

use crate::collegamento::{Collegamento, Evento};
use crate::{Certificato, Invito};

/// Notizie per l'interfaccia del tecnico.
#[derive(Debug)]
pub enum Notizia {
    /// Il telefono ha mandato l'offerta ed è stata accettata.
    Offerta,
    /// Video e audio collegati.
    Collegato,
    /// Nuova immagine della fotocamera.
    Immagine(Frame),
    /// 20 ms di audio dal telefono (8 kHz mono).
    Audio(Vec<i16>),
    /// Fine del collegamento, con il motivo.
    Chiuso(String),
}

/// Collegamento con il cellulare in corso (lato tecnico).
#[derive(Debug)]
pub struct Cellulare {
    /// Invito da mandare al PC del cliente (per il QR).
    pub invito: Invito,
    /// Indirizzo della pagina del telefono dichiarato dal centralino (vuoto
    /// se il centralino non lo conosce).
    pub pagina: String,
    /// Notizie per l'interfaccia.
    pub notizie: mpsc::Receiver<Notizia>,
    /// Microfono del tecnico: blocchi da 160 campioni a 8 kHz.
    pub microfono: mpsc::Sender<Vec<i16>>,
    chiudi: Option<tokio::sync::oneshot::Sender<()>>,
}

impl Cellulare {
    /// Indirizzo completo per il QR (`https://host/t#...`), se il centralino
    /// ha dichiarato la pagina.
    pub fn indirizzo(&self) -> Option<String> {
        (!self.pagina.is_empty()).then(|| self.invito.indirizzo(&self.pagina))
    }

    /// Stacca il cellulare.
    pub fn chiudi(&mut self) {
        if let Some(c) = self.chiudi.take() {
            let _ = c.send(());
        }
    }
}

impl Drop for Cellulare {
    fn drop(&mut self) {
        self.chiudi();
    }
}

/// Prepara il collegamento: certificato, invito e tunnel verso il centralino.
/// Da chiamare dentro un runtime tokio, a sessione aperta.
pub async fn avvia(
    client: &RelayClient,
    sessione: [u8; 16],
    login: [u8; 16],
) -> Result<Cellulare, String> {
    let cert = Certificato::nuovo().map_err(|e| e.to_string())?;
    let invito = Invito::nuovo(cert.impronta).map_err(|e| e.to_string())?;
    let tunnel = client
        .phone(sessione, login, invito.id)
        .await
        .map_err(|e| e.to_string())?;
    let pagina = tunnel.pagina.clone();
    let (tx, rx) = mpsc::channel(64);
    let (mic_tx, mic_rx) = mpsc::channel(50);
    let (stop_tx, stop_rx) = tokio::sync::oneshot::channel();
    let inv = invito.clone();
    tokio::spawn(async move {
        let motivo = guida(tunnel, cert, inv, tx.clone(), mic_rx, stop_rx).await;
        let _ = tx.send(Notizia::Chiuso(motivo)).await;
    });
    Ok(Cellulare {
        invito,
        pagina,
        notizie: rx,
        microfono: mic_tx,
        chiudi: Some(stop_tx),
    })
}

async fn guida(
    tunnel: ters_industry_transport::TunnelTecnico,
    cert: Certificato,
    invito: Invito,
    notizie: mpsc::Sender<Notizia>,
    mut microfono: mpsc::Receiver<Vec<i16>>,
    mut stop: tokio::sync::oneshot::Receiver<()>,
) -> String {
    let media = tunnel.media;
    let mut uscita = tunnel.uscita;
    let mut entrata = tunnel.entrata;
    // La lettura del tunnel in un compito a parte: `select!` non deve
    // interrompere una lettura a metà.
    let (in_tx, mut in_rx) = mpsc::channel::<Result<Tunnel, TransportError>>(256);
    tokio::spawn(async move {
        loop {
            let m = entrata.ricevi().await;
            let fine = m.is_err();
            if in_tx.send(m).await.is_err() || fine {
                break;
            }
        }
    });
    let mut coll: Option<Collegamento> = None;
    let motivo = loop {
        let scadenza = coll
            .as_ref()
            .map(|c| tokio::time::Instant::from_std(c.scadenza()));
        tokio::select! {
            _ = &mut stop => break "detached by the technician".to_string(),
            m = in_rx.recv() => match m {
                Some(Ok(Tunnel::Offerta { sdp, mac })) => {
                    if coll.is_some() {
                        continue;
                    }
                    match Collegamento::accetta(&cert, &invito, &sdp, &mac, media, Instant::now()) {
                        Ok((c, risposta)) => {
                            if uscita.invia(&Tunnel::Risposta { sdp: risposta }).await.is_err() {
                                break "broker unreachable".into();
                            }
                            coll = Some(c);
                            let _ = notizie.send(Notizia::Offerta).await;
                        }
                        Err(e) => {
                            let _ = uscita.invia(&Tunnel::Rifiuto(e.to_string())).await;
                            break format!("phone rejected: {e}");
                        }
                    }
                }
                Some(Ok(Tunnel::Pacchetto { indirizzo, dati })) => {
                    if let Some(c) = coll.as_mut() {
                        c.ricevi(indirizzo, &dati, Instant::now());
                    }
                }
                Some(Ok(_)) => {}
                Some(Err(_)) | None => break "broker unreachable".into(),
            },
            Some(pcm) = microfono.recv() => {
                if let Some(c) = coll.as_mut() {
                    c.invia_audio(&pcm, Instant::now());
                }
            }
            _ = async {
                match scadenza {
                    Some(t) => tokio::time::sleep_until(t).await,
                    None => std::future::pending().await,
                }
            } => {
                if let Some(c) = coll.as_mut() {
                    c.tempo(Instant::now());
                }
            }
        }
        if let Some(c) = coll.as_mut()
            && let Some(m) = svuota(c, &mut uscita, &notizie).await
        {
            break m;
        }
    };
    if let Some(c) = coll.as_mut() {
        c.chiudi();
        let _ = svuota(c, &mut uscita, &notizie).await;
    }
    uscita.chiudi();
    motivo
}

async fn svuota(
    c: &mut Collegamento,
    uscita: &mut TunnelUscita,
    notizie: &mpsc::Sender<Notizia>,
) -> Option<String> {
    while let Some(e) = c.prossimo() {
        match e {
            Evento::Invia { a, dati, .. } => {
                let m = Tunnel::Pacchetto { indirizzo: a, dati };
                if uscita.invia(&m).await.is_err() {
                    return Some("broker unreachable".into());
                }
            }
            Evento::Collegato => {
                let _ = notizie.try_send(Notizia::Collegato);
            }
            // Se l'interfaccia è indietro, l'immagine si salta: conta l'ultima.
            Evento::Immagine(f) => {
                let _ = notizie.try_send(Notizia::Immagine(f));
            }
            Evento::Audio(pcm) => {
                let _ = notizie.try_send(Notizia::Audio(pcm));
            }
            Evento::Chiuso => return Some("telefono scollegato".into()),
        }
    }
    None
}
