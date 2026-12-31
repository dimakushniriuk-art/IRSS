//! Sessione portata sul tubo locale tra il processo di rete e il programma del
//! cliente. La rete tiene canale cifrato e chiave; il programma del cliente
//! tiene chat, file, REC e rapporto. Lo schermo e i tasti non passano di qui.
//!
//! Il modulo non apre tubi: scambia pezzi già pronti da incorniciare. Così si
//! prova uguale su ogni sistema.

use crate::channel::{CloseReason, Event, Outgoing};
use crate::flow::Flow;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use ters_industry_proto::ConsentGrant;
use tokio::sync::{Semaphore, mpsc};

/// ID di una sessione.
pub type Sessione = [u8; 16];

/// Byte di un pezzo. Piccolo, così un blocco del cliente passa in mezzo a un file.
const PEZZO: usize = 8 * 1024;
/// Costo minimo di un pezzo: anche i messaggi vuoti occupano posto.
const COSTO_MINIMO: usize = 64;
/// Byte in viaggio al massimo per verso. Sta nel buffer del tubo: chi scrive
/// non resta mai fermo ad aspettare chi legge.
pub const FINESTRA: usize = 96 * 1024;
/// Messaggio intero più grande accettato (un pezzo di file e il suo contorno).
const MESSAGGIO_MAX: usize = (2 << 20) + 4096;
/// Messaggi incompleti insieme.
const APERTI_MAX: usize = 32;

/// Che cosa porta un messaggio.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Tipo {
    /// Chat.
    Chat,
    /// File.
    File,
    /// Controllo.
    Ctrl,
    /// Movimento del tecnico, solo per farlo vedere. Vuoto: ha premuto un tasto,
    /// e quale non si dice.
    Mouse,
}

/// Perché una sessione è finita.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Motivo {
    /// Chiusa da questo PC.
    Qui,
    /// Chiusa dal tecnico.
    Tecnico(String),
    /// Chiave tolta.
    Chiave,
    /// Rete persa.
    Rete(String),
    /// Chiusa dal centralino.
    Centralino(String),
}

impl From<&CloseReason> for Motivo {
    fn from(r: &CloseReason) -> Self {
        let corto = |s: &str| s.chars().take(400).collect::<String>();
        match r {
            CloseReason::LocalEnd => Motivo::Qui,
            CloseReason::PeerClosed(s) => Motivo::Tecnico(corto(s)),
            CloseReason::KeyRemoved => Motivo::Chiave,
            CloseReason::Timeout => Motivo::Rete("timeout".into()),
            CloseReason::Error(s) => Motivo::Rete(corto(s)),
            CloseReason::BrokerClosed(s) => Motivo::Centralino(corto(s)),
        }
    }
}

impl From<Motivo> for CloseReason {
    fn from(m: Motivo) -> Self {
        match m {
            Motivo::Qui => CloseReason::LocalEnd,
            Motivo::Tecnico(s) => CloseReason::PeerClosed(s),
            Motivo::Chiave => CloseReason::KeyRemoved,
            // La ripresa l'ha già tentata la rete: qui è finita davvero.
            Motivo::Rete(s) => CloseReason::BrokerClosed(format!("network lost ({s})")),
            Motivo::Centralino(s) => CloseReason::BrokerClosed(s),
        }
    }
}

/// Un tecnico, come lo mostra la rete dopo averlo verificato.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tecnico {
    /// Sessione.
    pub sessione: Sessione,
    /// Nome dal certificato.
    pub nome: String,
    /// Azienda dal certificato.
    pub azienda: String,
    /// Consenso firmato.
    pub consenso: ConsentGrant,
}

