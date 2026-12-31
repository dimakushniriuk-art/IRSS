//! Uso del servizio Windows: solo se installato e verificato.

use crate::collega::WindowUpdate;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use ters_industry_proto::{ApiResponse, PartyView};
use ters_industry_transport::tubo::{Entrata, Novita, Presa, Sessione, Uscita, Voce};
use tokio::sync::mpsc;

/// Come il cliente vede il servizio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(windows), allow(dead_code))]
pub enum UsoServizio {
    /// Non installato: resta il blocco 1.
    Assente,
    /// Installato e il tubo risponde.
    Pronto,
    /// Installato ma muto: niente accesso completo.
    Muto,
}

/// Stato attuale. Fuori da Windows il servizio non c'è.
pub fn uso() -> UsoServizio {
    #[cfg(windows)]
    {
        if !ters_industry_sessione_nt::servizio_installato() {
            return UsoServizio::Assente;
        }
        if ters_industry_sessione_nt::servizio_verificato() {
            UsoServizio::Pronto
        } else {
            UsoServizio::Muto
        }
    }
    #[cfg(not(windows))]
    {
        UsoServizio::Assente
    }
}

/// Accesso completo dal programma del cliente solo senza servizio (blocco 1).
/// Con servizio verificato il completo passa solo dalla finestra alta.
pub fn completo_ammesso() -> bool {
    matches!(uso(), UsoServizio::Assente)
}

/// Con servizio verificato il cliente legge codice e chat dal tubo, senza Consenti proprio.
pub fn percorso_servizio() -> bool {
    matches!(uso(), UsoServizio::Pronto)
}

/// «Ferma» al servizio solo se è verificato. L'errore torna al chiamante.
pub fn ferma_se_pronto() -> Result<(), String> {
    #[cfg(windows)]
    if matches!(uso(), UsoServizio::Pronto) {
        return ters_industry_sessione_nt::manda_ferma().map_err(|e| e.to_string());
    }
    Ok(())
}

/// Cosa arriva dal servizio durante l'assistenza, oltre alla sessione del primo tecnico.
pub enum DalServizio {
    /// Codice per il collega.
    Invito(String),
    /// Elenco dei partecipanti.
    Gruppo(PartyView),
    /// È entrato un collega.
    Ospite(Presa),
}

/// Assistenza aperta dal servizio.
pub struct Aperta {
    /// Sessione del primo tecnico.
    pub presa: Presa,
    /// Colleghi, inviti ed elenco.
    pub novita: mpsc::UnboundedReceiver<DalServizio>,
}

/// Capi del tubo verso la rete, comunque sia fatto.
pub struct Linea {
    /// Voci dalla rete. Chiuso: la rete non c'è più.
    pub voci: mpsc::UnboundedReceiver<Voce>,
    /// Voci per la rete.
    pub uscita: Uscita,
}

