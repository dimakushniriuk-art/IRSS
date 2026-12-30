//! Ponte verso il programma del cliente. Il programma può mancare, chiudersi e
//! tornare: a ogni ritorno riceve di nuovo codice, tecnici ed elenco.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use ters_industry_sessione_nt::{AssemblaTubo, MSG_CANALE, incornicia_tubo};
use ters_industry_transport::tubo::{Entrata, Fila, Motivo, Sessione, Tecnico, Tipo, Uscita, Voce};
use tokio::sync::mpsc;

/// Dopo questo tempo un programma che non legge si considera chiuso.
const FERMO: Duration = Duration::from_secs(20);

/// Ciò che il cliente chiede alla rete.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Richiesta {
    /// Mouse e tastiera ammessi o bloccati.
    Comandi(bool),
    /// Togliere un tecnico anche dal centralino.
    Caccia(Sessione),
    /// Chiudere il canale di un tecnico.
    Chiudi(Sessione),
    /// Codice nuovo.
    NuovoCodice,
    /// Fine dell'assistenza.
    Basta,
}

type Avvia = Arc<dyn Fn(Fila) + Send + Sync>;

#[derive(Default)]
struct Stato {
    /// Cresce a ogni programma collegato: chi parla del precedente non conta.
    giro: u64,
    capo: Option<(Uscita, Entrata)>,
    codice: Option<(String, Instant, u64)>,
    avviso: Option<String>,
    in_linea: bool,
    primo: Option<Tecnico>,
    ospiti: Vec<Tecnico>,
    persi: Vec<Sessione>,
    invito: Option<String>,
    gruppo: Option<Vec<u8>>,
    sessioni: HashMap<Sessione, Avvia>,
    /// Come è finita, se il programma del cliente non l'ha ancora saputo.
    finito: Option<String>,
    /// Da quando manca il programma del cliente, se c'è stato.
    manca_da: Option<Instant>,
}

/// Ponte condiviso tra il tubo e le sessioni.
#[derive(Clone)]
pub struct Ponte {
    stato: Arc<Mutex<Stato>>,
    richieste: mpsc::UnboundedSender<Richiesta>,
}

impl Ponte {
    /// Ponte nuovo, con le richieste del cliente.
    pub fn nuovo() -> (Self, mpsc::UnboundedReceiver<Richiesta>) {
        let (richieste, rx) = mpsc::unbounded_channel();
        (
            Self {
                stato: Arc::default(),
                richieste,
            },
            rx,
        )
    }

    fn stato(&self) -> MutexGuard<'_, Stato> {
        self.stato.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Il programma del cliente si è collegato. Restituisce i byte da scrivergli.
    pub fn attacca(&self) -> Filo {
        let (uscita, rx) = Uscita::nuova();
        let mut s = self.stato();
        s.giro += 1;
        if let Some((vecchia, _)) = s.capo.take() {
            vecchia.chiudi();
        }
        s.manca_da = None;
        let mut entrata = Entrata::nuova(uscita.clone());
        for (id, avvia) in &s.sessioni {
            avvia(entrata.apri(*id));
        }
        if s.in_linea {
            uscita.subito(&Voce::InLinea);
        }
        if let Some((codice, nato, vita)) = &s.codice {
            uscita.subito(&Voce::Codice {
                codice: codice.clone(),
                resta: vita.saturating_sub(nato.elapsed().as_secs()),
            });
        }
        if let Some(a) = &s.avviso {
            uscita.subito(&Voce::Avviso(a.clone()));
        }
        if let Some(t) = &s.primo {
            uscita.subito(&Voce::Aperta(t.clone()));
        }
        for t in &s.ospiti {
            uscita.subito(&Voce::Ospite(t.clone()));
        }
        for p in &s.persi {
            uscita.subito(&Voce::Perso(*p));
        }
        if let Some(i) = &s.invito {
            uscita.subito(&Voce::Invito(i.clone()));
        }
        if let Some(g) = &s.gruppo {
            uscita.subito(&Voce::Gruppo(g.clone()));
        }
        if let Some(f) = s.finito.take() {
            uscita.subito(&Voce::Fine(f));
        }
        let giro = s.giro;
        s.capo = Some((uscita, entrata));
        Filo {
            ponte: self.clone(),
            giro,
            rx,
            asm: AssemblaTubo::default(),
        }
    }