/// Una voce sul tubo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Voce {
    /// Pezzo di un messaggio.
    Pezzo {
        /// Sessione.
        s: Sessione,
        /// Contenuto.
        tipo: Tipo,
        /// Primo pezzo: un messaggio lasciato a metà prima si butta.
        primo: bool,
        /// Ultimo pezzo del messaggio.
        ultimo: bool,
        /// Byte.
        #[serde(with = "serde_bytes")]
        dati: Vec<u8>,
    },
    /// Byte consegnati: se ne possono mandare altrettanti.
    Presi(u32),
    /// La sessione di questo tecnico è finita, o va chiusa.
    Chiudi {
        /// Sessione.
        s: Sessione,
        /// Perché.
        motivo: Motivo,
    },

    /// Rete → cliente: in linea col centralino.
    InLinea,
    /// Rete → cliente: codice di assistenza e secondi rimasti.
    Codice {
        /// Codice.
        codice: String,
        /// Secondi.
        resta: u64,
    },
    /// Rete → cliente: centralino non raggiunto, si riprova.
    Avviso(String),
    /// Rete → cliente: si è aperta la sessione del primo tecnico.
    Aperta(Tecnico),
    /// Rete → cliente: è entrato un altro tecnico.
    Ospite(Tecnico),
    /// Rete → cliente: collegamento perso, la rete riprova.
    Perso(Sessione),
    /// Rete → cliente: collegamento ripreso.
    Ripreso(Sessione),
    /// Rete → cliente: codice per il collega.
    Invito(String),
    /// Rete → cliente: elenco dei partecipanti.
    Gruppo(#[serde(with = "serde_bytes")] Vec<u8>),
    /// Rete → cliente: assistenza finita, con l'eventuale errore.
    Fine(String),

    /// Cliente → rete: mouse e tastiera ammessi o bloccati.
    Comandi(bool),
    /// Cliente → rete: togliere un tecnico.
    Caccia(Sessione),
    /// Cliente → rete: annullare il codice e farne un altro.
    NuovoCodice,
    /// Cliente → rete: il programma ha chiuso l'assistenza.
    Basta,
}

impl Voce {
    /// Byte da incorniciare. Sempre sotto i 16 KiB del tubo.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        // Su un Vec la scrittura non può fallire.
        let _ = ciborium::into_writer(self, &mut out);
        out
    }

    /// Legge una voce. Tutto ciò che non torna si rifiuta.
    pub fn from_bytes(b: &[u8]) -> Result<Self, &'static str> {
        ciborium::from_reader(b).map_err(|_| "voce del tubo non valida")
    }

    /// Vero se questa voce può arrivare dal programma del cliente.
    pub fn dal_cliente(&self) -> bool {
        matches!(
            self,
            Voce::Pezzo {
                tipo: Tipo::Chat | Tipo::File | Tipo::Ctrl,
                ..
            } | Voce::Presi(_)
                | Voce::Chiudi { .. }
                | Voce::Comandi(_)
                | Voce::Caccia(_)
                | Voce::NuovoCodice
                | Voce::Basta
        )
    }
}

fn costo(n: usize) -> usize {
    n.max(COSTO_MINIMO)
}

/// Capo che scrive.
#[derive(Clone)]
pub struct Uscita {
    tx: mpsc::UnboundedSender<Vec<u8>>,
    posto: Arc<Semaphore>,
}

impl Uscita {
    /// Capo nuovo. Il ricevitore porta i byte da incorniciare e scrivere.
    pub fn nuova() -> (Self, mpsc::UnboundedReceiver<Vec<u8>>) {
        let (tx, rx) = mpsc::unbounded_channel();
        let posto = Arc::new(Semaphore::new(FINESTRA));
        (Self { tx, posto }, rx)
    }

    /// Voce breve, subito: passa davanti ai messaggi in attesa di posto.
    /// Falso se il tubo è chiuso.
    pub fn subito(&self, v: &Voce) -> bool {
        self.tx.send(v.to_bytes()).is_ok()
    }

    /// Messaggio intero, a pezzi. Aspetta finché l'altro capo ha posto.
    pub async fn manda(&self, s: Sessione, tipo: Tipo, dati: &[u8]) -> bool {
        let mut resto = dati;
        let mut primo = true;
        loop {
            let n = resto.len().min(PEZZO);
            let (ora, dopo) = resto.split_at(n);
            let Ok(p) = self.posto.acquire_many(costo(n) as u32).await else {
                return false;
            };
            p.forget();
            let v = Voce::Pezzo {
                s,
                tipo,
                primo,
                ultimo: dopo.is_empty(),
                dati: ora.to_vec(),
            };
            primo = false;
            if !self.subito(&v) {
                return false;
            }
            if dopo.is_empty() {
                return true;
            }
            resto = dopo;
        }
    }

    /// Messaggio di un pezzo solo che si può perdere (movimenti del mouse).
    pub fn prova(&self, s: Sessione, tipo: Tipo, dati: &[u8]) {
        if dati.len() > PEZZO {
            return;
        }
        if let Ok(p) = self.posto.try_acquire_many(costo(dati.len()) as u32) {
            p.forget();
            self.subito(&Voce::Pezzo {
                s,
                tipo,
                primo: true,
                ultimo: true,
                dati: dati.to_vec(),
            });
        }
    }

