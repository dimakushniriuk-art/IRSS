//! Nuovo collegamento: codice, consenso, canale cifrato.
//!
//! La finestra e il comando `collega` usano lo stesso flusso.

use crate::rete::{Channel, LiveCrl, MachineIdentity, Net, Started};
use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use ters_industry_core_crypto::{Signer, hex, random_bytes, sha256};
use ters_industry_hwkey_client::sim::SimUsbKey;
use ters_industry_hwkey_client::{HardwareKey, HwKey, InstallIdentity};
use ters_industry_proto::{
    ApiRequest, ApiResponse, CertKind, Certificate, CodePart, CodePolicy, ConnectClaim,
    ConnectRole, ConsentGrant, PendingConnectView, SecretCode,
};
use ters_industry_transport::client_api::{call, login_as, server_now};
use ters_industry_transport::{
    CloseReason, PeerIdentity, RelayClient, Role, establish_on_relay, run_session,
};
use tokio::sync::mpsc;

/// Identità aperta senza PIN, con installazione.
pub struct OpenCustomer {
    /// Chiave e certificato.
    pub id: Arc<MachineIdentity>,
    /// Installazione di questo PC.
    pub install: InstallIdentity,
}

/// Apre la chiave simulata senza PIN e verifica il certificato.
pub fn open_customer(usb: &Path, net: &Net) -> Result<OpenCustomer, String> {
    let id = open_identity(usb, net)?;
    let install = InstallIdentity::di_questo_pc(usb).map_err(|e| e.to_string())?;
    Ok(OpenCustomer {
        id: Arc::new(id),
        install,
    })
}

/// Apre la chiave della macchina o la master dello stesso cliente.
pub fn open_identity(usb: &Path, net: &Net) -> Result<MachineIdentity, String> {
    let key = SimUsbKey::open_without_pin(usb).map_err(|e| e.to_string())?;
    ters_industry_hwkey_client::presence_check(&key).map_err(|e| e.to_string())?;
    let master_path = key.master_cert_path();
    let machine_path = key.cert_path();
    let (cert, kind) = if master_path.is_file() {
        (
            Certificate::from_bytes(
                &std::fs::read(&master_path)
                    .map_err(|_| "the master certificate is missing from the key")?,
            )
            .map_err(|e| e.to_string())?,
            CertKind::Master,
        )
    } else {
        (
            Certificate::from_bytes(
                &std::fs::read(&machine_path)
                    .map_err(|_| "the machine certificate is missing from the key")?,
            )
            .map_err(|e| e.to_string())?,
            CertKind::Machine,
        )
    };
    let body = cert
        .verify_con_prossima(
            &net.anchor,
            net.next_anchor.as_ref(),
            kind,
            &net.crl.snapshot(),
            server_now(0),
        )
        .map_err(|e| format!("the certificate is not valid: {e}"))?;
    ters_industry_hwkey_client::duty_ok(
        body.kind,
        ters_industry_hwkey_client::KeyDuty::MachineOpen,
    )?;
    if body.public_key != Signer::public_key(&key).to_sec1() {
        return Err("the certificate on the key does not match the key".into());
    }
    let (machine, customer) = if kind == CertKind::Machine {
        let path = crate::rete::machine_id_path();
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        std::fs::write(&path, cert.to_bytes().map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        (body.subject.clone(), body.organization.clone())
    } else {
        let local = Certificate::from_bytes(
            &std::fs::read(crate::rete::machine_id_path()).map_err(|_| {
                "this PC does not know its machine yet. Insert the machine key once.".to_string()
            })?,
        )
        .map_err(|e| e.to_string())?;
        let local_body = local
            .verify_con_prossima(
                &net.anchor,
                net.next_anchor.as_ref(),
                CertKind::Machine,
                &net.crl.snapshot(),
                server_now(0),
            )
            .map_err(|e| format!("the machine certificate of this PC is not valid: {e}"))?;
        if local_body.organization != body.organization {
            return Err(
                "TERS Industry: this master key belongs to another customer. / TERS Industry: questa chiave master è di un altro cliente."
                    .into(),
            );
        }
        (local_body.subject, local_body.organization)
    };
    Ok(MachineIdentity {
        key,
        cert,
        body,
        machine,
        customer,
    })
}

/// Aggiornamenti della finestra durante il nuovo collegamento.
pub enum WindowUpdate {
    /// Collegato al centralino.
    Online,
    /// Centralino non raggiungibile.
    Offline(String),
    /// Codice da comunicare, già raggruppato, con i secondi rimasti.
    Code {
        /// Forma `K7M4-X9PR`.
        shown: String,
        /// Secondi alla scadenza.
        left: u64,
    },
    /// Il tecnico chiede di collegarsi, dopo la verifica locale.
    Request {
        /// Nome dal certificato.
        technician: String,
        /// Organizzazione dal certificato.
        org: String,
        /// Azienda dal certificato, vuota se non verificata.
        company: String,
        /// Clienti che il tecnico può assistere.
        customers: Vec<String>,
        /// Scadenza della risposta.
        answer_by: u64,
        /// Differenza di orologio.
        offset: i64,
        /// Richiesta a cui rispondere.
        request: [u8; 16],
        /// Permessi chiesti dal tecnico per questo cliente.
        requested: ters_industry_proto::Profile,
    },
    /// Richiesta chiusa senza sessione.
    Closed(String),
    /// Apertura in corso, dopo le scelte inviate.
    Opening {
        /// Richiesta in apertura.
        request: [u8; 16],
        /// Invio, verifica o canale pronto.
        step: OpeningStep,
    },
    /// Chiave tolta.
    KeyRemoved,
    /// Sessione aperta: nome verificato del tecnico.
    Sessione {
        /// Nome dal certificato.
        technician: String,
    },
    /// Riga di chat arrivata dal tubo.
    ChatLine(String),
}

/// Passo dell'apertura, dopo il consenso.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpeningStep {
    /// Le scelte partono verso il centralino.
    Sending,
    /// Consenso firmato: si apre il canale.
    Verifying,
    /// Canale verificato. La finestra passa alla sessione.
    Ready,
}