    fn stacca(&self, giro: u64) {
        let mut s = self.stato();
        if s.giro == giro
            && let Some((u, _)) = s.capo.take()
        {
            u.chiudi();
            s.manca_da = Some(Instant::now());
        }
    }

    fn arrivata(&self, giro: u64, v: Voce) -> Result<(), &'static str> {
        if !v.dal_cliente() {
            return Err("voce non ammessa dal cliente");
        }
        let mut s = self.stato();
        if s.giro != giro {
            return Err("programma sostituito");
        }
        let Some((uscita, entrata)) = s.capo.as_mut() else {
            return Err("tubo chiuso");
        };
        let r = match v {
            Voce::Pezzo {
                s,
                tipo,
                primo,
                ultimo,
                dati,
            } => return entrata.pezzo(s, tipo, (primo, ultimo), &dati),
            Voce::Presi(n) if uscita.presi(n) => return Ok(()),
            Voce::Presi(_) => return Err("conteggio non valido"),
            Voce::Comandi(on) => Richiesta::Comandi(on),
            Voce::Caccia(s) => Richiesta::Caccia(s),
            Voce::Chiudi { s, .. } => Richiesta::Chiudi(s),
            Voce::NuovoCodice => Richiesta::NuovoCodice,
            Voce::Basta => Richiesta::Basta,
            _ => return Err("voce non ammessa dal cliente"),
        };
        drop(s);
        let _ = self.richieste.send(r);
        Ok(())
    }

    fn di(&self, v: &Voce) {
        if let Some((u, _)) = &self.stato().capo {
            u.subito(v);
        }
    }

    /// Da quanto manca il programma del cliente. `None`: c'è, o non c'è mai stato.
    pub fn manca_da(&self) -> Option<Duration> {
        self.stato().manca_da.map(|t| t.elapsed())
    }

    /// In linea col centralino.
    pub fn in_linea(&self) {
        {
            let mut s = self.stato();
            s.in_linea = true;
            s.avviso = None;
        }
        self.di(&Voce::InLinea);
    }

    /// Codice in vista, con i secondi di vita.
    pub fn codice(&self, codice: &str, vita: u64) {
        {
            let mut s = self.stato();
            s.codice = Some((codice.into(), Instant::now(), vita));
            s.avviso = None;
        }
        self.di(&Voce::Codice {
            codice: codice.into(),
            resta: vita,
        });
    }

    /// Il codice non vale più, per il motivo indicato.
    pub fn avviso(&self, testo: &str) {
        {
            let mut s = self.stato();
            s.codice = None;
            s.in_linea = false;
            s.avviso = Some(testo.into());
        }
        self.di(&Voce::Avviso(testo.into()));
    }

    /// Apre una sessione: `avvia` parte ora e a ogni ritorno del programma.
    pub fn apri(&self, t: Tecnico, primo: bool, avvia: impl Fn(Fila) + Send + Sync + 'static) {
        let avvia: Avvia = Arc::new(avvia);
        let mut s = self.stato();
        s.sessioni.insert(t.sessione, avvia.clone());
        if primo {
            s.codice = None;
            s.primo = Some(t.clone());
        } else {
            s.ospiti.push(t.clone());
        }
        if let Some((u, e)) = s.capo.as_mut() {
            avvia(e.apri(t.sessione));
            u.subito(&if primo {
                Voce::Aperta(t)
            } else {
                Voce::Ospite(t)
            });
        }
    }

    /// Collegamento di un tecnico perso (`true`) o ripreso.
    pub fn perso(&self, id: Sessione, perso: bool) {
        {
            let mut s = self.stato();
            s.persi.retain(|p| *p != id);
            if perso {
                s.persi.push(id);
            }
        }
        self.di(&if perso {
            Voce::Perso(id)
        } else {
            Voce::Ripreso(id)
        });
    }

    /// Sessione finita.
    pub fn chiudi(&self, id: Sessione, motivo: Motivo) {
        let mut s = self.stato();
        s.sessioni.remove(&id);
        s.persi.retain(|p| *p != id);
        s.ospiti.retain(|t| t.sessione != id);
        if let Some((u, e)) = s.capo.as_mut() {
            e.chiudi(&id);
            u.subito(&Voce::Chiudi { s: id, motivo });
        }
    }

    /// Codice per il collega.
    pub fn invito(&self, codice: &str) {
        self.stato().invito = Some(codice.into());
        self.di(&Voce::Invito(codice.into()));
    }

    /// Elenco dei partecipanti, se è cambiato.
    pub fn gruppo(&self, elenco: Vec<u8>) {
        // Un elenco più grande del tubo non esiste: i tecnici sono al massimo tre.
        if elenco.len() > 12 * 1024 {
            return;
        }
        {
            let mut s = self.stato();
            if s.gruppo.as_ref() == Some(&elenco) {
                return;
            }
            s.gruppo = Some(elenco.clone());
        }
        self.di(&Voce::Gruppo(elenco));
    }

    /// Il tecnico ha premuto un tasto: si dice solo questo.
    pub fn tasto(&self, id: Sessione) {
        self.mouse(id, &[]);
    }

    /// Movimento del mouse da mostrare. Si può perdere.
    pub fn mouse(&self, id: Sessione, dati: &[u8]) {
        if let Some((u, _)) = &self.stato().capo {
            u.prova(id, Tipo::Mouse, dati);
        }
    }

    /// Messaggio del tecnico per il programma del cliente. Senza programma si
    /// perde; un programma fermo si stacca, così il tecnico non resta appeso.
    pub async fn manda(&self, id: Sessione, tipo: Tipo, dati: &[u8]) {
        let (giro, uscita) = {
            let s = self.stato();
            let Some((u, _)) = &s.capo else {
                return;
            };
            (s.giro, u.clone())
        };
        if tokio::time::timeout(FERMO, uscita.manda(id, tipo, dati))
            .await
            .is_err()
        {
            self.stacca(giro);
        }
    }

    /// Fine: il programma del cliente mostra il motivo.
    pub fn fine(&self, motivo: &str) {
        self.di(&Voce::Fine(motivo.into()));
        let mut s = self.stato();
        let (giro, capo) = (s.giro, s.capo.take());
        *s = Stato {
            giro,
            finito: capo.is_none().then(|| motivo.into()),
            capo,
            ..Stato::default()
        };
    }
}