/// Segue la rete dal codice alla fine dell'assistenza. `Ok`: assistenza finita.
pub async fn segui(
    mut linea: Linea,
    stop: &AtomicBool,
    nuovo_codice: &AtomicBool,
    send: &(dyn Fn(WindowUpdate) + Send + Sync),
    aperta: &(dyn Fn(Aperta) + Send + Sync),
) -> Result<(), String> {
    let uscita = linea.uscita.clone();
    let mut entrata = Entrata::nuova(uscita.clone());
    let mut sessioni: HashMap<Sessione, mpsc::UnboundedSender<Novita>> = HashMap::new();
    let mut resto: Option<mpsc::UnboundedSender<DalServizio>> = None;
    let mut codice: Option<(String, Instant, u64)> = None;
    let mut fermato = false;
    loop {
        let voce = tokio::select! {
            v = linea.voci.recv() => v,
            () = tokio::time::sleep(Duration::from_millis(250)) => {
                if stop.load(Ordering::Relaxed) && !fermato && resto.is_none() {
                    // La rete annulla il codice, poi chiude lei.
                    fermato = true;
                    uscita.subito(&Voce::Basta);
                    codice = None;
                }
                if nuovo_codice.swap(false, Ordering::Relaxed) && resto.is_none() {
                    uscita.subito(&Voce::NuovoCodice);
                    codice = None;
                }
                if let Some((shown, nato, vita)) = &codice {
                    send(WindowUpdate::Code {
                        shown: shown.clone(),
                        left: vita.saturating_sub(nato.elapsed().as_secs()),
                    });
                }
                continue;
            }
        };
        let Some(voce) = voce else {
            return if fermato {
                Err("stopped".into())
            } else if resto.is_some() {
                Ok(())
            } else {
                Err(SERVIZIO_CHIUSO.into())
            };
        };
        match voce {
            Voce::InLinea => send(WindowUpdate::Online),
            Voce::Avviso(a) => {
                codice = None;
                send(WindowUpdate::Offline(a));
            }
            Voce::Codice { codice: c, resta } => {
                send(WindowUpdate::Code {
                    shown: c.clone(),
                    left: resta,
                });
                codice = Some((c, Instant::now(), resta));
            }
            Voce::Aperta(t) => {
                codice = None;
                let id = t.sessione;
                let (presa, nov) = Presa::nuova(t, &mut entrata, uscita.clone());
                sessioni.insert(id, nov);
                let (tx, novita) = mpsc::unbounded_channel();
                resto = Some(tx);
                aperta(Aperta { presa, novita });
            }
            Voce::Ospite(t) => {
                let id = t.sessione;
                let (presa, nov) = Presa::nuova(t, &mut entrata, uscita.clone());
                sessioni.insert(id, nov);
                if let Some(r) = &resto {
                    let _ = r.send(DalServizio::Ospite(presa));
                }
            }
            Voce::Perso(id) => {
                if let Some(n) = sessioni.get(&id) {
                    let _ = n.send(Novita::Perso);
                }
            }
            Voce::Ripreso(id) => {
                if let Some(n) = sessioni.get(&id) {
                    let _ = n.send(Novita::Ripreso);
                }
            }
            Voce::Chiudi { s, motivo } => {
                entrata.chiudi(&s);
                if let Some(n) = sessioni.remove(&s) {
                    let _ = n.send(Novita::Chiusa(motivo.into()));
                }
            }
            Voce::Invito(c) => {
                if let Some(r) = &resto {
                    let _ = r.send(DalServizio::Invito(c));
                }
            }
            Voce::Gruppo(b) => {
                if let Some(r) = &resto
                    && let Ok(ApiResponse::Party(v)) = ApiResponse::from_bytes(&b)
                {
                    let _ = r.send(DalServizio::Gruppo(v));
                }
            }
            Voce::Pezzo {
                s,
                tipo,
                primo,
                ultimo,
                dati,
            } => entrata.pezzo(s, tipo, (primo, ultimo), &dati)?,
            Voce::Presi(n) => {
                if !uscita.presi(n) {
                    return Err("the service answered in an unexpected way".into());
                }
            }
            Voce::Fine(m) => {
                return if resto.is_some() { Ok(()) } else { Err(m) };
            }
            Voce::Comandi(_) | Voce::Caccia(_) | Voce::NuovoCodice | Voce::Basta => {}
        }
    }
}

/// Il servizio si è chiuso mentre si aspettava un tecnico.
pub const SERVIZIO_CHIUSO: &str = "The assistance service stopped.";

/// Chiede al servizio di accendere la rete e si collega al suo tubo.
#[cfg(windows)]
pub fn collega(stop: &AtomicBool) -> Result<Linea, String> {
    ters_industry_sessione_nt::manda_avvia().map_err(|e| e.to_string())?;
    apri_tubo(stop)
}

