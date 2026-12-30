//! L'assistenza vista dalla rete: primo tecnico, colleghi, rientro dopo una
//! caduta, inviti. Chat e file vanno al programma del cliente, schermo e
//! comandi all'aiuto. Il programma del cliente può solo togliere permessi.

use crate::collega::{Macchina, Net, consenso, registra, revoca, verifica_e_nome};
use crate::ponte::{Ponte, Richiesta};
use crate::schermo::Schermo;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use ters_industry_hwkey_client::HwKey;
use ters_industry_input::{InputEvent, InputGate};
use ters_industry_proto::{ApiRequest, ApiResponse, CodePart, ConsentGrant, PartyOp};
use ters_industry_screen::ScreenCtrl;
use ters_industry_transport::client_api::{call, server_now, session_pulse};
use ters_industry_transport::tubo::{Motivo, Sessione, Tecnico, Tipo, verso_il_tecnico};
use ters_industry_transport::{
    CloseReason, Event, Flow, Outgoing, PeerIdentity, RelayClient, RelayStream, Role,
    SecureChannel, establish_on_relay, run_session, while_disconnected,
};
use tokio::sync::{Notify, mpsc};
use tokio::task::JoinSet;

/// Senza il programma del cliente l'assistenza finisce dopo questo tempo.
const SENZA_CLIENTE: Duration = Duration::from_secs(15);
/// Tempo per rientrare nella stessa sessione dopo una caduta di rete.
const RIENTRO: Duration = Duration::from_secs(120);
/// Un tentativo di rientro.
const TENTATIVO: Duration = Duration::from_secs(15);
/// Tempo per aprire il canale di un collega.
const APERTURA: Duration = Duration::from_secs(30);
/// Tempo lasciato al saluto prima di tagliare.
const SALUTO: Duration = Duration::from_secs(1);
/// Ogni quanto al massimo si mostra al cliente che il tecnico usa il PC.
const PASSO_MOUSE: Duration = Duration::from_millis(30);

/// Tutto ciò che le sessioni di un'assistenza hanno in comune.
pub(crate) struct Contesto {
    pub net: Net,
    pub macchina: Arc<Macchina>,
    pub client: RelayClient,
    pub token: [u8; 16],
    pub offset: i64,
    /// Consenso firmato. Vale per tutti i tecnici e non cresce mai.
    pub consenso: ConsentGrant,
    pub primo: Sessione,
    pub ponte: Ponte,
    pub schermo: Schermo,
    pub filtro: Mutex<InputGate>,
    /// Tecnici con il canale aperto: chi va chiuso si avvisa da qui.
    pub aperti: Mutex<HashMap<Sessione, Arc<Notify>>>,
    /// Riavvio e Ctrl+Alt+Canc, chiesti al servizio.
    pub chiedi: fn(&ScreenCtrl) -> Option<ScreenCtrl>,
}

impl Contesto {
    fn filtro(&self) -> MutexGuard<'_, InputGate> {
        self.filtro.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn aperti(&self) -> MutexGuard<'_, HashMap<Sessione, Arc<Notify>>> {
        self.aperti.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn taglia(&self, id: &Sessione) {
        if let Some(n) = self.aperti().get(id) {
            n.notify_one();
        }
    }

    /// Il cliente ammette o blocca mouse e tastiera. Riammettere vale solo
    /// entro il consenso firmato: lo decide il filtro, non chi chiede.
    fn comandi(&self, ammessi: bool) {
        let rilasci = self.filtro().set_enabled(ammessi).unwrap_or_default();
        for ev in &rilasci {
            self.schermo.comando(ev);
        }
        if !ammessi {
            self.schermo.lascia();
        }
    }

    /// Mouse o tastiera di un tecnico. Vero se è arrivato all'aiuto.
    fn input(&self, id: Sessione, b: &[u8]) -> Option<InputEvent> {
        if !self.schermo.visto(&id) {
            return None;
        }
        let ev = InputEvent::from_bytes(b).ok()?;
        let mut filtro = self.filtro();
        let ok = filtro.check_from(id, ev.clone(), Instant::now()).ok()?;
        if let Some(ok) = ok {
            self.schermo.comando(&ok);
        }
        Some(ev)
    }

