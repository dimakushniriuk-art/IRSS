//! Percorso col servizio di Windows, tutto insieme: centralino vero, processo
//! di rete vero, programma del cliente vero. I tubi sono in memoria e l'aiuto
//! ha uno schermo finto: il resto è il codice che gira sul PC del cliente.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::prove::{MOUSE, SESSION};
use crate::prove_collega::{Mondo, mondo, tecnico_collega_on};
use crate::servizio::{Aperta, Linea, segui, segui_colleghi};
use crate::session::{Front, GuestHub, ScreenMode, UserCmd, machine_session};
use crate::window::ClientShared;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc as filo;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ters_industry_chat::Side;
use ters_industry_hwkey_client::sim::SimUsbKey;
use ters_industry_input::{Button, InputEvent, KeyCode};
use ters_industry_proto::Certificate;
use ters_industry_rete::{Collegamenti, ConfigRete, Ponte, Schermo, attendi_e_collega};
use ters_industry_screen::{Decoder, ScreenCtrl, SyntheticSource};
use ters_industry_sessione_nt::{
    AssemblaTubo, MSG_CANALE, MSG_COMANDO, MSG_LASCIA, Risposta, incornicia_tubo,
};
use ters_industry_transport::client_api::server_now;
use ters_industry_transport::tubo::{Uscita, Voce};
use ters_industry_transport::{
    CloseReason, Event, Flow, Outgoing, PeerIdentity, RelayClient, Role, establish_on_relay,
    run_session,
};
use ters_industry_ui_common::{ChatAction, ChatLink, Line, LinkConfig};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

async fn entro<T>(che: &str, s: u64, f: impl Future<Output = T>) -> T {
    match tokio::time::timeout(Duration::from_secs(s), f).await {
        Ok(t) => t,
        Err(_) => panic!("tempo scaduto: {che}"),
    }
}