impl Ponte {
    /// Vero se nessuno ha ancora letto com'è finita.
    pub fn da_dire(&self) -> bool {
        self.stato().finito.is_some()
    }
}

/// Un collegamento del programma del cliente, visto dal tubo.
pub struct Filo {
    ponte: Ponte,
    giro: u64,
    rx: mpsc::UnboundedReceiver<Vec<u8>>,
    asm: AssemblaTubo,
}

impl Filo {
    /// Prossimi byte da scrivere. `Err`: la rete ha chiuso questo collegamento.
    pub fn da_scrivere(&mut self) -> Result<Option<Vec<u8>>, &'static str> {
        match self.rx.try_recv() {
            Ok(v) => incornicia_tubo(MSG_CANALE, &v).map(Some),
            Err(mpsc::error::TryRecvError::Empty) => Ok(None),
            Err(mpsc::error::TryRecvError::Disconnected) => Err("chiuso"),
        }
    }

    /// Byte letti dal tubo. `Err`: il programma non rispetta il protocollo.
    pub fn letti(&mut self, b: &[u8]) -> Result<(), &'static str> {
        self.asm.push(b);
        while let Some((tipo, dati)) = self.asm.prossimo()? {
            if tipo != MSG_CANALE {
                return Err("tipo non ammesso");
            }
            self.ponte.arrivata(self.giro, Voce::from_bytes(&dati)?)?;
        }
        Ok(())
    }
}