    /// Ciò che il programma del cliente può mandare ai tecnici.
    fn ammesso_dal_cliente(&self, tipo: Tipo, b: &[u8]) -> bool {
        match tipo {
            Tipo::Chat => true,
            Tipo::File => self.consenso.profile().files,
            Tipo::Mouse => false,
            Tipo::Ctrl => match ScreenCtrl::from_bytes(b) {
                Some(ScreenCtrl::SessionState(w)) => {
                    self.schermo.video(w.video);
                    true
                }
                Some(ScreenCtrl::RecordShown | ScreenCtrl::Actor(_)) => true,
                Some(_) => false,
                None => ters_industry_proto::invite_from_ctrl(b).is_some(),
            },
        }
    }

    pub(crate) async fn apri(
        &self,
        id: Sessione,
        nome: &str,
    ) -> Result<SecureChannel<RelayStream>, String> {
        let io = self
            .client
            .open(id, Role::Machine.code(), self.token)
            .await
            .map_err(|e| e.to_string())?;
        let crl = self.net.crl.snapshot();
        let me = PeerIdentity {
            anchor: &self.net.anchor,
            next_anchor: self.net.next_anchor.as_ref(),
            crl: &crl,
            my_cert: &self.macchina.cert,
            signer: &self.macchina.key,
            expect_subject: nome,
            expect_org: None,
        };
        establish_on_relay(io, Role::Machine, id, &me, server_now(self.offset))
            .await
            .map_err(|e| e.to_string())
    }