    /// L'altro capo ha consegnato `n` byte. Più di quanti ne aveva: si nega.
    pub fn presi(&self, n: u32) -> bool {
        let n = n as usize;
        if self.posto.available_permits().saturating_add(n) > FINESTRA {
            return false;
        }
        self.posto.add_permits(n);
        true
    }

    /// Chiude: chi aspetta posto esce.
    pub fn chiudi(&self) {
        self.posto.close();
    }
}

/// Un messaggio completo, o solo il posto da restituire.
struct Consegna {
    messaggio: Option<(Tipo, Vec<u8>)>,
    costo: u32,
}

/// Ricompone i pezzi, una fila per sessione. Il posto si restituisce solo dopo
/// la consegna: chi riceve lentamente rallenta chi manda, senza riempire la memoria.
pub struct Entrata {
    uscita: Uscita,
    parziali: HashMap<(Sessione, Tipo), Vec<u8>>,
    file: HashMap<Sessione, mpsc::UnboundedSender<Consegna>>,
}

/// Messaggi completi di una sessione, da consegnare con [`Fila::prossimo`].
pub struct Fila {
    rx: mpsc::UnboundedReceiver<Consegna>,
    uscita: Uscita,
    /// Posto da restituire quando il messaggio in mano è stato consegnato.
    debito: u32,
}

impl Fila {
    /// Prossimo messaggio. Chiamarlo vuol dire che il precedente è consegnato.
    pub async fn prossimo(&mut self) -> Option<(Tipo, Vec<u8>)> {
        loop {
            self.salda();
            let c = self.rx.recv().await?;
            self.debito = c.costo;
            if let Some(m) = c.messaggio {
                return Some(m);
            }
        }
    }

    fn salda(&mut self) {
        if self.debito > 0 {
            self.uscita.subito(&Voce::Presi(self.debito));
            self.debito = 0;
        }
    }
}

impl Drop for Fila {
    fn drop(&mut self) {
        // La sessione è finita: il posto torna a chi manda per le altre.
        self.salda();
        self.rx.close();
        let mut resto = 0u32;
        while let Ok(c) = self.rx.try_recv() {
            resto = resto.saturating_add(c.costo);
        }
        if resto > 0 {
            self.uscita.subito(&Voce::Presi(resto));
        }
    }
}

impl Entrata {
    /// Capo che legge, con l'uscita dello stesso tubo per restituire il posto.
    pub fn nuova(uscita: Uscita) -> Self {
        Self {
            uscita,
            parziali: HashMap::new(),
            file: HashMap::new(),
        }
    }

    /// Apre la fila di una sessione. Una fila precedente si chiude.
    pub fn apri(&mut self, s: Sessione) -> Fila {
        let (tx, rx) = mpsc::unbounded_channel();
        self.parziali.retain(|(k, _), _| *k != s);
        self.file.insert(s, tx);
        Fila {
            rx,
            uscita: self.uscita.clone(),
            debito: 0,
        }
    }

    /// Chiude la fila: i messaggi già completi arrivano ancora.
    pub fn chiudi(&mut self, s: &Sessione) {
        self.parziali.retain(|(k, _), _| k != s);
        self.file.remove(s);
    }

    /// Un pezzo arrivato. Errore: l'altro capo non rispetta il protocollo.
    pub fn pezzo(
        &mut self,
        s: Sessione,
        tipo: Tipo,
        (primo, ultimo): (bool, bool),
        dati: &[u8],
    ) -> Result<(), &'static str> {
        if dati.len() > PEZZO {
            return Err("pezzo troppo lungo");
        }
        let costo = costo(dati.len()) as u32;
        let Some(fila) = self.file.get(&s) else {
            // Sessione appena chiusa: il messaggio si perde, il posto si rende.
            self.uscita.subito(&Voce::Presi(costo));
            return Ok(());
        };
        if !self.parziali.contains_key(&(s, tipo)) && self.parziali.len() >= APERTI_MAX {
            return Err("troppi messaggi aperti");
        }
        let buf = self.parziali.entry((s, tipo)).or_default();
        if primo {
            buf.clear();
        }
        if buf.len() + dati.len() > MESSAGGIO_MAX {
            return Err("messaggio troppo lungo");
        }
        buf.extend_from_slice(dati);
        let messaggio = if ultimo {
            self.parziali.remove(&(s, tipo)).map(|b| (tipo, b))
        } else {
            None
        };
        if fila.send(Consegna { messaggio, costo }).is_err() {
            self.uscita.subito(&Voce::Presi(costo));
        }
        Ok(())
    }
}