impl Drop for Filo {
    fn drop(&mut self) {
        self.ponte.stacca(self.giro);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;

    fn voci(f: &mut Filo) -> Vec<Voce> {
        let mut asm = AssemblaTubo::default();
        let mut out = Vec::new();
        while let Ok(Some(b)) = f.da_scrivere() {
            asm.push(&b);
            while let Some((tipo, d)) = asm.prossimo().unwrap() {
                assert_eq!(tipo, MSG_CANALE);
                out.push(Voce::from_bytes(&d).unwrap());
            }
        }
        out
    }

    fn da_cliente(v: &Voce) -> Vec<u8> {
        incornicia_tubo(MSG_CANALE, &v.to_bytes()).unwrap()
    }

    fn tecnico(n: u8) -> Tecnico {
        Tecnico {
            sessione: [n; 16],
            nome: format!("T{n}"),
            azienda: String::new(),
            consenso: ters_industry_proto::ConsentGrant::COMPLETE,
        }
    }

    #[tokio::test]
    async fn il_programma_che_torna_ritrova_tutto() {
        let (p, mut richieste) = Ponte::nuovo();
        assert!(p.manca_da().is_none());
        p.in_linea();
        p.codice("K7M4X9PR", 3600);
        let mut uno = p.attacca();
        let v = voci(&mut uno);
        assert!(v.contains(&Voce::InLinea));
        assert!(matches!(&v[1], Voce::Codice { codice, .. } if codice == "K7M4X9PR"));
        let avviate = Arc::new(Mutex::new(0));
        let conta = avviate.clone();
        p.apri(tecnico(1), true, move |_| *conta.lock().unwrap() += 1);
        p.apri(tecnico(2), false, |_| {});
        p.perso([2; 16], true);
        uno.letti(&da_cliente(&Voce::Comandi(false))).unwrap();
        assert_eq!(richieste.try_recv().unwrap(), Richiesta::Comandi(false));
        drop(uno);
        assert!(p.manca_da().is_some());
        let mut due = p.attacca();
        assert!(p.manca_da().is_none());
        let v = voci(&mut due);
        assert!(!v.iter().any(|x| matches!(x, Voce::Codice { .. })));
        assert!(v.contains(&Voce::Aperta(tecnico(1))));
        assert!(v.contains(&Voce::Ospite(tecnico(2))));
        assert!(v.contains(&Voce::Perso([2; 16])));
        assert_eq!(*avviate.lock().unwrap(), 2);
        p.chiudi([2; 16], Motivo::Qui);
        p.fine("finita");
        let v = voci(&mut due);
        assert_eq!(v.last(), Some(&Voce::Fine("finita".into())));
        drop(due);
        assert!(voci(&mut p.attacca()).is_empty());
        // Finita prima che il programma si colleghi: il motivo lo aspetta.
        p.fine("chiavetta assente");
        assert!(p.da_dire());
        assert_eq!(
            voci(&mut p.attacca()),
            [Voce::Fine("chiavetta assente".into())]
        );
        assert!(!p.da_dire());
    }

    #[test]
    fn il_cliente_non_puo_parlare_da_rete() {
        let (p, _r) = Ponte::nuovo();
        let mut f = p.attacca();
        for v in [
            Voce::Aperta(tecnico(1)),
            Voce::Presi(1),
            Voce::Pezzo {
                s: [1; 16],
                tipo: Tipo::Mouse,
                primo: true,
                ultimo: true,
                dati: vec![1],
            },
        ] {
            assert!(f.letti(&da_cliente(&v)).is_err(), "{v:?}");
        }
        let mut f = p.attacca();
        assert!(f.letti(&incornicia_tubo(3, b"ciao").unwrap()).is_err());
    }
}