async fn finche(che: &str, s: u64, mut ok: impl FnMut() -> bool) {
    entro(che, s, async {
        while !ok() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await;
}

/// Un capo del tubo dell'aiuto, in memoria.
struct Capo {
    tx: filo::Sender<Vec<u8>>,
    rx: filo::Receiver<Vec<u8>>,
    resto: Vec<u8>,
}

impl ters_industry_rete::Tubo for Capo {
    fn leggi(&mut self, buf: &mut [u8]) -> Result<usize, String> {
        if self.resto.is_empty() {
            match self.rx.try_recv() {
                Ok(b) => self.resto = b,
                Err(filo::TryRecvError::Empty) => return Ok(0),
                Err(_) => return Err("chiuso".into()),
            }
        }
        let n = self.resto.len().min(buf.len());
        buf[..n].copy_from_slice(&self.resto[..n]);
        self.resto.drain(..n);
        Ok(n)
    }

    fn scrivi(&mut self, b: &[u8]) -> Result<(), String> {
        self.tx.send(b.to_vec()).map_err(|e| e.to_string())
    }
}

/// Aiuto con uno schermo finto: annota i comandi invece di eseguirli.
#[derive(Clone, Default)]
struct Aiuto {
    comandi: Arc<Mutex<Vec<InputEvent>>>,
    lasciati: Arc<AtomicUsize>,
}

impl Aiuto {
    fn accendi(&self, schermo: Schermo) {
        let (a_tx, a_rx) = filo::channel();
        let (b_tx, b_rx) = filo::channel();
        std::thread::spawn(move || {
            let mut capo = Capo {
                tx: a_tx,
                rx: b_rx,
                resto: Vec::new(),
            };
            let _ = schermo.ciclo(&mut capo);
        });
        let io = self.clone();
        std::thread::spawn(move || {
            let (ordini, ordini_rx) = filo::channel();
            let (p_tx, p_rx) = filo::channel();
            std::thread::spawn(move || {
                let mut src = SyntheticSource::new(640, 360);
                ters_industry_aiuto::cattura(&mut src, &ordini_rx, &p_tx);
            });
            std::thread::spawn(move || {
                while let Ok(p) = p_rx.recv() {
                    if let ters_industry_aiuto::Prodotto::Byte(b) = p
                        && b_tx.send(b).is_err()
                    {
                        return;
                    }
                }
            });
            let mut asm = AssemblaTubo::aiuto();
            while let Ok(b) = a_rx.recv() {
                asm.push(&b);
                while let Some((tipo, dati)) = asm.prossimo().unwrap() {
                    match tipo {
                        MSG_COMANDO => io
                            .comandi
                            .lock()
                            .unwrap()
                            .push(ters_industry_aiuto::comando_da_tubo(tipo, &dati).unwrap()),
                        MSG_LASCIA => {
                            io.lasciati.fetch_add(1, Ordering::Relaxed);
                        }
                        _ => {
                            let _ = ordini
                                .send(ters_industry_aiuto::ordine_da_tubo(tipo, &dati).unwrap());
                        }
                    }
                }
            }
        });
    }

    fn visto(&self, ev: &InputEvent) -> bool {
        self.comandi.lock().unwrap().contains(ev)
    }
}

/// Processo di rete e aiuto.
struct Rete {
    ponte: Ponte,
    aiuto: Aiuto,
    nomi: Arc<Mutex<Vec<String>>>,
    fine: JoinHandle<Result<(), String>>,
}

fn rete(m: &Mondo, risposte: Vec<Risposta>) -> Rete {
    let d = m.dir.path();
    std::fs::write(d.join("server.der"), &m.net.cert_server).unwrap();
    std::fs::write(d.join("radice.bin"), m.net.anchor.to_bytes().unwrap()).unwrap();
    std::fs::write(
        d.join("revoche.bin"),
        m.net.crl.snapshot().to_bytes().unwrap(),
    )
    .unwrap();
    std::fs::write(
        d.join("rete.cfg"),
        format!(
            "server = {}\ncert-server = server.der\nradice = radice.bin\nrevoche = revoche.bin\nusb = usb-c\n",
            m.net.server
        ),
    )
    .unwrap();
    let cfg = ConfigRete::load(&d.join("rete.cfg")).unwrap();
    let (ponte, richieste) = Ponte::nuovo();
    let schermo = Schermo::default();
    let aiuto = Aiuto::default();
    let nomi = Arc::new(Mutex::new(Vec::new()));
    let (p, s, a, n) = (ponte.clone(), schermo.clone(), aiuto.clone(), nomi.clone());
    let fine = tokio::spawn(async move {
        let stop = AtomicBool::new(false);
        let risposte = Mutex::new(risposte.into_iter());
        let consenti = move |nome: &str, solo_vista: bool| {
            assert!(!solo_vista);
            n.lock().unwrap().push(nome.to_string());
            let r = risposte.lock().unwrap().next().unwrap_or(Risposta::No);
            if r != Risposta::No {
                a.accendi(s.clone());
            }
            r
        };
        attendi_e_collega(
            &cfg,
            &stop,
            Collegamenti {
                ponte: p,
                richieste,
                schermo,
                consenti: &consenti,
            },
        )
        .await
    });
    Rete {
        ponte,
        aiuto,
        nomi,
        fine,
    }
}

/// Su Windows, con `TERS_CI_TUBI=1`, i byte passano dal tubo vero.
#[cfg(windows)]
async fn tubo_vero(ponte: &Ponte) -> Option<(Linea, JoinHandle<()>)> {
    if std::env::var("TERS_CI_TUBI").ok().as_deref() != Some("1") {
        return None;
    }
    // Il tubo ha un nome solo: i fili della prova di prima devono essere usciti.
    static PRIMA: Mutex<Option<std::thread::JoinHandle<()>>> = Mutex::new(None);
    let prima = PRIMA.lock().unwrap().take();
    if let Some(p) = prima {
        tokio::task::spawn_blocking(move || p.join().unwrap())
            .await
            .unwrap();
    }
    let schermo = Schermo::default();
    let fili = ters_industry_rete::avvia_fili(ponte.clone(), schermo.clone());
    // L'aiuto di questa prova resta in memoria.
    schermo.finisci();
    let linea = tokio::task::spawn_blocking(|| {
        crate::servizio::apri_tubo(&AtomicBool::new(false)).expect("tubo della sessione")
    })
    .await
    .unwrap();
    // Fermando questo lavoro si chiudono i fili, come se il programma uscisse.
    struct Chiude(Option<ters_industry_rete::Fili>);
    impl Drop for Chiude {
        fn drop(&mut self) {
            if let Some(f) = self.0.take() {
                *PRIMA.lock().unwrap() = Some(std::thread::spawn(move || f.finisci()));
            }
        }
    }
    let chiude = Chiude(Some(fili));
    Some((
        linea,
        tokio::spawn(async move {
            let _chiude = chiude;
            std::future::pending::<()>().await;
        }),
    ))
}

/// Tubo tra rete e programma del cliente. Fermandolo, il programma è chiuso.
async fn collega(ponte: &Ponte) -> (Linea, JoinHandle<()>) {
    #[cfg(windows)]
    if let Some(t) = tubo_vero(ponte).await {
        println!("tubo vero di Windows");
        return t;
    }
    let (uscita, mut da_scrivere) = Uscita::nuova();
    let (tx, voci) = mpsc::unbounded_channel();
    let mut filo = ponte.attacca();
    let t = tokio::spawn(async move {
        let mut asm = AssemblaTubo::default();
        loop {
            loop {
                match filo.da_scrivere() {
                    Ok(Some(b)) => asm.push(&b),
                    Ok(None) => break,
                    Err(_) => return,
                }
            }
            while let Some((tipo, dati)) = asm.prossimo().unwrap() {
                assert_eq!(tipo, MSG_CANALE);
                if tx.send(Voce::from_bytes(&dati).unwrap()).is_err() {
                    return;
                }
            }
            while let Ok(v) = da_scrivere.try_recv() {
                let b = incornicia_tubo(MSG_CANALE, &v).unwrap();
                filo.letti(&b).expect("voce del cliente ammessa");
            }
            tokio::time::sleep(Duration::from_millis(3)).await;
        }
    });
    (Linea { voci, uscita }, t)
}

/// Programma del cliente: finestra d'attesa e sessione vera.
struct Cliente {
    codici: mpsc::UnboundedReceiver<String>,
    aperte: mpsc::UnboundedReceiver<Aperta>,
    segue: JoinHandle<Result<(), String>>,
    tubo: JoinHandle<()>,
    stop: Arc<AtomicBool>,
    nuovo: Arc<AtomicBool>,
}

async fn cliente(ponte: &Ponte) -> Cliente {
    let (linea, tubo) = collega(ponte).await;
    let (c_tx, codici) = mpsc::unbounded_channel();
    let (a_tx, aperte) = mpsc::unbounded_channel();
    let stop = Arc::new(AtomicBool::new(false));
    let nuovo = Arc::new(AtomicBool::new(false));
    let (s, n) = (stop.clone(), nuovo.clone());
    let ultimo = Mutex::new(String::new());
    let segue = tokio::spawn(async move {
        segui(
            linea,
            &s,
            &n,
            &move |u| {
                if let crate::collega::WindowUpdate::Code { shown, .. } = u {
                    let mut g = ultimo.lock().unwrap();
                    if *g != shown {
                        g.clone_from(&shown);
                        let _ = c_tx.send(shown);
                    }
                }
            },
            &move |a| {
                let _ = a_tx.send(a);
            },
        )
        .await
    });
    Cliente {
        codici,
        aperte,
        segue,
        tubo,
        stop,
        nuovo,
    }
}

struct Sessione {
    cmds: mpsc::Sender<UserCmd>,
    hub: GuestHub,
    righe: Arc<Mutex<Vec<String>>>,
    file: PathBuf,
    shared: Arc<Mutex<ClientShared>>,
    fine: JoinHandle<CloseReason>,
}

fn sessione(m: &Mondo, a: Aperta) -> Sessione {
    let file = m.dir.path().join("cliente");
    std::fs::create_dir_all(&file).unwrap();
    let (cmds, cmds_rx) = mpsc::channel(16);
    let hub = GuestHub::new();
    let t = a.presa.tecnico.clone();
    hub.set_host(t.sessione);
    hub.set_host_name(&t.nome);
    let shared = Arc::new(Mutex::new(ClientShared {
        hub: Some(hub.clone()),
        ..Default::default()
    }));
    tokio::spawn(segui_colleghi(
        a.novita,
        a.presa.uscita().clone(),
        hub.clone(),
        "it".into(),
        shared.clone(),
        ters_industry_ui_common::Recorder::new(t.sessione, "cliente", "MAC-0001", &t.nome),
    ));
    let righe = Arc::new(Mutex::new(Vec::new()));
    let r = righe.clone();
    let usb = m.usb_c.join("TERS-INDUSTRY-SIM").join("key.cbor");
    let fine = tokio::spawn(machine_session(
        a.presa,
        Box::new(move || usb.is_file()),
        t.consenso.profile(),
        ScreenMode::Synthetic,
        file.clone(),
        "it".into(),
        Front {
            cmds: cmds_rx,
            show: Arc::new(move |l: Line| r.lock().unwrap().push(format!("{l:?}"))),
            report: None,
            files_ui: None,
            hub: Some(hub.clone()),
            session_ui: None,
            grant: Some(t.consenso),
        },
    ));
    Sessione {
        cmds,
        hub,
        righe,
        file,
        shared,
        fine,
    }
}

/// Programma del tecnico: canale vero, chat e file veri.
struct Tecnico {
    client: RelayClient,
    token: [u8; 16],
    sid: [u8; 16],
    out: mpsc::Sender<Outgoing>,
    link: Arc<ChatLink>,
    file: PathBuf,
    schermi: Arc<AtomicUsize>,
    ctrl: Arc<Mutex<Vec<ScreenCtrl>>>,
    invito: Arc<Mutex<Option<String>>>,
    righe: Arc<Mutex<Vec<String>>>,
    fine: JoinHandle<CloseReason>,
}

async fn canale_tecnico(
    m: &Mondo,
    usb: &Path,
    client: &RelayClient,
    token: [u8; 16],
    sid: [u8; 16],
) -> ters_industry_transport::SecureChannel<ters_industry_transport::RelayStream> {
    let key = SimUsbKey::open_without_pin(usb).unwrap();
    let cert = Certificate::from_bytes(&std::fs::read(key.tech_cert_path()).unwrap()).unwrap();
    let crl = m.net.crl.snapshot();
    let me = PeerIdentity {
        anchor: &m.net.anchor,
        next_anchor: None,
        crl: &crl,
        my_cert: &cert,
        signer: &key,
        expect_subject: "MAC-0001",
        expect_org: None,
    };
    let io = client
        .open(sid, Role::Technician.code(), token)
        .await
        .unwrap();
    establish_on_relay(io, Role::Technician, sid, &me, server_now(0))
        .await
        .unwrap()
}

async fn tecnico(m: &Mondo, usb: &Path, codice: &str, nome: &str) -> Tecnico {
    let codice = codice.replace('-', "");
    let (client, token, sid, _) = tecnico_collega_on(&m.net, usb, &codice).await;
    let file = m.dir.path().join(nome);
    std::fs::create_dir_all(&file).unwrap();
    let ch = canale_tecnico(m, usb, &client, token, sid).await;
    avvia_tecnico(client, token, sid, ch, file)
}

fn avvia_tecnico(
    client: RelayClient,
    token: [u8; 16],
    sid: [u8; 16],
    ch: ters_industry_transport::SecureChannel<ters_industry_transport::RelayStream>,
    file: PathBuf,
) -> Tecnico {
    let flow = Flow::new();
    let (out, mut out_rx) = mpsc::channel(64);
    let (ev, mut ev_rx) = mpsc::channel(64);
    let righe = Arc::new(Mutex::new(Vec::new()));
    let r = righe.clone();
    let link = ChatLink::start(
        LinkConfig {
            side: Side::Technician,
            lang: "it".into(),
            files_allowed: true,
            dest: file.clone(),
            translator: None,
            flow: Some(flow.clone()),
            report: None,
            files_ui: None,
        },
        out.clone(),
        Arc::new(move |l: Line| r.lock().unwrap().push(format!("{l:?}"))),
    );
    let fine = tokio::spawn(async move { run_session(ch, None, &mut out_rx, ev, flow).await });
    let schermi = Arc::new(AtomicUsize::new(0));
    let ctrl = Arc::new(Mutex::new(Vec::new()));
    let invito = Arc::new(Mutex::new(None));
    let (s, c, i, l) = (schermi.clone(), ctrl.clone(), invito.clone(), link.clone());
    tokio::spawn(async move {
        let mut dec = Decoder::new();
        while let Some(e) = ev_rx.recv().await {
            match e {
                Event::Screen(b) => {
                    if dec.apply(&b).is_ok() && dec.frame().is_some() {
                        s.fetch_add(1, Ordering::Relaxed);
                    }
                }
                Event::Chat(b) => {
                    let _ = l.chat_from("MAC-0001", &b);
                }
                Event::File(b) => l.file_in(b),
                Event::Ctrl(b) => {
                    if let Some(x) = ters_industry_proto::invite_from_ctrl(&b) {
                        *i.lock().unwrap() = Some(x);
                    } else if let Some(x) = ScreenCtrl::from_bytes(&b) {
                        c.lock().unwrap().push(x);
                    }
                }
                Event::Input(_) => panic!("i comandi non tornano indietro"),
            }
        }
    });
    Tecnico {
        client,
        token,
        sid,
        out,
        link,
        file,
        schermi,
        ctrl,
        invito,
        righe,
        fine,
    }
}

impl Tecnico {
    async fn vede(&self) {
        let prima = self.schermi.load(Ordering::Relaxed);
        finche("schermo al tecnico", 15, || {
            self.schermi.load(Ordering::Relaxed) > prima
        })
        .await;
    }

    async fn preme(&self, ev: &InputEvent) {
        self.out.send(Outgoing::Input(ev.to_bytes())).await.unwrap();
    }

    async fn di(&self, a: ChatAction) {
        if let Some(m) = self.link.apply(a) {
            self.out.send(m).await.unwrap();
        }
    }
}

fn tasto(c: char) -> InputEvent {
    InputEvent::Key {
        key: KeyCode::Char(c),
        down: true,
    }
}

async fn contiene(che: &str, righe: &Arc<Mutex<Vec<String>>>, testo: &str) {
    finche(che, 15, || {
        righe.lock().unwrap().iter().any(|r| r.contains(testo))
    })
    .await;
}

fn dati(n: usize) -> Vec<u8> {
    (0..n as u32)
        .map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8)
        .collect()
}

async fn file_arrivato(dir: &Path, nome: &str, atteso: &[u8]) {
    let p = dir.join(nome);
    finche("file arrivato", 40, || {
        std::fs::read(&p).is_ok_and(|b| b == atteso)
    })
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 6)]
async fn assistenza_intera_col_servizio() {
    let _session = SESSION.lock().await;
    let _mouse = MOUSE.lock().await;
    let m = mondo().await;
    let r = rete(&m, vec![Risposta::Completo]);
    let mut c = cliente(&r.ponte).await;
    let codice = entro("codice", 15, c.codici.recv()).await.unwrap();
    let t = entro("tecnico", 20, tecnico(&m, &m.usb_t, &codice, "tecnico")).await;
    assert_eq!(
        *r.nomi.lock().unwrap(),
        ["Mario Rossi · Tecnico TERS Industry"]
    );
    let s = sessione(&m, entro("sessione", 10, c.aperte.recv()).await.unwrap());

    // Schermo dall'aiuto, con l'elenco dei monitor.
    t.vede().await;
    assert!(
        t.ctrl
            .lock()
            .unwrap()
            .iter()
            .any(|x| matches!(x, ScreenCtrl::Monitors(v) if !v.is_empty()))
    );

    // Mouse e tasti arrivano all'aiuto; il cliente vede chi muove, non i tasti.
    let mosso = InputEvent::MouseMove { x: 1000, y: 2000 };
    t.preme(&mosso).await;
    t.preme(&tasto('q')).await;
    finche("comandi all'aiuto", 5, || {
        r.aiuto.visto(&mosso) && r.aiuto.visto(&tasto('q'))
    })
    .await;
    finche("nome sul puntatore", 5, || {
        s.hub
            .actor()
            .is_some_and(|(n, x, _)| n == "Mario Rossi" && x == 1000)
    })
    .await;
    assert_eq!(s.hub.chi_muove(), Some(t.sid));

    // Chat nei due versi.
    t.di(ChatAction::Text {
        text: "buongiorno dal tecnico".into(),
        critical: false,
    })
    .await;
    contiene("chat al cliente", &s.righe, "buongiorno dal tecnico").await;
    s.cmds
        .send(UserCmd::Chat(ChatAction::Text {
            text: "salve dal reparto".into(),
            critical: false,
        }))
        .await
        .unwrap();
    contiene("chat al tecnico", &t.righe, "salve dal reparto").await;

    // File nei due versi, più grandi della finestra del tubo.
    let ricetta = dati(3_000_000);
    let da_t = m.dir.path().join("ricetta.bin");
    std::fs::write(&da_t, &ricetta).unwrap();
    t.di(ChatAction::File(da_t)).await;
    file_arrivato(&s.file, "ricetta.bin", &ricetta).await;
    let registro = dati(2_500_000);
    let da_c = m.dir.path().join("registro.bin");
    std::fs::write(&da_c, &registro).unwrap();
    s.cmds
        .send(UserCmd::Chat(ChatAction::File(da_c)))
        .await
        .unwrap();
    // «Blocca» vale subito anche con un file in viaggio.
    s.cmds
        .send(UserCmd::Chat(ChatAction::Control(false)))
        .await
        .unwrap();
    finche("tasti alzati", 5, || {
        r.aiuto.lasciati.load(Ordering::Relaxed) > 0
    })
    .await;
    t.preme(&tasto('z')).await;
    file_arrivato(&t.file, "registro.bin", &registro).await;
    assert!(
        !r.aiuto.visto(&tasto('z')),
        "comando passato dopo il blocco"
    );
    s.cmds
        .send(UserCmd::Chat(ChatAction::Control(true)))
        .await
        .unwrap();
    let t0 = Instant::now();
    while !r.aiuto.visto(&tasto('y')) {
        assert!(
            t0.elapsed() < Duration::from_secs(5),
            "comandi non riaccesi"
        );
        t.preme(&tasto('y')).await;
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    // REC: chiesto dal tecnico, mostrato qui, confermato a lui.
    t.out
        .send(Outgoing::Ctrl(ScreenCtrl::Record(true).to_bytes()))
        .await
        .unwrap();
    finche("REC chiesto", 5, || s.hub.recording_on()).await;
    s.hub.note_record_shown();
    finche("REC confermato", 5, || {
        s.hub.note_record_shown();
        t.ctrl.lock().unwrap().contains(&ScreenCtrl::RecordShown)
    })
    .await;

    // Caduta di rete: stessa sessione, senza nuovo consenso.
    t.fine.abort();
    let _ = t.fine.await;
    contiene("caduta vista", &s.righe, "Network lost").await;
    let ch = entro(
        "rientro",
        20,
        canale_tecnico(&m, &m.usb_t, &t.client, t.token, t.sid),
    )
    .await;
    let t = avvia_tecnico(t.client, t.token, t.sid, ch, t.file);
    contiene("ripresa vista", &s.righe, "Reconnected").await;
    t.vede().await;
    t.preme(&tasto('r')).await;
    finche("comandi dopo la ripresa", 5, || r.aiuto.visto(&tasto('r'))).await;
    assert_eq!(r.nomi.lock().unwrap().len(), 1, "un solo consenso");

    // Un collega entra col codice d'invito, vede e comanda; poi il cliente lo toglie.
    s.cmds
        .send(UserCmd::Chat(ChatAction::Text {
            text: "arriva un collega".into(),
            critical: false,
        }))
        .await
        .unwrap();
    let invito = {
        let i = t.invito.clone();
        let hub = s.hub.clone();
        finche("codice per il collega", 15, || {
            i.lock().unwrap().is_some() || hub.invite_code().is_some()
        })
        .await;
        s.hub.invite_code().unwrap()
    };
    let t2 = entro("collega", 20, tecnico(&m, &m.usb_t2, &invito, "collega")).await;
    t2.vede().await;
    finche("collega nella finestra", 10, || {
        s.hub.open_guest_count() == 1
    })
    .await;
    t2.preme(&tasto('c')).await;
    finche("comandi del collega", 5, || r.aiuto.visto(&tasto('c'))).await;
    t2.di(ChatAction::Text {
        text: "ciao dal collega".into(),
        critical: false,
    })
    .await;
    contiene("collega al cliente", &s.righe, "ciao dal collega").await;
    contiene("collega al primo", &t.righe, "ciao dal collega").await;
    finche("elenco con due tecnici", 10, || {
        s.shared
            .lock()
            .unwrap()
            .party
            .as_ref()
            .is_some_and(|p| p.participants.len() == 2)
    })
    .await;
    assert!(s.hub.kick(t2.sid));
    s.shared
        .lock()
        .unwrap()
        .party_clicks
        .push(ters_industry_ui_common::party::PartyClick::Kick(t2.sid));
    let fuori = entro("collega fuori", 10, t2.fine).await.unwrap();
    assert!(
        !matches!(fuori, CloseReason::LocalEnd),
        "chiuso dal cliente: {fuori:?}"
    );
    t.vede().await;

    // «Termina» chiude tutto, da tutte le parti.
    s.cmds.send(UserCmd::End).await.unwrap();
    assert_eq!(
        entro("fine cliente", 15, s.fine).await.unwrap(),
        CloseReason::LocalEnd
    );
    entro("fine rete", 15, r.fine).await.unwrap().unwrap();
    entro("fine tecnico", 15, t.fine).await.unwrap();
    entro("fine finestra", 15, c.segue).await.unwrap().unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 6)]