/// Novità di una sessione per il programma del cliente.
#[derive(Debug)]
pub enum Novita {
    /// Collegamento perso: la rete riprova da sola.
    Perso,
    /// Collegamento ripreso.
    Ripreso,
    /// Sessione finita.
    Chiusa(CloseReason),
}

/// Una sessione vista dal programma del cliente: sta al posto del canale cifrato.
pub struct Presa {
    /// Tecnico verificato dalla rete.
    pub tecnico: Tecnico,
    fila: Fila,
    novita: mpsc::UnboundedReceiver<Novita>,
    uscita: Uscita,
    /// Il motivo della chiusura, se è già arrivato.
    chiusa: Option<CloseReason>,
}

impl Presa {
    /// Presa di una sessione, con chi le manda le novità.
    pub fn nuova(
        tecnico: Tecnico,
        entrata: &mut Entrata,
        uscita: Uscita,
    ) -> (Self, mpsc::UnboundedSender<Novita>) {
        let (tx, novita) = mpsc::unbounded_channel();
        let fila = entrata.apri(tecnico.sessione);
        (
            Self {
                tecnico,
                fila,
                novita,
                uscita,
                chiusa: None,
            },
            tx,
        )
    }

    /// Capo che scrive, per le voci del cliente fuori dalla sessione.
    pub fn uscita(&self) -> &Uscita {
        &self.uscita
    }

    /// Come [`crate::run_session`], ma sul tubo. Torna `Timeout` se la rete ha
    /// perso il collegamento: allora si aspetta [`Presa::ripresa`].
    pub async fn sessione(
        &mut self,
        outgoing: &mut mpsc::Receiver<Outgoing>,
        events: &mpsc::Sender<Event>,
    ) -> CloseReason {
        if let Some(r) = self.chiusa.clone() {
            return r;
        }
        let s = self.tecnico.sessione;
        let uscita = self.uscita.clone();
        let manda = async {
            while let Some(m) = outgoing.recv().await {
                let vivo = match m {
                    Outgoing::Chat(b) => uscita.manda(s, Tipo::Chat, &b).await,
                    Outgoing::File(b) => uscita.manda(s, Tipo::File, &b).await,
                    Outgoing::Ctrl(b) => uscita.manda(s, Tipo::Ctrl, &b).await,
                    // Schermo e comandi non passano mai da questo programma.
                    Outgoing::Screen(_) | Outgoing::Input(_) => true,
                    Outgoing::End => {
                        uscita.subito(&Voce::Chiudi {
                            s,
                            motivo: Motivo::Qui,
                        });
                        return CloseReason::LocalEnd;
                    }
                    Outgoing::BrokerClosed(r) => return CloseReason::BrokerClosed(r),
                };
                if !vivo {
                    return CloseReason::BrokerClosed("the service closed the session".into());
                }
            }
            std::future::pending().await
        };
        let fila = &mut self.fila;
        let ricevi = async {
            while let Some((tipo, b)) = fila.prossimo().await {
                let ev = match tipo {
                    Tipo::Chat => Event::Chat(b),
                    Tipo::File => Event::File(b),
                    Tipo::Ctrl => Event::Ctrl(b),
                    Tipo::Mouse => Event::Input(b),
                };
                if events.send(ev).await.is_err() {
                    break;
                }
            }
            std::future::pending::<CloseReason>().await
        };
        let novita = &mut self.novita;
        let segui = async {
            loop {
                match novita.recv().await {
                    Some(Novita::Perso) => return (CloseReason::Timeout, false),
                    Some(Novita::Ripreso) => {}
                    Some(Novita::Chiusa(r)) => return (r, true),
                    None => {
                        return (
                            CloseReason::BrokerClosed("the service closed the session".into()),
                            true,
                        );
                    }
                }
            }
        };
        tokio::select! {
            r = manda => r,
            r = ricevi => r,
            (r, finita) = segui => {
                if finita {
                    self.chiusa = Some(r.clone());
                }
                r
            }
        }
    }