    async fn rientra(&self, id: Sessione, nome: &str) -> Result<SecureChannel<RelayStream>, ()> {
        let inizio = Instant::now();
        loop {
            if let Ok(Ok(c)) = tokio::time::timeout(TENTATIVO, self.apri(id, nome)).await {
                return Ok(c);
            }
            if inizio.elapsed() > RIENTRO {
                return Err(());
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
    }
}

/// Fa girare la sessione di un tecnico finché si chiude.
async fn tecnico(
    ctx: Arc<Contesto>,
    t: Tecnico,
    mut canale: SecureChannel<RelayStream>,
) -> CloseReason {
    let id = t.sessione;
    let nome = t.nome.clone();
    let primo = id == ctx.primo;
    let (out, mut out_rx) = mpsc::channel(8);
    let (ev_tx, ev_rx) = mpsc::channel(64);
    let flow = Flow::new();
    let taglia = Arc::new(Notify::new());
    ctx.aperti().insert(id, taglia.clone());
    ctx.schermo.entra(id, out.clone(), flow.clone(), primo);
    {
        let (ctx2, out, flow) = (ctx.clone(), out.clone(), flow.clone());
        let rt = tokio::runtime::Handle::current();
        ctx.ponte.apri(t, primo, move |fila| {
            let ctx = ctx2.clone();
            rt.spawn(verso_il_tecnico(
                fila,
                out.clone(),
                flow.clone(),
                move |tipo, b| ctx.ammesso_dal_cliente(tipo, b),
            ));
        });
    }
    let eventi = tokio::spawn(eventi(ctx.clone(), id, ev_rx, out.clone()));
    let polso = primo.then(|| tokio::spawn(polso(ctx.clone(), out.clone())));
    let motivo = loop {
        let chiave = ctx.macchina.clone();
        let saluto = async {
            taglia.notified().await;
            let _ = out.try_send(Outgoing::End);
            tokio::time::sleep(SALUTO).await;
        };
        let motivo = tokio::select! {
            r = run_session(
                canale,
                Some(Box::new(move || chiave.key.is_present())),
                &mut out_rx,
                ev_tx.clone(),
                flow.clone(),
            ) => r,
            () = saluto => CloseReason::LocalEnd,
        };
        let motivo = if motivo == CloseReason::LocalEnd && !ctx.macchina.key.is_present() {
            CloseReason::KeyRemoved
        } else {
            motivo
        };
        // Il pulsante tenuto premuto non resta giù mentre il tecnico è fuori.
        let rilasci = ctx.filtro().release_from(id);
        for ev in &rilasci {
            ctx.schermo.comando(ev);
        }
        // I colleghi non rientrano da soli: li riapre l'elenco del centralino.
        if !primo || !matches!(motivo, CloseReason::Timeout | CloseReason::Error(_)) {
            break motivo;
        }
        ctx.ponte.perso(id, true);
        ctx.schermo.vivo(&id, false);
        let rientro = tokio::select! {
            r = while_disconnected(&mut out_rx, &flow, ctx.rientra(id, &nome)) => r,
            () = taglia.notified() => break CloseReason::LocalEnd,
        };
        match rientro {
            Ok((Ok(c), tenuti)) => {
                canale = c;
                ctx.schermo.vivo(&id, true);
                ctx.ponte.perso(id, false);
                let out = out.clone();
                tokio::spawn(async move {
                    for m in tenuti {
                        let _ = out.send(m).await;
                    }
                });
            }
            Ok((Err(()), _)) => break motivo,
            Err(perche) => break perche,
        }
    };
    if let Some(p) = polso {
        p.abort();
    }
    flow.close();
    ctx.schermo.esce(&id);
    ctx.aperti().remove(&id);
    drop(ev_tx);
    // Gli ultimi messaggi arrivano al cliente prima dell'avviso di chiusura.
    let _ = tokio::time::timeout(SALUTO, eventi).await;
    ctx.ponte.chiudi(id, Motivo::from(&motivo));
    motivo
}

/// Smista ciò che arriva da un tecnico.
async fn eventi(
    ctx: Arc<Contesto>,
    id: Sessione,
    mut rx: mpsc::Receiver<Event>,
    out: mpsc::Sender<Outgoing>,
) {
    let primo = id == ctx.primo;
    // La fila verso il cliente è a parte: un programma lento non ferma il mouse.
    let (al_cliente, mut da_mandare) = mpsc::channel::<(Tipo, Vec<u8>)>(64);
    let ponte = ctx.ponte.clone();
    let consegna = tokio::spawn(async move {
        while let Some((tipo, b)) = da_mandare.recv().await {
            ponte.manda(id, tipo, &b).await;
        }
    });
    let mut mostrato: Option<Instant> = None;
    while let Some(ev) = rx.recv().await {
        let messaggio = match ev {
            Event::Input(b) => {
                if let Some(ev) = ctx.input(id, &b)
                    && mostrato.is_none_or(|t| t.elapsed() >= PASSO_MOUSE)
                {
                    mostrato = Some(Instant::now());
                    // I tasti possono essere una password: al programma del
                    // cliente si dice solo che c'è stato un tasto.
                    match ev {
                        InputEvent::Key { .. } | InputEvent::Text(_) => ctx.ponte.tasto(id),
                        _ => ctx.ponte.mouse(id, &b),
                    }
                }
                continue;
            }
            Event::Chat(b) => (Tipo::Chat, b),
            Event::File(b) if primo && ctx.consenso.profile().files => (Tipo::File, b),
            Event::Ctrl(b) if b == b"need-full" => {
                ctx.schermo.intera(primo);
                continue;
            }
            Event::Ctrl(b) => match ScreenCtrl::from_bytes(&b) {
                Some(ScreenCtrl::Select(n)) if primo => {
                    ctx.schermo.scegli(n);
                    (Tipo::Ctrl, b)
                }
                Some(c @ (ScreenCtrl::Riavvio | ScreenCtrl::Sas)) => {
                    let ammesso = primo && ctx.consenso.complete;
                    let chiedi = ctx.chiedi;
                    let out = out.clone();
                    // Il servizio risponde con calma: su un filo a parte, così
                    // schermo, chat e stop non si fermano.
                    tokio::task::spawn_blocking(move || {
                        let r = if ammesso {
                            chiedi(&c)
                        } else if c == ScreenCtrl::Riavvio {
                            Some(ScreenCtrl::RiavvioNegato)
                        } else {
                            Some(ScreenCtrl::SasNegato)
                        };
                        if let Some(r) = r {
                            let _ = out.blocking_send(Outgoing::Ctrl(r.to_bytes()));
                        }
                    });
                    continue;
                }
                Some(ScreenCtrl::Session(_) | ScreenCtrl::Record(_)) => (Tipo::Ctrl, b),
                _ => continue,
            },
            _ => continue,
        };
        if al_cliente.send(messaggio).await.is_err() {
            break;
        }
    }
    drop(al_cliente);
    let _ = consegna.await;
}

/// Il centralino può chiudere la sessione anche con il canale fermo.
async fn polso(ctx: Arc<Contesto>, out: mpsc::Sender<Outgoing>) {
    let mut api = None;
    loop {
        tokio::time::sleep(Duration::from_secs(2)).await;
        if api.is_none() {
            api = ctx.client.api().await.ok();
        }
        let Some(a) = api.as_mut() else {
            continue;
        };
        match session_pulse(a, ctx.token, ctx.primo).await {
            Ok(None) => {}
            Ok(Some(r)) => {
                let _ = out.send(Outgoing::BrokerClosed(r)).await;
                return;
            }
            Err(_) => api = None,
        }
    }
}

/// Colleghi: codici nuovi, consenso già dato, elenco, canali da aprire.
#[derive(Default)]
struct Colleghi {
    ammessi: HashMap<Sessione, Tecnico>,
    cacciati: HashSet<Sessione>,
}

type Condivisi = Arc<Mutex<Colleghi>>;

fn colleghi(c: &Condivisi) -> MutexGuard<'_, Colleghi> {
    c.lock().unwrap_or_else(|e| e.into_inner())
}

/// Un codice sempre pronto per il prossimo collega.
async fn inviti(ctx: Arc<Contesto>, c: Condivisi) {
    let mut api = None;
    let mut codice: Option<(CodePart, Instant)> = None;
    loop {
        tokio::time::sleep(Duration::from_millis(250)).await;
        if api.is_none() {
            api = ctx.client.api().await.ok();
        }
        let Some(a) = api.as_mut() else {
            continue;
        };
        let scaduto = codice.as_ref().is_some_and(|(_, nato)| {
            nato.elapsed().as_secs() >= ters_industry_proto::connect::CODE_TTL_SECS
        });
        if scaduto && let Some((vecchio, _)) = codice.take() {
            let _ = revoca(a, ctx.token, &ctx.macchina, &vecchio).await;
        }
        let Some((adesso, _)) = &codice else {
            match registra(a, ctx.token, &ctx.macchina).await {
                Ok(nuovo) => {
                    ctx.ponte.invito(&nuovo.grouped());
                    codice = Some((nuovo, Instant::now()));
                }
                Err(_) => api = None,
            }
            continue;
        };
        match call(a, &ApiRequest::PendingConnect { token: ctx.token }).await {
            Ok(ApiResponse::PendingConnect(Some(v))) => {
                let Ok((nome, azienda)) =
                    verifica_e_nome(&ctx.net, &v, ctx.offset, adesso.as_normalized())
                else {
                    continue;
                };
                if consenso(a, ctx.token, &ctx.macchina, &v, Some(ctx.consenso))
                    .await
                    .is_ok()
                {
                    colleghi(&c).ammessi.insert(
                        v.session_id,
                        Tecnico {
                            sessione: v.session_id,
                            nome,
                            azienda,
                            consenso: ctx.consenso,
                        },
                    );
                    codice = None;
                }
            }
            Ok(_) => {}
            Err(_) => api = None,
        }
    }
}

/// Parla col centralino a parte: una rete lenta non ritarda il «Blocca» del cliente.
async fn partecipanti(
    ctx: Arc<Contesto>,
    mut cacciati: mpsc::UnboundedReceiver<Sessione>,
    viste: mpsc::Sender<HashSet<Sessione>>,
) {
    let mut api = None;
    let mut elenco = tokio::time::interval(Duration::from_secs(1));
    elenco.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        let caccia = tokio::select! {
            Some(id) = cacciati.recv() => Some(id),
            _ = elenco.tick() => None,
        };
        if api.is_none() {
            api = ctx.client.api().await.ok();
        }
        let Some(a) = api.as_mut() else {
            continue;
        };
        let (token, session_id) = (ctx.token, ctx.primo);
        let richiesta = match caccia {
            Some(session) => ApiRequest::PartyAction {
                token,
                session_id,
                op: PartyOp::Kick { session },
            },
            None => ApiRequest::ListParty { token, session_id },
        };
        match call(a, &richiesta).await {
            Ok(ApiResponse::Party(v)) if caccia.is_none() => {
                if let Ok(b) = ApiResponse::Party(v.clone()).to_bytes() {
                    ctx.ponte.gruppo(b);
                }
                let presenti = v.participants.iter().map(|p| p.session_id).collect();
                if viste.send(presenti).await.is_err() {
                    return;
                }
            }
            Ok(_) => {}
            Err(_) => api = None,
        }
    }
}