async fn solo_vedere_e_programma_chiuso() {
    let _session = SESSION.lock().await;
    let _mouse = MOUSE.lock().await;
    let m = mondo().await;
    let r = rete(&m, vec![Risposta::SoloVista]);
    let mut c = cliente(&r.ponte).await;
    let codice = entro("codice", 15, c.codici.recv()).await.unwrap();
    let t = entro("tecnico", 20, tecnico(&m, &m.usb_t, &codice, "tecnico")).await;
    let s = sessione(&m, entro("sessione", 10, c.aperte.recv()).await.unwrap());
    t.vede().await;
    t.preme(&InputEvent::Button {
        button: Button::Left,
        down: true,
    })
    .await;
    // Anche se il programma del cliente chiede di più, il consenso non cresce.
    s.cmds
        .send(UserCmd::Chat(ChatAction::Control(true)))
        .await
        .unwrap();
    t.out
        .send(Outgoing::Ctrl(ScreenCtrl::Sas.to_bytes()))
        .await
        .unwrap();
    finche("Ctrl+Alt+Canc negato", 5, || {
        t.ctrl.lock().unwrap().contains(&ScreenCtrl::SasNegato)
    })
    .await;
    let da_t = m.dir.path().join("no.bin");
    std::fs::write(&da_t, dati(1000)).unwrap();
    t.di(ChatAction::File(da_t)).await;
    t.preme(&tasto('a')).await;
    tokio::time::sleep(Duration::from_millis(700)).await;
    assert!(r.aiuto.comandi.lock().unwrap().is_empty());
    assert!(!s.file.join("no.bin").exists());
    // Il programma del cliente si chiude: l'assistenza non resta aperta da sola.
    c.tubo.abort();
    let fine = entro("fine del tecnico", 30, t.fine).await.unwrap();
    assert!(!matches!(fine, CloseReason::LocalEnd), "{fine:?}");
    entro("fine rete", 10, r.fine).await.unwrap().unwrap();
    entro("fine sessione", 10, s.fine).await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 6)]
