//! Vetrina: apre una schermata con dati finti e ne salva l'immagine, per le
//! schermate dei documenti e per controllare l'aspetto. Solo nelle versioni di
//! sviluppo: nel pacchetto non c'è.

use crate::app::TechApp;
use crate::viewer::{SessionInfo, Shared, Viewer};
use eframe::egui;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use ters_industry_proto::{Participant, PartyView, Profile};
use ters_industry_ui_common::{
    Area, ChatAction, ChatLink, ChatLog, Line, LinkConfig, Parte, Passo, PhoneLine, lingua,
};

/// Eventi da simulare: `t` secondi, poi clic in `x,y` o testo.
struct Gesto {
    t: f32,
    pos: Option<egui::Pos2>,
    testo: String,
    fatto: u8,
}

struct Vetrina {
    app: TechApp,
    file: String,
    da: Instant,
    chiesta: bool,
    gesti: Vec<Gesto>,
    dopo: f32,
}

impl eframe::App for Vetrina {
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        let t = self.da.elapsed().as_secs_f32();
        for g in &mut self.gesti {
            if g.fatto < 3 && t > g.t + 0.1 * f32::from(g.fatto) {
                if let Some(pos) = g.pos {
                    raw.events.push(match g.fatto {
                        0 => egui::Event::PointerMoved(pos),
                        n => egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed: n == 1,
                            modifiers: egui::Modifiers::NONE,
                        },
                    });
                } else if g.fatto == 0 {
                    raw.events.push(egui::Event::Text(g.testo.clone()));
                }
                g.fatto += 1;
            }
        }
        self.app.raw_input_hook(ctx, raw);
    }

    fn clear_color(&self, v: &egui::Visuals) -> [f32; 4] {
        self.app.clear_color(v)
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.app.ui(ui, frame);
        let ctx = ui.ctx().clone();
        ctx.request_repaint();
        if !self.chiesta && self.da.elapsed().as_secs_f32() > self.dopo {
            self.chiesta = true;
            let file = self.file.clone();
            ctx.request_screenshot(move |img| {
                let [w, h] = img.resolution();
                let rgba: Vec<u8> = img.pixels().iter().flat_map(|p| p.to_array()).collect();
                if let Some(b) = image::RgbaImage::from_raw(w as u32, h as u32, rgba) {
                    let _ = b.save(&file);
                }
                std::process::exit(0);
            });
        }
    }
}

fn passi(fatti: usize) -> Vec<Passo> {
    [
        "Ferma il ciclo e apri la porta",
        "Pulisci la lente del sensore S3",
        "Stringi il connettore del cavo",
        "Chiudi la porta e azzera l'allarme",
    ]
    .iter()
    .enumerate()
    .filter_map(|(i, t)| {
        let mut p = Passo::nuovo(t).ok()?;
        p.fatto = i < fatti;
        Some(p)
    })
    .collect()
}