    /// Aspetta che la rete riprenda la stessa sessione.
    pub async fn ripresa(&mut self) -> Result<(), String> {
        loop {
            match self.novita.recv().await {
                Some(Novita::Ripreso) => return Ok(()),
                Some(Novita::Perso) => {}
                Some(Novita::Chiusa(r)) => {
                    let testo = r.to_string();
                    self.chiusa = Some(r);
                    return Err(testo);
                }
                None => return Err("the service closed the session".into()),
            }
        }
    }
}

/// Consegna alla sessione vera ciò che arriva dal programma del cliente.
/// I file aspettano posto nella coda della rete, senza fermare gli altri.
pub async fn verso_il_tecnico(
    mut fila: Fila,
    out: mpsc::Sender<Outgoing>,
    flow: Flow,
    ammesso: impl Fn(Tipo, &[u8]) -> bool,
) {
    while let Some((tipo, b)) = fila.prossimo().await {
        if !ammesso(tipo, &b) {
            continue;
        }
        let m = match tipo {
            Tipo::Chat => Outgoing::Chat(b),
            Tipo::Ctrl => Outgoing::Ctrl(b),
            Tipo::File => {
                while !flow.file_room() {
                    if flow.is_closed() {
                        return;
                    }
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
                Outgoing::File(b)
            }
            Tipo::Mouse => continue,
        };
        if out.send(m).await.is_err() {
            return;
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;

    const S: Sessione = [7; 16];

    fn tecnico() -> Tecnico {
        Tecnico {
            sessione: S,
            nome: "Mario Rossi".into(),
            azienda: "Ditta".into(),
            consenso: ConsentGrant::COMPLETE,
        }
    }

    #[test]
    fn dal_cliente_solo_cio_che_puo_dire() {
        let pezzo = |tipo| Voce::Pezzo {
            s: S,
            tipo,
            primo: true,
            ultimo: true,
            dati: vec![1],
        };
        assert!(pezzo(Tipo::Chat).dal_cliente());
        assert!(pezzo(Tipo::File).dal_cliente());
        assert!(!pezzo(Tipo::Mouse).dal_cliente());
        assert!(Voce::Comandi(false).dal_cliente());
        assert!(!Voce::Aperta(tecnico()).dal_cliente());
        assert!(!Voce::Perso(S).dal_cliente());
        assert!(Voce::from_bytes(b"a caso").is_err());
        let v = Voce::Aperta(tecnico());
        assert_eq!(Voce::from_bytes(&v.to_bytes()).unwrap(), v);
    }

    #[test]
    fn un_pezzo_sta_nel_tubo() {
        let v = Voce::Pezzo {
            s: [0xFF; 16],
            tipo: Tipo::File,
            primo: true,
            ultimo: true,
            dati: vec![0xFF; PEZZO],
        };
        assert!(v.to_bytes().len() < 16 * 1024 - 1);
    }

    /// Un file più grande della finestra passa intero, e una voce breve gli
    /// passa davanti.
    #[tokio::test]
    async fn file_grande_e_blocco_in_mezzo() {
        let (a, mut a_rx) = Uscita::nuova();
        let (b, mut b_rx) = Uscita::nuova();
        let mut entrata = Entrata::nuova(b);
        let mut fila = entrata.apri(S);
        let file: Vec<u8> = (0..1_500_000u32).map(|i| i as u8).collect();
        let atteso = file.clone();
        let a2 = a.clone();
        let manda = tokio::spawn(async move { a2.manda(S, Tipo::File, &file).await });
        // Il primo giro riempie la finestra e si ferma lì.
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(!manda.is_finished());
        a.subito(&Voce::Comandi(false));
        let letto = tokio::spawn(async move { fila.prossimo().await });
        let mut prima_del_blocco = 0;
        let mut visto = false;
        loop {
            tokio::select! {
                Some(x) = a_rx.recv() => match Voce::from_bytes(&x).unwrap() {
                    Voce::Pezzo { s, tipo, primo, ultimo, dati } => {
                        if !visto {
                            prima_del_blocco += dati.len();
                        }
                        entrata.pezzo(s, tipo, (primo, ultimo), &dati).unwrap();
                        if ultimo {
                            break;
                        }
                    }
                    Voce::Comandi(false) => visto = true,
                    v => panic!("{v:?}"),
                },
                Some(x) = b_rx.recv() => {
                    let Voce::Presi(n) = Voce::from_bytes(&x).unwrap() else {
                        panic!("attesi i byte presi");
                    };
                    assert!(a.presi(n));
                }
            }
        }
        assert!(visto && prima_del_blocco <= FINESTRA);
        assert!(manda.await.unwrap());
        let (tipo, b) = letto.await.unwrap().unwrap();
        assert_eq!(tipo, Tipo::File);
        assert_eq!(b, atteso);
    }

    #[test]
    fn posto_inventato_si_nega() {
        let (a, _rx) = Uscita::nuova();
        assert!(!a.presi(1));
        a.prova(S, Tipo::Chat, b"ciao");
        assert!(a.presi(COSTO_MINIMO as u32));
        assert!(!a.presi(u32::MAX));
    }

    /// Chi non legge non fa crescere la memoria: il mittente si ferma.
    #[tokio::test]
    async fn chi_non_legge_ferma_chi_manda() {
        let (a, mut a_rx) = Uscita::nuova();
        let (b, _b_rx) = Uscita::nuova();
        let mut entrata = Entrata::nuova(b);
        let _fila = entrata.apri(S);
        let a2 = a.clone();
        let t = tokio::spawn(async move { while a2.manda(S, Tipo::Chat, &[1; 1000]).await {} });
        tokio::time::sleep(Duration::from_millis(50)).await;
        let mut n = 0;
        while let Ok(x) = a_rx.try_recv() {
            if let Voce::Pezzo { dati, .. } = Voce::from_bytes(&x).unwrap() {
                n += dati.len();
                entrata.pezzo(S, Tipo::Chat, (true, true), &dati).unwrap();
            }
        }
        assert!(n <= FINESTRA, "{n}");
        t.abort();
    }

    #[test]
    fn messaggi_oltre_misura_si_rifiutano() {
        let (b, _rx) = Uscita::nuova();
        let mut e = Entrata::nuova(b);
        let _f = e.apri(S);
        assert!(
            e.pezzo(S, Tipo::File, (true, false), &vec![0; PEZZO + 1])
                .is_err()
        );
        let mut esito = Ok(());
        for _ in 0..=MESSAGGIO_MAX / PEZZO {
            esito = e.pezzo(S, Tipo::File, (false, false), &[0; PEZZO]);
        }
        assert!(esito.is_err());
        // Una sessione che non c'è non occupa memoria.
        assert!(
            e.pezzo([1; 16], Tipo::File, (true, false), &[0; 10])
                .is_ok()
        );
    }

    #[tokio::test]
    async fn presa_perde_riprende_e_chiude() {
        let (u, mut u_rx) = Uscita::nuova();
        let mut entrata = Entrata::nuova(u.clone());
        let (mut presa, nov) = Presa::nuova(tecnico(), &mut entrata, u);
        let (out, mut out_rx) = mpsc::channel(4);
        let (ev, mut ev_rx) = mpsc::channel(4);
        out.send(Outgoing::Chat(b"ciao".to_vec())).await.unwrap();
        out.send(Outgoing::Screen(vec![1])).await.unwrap();
        entrata
            .pezzo(S, Tipo::Chat, (true, true), b"salve")
            .unwrap();
        nov.send(Novita::Perso).unwrap();
        // Prima del guasto i due messaggi possono essere passati o no: contano
        // la ripresa e la chiusura.
        let r = tokio::time::timeout(Duration::from_secs(2), presa.sessione(&mut out_rx, &ev))
            .await
            .unwrap();
        assert_eq!(r, CloseReason::Timeout);
        nov.send(Novita::Ripreso).unwrap();
        presa.ripresa().await.unwrap();
        out.send(Outgoing::Chat(b"dopo".to_vec())).await.unwrap();
        let chiudi = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(100)).await;
            nov.send(Novita::Chiusa(CloseReason::PeerClosed("fine".into())))
                .unwrap();
        });
        let r = presa.sessione(&mut out_rx, &ev).await;
        assert_eq!(r, CloseReason::PeerClosed("fine".into()));
        chiudi.await.unwrap();
        assert!(matches!(ev_rx.try_recv(), Ok(Event::Chat(b)) if b == b"salve"));
        let mut dopo = false;
        while let Ok(x) = u_rx.try_recv() {
            match Voce::from_bytes(&x).unwrap() {
                Voce::Pezzo { tipo, dati, .. } => {
                    assert_eq!(tipo, Tipo::Chat);
                    dopo |= dati == b"dopo";
                }
                Voce::Presi(_) => {}
                v => panic!("{v:?}"),
            }
        }
        assert!(dopo);
    }
}