async fn rifiuto_codice_nuovo_e_annulla() {
    let _session = SESSION.lock().await;
    let _mouse = MOUSE.lock().await;
    let m = mondo().await;
    let r = rete(&m, vec![Risposta::No]);
    let mut c = cliente(&r.ponte).await;
    let primo = entro("codice", 15, c.codici.recv()).await.unwrap();
    c.nuovo.store(true, Ordering::Relaxed);
    let secondo = entro("codice nuovo", 15, c.codici.recv()).await.unwrap();
    assert_ne!(primo, secondo);
    let net = m.net.clone();
    let usb = m.usb_t.clone();
    let cod = secondo.replace('-', "");
    let rifiutato = tokio::spawn(async move { tecnico_collega_on(&net, &usb, &cod).await.3 }).await;
    assert!(rifiutato.is_err(), "il tecnico deve vedere il rifiuto");
    let terzo = entro("codice dopo il rifiuto", 15, c.codici.recv())
        .await
        .unwrap();
    assert_ne!(terzo, secondo);
    c.stop.store(true, Ordering::Relaxed);
    assert!(entro("annullato", 10, c.segue).await.unwrap().is_err());
    assert_eq!(
        entro("rete spenta", 10, r.fine).await.unwrap(),
        Err("stopped".into())
    );
    assert!(r.aiuto.comandi.lock().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 6)]