/// Segue l'assistenza dal primo tecnico collegato fino alla fine.
pub(crate) async fn assistenza(
    ctx: Arc<Contesto>,
    t: Tecnico,
    canale: SecureChannel<RelayStream>,
    richieste: &mut mpsc::UnboundedReceiver<Richiesta>,
    stop: &AtomicBool,
) -> CloseReason {
    let condivisi = Condivisi::default();
    let inviti = tokio::spawn(inviti(ctx.clone(), condivisi.clone()));
    let mut lavori = JoinSet::new();
    {
        let ctx = ctx.clone();
        lavori.spawn(async move { (ctx.primo, Some(tecnico(ctx, t, canale).await)) });
    }
    let mut in_corso: HashSet<Sessione> = HashSet::new();
    let mut primo_uscito: Option<CloseReason> = None;
    let mut giro = tokio::time::interval(Duration::from_millis(200));
    giro.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let (caccia, cacciati) = mpsc::unbounded_channel();
    let (viste_tx, mut viste) = mpsc::channel(1);
    let elenco = tokio::spawn(partecipanti(ctx.clone(), cacciati, viste_tx));
    let motivo = loop {
        tokio::select! {
            Some(fatto) = lavori.join_next() => {
                let Ok((id, r)) = fatto else {
                    continue;
                };
                in_corso.remove(&id);
                if id != ctx.primo {
                    continue;
                }
                let r = r.unwrap_or(CloseReason::LocalEnd);
                // Il primo tecnico è uscito: se restano colleghi si continua.
                let resta = matches!(r, CloseReason::PeerClosed(_) | CloseReason::BrokerClosed(_))
                    && (!in_corso.is_empty() || !colleghi(&condivisi).ammessi.is_empty());
                if !resta {
                    break r;
                }
                primo_uscito = Some(r);
            }
            Some(r) = richieste.recv() => match r {
                Richiesta::Comandi(on) => ctx.comandi(on),
                Richiesta::Basta => break CloseReason::LocalEnd,
                Richiesta::Chiudi(id) if id == ctx.primo && primo_uscito.is_none() => {
                    break CloseReason::LocalEnd;
                }
                Richiesta::Chiudi(id) => {
                    togli(&condivisi, id);
                    ctx.taglia(&id);
                }
                Richiesta::Caccia(id) => {
                    togli(&condivisi, id);
                    ctx.taglia(&id);
                    let _ = caccia.send(id);
                }
                Richiesta::NuovoCodice => {}
            },
            _ = giro.tick() => {
                if !ctx.macchina.key.is_present() {
                    break CloseReason::KeyRemoved;
                }
                if stop.load(Ordering::Relaxed)
                    || ctx.ponte.manca_da().is_some_and(|d| d > SENZA_CLIENTE)
                {
                    break CloseReason::LocalEnd;
                }
                if let Some(r) = &primo_uscito
                    && in_corso.is_empty()
                    && colleghi(&condivisi).ammessi.is_empty()
                {
                    break r.clone();
                }
            }
            Some(presenti) = viste.recv() => {
                for id in allinea(&condivisi, &presenti) {
                    ctx.taglia(&id);
                }
                let da_aprire: Vec<Tecnico> = colleghi(&condivisi)
                    .ammessi
                    .values()
                    .filter(|t| !in_corso.contains(&t.sessione))
                    .cloned()
                    .collect();
                for t in da_aprire {
                    in_corso.insert(t.sessione);
                    let ctx = ctx.clone();
                    lavori.spawn(async move {
                        let id = t.sessione;
                        let aperto = tokio::time::timeout(APERTURA, ctx.apri(id, &t.nome)).await;
                        let r = match aperto {
                            Ok(Ok(c)) => Some(tecnico(ctx, t, c).await),
                            _ => None,
                        };
                        (id, r)
                    });
                }
            }
        }
    };
    elenco.abort();
    inviti.abort();
    // Prima si ferma tutto su questo PC, poi si salutano i tecnici.
    ctx.comandi(false);
    ctx.schermo.video(false);
    let aperti: Vec<Sessione> = ctx.aperti().keys().copied().collect();
    for id in aperti {
        ctx.taglia(&id);
    }
    let _ = tokio::time::timeout(SALUTO * 3, async {
        while lavori.join_next().await.is_some() {}
    })
    .await;
    lavori.abort_all();
    let _ = tokio::time::timeout(Duration::from_secs(3), async {
        let mut a = ctx.client.api().await.map_err(|e| e.to_string())?;
        call(
            &mut a,
            &ApiRequest::SessionClosed {
                token: ctx.token,
                session_id: ctx.primo,
            },
        )
        .await
    })
    .await;
    motivo
}

fn togli(c: &Condivisi, id: Sessione) {
    let mut c = colleghi(c);
    c.ammessi.remove(&id);
    c.cacciati.insert(id);
}

/// Chi non è più nell'elenco del centralino, o è stato cacciato, esce.
fn allinea(c: &Condivisi, presenti: &HashSet<Sessione>) -> Vec<Sessione> {
    let mut c = colleghi(c);
    let via: Vec<Sessione> = c
        .ammessi
        .keys()
        .filter(|id| !presenti.contains(*id) || c.cacciati.contains(*id))
        .copied()
        .collect();
    for id in &via {
        c.ammessi.remove(id);
    }
    via
}