/// Risposta del cliente nella finestra.
#[derive(Debug, Clone, Copy)]
pub enum WindowAnswer {
    /// Consenti con questo consenso, per questa richiesta.
    Accept {
        /// Sessione a cui risponde.
        request: [u8; 16],
        /// Consenso.
        grant: ConsentGrant,
    },
    /// Rifiuta questa richiesta.
    Reject {
        /// Sessione a cui risponde.
        request: [u8; 16],
    },
}

impl WindowAnswer {
    /// Richiesta a cui è legata la risposta.
    pub fn request(&self) -> [u8; 16] {
        match self {
            Self::Accept { request, .. } | Self::Reject { request } => *request,
        }
    }
}

/// Comandi della finestra.
pub struct WindowControl {
    /// Risposte.
    pub answers: mpsc::Receiver<WindowAnswer>,
    /// Rifiuto locale: vale anche se la coda è piena o la rete è ferma.
    pub refuse: Arc<Mutex<Option<[u8; 16]>>>,
    /// Codice nuovo chiesto dal cliente.
    pub new_code: Arc<AtomicBool>,
    /// Finestra chiusa.
    pub stop: Arc<AtomicBool>,
}

/// Sessione aperta con il nuovo collegamento.
pub struct Linked {
    /// Canale già verificato.
    pub channel: Channel,
    /// Collegamento al centralino.
    pub client: RelayClient,
    /// Token.
    pub token: [u8; 16],
    /// Sessione.
    pub session_id: [u8; 16],
    /// Tecnico verificato.
    pub technician: String,
    /// Consenso.
    #[allow(dead_code)]
    pub grant: ConsentGrant,
    /// Differenza di orologio.
    pub offset: i64,
}