/// Il tubo della rete, appena c'è. Un filo a parte legge e scrive.
#[cfg(windows)]
pub fn apri_tubo(stop: &AtomicBool) -> Result<Linea, String> {
    use ters_industry_sessione_nt::{TUBO_CHAT, connetti_tubo};
    let mut tubo = None;
    for _ in 0..150 {
        if stop.load(Ordering::Relaxed) {
            return Err("stopped".into());
        }
        if let Ok(t) = connetti_tubo(TUBO_CHAT) {
            tubo = Some(t);
            break;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    let tubo = tubo.ok_or_else(|| SERVIZIO_CHIUSO.to_string())?;
    let (uscita, mut da_scrivere) = Uscita::nuova();
    let (tx, voci) = mpsc::unbounded_channel();
    std::thread::spawn(move || {
        let _ = filo(&tubo, &mut da_scrivere, &tx);
    });
    Ok(Linea { voci, uscita })
}

#[cfg(windows)]
fn filo(
    tubo: &ters_industry_sessione_nt::Tubo,
    da_scrivere: &mut mpsc::UnboundedReceiver<Vec<u8>>,
    voci: &mpsc::UnboundedSender<Voce>,
) -> Result<(), String> {
    use ters_industry_sessione_nt::{AssemblaTubo, MSG_CANALE, incornicia_tubo};
    let mut asm = AssemblaTubo::default();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let mut fermo = true;
        loop {
            match da_scrivere.try_recv() {
                Ok(v) => tubo
                    .scrivi(&incornicia_tubo(MSG_CANALE, &v)?)
                    .map_err(|e| e.to_string())?,
                Err(mpsc::error::TryRecvError::Empty) => break,
                Err(mpsc::error::TryRecvError::Disconnected) => return Ok(()),
            }
            fermo = false;
        }
        if tubo.disponibili().map_err(|e| e.to_string())? > 0 {
            let n = tubo.leggi(&mut buf).map_err(|e| e.to_string())?;
            asm.push(&buf[..n]);
            while let Some((tipo, dati)) = asm.prossimo()? {
                if tipo == MSG_CANALE && voci.send(Voce::from_bytes(&dati)?).is_err() {
                    return Ok(());
                }
            }
            fermo = false;
        }
        if fermo {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

/// Fuori da Windows il servizio non c'è.
#[cfg(not(windows))]
pub fn collega(_stop: &AtomicBool) -> Result<Linea, String> {
    Err("servizio solo su Windows".into())
}

/// Aspetta fino a due minuti che il servizio riprenda un'assistenza dopo il
/// riavvio di Windows. Falso: non c'è niente da riprendere.
pub fn riprende_dopo_riavvio() -> bool {
    #[cfg(windows)]
    {
        let inizio = Instant::now();
        while inizio.elapsed() < Duration::from_secs(120) {
            if ters_industry_sessione_nt::tubo_presente(ters_industry_sessione_nt::TUBO_CHAT) {
                return true;
            }
            std::thread::sleep(Duration::from_secs(1));
        }
    }
    false
}

/// Durante l'assistenza col servizio: colleghi, inviti, elenco, «Togli».
/// Sta al posto di `watch_invites` e `watch_party`.
pub async fn segui_colleghi(
    mut novita: mpsc::UnboundedReceiver<DalServizio>,
    uscita: Uscita,
    hub: crate::session::GuestHub,
    ui_lang: String,
    shared: Arc<std::sync::Mutex<crate::window::ClientShared>>,
    rec: ters_industry_ui_common::Recorder,
) {
    let mut muove = None;
    let mut ultimo = String::new();
    let say = |text: String| {
        rec.event(&text);
        if let Ok(mut s) = shared.lock() {
            s.log.push(ters_industry_ui_common::Line::System(text));
            s.repaint();
        }
    };
    loop {
        let n = tokio::select! {
            n = novita.recv() => n,
            () = tokio::time::sleep(Duration::from_millis(250)) => {
                let clicks = match shared.lock() {
                    Ok(mut s) if s.closed.is_none() => {
                        if let Some(a) = hub.actor() {
                            s.actor = Some(a);
                        }
                        std::mem::take(&mut s.party_clicks)
                    }
                    _ => return,
                };
                for c in clicks {
                    if let ters_industry_ui_common::party::PartyClick::Kick(id) = c {
                        uscita.subito(&Voce::Caccia(id));
                    }
                }
                let ora = hub.chi_muove();
                if ora != muove {
                    muove = ora;
                    hub.annuncia_chi_muove(ora);
                }
                continue;
            }
        };
        match n {
            None => return,
            Some(DalServizio::Invito(c)) => hub.send_invite(&c),
            Some(DalServizio::Ospite(p)) => {
                let (id, nome) = (p.tecnico.sessione, p.tecnico.nome.clone());
                hub.accept(id, &nome);
                say(format!("{nome} connected"));
                let hub = hub.clone();
                tokio::spawn(async move {
                    crate::session::guest_session(p, hub.clone(), id, nome).await;
                    hub.free(id);
                });
            }
            Some(DalServizio::Gruppo(v)) => {
                // Chi non è più nell'elenco esce; i canali li apre il servizio.
                let _ = hub.sync(&v);
                let line = crate::rete::riga_partecipanti(&v, &ui_lang);
                if let Ok(mut s) = shared.lock() {
                    s.party = Some(v);
                    s.repaint();
                }
                if line != ultimo {
                    say(line.clone());
                    ultimo = line;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn senza_servizio_resta_il_blocco_1() {
        #[cfg(windows)]
        let senza = !ters_industry_sessione_nt::servizio_installato();
        #[cfg(not(windows))]
        let senza = true;
        if senza {
            assert_eq!(uso(), UsoServizio::Assente);
            assert!(completo_ammesso());
            assert!(!percorso_servizio());
        }
    }

    #[test]
    fn servizio_muto_completo_negato() {
        if std::env::var("TERS_CI_MUTO").ok().as_deref() != Some("1") {
            return;
        }
        assert_eq!(uso(), UsoServizio::Muto);
        assert!(!completo_ammesso());
        assert!(!percorso_servizio());
    }
}
