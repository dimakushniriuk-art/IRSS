//! Vetrina: apre una schermata del cliente con dati finti, per le schermate dei
//! documenti e per controllare l'aspetto. Solo nelle versioni di sviluppo: nel
//! pacchetto non c'è, e non apre nessun collegamento.

use crate::app::ClientApp;
use crate::window::{ClientShared, SessionInfo, SessionView};
use eframe::egui;
use std::sync::{Arc, Mutex};
use ters_industry_proto::{Participant, PartyView, PendingView, Profile};
use ters_industry_ui_common::{
    Area, Forma, Line, Parte, Passo, PhoneLine, PhoneStatus, Segno, lingua,
};

fn sessione(fase: &str) -> SessionView {
    let (cmds, mut rx) = tokio::sync::mpsc::channel(64);
    std::thread::spawn(move || while rx.blocking_recv().is_some() {});
    let shared = Arc::new(Mutex::new(ClientShared::default()));
    let dima = [1; 16];
    if let Ok(mut s) = shared.lock() {
        let hub = crate::session::GuestHub::new();
        hub.set_host(dima);
        s.hub = Some(hub);
        s.session = ters_industry_screen::SessionWant::start(true);
        s.party = Some(PartyView {
            room: dima,
            machine: "Linea 04".into(),
            responsible: Some(dima),
            participants: vec![Participant {
                name: "Dima Kushniriuk".into(),
                org: "Azienda Esempio".into(),
                session_id: dima,
            }],
        });
        if let Ok(mut f) = s.files.lock() {
            f.allowed = true;
        }
        let l = &mut s.log;
        l.push(Line::Control(fase != "fermo"));
        if fase != "sola" {
            l.push(Line::Peer("Ciao, che errore vedi?".into()));
            l.push(Line::Me("E42, il sensore S3 non dà segnale.".into()));
            let passi: Vec<Passo> = [
                "Ferma il ciclo e apri la porta",
                "Pulisci la lente del sensore S3",
                "Stringi il connettore del cavo",
                "Chiudi la porta e azzera l'allarme",
            ]
            .iter()
            .enumerate()
            .filter_map(|(i, t)| {
                let mut p = Passo::nuovo(t).ok()?;
                p.fatto = i < 2;
                Some(p)
            })
            .collect();
            l.push(Line::Passi(passi));
        }
        match fase {
            "movimento" => l.push(Line::Movimento(Parte::Asse)),
            "telefono" => l.push(Line::Phone(PhoneLine::Invite(
                "https://aiuto.example/t/7Q2K".into(),
            ))),
            "collegato" => l.push(Line::Phone(PhoneLine::State(true))),
            "collega" => {
                s.pending = Some(PendingView {
                    technician: "Elena Bianchi".into(),
                    technician_org: "Azienda Esempio".into(),
                    id: [7; 16],
                    requested: Profile::VIEW_ONLY,
                    answer_by: std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map_or(0, |d| d.as_secs())
                        + 70,
                });
            }
            "nero" => s.session.privacy = true,
            "fine" => s.closed = Some("Assistenza terminata dal tecnico.".into()),
            "segni" => l.push(Line::Segni(
                Area {
                    x: 0,
                    y: 0,
                    w: 1600,
                    h: 900,
                },
                vec![Segno {
                    forma: Forma::Archi,
                    colore: 0,
                    punti: vec![[50_000, 34_000], [60_000, 40_000]],
                    testo: String::new(),
                }],
            )),
            _ => {}
        }
        let _ = PhoneStatus::default();
    }
    let info = SessionInfo {
        technician: "Dima Kushniriuk".into(),
        technician_org: "Azienda Esempio".into(),
        machine: "Linea 04".into(),
        profile: Profile::FULL,
    };
    let mut v = SessionView::new(shared, cmds, info, "it");
    if fase == "fine" {
        v.notes = Some(vec!["Log saved and encrypted for the company.".into()]);
        v.offer_new = true;
    }
    v.vetrina(fase);
    v
}

/// `vetrina FASE [scuro]`
pub fn apri(args: &[String]) -> Result<(), String> {
    let fase = args.get(1).cloned().unwrap_or_default();
    let scuro = args.get(2).is_some_and(|a| a == "scuro");
    let fonts = ters_industry_ui_common::system_fonts().ok_or("caratteri")?;
    let rt = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
    let handle = rt.handle().clone();
    crate::apri_finestra(&fonts, |ctx: egui::Context| {
        let mut app = ClientApp::new(
            handle.clone(),
            Err("vetrina".into()),
            std::path::PathBuf::new(),
            ctx.clone(),
            Arc::new(()),
        );
        lingua::imposta("it");
        ters_industry_ui_common::aspetto::metti_scuro(&ctx, scuro);
        let vista = (!matches!(
            fase.as_str(),
            "attesa" | "codice" | "arriva" | "consenti" | "parziale" | "chiave" | "rete"
        ))
        .then(|| sessione(&fase));
        app.vetrina(&fase, vista);
        app
    })
    .map_err(|e| e.to_string())
}