/// Registra un codice, attende il tecnico, verifica, consente e apre il canale.
pub async fn wait_and_link(
    net: &Net,
    open: &OpenCustomer,
    grant: ConsentGrant,
    auto: bool,
    stop: &AtomicBool,
    on_code: &(dyn Fn(&str) + Sync),
) -> Result<Linked, String> {
    let client = net.client()?;
    let mut api = client
        .api()
        .await
        .map_err(|e| format!("broker unreachable ({e})"))?;
    let (token, _, offset) = login_customer(&mut api, open).await?;
    let mut detto = false;
    while let Some(codice) = pc_ok(&mut api, token, open).await? {
        if stop.load(Ordering::Relaxed) || !open.id.present() {
            return Err("customer key removed".into());
        }
        if !detto {
            println!("{PC_DA_APPROVARE}{codice}");
            detto = true;
        }
        tokio::time::sleep(Duration::from_secs(3)).await;
    }
    let first = register(&mut api, token, open).await?;
    on_code(first.as_normalized());
    println!("Support code: {}", first.grouped());
    println!("Give this code to the technician.");
    let pending = loop {
        if stop.load(Ordering::Relaxed) || !open.id.present() {
            let _ = revoke(&mut api, token, open, &first).await;
            return Err("customer key removed".into());
        }
        match call(&mut api, &ApiRequest::PendingConnect { token }).await? {
            ApiResponse::PendingConnect(Some(view)) => break view,
            ApiResponse::PendingConnect(None) => {
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
            _ => return Err("unexpected answer from the broker".into()),
        }
    };
    let tech_cert = verify_technician(net, open, &pending, offset, first.as_normalized())?;
    chiudi_verifica(&pending);
    println!("{} wants to connect to this machine.", tech_cert.subject);
    if !auto {
        println!("Type yes to allow, anything else to refuse.");
        let mut line = String::new();
        let _ = std::io::stdin().read_line(&mut line);
        if line.trim() != "yes" {
            consent(
                &mut api,
                token,
                open,
                &pending,
                false,
                ConsentGrant::VIEW_ONLY,
                false,
            )
            .await?;
            return Err("The customer did not authorize the connection.".into());
        }
    }
    println!("Macchina autenticata: {}", open.id.machine);
    println!(
        "Consenso locale: decisione al banco, senza nominativo dell'operatore. / Local consent: decision at the machine, without an operator name."
    );
    consent(&mut api, token, open, &pending, true, grant, false).await?;
    let io = client
        .open(pending.session_id, Role::Machine.code(), token)
        .await
        .map_err(|e| e.to_string())?;
    let crl_now = net.crl.snapshot();
    let me = PeerIdentity {
        anchor: &net.anchor,
        next_anchor: net.next_anchor.as_ref(),
        crl: &crl_now,
        my_cert: &open.id.cert,
        signer: &open.id.key,
        expect_subject: &tech_cert.subject,
        expect_org: None,
    };
    let channel = establish_on_relay(
        io,
        Role::Machine,
        pending.session_id,
        &me,
        server_now(offset),
    )
    .await
    .map_err(|e| e.to_string())?;
    println!(
        "Connected: identities verified ({}, {}).",
        channel.peer.subject,
        grant.profile().describe()
    );
    Ok(Linked {
        channel,
        client,
        token,
        session_id: pending.session_id,
        technician: tech_cert.subject,
        grant,
        offset,
    })
}

/// Attesa della finestra: codice, richiesta verificata, consenso, canale.
pub async fn wait_for_window(
    net: Net,
    open: Arc<OpenCustomer>,
    mut ctl: WindowControl,
    send: Box<dyn Fn(WindowUpdate) + Send + Sync>,
) -> Result<Started, String> {
    let send = &*send;
    let mut refused: Option<[u8; 16]> = None;
    loop {
        if ctl.stop.load(Ordering::Relaxed) {
            return Err("stopped".into());
        }
        if !open.id.present() {
            send(WindowUpdate::KeyRemoved);
            return Err("customer key removed".into());
        }
        let client = match net.client() {
            Ok(c) => c,
            Err(e) => {
                send(WindowUpdate::Offline(
                    "Server not reachable. Check the network or contact IT.".into(),
                ));
                let _ = e;
                tokio::time::sleep(Duration::from_secs(2)).await;
                continue;
            }
        };
        let mut api = match client.api().await {
            Ok(a) => a,
            Err(_) => {
                send(WindowUpdate::Offline(
                    "Server not reachable. Check the network or contact IT.".into(),
                ));
                tokio::time::sleep(Duration::from_secs(2)).await;
                continue;
            }
        };
        let (token, _, offset) = match login_customer(&mut api, &open).await {
            Ok(v) => v,
            Err(_) => {
                send(WindowUpdate::Offline(
                    "Server not reachable. Check the network or contact IT.".into(),
                ));
                tokio::time::sleep(Duration::from_secs(2)).await;
                continue;
            }
        };
        // Si aspetta l'IT sullo stesso collegamento, senza entrare ogni volta.
        let approvato = loop {
            match pc_ok(&mut api, token, &open).await {
                Ok(None) => break Ok(()),
                Ok(Some(codice)) => {
                    send(WindowUpdate::Offline(format!("{PC_DA_APPROVARE}{codice}")));
                    tokio::time::sleep(Duration::from_secs(3)).await;
                }
                Err(e) => break Err(e),
            }
            if ctl.stop.load(Ordering::Relaxed) || !open.id.present() {
                break Err(String::new());
            }
        };
        if let Err(e) = approvato {
            if !e.is_empty() {
                send(WindowUpdate::Offline(e));
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
            continue;
        }
        send(WindowUpdate::Online);
        let mut first = match register(&mut api, token, &open).await {
            Ok(c) => c,
            Err(e) if e.contains("not authorized") => {
                send(WindowUpdate::Closed(
                    "This computer is not authorized yet. Contact support.".into(),
                ));
                return Err(e);
            }
            Err(e) => {
                send(WindowUpdate::Offline(e));
                tokio::time::sleep(Duration::from_secs(2)).await;
                continue;
            }
        };
        let mut born = std::time::Instant::now();
        send(WindowUpdate::Code {
            shown: first.grouped(),
            left: ters_industry_proto::connect::CODE_TTL_SECS,
        });
        loop {
            if ctl.stop.load(Ordering::Relaxed) {
                let _ = revoke(&mut api, token, &open, &first).await;
                return Err("stopped".into());
            }
            if !open.id.present() {
                let _ = revoke(&mut api, token, &open, &first).await;
                send(WindowUpdate::KeyRemoved);
                return Err("customer key removed".into());
            }
            let left = ters_industry_proto::connect::CODE_TTL_SECS
                .saturating_sub(born.elapsed().as_secs());
            if left == 0 || ctl.new_code.swap(false, Ordering::Relaxed) {
                let _ = revoke(&mut api, token, &open, &first).await;
                if left == 0 {
                    send(WindowUpdate::Closed(
                        "The code has expired. Here is a new one.".into(),
                    ));
                }
                first = match register(&mut api, token, &open).await {
                    Ok(c) => c,
                    Err(e) if e.contains("not authorized") => {
                        send(WindowUpdate::Closed(
                            "This computer is not authorized yet. Contact support.".into(),
                        ));
                        return Err(e);
                    }
                    Err(e) => {
                        send(WindowUpdate::Offline(e));
                        break;
                    }
                };
                born = std::time::Instant::now();
                send(WindowUpdate::Code {
                    shown: first.grouped(),
                    left: ters_industry_proto::connect::CODE_TTL_SECS,
                });
                continue;
            }
            send(WindowUpdate::Code {
                shown: first.grouped(),
                left,
            });
            match call(&mut api, &ApiRequest::PendingConnect { token }).await {
                Ok(ApiResponse::PendingConnect(Some(view))) => {
                    let tech_cert = match verify_technician(
                        &net,
                        &open,
                        &view,
                        offset,
                        first.as_normalized(),
                    ) {
                        Ok(b) => b,
                        Err(_) => {
                            send(WindowUpdate::Closed("identity rejected".into()));
                            continue;
                        }
                    };
                    if refused == Some(view.session_id) {
                        chiudi_verifica(&view);
                        let _ = consent(
                            &mut api,
                            token,
                            &open,
                            &view,
                            false,
                            ConsentGrant::VIEW_ONLY,
                            false,
                        )
                        .await;
                        send(WindowUpdate::Closed("You refused the connection.".into()));
                        continue;
                    }
                    send(WindowUpdate::Request {
                        technician: tech_cert.subject.clone(),
                        org: tech_cert.organization.clone(),
                        company: tech_cert.company.clone(),
                        customers: tech_cert.customers.clone(),
                        answer_by: view.answer_by,
                        offset,
                        request: view.session_id,
                        requested: view.requested,
                    });
                    let mut withdrawn = false;
                    let mut timed_out = false;
                    let answer = loop {
                        if server_now(offset) > view.answer_by {
                            timed_out = true;
                            break None;
                        }
                        if refuse_of(&ctl, view.session_id) {
                            break Some(WindowAnswer::Reject {
                                request: view.session_id,
                            });
                        }
                        tokio::select! {
                            a = ctl.answers.recv() => {
                                if refuse_of(&ctl, view.session_id) {
                                    break Some(WindowAnswer::Reject {
                                        request: view.session_id,
                                    });
                                }
                                break a;
                            }
                            () = tokio::time::sleep(Duration::from_millis(250)) => {
                                if ctl.stop.load(Ordering::Relaxed) {
                                    return Err("stopped".into());
                                }
                                if !open.id.present() {
                                    send(WindowUpdate::KeyRemoved);
                                    return Err("customer key removed".into());
                                }
                                match call(&mut api, &ApiRequest::PendingConnect { token }).await {
                                    Ok(ApiResponse::PendingConnect(Some(now)))
                                        if now.session_id == view.session_id => {}
                                    Ok(ApiResponse::PendingConnect(_)) => {
                                        if server_now(offset) > view.answer_by {
                                            timed_out = true;
                                        } else {
                                            withdrawn = true;
                                            send(WindowUpdate::Closed(
                                                "The request is no longer open.".into(),
                                            ));
                                        }
                                        break None;
                                    }
                                    Err(_) if refuse_of(&ctl, view.session_id) => {
                                        refused = Some(view.session_id);
                                        break Some(WindowAnswer::Reject {
                                            request: view.session_id,
                                        });
                                    }
                                    _ => {}
                                }
                            }
                        }
                    };
                    let Some(answer) = answer else {
                        chiudi_verifica(&view);
                        if timed_out || !withdrawn {
                            send(WindowUpdate::Closed(
                                "Time expired. The request closed.".into(),
                            ));
                        }
                        break;
                    };
                    if answer.request() != view.session_id {
                        send(WindowUpdate::Closed(
                            "That answer belonged to another request.".into(),
                        ));
                        continue;
                    }
                    match answer {
                        WindowAnswer::Reject { .. } => {
                            chiudi_verifica(&view);
                            refused = Some(view.session_id);
                            let sent = consent(
                                &mut api,
                                token,
                                &open,
                                &view,
                                false,
                                ConsentGrant::VIEW_ONLY,
                                false,
                            )
                            .await
                            .is_ok();
                            if sent {
                                refused = None;
                            }
                            send(WindowUpdate::Closed("You refused the connection.".into()));
                            if sent {
                                break;
                            }
                            continue;
                        }
                        WindowAnswer::Accept { grant, .. } => {
                            let grant = riduci_al_chiesto(grant, view.requested);
                            chiudi_verifica(&view);
                            if refuse_of(&ctl, view.session_id) {
                                refused = Some(view.session_id);
                                let sent = consent(
                                    &mut api,
                                    token,
                                    &open,
                                    &view,
                                    false,
                                    ConsentGrant::VIEW_ONLY,
                                    false,
                                )
                                .await
                                .is_ok();
                                if sent {
                                    refused = None;
                                }
                                send(WindowUpdate::Closed("You refused the connection.".into()));
                                if sent {
                                    break;
                                }
                                continue;
                            }
                            send(WindowUpdate::Opening {
                                request: view.session_id,
                                step: OpeningStep::Sending,
                            });
                            consent(&mut api, token, &open, &view, true, grant, false).await?;
                            if refuse_of(&ctl, view.session_id) {
                                chiudi_sessione(&mut api, token, view.session_id).await;
                                send(WindowUpdate::Closed("You refused the connection.".into()));
                                break;
                            }
                            send(WindowUpdate::Opening {
                                request: view.session_id,
                                step: OpeningStep::Verifying,
                            });
                            let io = client
                                .open(view.session_id, Role::Machine.code(), token)
                                .await
                                .map_err(|e| e.to_string())?;
                            let crl_now = net.crl.snapshot();
                            let me = PeerIdentity {
                                anchor: &net.anchor,
                                next_anchor: net.next_anchor.as_ref(),
                                crl: &crl_now,
                                my_cert: &open.id.cert,
                                signer: &open.id.key,
                                expect_subject: &tech_cert.subject,
                                expect_org: None,
                            };
                            let opened = establish_on_relay(
                                io,
                                Role::Machine,
                                view.session_id,
                                &me,
                                server_now(offset),
                            );
                            tokio::pin!(opened);
                            let mut interrupted = false;
                            let channel = loop {
                                tokio::select! {
                                    ready = &mut opened => {
                                        break Some(ready.map_err(|e| e.to_string())?);
                                    }
                                    () = tokio::time::sleep(Duration::from_millis(40)) => {
                                        if refuse_pending(&ctl, view.session_id) {
                                            interrupted = true;
                                            break None;
                                        }
                                    }
                                }
                            };
                            if interrupted {
                                let _ = refuse_of(&ctl, view.session_id);
                                chiudi_sessione(&mut api, token, view.session_id).await;
                                send(WindowUpdate::Closed("You refused the connection.".into()));
                                break;
                            }
                            let Some(channel) = channel else {
                                break;
                            };
                            if refuse_of(&ctl, view.session_id) {
                                chiudi_sessione(&mut api, token, view.session_id).await;
                                send(WindowUpdate::Closed("You refused the connection.".into()));
                                break;
                            }
                            send(WindowUpdate::Opening {
                                request: view.session_id,
                                step: OpeningStep::Ready,
                            });
                            return Ok(Started {
                                technician: channel.peer.subject.clone(),
                                technician_org: channel.peer.organization.clone(),
                                channel,
                                client,
                                profile: grant.profile(),
                                session_id: view.session_id,
                                token,
                                offset,
                                grant,
                            });
                        }
                    }
                }
                Ok(ApiResponse::PendingConnect(None)) => {
                    tokio::time::sleep(Duration::from_millis(250)).await;
                }
                Ok(_) => return Err("unexpected answer from the broker".into()),
                Err(e) => {
                    send(WindowUpdate::Offline(e));
                    break;
                }
            }
        }
    }
}

fn refuse_of(ctl: &WindowControl, id: [u8; 16]) -> bool {
    let Ok(mut slot) = ctl.refuse.lock() else {
        return false;
    };
    if *slot == Some(id) {
        *slot = None;
        true
    } else {
        false
    }
}

fn refuse_pending(ctl: &WindowControl, id: [u8; 16]) -> bool {
    ctl.refuse
        .lock()
        .map(|slot| *slot == Some(id))
        .unwrap_or(false)
}

/// Chiude sul centralino una sessione già consentita, prima che il desktop si apra.
async fn chiudi_sessione(
    api: &mut ters_industry_transport::ApiClient,
    token: [u8; 16],
    session_id: [u8; 16],
) {
    let _ = call(api, &ApiRequest::SessionClosed { token, session_id }).await;
}

/// Tiene il canale finché la chiave resta inserita. Una caduta di rete
/// riprende entro 2 minuti con chiavi nuove, se la chiave non è mai stata tolta.
pub async fn hold(net: &Net, open: &OpenCustomer, linked: Linked) -> Result<(), String> {
    let Linked {
        mut channel,
        client,
        token,
        session_id,
        technician,
        grant: _,
        offset,
    } = linked;
    loop {
        let (out_tx, mut out_rx) = mpsc::channel(8);
        let (ev_tx, mut ev_rx) = mpsc::channel(8);
        let present = open.id.clone();
        let presence = Some(Box::new(move || present.present()) as Box<dyn FnMut() -> bool + Send>);
        let reason = run_session(
            channel,
            presence,
            &mut out_rx,
            ev_tx,
            ters_industry_transport::Flow::default(),
        )
        .await;
        drop(out_tx);
        while ev_rx.try_recv().is_ok() {}
        match reason {
            CloseReason::KeyRemoved => return Err("customer key removed".into()),
            CloseReason::LocalEnd | CloseReason::PeerClosed(_) | CloseReason::BrokerClosed(_) => {
                return Ok(());
            }
            CloseReason::Timeout | CloseReason::Error(_) if open.id.present() => {
                println!("Connection lost. Resuming...");
                channel = resume(
                    net,
                    open,
                    &Resume {
                        client: &client,
                        token,
                        session_id,
                        technician: &technician,
                        offset,
                    },
                )
                .await?;
                println!("Reconnected with new session keys.");
            }
            other => return Err(other.to_string()),
        }
    }
}

struct Resume<'a> {
    client: &'a RelayClient,
    token: [u8; 16],
    session_id: [u8; 16],
    technician: &'a str,
    offset: i64,
}

/// Comando `collega`.
pub async fn cli(args: &[String]) -> Result<(), String> {
    let opt = |n: &str| {
        args.iter()
            .position(|a| a == n)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let req = |n: &str| opt(n).ok_or_else(|| format!("missing {n}"));
    let net = Net {
        server: req("--server")?,
        cert_server: std::fs::read(req("--cert-server")?).map_err(|e| e.to_string())?,
        proxy: opt("--proxy"),
        anchor: ters_industry_proto::radice_da_bytes(
            &std::fs::read(req("--radice")?).map_err(|e| e.to_string())?,
        )?,
        next_anchor: crate::rete::radice_prossima(Path::new(&req("--radice")?))?,
        crl: LiveCrl::new(
            ters_industry_proto::RevocationList::from_bytes(
                &std::fs::read(req("--revoche")?).map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?,
        ),
    };
    let usb = std::path::PathBuf::from(req("--usb")?);
    let open = open_customer(&usb, &net)?;
    if open.id.key.is_simulated() {
        eprintln!("WARNING: simulated key, for development only.");
    }
    let grant = match opt("--consenti").as_deref() {
        Some("completo") | None if crate::servizio::completo_ammesso() => ConsentGrant::COMPLETE,
        Some("completo") | None if crate::servizio::percorso_servizio() => {
            return Err("complete consent is only the high Allow window".into());
        }
        Some("completo") | None | Some("parziale") => ConsentGrant {
            complete: false,
            mouse: args.iter().any(|a| a == "--mouse"),
            keyboard: args.iter().any(|a| a == "--tastiera"),
            files: args.iter().any(|a| a == "--file"),
        },
        Some(other) => return Err(format!("unknown consent: {other}")),
    };
    let auto = opt("--consenti").is_some() || args.iter().any(|a| a == "--si");
    let stop = AtomicBool::new(false);
    let linked = wait_and_link(&net, &open, grant, auto, &stop, &|_| {}).await?;
    hold(&net, &open, linked).await
}

/// Ripresa: chiavi nuove, nessun codice e nessun nuovo consenso.
async fn resume(net: &Net, open: &OpenCustomer, linked: &Resume<'_>) -> Result<Channel, String> {
    let start = std::time::Instant::now();
    loop {
        if !open.id.present() {
            return Err("customer key removed".into());
        }
        let attempt = async {
            let io = linked
                .client
                .open(linked.session_id, Role::Machine.code(), linked.token)
                .await
                .map_err(|e| e.to_string())?;
            let crl_now = net.crl.snapshot();
            let me = PeerIdentity {
                anchor: &net.anchor,
                next_anchor: net.next_anchor.as_ref(),
                crl: &crl_now,
                my_cert: &open.id.cert,
                signer: &open.id.key,
                expect_subject: linked.technician,
                expect_org: None,
            };
            establish_on_relay(
                io,
                Role::Machine,
                linked.session_id,
                &me,
                server_now(linked.offset),
            )
            .await
            .map_err(|e| e.to_string())
        };
        if let Ok(Ok(ch)) = tokio::time::timeout(Duration::from_secs(15), attempt).await {
            return Ok(ch);
        }
        if start.elapsed() > Duration::from_secs(crate::session::resume_secs()) {
            return Err("reconnect failed".into());
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
}

async fn login_customer(
    api: &mut ters_industry_transport::ApiClient,
    open: &OpenCustomer,
) -> Result<([u8; 16], String, i64), String> {
    let machine = (open.id.body.kind == CertKind::Master).then_some(open.id.machine.as_str());
    login_as(api, &open.id.cert, &open.id.key, machine, server_now(0)).await
}

/// Avviso per la finestra, seguito dal codice di questo PC.
pub const PC_DA_APPROVARE: &str = "This PC is waiting for IT approval. PC code: ";

/// Niente se il PC è approvato, altrimenti il codice da dire all'IT.
async fn pc_ok(
    api: &mut ters_industry_transport::ApiClient,
    token: [u8; 16],
    open: &OpenCustomer,
) -> Result<Option<String>, String> {
    let ok = ters_industry_transport::client_api::pc_approvato(
        api,
        token,
        ConnectRole::Customer,
        open.id.key.serial(),
        &open.install.id,
        &open.install,
    )
    .await?;
    Ok(
        (!ok)
            .then(|| ters_industry_proto::connect::codice_pc(&open.install.public_key().to_sec1())),
    )
}

async fn register(
    api: &mut ters_industry_transport::ApiClient,
    token: [u8; 16],
    open: &OpenCustomer,
) -> Result<CodePart, String> {
    let policy = CodePolicy::default();
    for _ in 0..8 {
        let first = CodePart::generate(policy).map_err(|e| e.to_string())?;
        let nonce = challenge(api, token).await?;
        let claim = claim(
            "RegisterCode",
            ConnectRole::Customer,
            open.id.key.serial(),
            &open.install.id,
            "",
            nonce,
            vec![first.as_normalized().into(), String::new()],
        );
        let (hw, inst) = sign_claim(open, &claim)?;
        match call(
            api,
            &ApiRequest::RegisterCode {
                token,
                code: SecretCode(first.as_normalized().into()),
                install_id: open.install.id.clone(),
                nonce,
                hw_sig: hw,
                install_sig: inst,
            },
        )
        .await
        {
            Ok(ApiResponse::CodeRegistered { .. }) => return Ok(first),
            Ok(_) => return Err("unexpected answer from the broker".into()),
            Err(e) if e.contains("already registered") => continue,
            Err(e) => return Err(e),
        }
    }
    Err("code not registered".into())
}

async fn revoke(
    api: &mut ters_industry_transport::ApiClient,
    token: [u8; 16],
    open: &OpenCustomer,
    first: &CodePart,
) -> Result<(), String> {
    let nonce = challenge(api, token).await?;
    let claim = claim(
        "RevokeCode",
        ConnectRole::Customer,
        open.id.key.serial(),
        &open.install.id,
        "",
        nonce,
        vec![first.as_normalized().into(), String::new()],
    );
    let (hw, inst) = sign_claim(open, &claim)?;
    call(
        api,
        &ApiRequest::RevokeCode {
            token,
            code: SecretCode(first.as_normalized().into()),
            install_id: open.install.id.clone(),
            nonce,
            hw_sig: hw,
            install_sig: inst,
        },
    )
    .await?;
    Ok(())
}

fn nonces_visti() -> &'static Mutex<HashSet<[u8; 32]>> {
    static N: OnceLock<Mutex<HashSet<[u8; 32]>>> = OnceLock::new();
    N.get_or_init(|| Mutex::new(HashSet::new()))
}

fn sessioni_viste() -> &'static Mutex<HashSet<[u8; 16]>> {
    static S: OnceLock<Mutex<HashSet<[u8; 16]>>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(HashSet::new()))
}

fn verify_technician(
    net: &Net,
    open: &OpenCustomer,
    pending: &PendingConnectView,
    offset: i64,
    codice_locale: &str,
) -> Result<ters_industry_proto::CertBody, String> {
    if pending.first.0 != codice_locale {
        return Err("identity rejected".into());
    }
    if sessioni_viste()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .contains(&pending.session_id)
    {
        return Err("identity rejected".into());
    }
    if nonces_visti()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .contains(&pending.nonce)
    {
        return Err("identity rejected".into());
    }
    let cert = Certificate::from_bytes(&pending.cert).map_err(|e| e.to_string())?;
    let body = cert
        .verify_con_prossima(
            &net.anchor,
            net.next_anchor.as_ref(),
            CertKind::Technician,
            &net.crl.snapshot(),
            server_now(offset),
        )
        .map_err(|_| "identity rejected".to_string())?;
    if body.subject != pending.technician {
        return Err("identity rejected".into());
    }
    let first = SecretCode(codice_locale.to_string());
    let second = SecretCode(pending.second.0.clone());
    let fields = ters_industry_server_fields(
        &first,
        &second,
        &pending.cert,
        &pending.ephemeral,
        pending.requested,
    );
    let claim = claim(
        "ConnectRequest",
        ConnectRole::Technician,
        &pending.key_serial,
        &pending.install_id,
        &hex(&pending.session_id),
        pending.nonce,
        fields,
    );
    let public = ters_industry_core_crypto::PublicKey::from_sec1(&body.public_key)
        .map_err(|e| e.to_string())?;
    claim
        .verify(&public, &pending.hw_sig)
        .map_err(|_| "identity rejected".to_string())?;
    let _ = open;
    Ok(body)
}

/// Segna sessione e nonce quando la richiesta è chiusa: non si riusano.
fn chiudi_verifica(pending: &PendingConnectView) {
    nonces_visti()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(pending.nonce);
    sessioni_viste()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(pending.session_id);
}

async fn consent(
    api: &mut ters_industry_transport::ApiClient,
    token: [u8; 16],
    open: &OpenCustomer,
    pending: &PendingConnectView,
    accept: bool,
    grant: ConsentGrant,
    presence: bool,
) -> Result<(), String> {
    let nonce = challenge(api, token).await?;
    let cert = open.id.cert.to_bytes().map_err(|e| e.to_string())?;
    let mut ephemeral = [0u8; 32];
    random_bytes(&mut ephemeral).map_err(|e| e.to_string())?;
    let mut fields = vec![
        if accept { "1".into() } else { "0".into() },
        hex(&pending.ephemeral),
        hex(&ephemeral),
        hex(&sha256(&cert)),
    ];
    fields.extend(grant.fields());
    let claim = claim(
        "ConsentResponse",
        ConnectRole::Customer,
        open.id.key.serial(),
        &open.install.id,
        &hex(&pending.session_id),
        nonce,
        fields,
    );
    let (hw, inst) = if presence {
        sign_claim_presence(open, &claim)?
    } else {
        sign_claim(open, &claim)?
    };
    call(
        api,
        &ApiRequest::ConsentResponse {
            token,
            session_id: pending.session_id,
            accept,
            grant,
            cert,
            ephemeral,
            install_id: open.install.id.clone(),
            nonce,
            hw_sig: hw,
            install_sig: inst,
        },
    )
    .await?;
    Ok(())
}

async fn challenge(
    api: &mut ters_industry_transport::ApiClient,
    token: [u8; 16],
) -> Result<[u8; 32], String> {
    match call(api, &ApiRequest::ConnectChallenge { token }).await? {
        ApiResponse::ConnectChallenge { nonce, .. } => Ok(nonce),
        _ => Err("unexpected answer from the broker".into()),
    }
}

fn sign_claim(open: &OpenCustomer, claim: &ConnectClaim) -> Result<(Vec<u8>, Vec<u8>), String> {
    ters_industry_hwkey_client::duty_ok(
        open.id.body.kind,
        ters_industry_hwkey_client::KeyDuty::MachineConsent,
    )?;
    let bytes = claim.encode();
    let hw = open
        .id
        .key
        .sign_approval(&bytes)
        .map_err(|e| e.to_string())?;
    let inst = claim.sign(&open.install).map_err(|e| e.to_string())?;
    Ok((hw, inst))
}

fn sign_claim_presence(
    open: &OpenCustomer,
    claim: &ConnectClaim,
) -> Result<(Vec<u8>, Vec<u8>), String> {
    let bytes = claim.encode();
    let hw = open
        .id
        .key
        .sign_presence(&bytes)
        .map_err(|e| e.to_string())?;
    let inst = claim.sign(&open.install).map_err(|e| e.to_string())?;
    Ok((hw, inst))
}

/// Dati per i codici successivi durante l'intervento.
pub struct InviteLink {
    /// Centralino.
    pub net: Net,
    /// Chiave e installazione.
    pub open: Arc<OpenCustomer>,
    /// Collegamento già aperto.
    pub client: RelayClient,
    /// Login.
    pub token: [u8; 16],
    /// Consenso del primo tecnico.
    pub grant: ConsentGrant,
    /// Differenza di orologio.
    pub offset: i64,
    /// Tecnici della sessione.
    pub hub: crate::session::GuestHub,
}

/// Dopo il primo collegamento: codice nuovo, invito sul canale cifrato,
/// consenso automatico dei tecnici successivi.
pub async fn watch_invites(
    p: InviteLink,
    shared: Arc<std::sync::Mutex<crate::window::ClientShared>>,
) {
    let mut api = None;
    let mut muove = None;
    let mut current: Option<(CodePart, std::time::Instant)> = None;
    loop {
        tokio::time::sleep(Duration::from_millis(250)).await;
        if shared.lock().map_or(true, |s| s.closed.is_some()) {
            break;
        }
        if !p.open.id.present() {
            break;
        }
        if let Some(actor) = p.hub.actor()
            && let Ok(mut s) = shared.lock()
        {
            s.actor = Some(actor);
        }
        let ora = p.hub.chi_muove();
        if ora != muove {
            muove = ora;
            p.hub.annuncia_chi_muove(ora);
        }
        if api.is_none() {
            api = p.client.api().await.ok();
        }
        let Some(mut open_api) = api.take() else {
            continue;
        };
        let expired = current.as_ref().is_some_and(|(_, born)| {
            born.elapsed().as_secs() >= ters_industry_proto::connect::CODE_TTL_SECS
        });
        if current.is_none() || expired {
            if let Some((old, _)) = current.take() {
                let _ = revoke(&mut open_api, p.token, &p.open, &old).await;
            }
            match register(&mut open_api, p.token, &p.open).await {
                Ok(code) => {
                    p.hub.send_invite(&code.grouped());
                    current = Some((code, std::time::Instant::now()));
                }
                Err(_) => {
                    api = Some(open_api);
                    continue;
                }
            }
        }
        match call(
            &mut open_api,
            &ApiRequest::PendingConnect { token: p.token },
        )
        .await
        {
            Ok(ApiResponse::PendingConnect(Some(view))) => {
                let codice = current
                    .as_ref()
                    .map(|(c, _)| c.as_normalized().to_string())
                    .unwrap_or_default();
                if verify_technician(&p.net, &p.open, &view, p.offset, &codice).is_err() {
                    api = Some(open_api);
                    continue;
                }
                chiudi_verifica(&view);
                if consent(&mut open_api, p.token, &p.open, &view, true, p.grant, true)
                    .await
                    .is_ok()
                {
                    p.hub.accept(view.session_id, &view.technician);
                    if let Ok(mut s) = shared.lock() {
                        s.log.push(ters_industry_ui_common::Line::System(format!(
                            "{} connected",
                            view.technician
                        )));
                        s.repaint();
                    }
                    current = None;
                }
                api = Some(open_api);
            }
            Ok(ApiResponse::PendingConnect(None)) => {
                api = Some(open_api);
            }
            Ok(_) | Err(_) => {}
        }
    }
    if let (Some(mut open_api), Some((code, _))) = (api, current) {
        let _ = revoke(&mut open_api, p.token, &p.open, &code).await;
    }
}

fn claim(
    message: &str,
    role: ConnectRole,
    key_serial: &str,
    install_id: &str,
    session: &str,
    nonce: [u8; 32],
    fields: Vec<String>,
) -> ConnectClaim {
    ConnectClaim {
        message: message.into(),
        version: 1,
        role,
        key_serial: key_serial.into(),
        install_id: install_id.into(),
        session: session.into(),
        nonce,
        fields,
    }
}

/// Il cliente non concede più di quanto il tecnico ha chiesto.
pub(crate) fn riduci_al_chiesto(
    grant: ConsentGrant,
    requested: ters_industry_proto::Profile,
) -> ConsentGrant {
    let mouse = grant.complete || grant.mouse;
    let keyboard = grant.complete || grant.keyboard;
    let files = grant.complete || grant.files;
    let mouse = mouse && requested.control;
    let keyboard = keyboard && requested.control;
    let files = files && requested.files;
    if mouse && keyboard && files {
        ConsentGrant::COMPLETE
    } else {
        ConsentGrant {
            complete: false,
            mouse,
            keyboard,
            files,
        }
    }
}

fn ters_industry_server_fields(
    first: &SecretCode,
    second: &SecretCode,
    cert: &[u8],
    ephemeral: &[u8; 32],
    requested: ters_industry_proto::Profile,
) -> Vec<String> {
    vec![
        first.0.clone(),
        second.0.clone(),
        hex(&sha256(cert)),
        hex(ephemeral),
        requested.claim_field(),
    ]
}