async fn chiave_tolta_chiude_col_servizio() {
    let _session = SESSION.lock().await;
    let _mouse = MOUSE.lock().await;
    let m = mondo().await;
    let r = rete(&m, vec![Risposta::Completo]);
    let mut c = cliente(&r.ponte).await;
    let codice = entro("codice", 15, c.codici.recv()).await.unwrap();
    let t = entro("tecnico", 20, tecnico(&m, &m.usb_t, &codice, "tecnico")).await;
    let s = sessione(&m, entro("sessione", 10, c.aperte.recv()).await.unwrap());
    t.vede().await;
    std::fs::remove_file(m.usb_c.join("TERS-INDUSTRY-SIM").join("key.cbor")).unwrap();
    entro("tecnico fuori", 10, t.fine).await.unwrap();
    entro("rete ferma", 10, r.fine).await.unwrap().unwrap();
    assert_eq!(
        entro("sessione chiusa", 10, s.fine).await.unwrap(),
        CloseReason::KeyRemoved
    );
}

/// Un server che non risponde non tiene accesa la rete dopo lo stop.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn stop_con_il_server_muto_e_subito() {
    let mut m = mondo().await;
    // Una porta che riceve e non risponde mai.
    let muto = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    m.net.server = muto.local_addr().unwrap().to_string();
    drop(rete(&m, vec![]));
    let cfg = ConfigRete::load(&m.dir.path().join("rete.cfg")).unwrap();
    let (ponte, richieste) = Ponte::nuovo();
    let stop = Arc::new(AtomicBool::new(false));
    let s = stop.clone();
    let fine = tokio::spawn(async move {
        attendi_e_collega(
            &cfg,
            &s,
            Collegamenti {
                ponte,
                richieste,
                schermo: Schermo::default(),
                consenti: &|_, _| Risposta::No,
            },
        )
        .await
    });
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!fine.is_finished());
    stop.store(true, Ordering::Relaxed);
    assert!(entro("rete ferma", 3, fine).await.unwrap().is_err());
}