pub(crate) fn sessione(schermo: &str, fase: &str) -> Viewer {
    let (out, mut rx) = tokio::sync::mpsc::channel(256);
    std::thread::spawn(move || while rx.blocking_recv().is_some() {});
    let shared = Arc::new(Mutex::new(Shared::default()));
    let show = {
        let sh = shared.clone();
        Arc::new(move |l: Line| {
            if let Ok(mut s) = sh.lock() {
                let s: &mut Shared = &mut s;
                let log: &mut ChatLog = &mut s.log;
                log.push(l);
            }
        })
    };
    let link = ChatLink::start(
        LinkConfig {
            side: ters_industry_chat::Side::Technician,
            lang: "it".into(),
            files_allowed: true,
            dest: std::env::temp_dir().join("TERS-Industry-vetrina"),
            translator: None,
            flow: None,
            report: None,
            files_ui: None,
        },
        out.clone(),
        show,
    );
    let info = SessionInfo {
        machine: "Linea 04".into(),
        customer: "Occhialeria Nord".into(),
        granted: Profile::FULL,
        complete: true,
        requested: Profile::FULL,
    };
    let elena = [7; 16];
    if let Ok(mut s) = shared.lock() {
        if let Ok(i) = image::open(schermo) {
            let i = i.to_rgba8();
            let mut f = ters_industry_screen::Frame::black(i.width(), i.height());
            f.rgba.copy_from_slice(i.as_raw());
            let mut enc = ters_industry_screen::Encoder::new();
            for m in enc.encode(f).unwrap_or_default() {
                let _ = s.decoder.apply(&m);
            }
        }
        s.version = 1;
        s.frame_ready = true;
        s.me = [1; 16];
        s.me_name = "Dima".into();
        s.monitors = ters_industry_screen::synthetic_monitors();
        s.party = Some(PartyView {
            room: [1; 16],
            machine: "Linea 04".into(),
            responsible: Some([1; 16]),
            participants: vec![
                Participant {
                    name: "Dima Kushniriuk".into(),
                    org: "Azienda Esempio".into(),
                    session_id: [1; 16],
                },
                Participant {
                    name: "Elena Bianchi".into(),
                    org: "Azienda Esempio".into(),
                    session_id: elena,
                },
            ],
        });
        let start = ters_industry_screen::SessionWant::start(true);
        s.session = start;
        s.session_sent = start;
        s.rx_bytes = 240_000;
        let l = &mut s.log;
        l.push(Line::Control(fase != "fermo"));
        l.push(Line::Me("Ciao, che errore vedi?".into()));
        l.push(Line::Peer("E42, il sensore S3 non dà segnale.".into()));
        l.push(Line::Guest {
            name: "Elena Bianchi".into(),
            text: "Il cavo sembra allentato, si vede nella foto.".into(),
        });
        l.push(Line::Riservato {
            con: elena,
            nome: "Elena Bianchi".into(),
            testo: "Controllo lo storico degli allarmi.".into(),
            mio: false,
        });
        l.push(Line::Phone(PhoneLine::State(true)));
        if fase != "senzapassi" {
            l.push(Line::Passi(passi(1)));
            l.push(Line::Passi(passi(2)));
        }
        if fase == "critica" {
            l.push(Line::Critical {
                id: 1,
                text: "Fermare subito la macchina e attendere istruzioni.".into(),
                mine: true,
                safety: true,
            });
        }
        if fase == "rapporto" {
            s.closed = Some("ended by the technician".into());
        }
    }
    if fase == "attesa" {
        let _ = link.apply(ChatAction::Movimento(Parte::Asse));
    }
    let _ = Area::default();
    let mut v = Viewer::new(shared, out, info, link);
    if fase == "rapporto" {
        v.notes = Some(vec!["Log saved and encrypted for the company.".into()]);
        v.offer_new = true;
    }
    v.vetrina(fase);
    v
}

/// `vetrina FASE FILE.png LARGO ALTO SCHERMO.png [t:x,y | t:=testo]...`
pub fn apri(args: &[String]) -> Result<(), String> {
    let arg = |i: usize| args.get(i).cloned().unwrap_or_default();
    let (fase, file) = (arg(1), arg(2));
    let num = |i: usize, base: f32| arg(i).parse::<f32>().unwrap_or(base);
    let (w, h, schermo) = (num(3, 1440.0), num(4, 900.0), arg(5));
    let mut ultimo = 1.6_f32;
    let gesti: Vec<Gesto> = args
        .iter()
        .skip(6)
        .filter_map(|a| {
            let (t, resto) = a.split_once(':')?;
            let t: f32 = t.parse().ok()?;
            ultimo = ultimo.max(t + 1.0);
            let pos = resto
                .split_once(',')
                .and_then(|(x, y)| Some(egui::pos2(x.parse().ok()?, y.parse().ok()?)));
            Some(Gesto {
                t,
                pos,
                testo: resto.trim_start_matches('=').to_owned(),
                fatto: 0,
            })
        })
        .collect();
    if fase == "attraversa" {
        ultimo = 0.75;
    }
    let fonts = ters_industry_ui_common::system_fonts().ok_or("caratteri")?;
    let rt = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
    let handle = rt.handle().clone();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([w, h])
            .with_decorations(false),
        ..Default::default()
    };
    eframe::run_native(
        "vetrina",
        options,
        Box::new(move |cc| {
            cc.egui_ctx.set_fonts(fonts);
            let mut app = TechApp::new(
                handle,
                Err("vetrina".into()),
                cc.egui_ctx.clone(),
                Arc::new(()),
            );
            lingua::imposta("it");
            app.vetrina(&fase, &schermo);
            Ok(Box::new(Vetrina {
                app,
                file,
                da: Instant::now(),
                chiesta: false,
                gesti,
                dopo: ultimo,
            }))
        }),
    )
    .map_err(|e| e.to_string())
}
