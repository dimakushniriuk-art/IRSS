//! Finestra del centralino: si apre senza argomenti, come cliente e tecnico.
//! Mostra se il server è acceso, l'indirizzo e i conteggi. Chiudere la
//! finestra ferma il centralino, salvo quando gira come servizio: allora la
//! finestra si collega al servizio e lo gestisce.

use crate::config::Config;
use eframe::egui::{self, Color32, RichText};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ters_industry_server::it::{self, Domanda, Risposta, Sportello};
use ters_industry_server::pc::{Id32, PcVista};
use ters_industry_server::stato::{AssistenzaVista, ChiaveVista};

const BG: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF);
const TEXT: Color32 = Color32::from_rgb(0x0D, 0x0D, 0x0D);
const MUTED: Color32 = Color32::from_rgb(0x67, 0x67, 0x67);
const OK: Color32 = Color32::from_rgb(0x10, 0x84, 0x62);
const DANGER: Color32 = Color32::from_rgb(0xC5, 0x2E, 0x32);
const PANEL: Color32 = Color32::from_rgb(0xF9, 0xF9, 0xF9);
/// Bordo dei campi: contrasto 3:1 sul fondo.
const FIELD: Color32 = Color32::from_rgb(0x8A, 0x8A, 0x8A);
const LINE: Color32 = Color32::from_rgb(0xE5, 0xE5, 0xE5);

/// Stato condiviso fra il centralino e la finestra.
#[derive(Clone)]
pub struct Live {
    inner: Arc<Mutex<LiveInner>>,
}

struct LiveInner {
    phase: Phase,
    porta: Option<Arc<Mutex<Porta>>>,
    #[cfg(windows)]
    servizio: bool,
}

/// Dove sta il server: in questo programma o nel servizio di Windows.
enum Porta {
    Qui(Sportello),
    #[cfg(windows)]
    Servizio(crate::tubo::Collegamento),
}

#[derive(Clone)]
enum Phase {
    Starting,
    Listening {
        addr: String,
        dati: String,
    },
    Ready {
        addr: String,
        dati: String,
    },
    /// Il server gira come servizio; questa finestra lo gestisce soltanto.
    #[cfg(windows)]
    Servizio,
    Failed(String),
}

impl Live {
    /// Nuovo stato: avvio in corso.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(LiveInner {
                phase: Phase::Starting,
                porta: None,
                #[cfg(windows)]
                servizio: false,
            })),
        }
    }

    /// Stato del server che gira come servizio: apre lo sportello per la finestra.
    #[cfg(windows)]
    pub fn del_servizio() -> Self {
        let live = Self::new();
        if let Ok(mut g) = live.inner.lock() {
            g.servizio = true;
        }
        live
    }

    /// Finestra collegata al servizio già acceso.
    #[cfg(windows)]
    pub fn verso_servizio() -> Self {
        let live = Self::new();
        if let Ok(mut g) = live.inner.lock() {
            g.phase = Phase::Servizio;
            g.porta = Some(Arc::new(Mutex::new(Porta::Servizio(
                crate::tubo::Collegamento::default(),
            ))));
        }
        live
    }

    /// Il centralino è in ascolto.
    pub fn listening(
        &self,
        addr: String,
        dati: String,
        broker: Arc<Mutex<ters_industry_server::Broker>>,
    ) {
        if let Ok(mut g) = self.inner.lock() {
            g.phase = Phase::Listening { addr, dati };
            #[cfg(windows)]
            if g.servizio
                && let Err(e) = crate::tubo::apri_sportello(broker.clone())
                && let Ok(mut b) = broker.lock()
            {
                b.esito("gestione dalla finestra", ora(), Err(e));
            }
            g.porta = Some(Arc::new(Mutex::new(Porta::Qui(Sportello::new(broker)))));
        }
    }

    /// Controlli finiti: il centralino è pronto.
    pub fn ready(&self, addr: String, dati: String) {
        if let Ok(mut g) = self.inner.lock()
            && let Phase::Listening { .. } = g.phase
        {
            g.phase = Phase::Ready { addr, dati };
        }
    }

    /// Avvio non riuscito.
    pub fn failed(&self, msg: String) {
        if let Ok(mut g) = self.inner.lock() {
            g.phase = Phase::Failed(msg);
            g.porta = None;
        }
    }

    fn fase(&self) -> Phase {
        self.inner
            .lock()
            .map(|g| g.phase.clone())
            .unwrap_or_else(|_| Phase::Failed("stato non leggibile".into()))
    }

    /// Una domanda al server, acceso qui o come servizio.
    pub fn chiedi(&self, domanda: &Domanda) -> Result<Risposta, String> {
        const NON_PRONTO: &str =
            "TERS Industry: centralino non pronto. / TERS Industry: server not ready.";
        let porta = self
            .inner
            .lock()
            .ok()
            .and_then(|g| g.porta.clone())
            .ok_or(NON_PRONTO)?;
        let mut p = porta.lock().map_err(|_| NON_PRONTO)?;
        match &mut *p {
            Porta::Qui(s) => Ok(s.rispondi(domanda.clone(), ora())),
            #[cfg(windows)]
            Porta::Servizio(c) => c.chiedi(domanda),
        }
    }

    /// Azione con esito da mostrare.
    pub fn azione(&self, domanda: &Domanda) -> Result<String, String> {
        match self.chiedi(domanda)? {
            Risposta::Fatto(t) => Ok(t),
            Risposta::Errore(e) => Err(e),
            _ => {
                Err("TERS Industry: risposta inattesa. / TERS Industry: unexpected answer.".into())
            }
        }
    }

    /// Approva un PC in attesa: la chiave madre firma la sfida qui.
    pub fn approva_pc(&self, impronta: &Id32, madre: &Path) -> Result<String, String> {
        let sfida = match self.chiedi(&Domanda::Sfida)? {
            Risposta::Sfida(s) => s,
            Risposta::Errore(e) => return Err(e),
            _ => {
                return Err(
                    "TERS Industry: risposta inattesa. / TERS Industry: unexpected answer.".into(),
                );
            }
        };
        self.azione(&Domanda::ApprovaPc {
            impronta: *impronta,
            firma: it::firma_pc(madre, &sfida, impronta)?,
        })
    }

    /// Aggiunge o sostituisce una chiave: la chiave madre firma la sfida qui,
    /// il server controlla la firma.
    pub fn carica(&self, cert: &Path, madre: &Path, sostituisci: bool) -> Result<String, String> {
        let cert = std::fs::read(cert).map_err(|_| {
            "TERS Industry: certificato non letto. / TERS Industry: certificate not read."
                .to_owned()
        })?;
        let sfida = match self.chiedi(&Domanda::Sfida)? {
            Risposta::Sfida(s) => s,
            Risposta::Errore(e) => return Err(e),
            _ => {
                return Err(
                    "TERS Industry: risposta inattesa. / TERS Industry: unexpected answer.".into(),
                );
            }
        };
        let firma = it::firma_madre(madre, &sfida, &cert, sostituisci)?;
        self.azione(&Domanda::Carica {
            cert,
            firma,
            sostituisci,
        })
    }
}

/// Utente di Windows che usa la finestra, per il motivo di un blocco.
pub fn chi() -> String {
    std::env::var("USERNAME")
        .or_else(|_| std::env::var("USER"))
        .unwrap_or_default()
}

/// Secondi Unix.
pub fn ora() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Se il servizio è acceso ci si collega, altrimenti il server parte qui.
fn apri(cfg_path: PathBuf) -> Result<Live, String> {
    #[cfg(windows)]
    if crate::servizio::acceso() {
        return Ok(Live::verso_servizio());
    }
    let live = Live::new();
    let live_bg = live.clone();
    std::thread::Builder::new()
        .name("ters-industry-server".into())
        .spawn(move || {
            if let Err(e) = boot(&cfg_path, &live_bg) {
                live_bg.failed(e);
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(live)
}

/// In laboratorio la chiave madre di prova sta accanto alla radice: il campo
/// parte già scritto. In produzione resta vuoto.
fn madre_di_laboratorio(cfg_path: &Path) -> String {
    Config::load_or_lab(cfg_path)
        .ok()
        .filter(|c| c.profilo != "produzione")
        .and_then(|c| c.radice.parent().map(Path::to_path_buf))
        .filter(|d| d.join("madre.key").is_file())
        .map(|d| d.display().to_string())
        .unwrap_or_default()
}

/// Apre la finestra e avvia il centralino.
pub fn run(cfg_path: PathBuf) -> Result<(), String> {
    let madre_lab = madre_di_laboratorio(&cfg_path);
    let live = apri(cfg_path)?;

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("TERS Industry Server")
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!(
                    "../../ui-common/assets/tecnico-256.png"
                ))
                .unwrap_or_default(),
            )
            .with_inner_size([720.0, 760.0])
            .with_min_inner_size([520.0, 480.0]),
        ..Default::default()
    };
    let fonts = system_fonts().ok_or("nessun carattere di sistema per la finestra")?;
    eframe::run_native(
        "TERS-Industry-server",
        options,
        Box::new(move |cc| {
            cc.egui_ctx.set_fonts(fonts);
            let mut visuals = egui::Visuals::light();
            visuals.panel_fill = BG;
            visuals.window_fill = BG;
            visuals.override_text_color = Some(TEXT);
            visuals.widgets.inactive.corner_radius = egui::CornerRadius::same(16);
            visuals.widgets.hovered.corner_radius = egui::CornerRadius::same(16);
            visuals.widgets.active.corner_radius = egui::CornerRadius::same(16);
            // Senza bordo i campi bianchi non si distinguono dal fondo bianco.
            visuals.text_edit_bg_color = Some(PANEL);
            visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, FIELD);
            cc.egui_ctx.set_visuals(visuals);
            Ok(Box::new(ServerApp {
                live,
                cerca: String::new(),
                cert_path: String::new(),
                madre_path: madre_lab.clone(),
                messaggio: String::new(),
                conferma: None,
                motivo: String::new(),
                visto: Visto::default(),
            }))
        }),
    )
    .map_err(|e| format!("finestra: {e}"))
}

/// Caratteri di sistema: quelli di egui hanno licenze fuori dall'elenco TERS Industry.
fn system_fonts() -> Option<egui::FontDefinitions> {
    const REGULAR: &[&str] = &[
        "C:\\Windows\\Fonts\\segoeui.ttf",
        "C:\\Windows\\Fonts\\arial.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
    ];
    let regular = REGULAR.iter().find_map(|p| std::fs::read(p).ok())?;
    let mut fonts = egui::FontDefinitions::empty();
    fonts.font_data.insert(
        "sistema".into(),
        std::sync::Arc::new(egui::FontData::from_owned(regular)),
    );
    fonts
        .families
        .insert(egui::FontFamily::Proportional, vec!["sistema".into()]);
    fonts
        .families
        .insert(egui::FontFamily::Monospace, vec!["sistema".into()]);
    Some(fonts)
}

fn boot(cfg_path: &Path, live: &Live) -> Result<(), String> {
    let cfg = Config::load_or_lab(cfg_path)?;
    prepare_lab(&cfg)?;
    crate::start_with_config(&cfg, live)
}

/// Prepara solo la cartella dati. Il server non crea la CA né la chiave madre.
fn prepare_lab(cfg: &Config) -> Result<(), String> {
    if let Some(parent) = cfg.dati.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::create_dir_all(&cfg.dati).map_err(|e| format!("{}: {e}", cfg.dati.display()))?;
    rifiuta_creazione_ca(cfg)
}

/// Il server non crea la CA. Servono radice e revoche già firmate.
fn rifiuta_creazione_ca(cfg: &Config) -> Result<(), String> {
    if cfg.radice.is_file() && cfg.revoche.is_file() {
        return Ok(());
    }
    Err(
        "TERS Industry: il server non può creare la chiave madre né la CA. Servono radice e revoche già firmate. / TERS Industry: the server cannot create the mother key or the CA. Signed root and revocation list are required."
            .into(),
    )
}

struct ServerApp {
    live: Live,
    cerca: String,
    cert_path: String,
    madre_path: String,
    messaggio: String,
    conferma: Option<Conferma>,
    motivo: String,
    visto: Visto,
}

/// Ultima lettura del server: la finestra si ridisegna più spesso di così.
#[derive(Default)]
struct Visto {
    quando: Option<Instant>,
    cerca: String,
    righe: Vec<(String, String)>,
    guasti: Vec<String>,
    assistenze: Vec<AssistenzaVista>,
    chiavi: Vec<ChiaveVista>,
    pc: Vec<PcVista>,
    registro: Vec<String>,
    errore: String,
}

impl Visto {
    fn aggiorna(&mut self, live: &Live, cerca: &str) {
        let fresco = self
            .quando
            .is_some_and(|t| t.elapsed() < Duration::from_millis(500));
        if fresco && self.cerca == cerca {
            return;
        }
        self.quando = Some(Instant::now());
        self.cerca = cerca.to_owned();
        self.errore.clear();
        match live.chiedi(&Domanda::Stato) {
            Ok(Risposta::Stato { righe, guasti }) => {
                self.righe = righe;
                self.guasti = guasti;
            }
            Ok(_) => {}
            Err(e) => {
                *self = Self {
                    quando: self.quando,
                    cerca: cerca.to_owned(),
                    errore: e,
                    ..Self::default()
                };
                return;
            }
        }
        if let Ok(Risposta::Assistenze(a)) = live.chiedi(&Domanda::Assistenze) {
            self.assistenze = a;
        }
        if let Ok(Risposta::Elenco(c)) = live.chiedi(&Domanda::Elenco(cerca.to_owned())) {
            self.chiavi = c;
        }
        if let Ok(Risposta::Pc(p)) = live.chiedi(&Domanda::Pc) {
            self.pc = p;
        }
        if let Ok(Risposta::Registro(r)) = live.chiedi(&Domanda::Registro) {
            self.registro = r;
        }
    }
}

impl eframe::App for ServerApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(500));
        let phase = self.live.fase();
        self.visto.aggiorna(&self.live, &self.cerca);
        let rows = self.visto.righe.clone();
        egui::CentralPanel::default()
            .frame(
                egui::Frame::NONE
                    .fill(BG)
                    .inner_margin(egui::Margin::same(24)),
            )
            .show(ui, |ui| {
              egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.label(RichText::new("TERS Industry").size(14.0).color(MUTED));
                ui.label(RichText::new("Server").size(29.0).color(TEXT).strong());
                ui.add_space(8.0);
                if ters_industry_proto::laboratorio_ammesso().is_ok() {
                    ui.label(
                        RichText::new(
                            "TERS Industry: laboratorio. Non è l'istanza di produzione. / Laboratory. This is not the production instance.",
                        )
                        .size(14.0)
                        .color(DANGER),
                    );
                    ui.add_space(8.0);
                }
                match &phase {
                    Phase::Starting => {
                        ui.label(RichText::new("Avvio del centralino…").size(18.0).color(TEXT));
                    }
                    Phase::Listening { addr, dati } => {
                        ui.label(
                            RichText::new("In ascolto, controlli in corso")
                                .size(20.0)
                                .color(TEXT)
                                .strong(),
                        );
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(format!("In ascolto su {addr}"))
                                .size(16.0)
                                .color(TEXT),
                        );
                        ui.label(
                            RichText::new(format!("Dati: {dati}"))
                                .size(14.0)
                                .color(MUTED),
                        );
                    }
                    Phase::Ready { addr, dati } => {
                        ui.label(
                            RichText::new("Pronto")
                                .size(20.0)
                                .color(OK)
                                .strong(),
                        );
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(format!("In ascolto su {addr}"))
                                .size(16.0)
                                .color(TEXT),
                        );
                        ui.label(
                            RichText::new(format!("Dati: {dati}"))
                                .size(14.0)
                                .color(MUTED),
                        );
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new(
                                "Lascia aperta questa finestra. Cliente e tecnico si collegano a questo server. Se la chiudi, il server si spegne.",
                            )
                            .size(14.0)
                            .color(MUTED),
                        );
                    }
                    #[cfg(windows)]
                    Phase::Servizio => {
                        let pronto = self.visto.errore.is_empty();
                        ui.label(
                            RichText::new(if pronto {
                                "Il server gira come servizio"
                            } else {
                                "Servizio non raggiungibile"
                            })
                            .size(20.0)
                            .color(if pronto { OK } else { DANGER })
                            .strong(),
                        );
                        ui.add_space(6.0);
                        let testo = if pronto {
                            "Questa finestra serve solo a gestirlo. Se la chiudi, il server resta acceso."
                        } else {
                            self.visto.errore.as_str()
                        };
                        ui.label(RichText::new(testo).size(14.0).color(MUTED));
                    }
                    Phase::Failed(msg) => {
                        ui.label(
                            RichText::new("Il server non è partito")
                                .size(20.0)
                                .color(DANGER)
                                .strong(),
                        );
                        ui.add_space(6.0);
                        ui.label(RichText::new(msg).size(14.0).color(TEXT));
                    }
                }
                    if !self.visto.guasti.is_empty() {
                        ui.add_space(12.0);
                        ui.label(
                            RichText::new("Da sistemare")
                                .size(16.0)
                                .color(DANGER)
                                .strong(),
                        );
                        for g in &self.visto.guasti {
                            ui.label(RichText::new(g).size(14.0).color(DANGER));
                        }
                    } else if !rows.is_empty() {
                        ui.add_space(8.0);
                        ui.label(RichText::new("Nessun guasto").size(14.0).color(OK));
                    }
                let nuovi = self
                    .visto
                    .pc
                    .iter()
                    .filter(|p| p.approvato.is_empty())
                    .count();
                if nuovi > 0 {
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(format!("PC da approvare: {nuovi}. Sono più in basso."))
                            .size(16.0)
                            .color(TEXT)
                            .strong(),
                    );
                }
                if !rows.is_empty() {
                    ui.add_space(16.0);
                    egui::Frame::NONE
                        .fill(PANEL)
                        .stroke(egui::Stroke::new(1.0, LINE))
                        .inner_margin(egui::Margin::same(20))
                        .corner_radius(egui::CornerRadius::same(20))
                        .show(ui, |ui| {
                            ui.label(RichText::new("Stato").size(16.0).color(TEXT).strong());
                            ui.add_space(8.0);
                            for (k, v) in &rows {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(k).color(MUTED));
                                    ui.label(RichText::new(v).color(TEXT));
                                });
                            }
                        });
                }
                if !rows.is_empty() {
                    ui.add_space(16.0);
                    self.disegna_it(ui);
                }
              });
            });
    }
}

/// Azione che toglie accesso a qualcuno: serve un secondo clic.
#[derive(Clone)]
enum Conferma {
    Sostituisci,
    Rimuovi { id: String, nome: String },
    Blocca { id: String, nome: String },
    TogliPc { impronta: Id32, nome: String },
}

fn campo(ui: &mut egui::Ui, nome: &str, aiuto: &str, testo: &mut String) {
    let etichetta = ui.label(RichText::new(nome).color(MUTED));
    ui.add(
        egui::TextEdit::singleline(testo)
            .hint_text(RichText::new(aiuto).color(MUTED))
            .desired_width(420.0)
            .margin(egui::Margin::symmetric(10, 6)),
    )
    .labelled_by(etichetta.id);
    ui.end_row();
}

impl ServerApp {
    fn disegna_it(&mut self, ui: &mut egui::Ui) {
        ui.label(
            RichText::new("Assistenze aperte")
                .size(16.0)
                .color(TEXT)
                .strong(),
        );
        if self.visto.assistenze.is_empty() {
            ui.label(RichText::new("Nessuna").color(MUTED));
        }
        for a in &self.visto.assistenze {
            ui.label(
                RichText::new(format!("{} · {} · {}", a.macchina, a.cliente, a.tecnico))
                    .color(TEXT),
            );
            ui.label(
                RichText::new(format!("dal {}, {}", a.dal, a.stato))
                    .size(13.0)
                    .color(MUTED),
            );
        }
        ui.add_space(16.0);
        self.disegna_pc(ui);
        ui.label(RichText::new("Chiavi").size(16.0).color(TEXT).strong());
        ui.add_space(6.0);
        egui::Grid::new("campi-chiavi")
            .num_columns(2)
            .spacing([12.0, 8.0])
            .show(ui, |ui| {
                campo(
                    ui,
                    "Cerca",
                    "nome, cliente o identificativo",
                    &mut self.cerca,
                );
                campo(
                    ui,
                    "Certificato",
                    "percorso del file .cert",
                    &mut self.cert_path,
                );
            });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui
                .button("Aggiungi")
                .on_hover_text("Le altre chiavi della stessa persona restano valide")
                .clicked()
            {
                self.aggiungi(false);
            }
            if ui
                .button("Sostituisci…")
                .on_hover_text("Tutte le chiavi precedenti, riserva compresa, smettono di valere")
                .clicked()
            {
                self.conferma = Some(Conferma::Sostituisci);
            }
        });
        self.chiedi_conferma(ui);
        if !self.messaggio.is_empty() {
            ui.add_space(6.0);
            ui.label(RichText::new(&self.messaggio).size(14.0).color(TEXT));
        }
        ui.add_space(8.0);
        if self.visto.chiavi.is_empty() {
            ui.label(RichText::new("Nessuna chiave trovata").color(MUTED));
        }
        let mut azione = None;
        for c in self.visto.chiavi.clone() {
            let (ruolo, nome, org, blocked, id) =
                (c.ruolo, c.nome, c.organizzazione, c.bloccata, c.id);
            let dettagli = format!("{} · {}", c.certificato, c.contatto);
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(format!("{ruolo} {nome} · {org}")).color(TEXT));
                if id != nome {
                    ui.label(RichText::new(&id).size(13.0).color(MUTED));
                }
                if blocked {
                    ui.label(RichText::new("bloccata").color(DANGER));
                    if ui.button("Sblocca").clicked() {
                        azione = Some(Domanda::Sblocca(id.clone()));
                    }
                } else if ui.button("Blocca…").clicked() {
                    self.motivo.clear();
                    self.conferma = Some(Conferma::Blocca {
                        id: id.clone(),
                        nome: nome.clone(),
                    });
                }
                if ui.button("Rimuovi…").clicked() {
                    self.conferma = Some(Conferma::Rimuovi {
                        id: id.clone(),
                        nome: nome.clone(),
                    });
                }
            });
            ui.label(RichText::new(dettagli).size(13.0).color(MUTED));
            if !c.blocco.is_empty() {
                ui.label(RichText::new(&c.blocco).size(13.0).color(DANGER));
            }
            ui.add_space(6.0);
        }
        if let Some(d) = azione {
            self.esegui(|live| live.azione(&d));
        }
        ui.add_space(12.0);
        ui.label(
            RichText::new("Ultimi eventi")
                .size(16.0)
                .color(TEXT)
                .strong(),
        );
        ui.label(
            RichText::new(
                "Da quando il server è acceso. Tutti gli altri sono nel log giornaliero.",
            )
            .size(13.0)
            .color(MUTED),
        );
        for line in &self.visto.registro {
            ui.label(RichText::new(line).size(13.0).color(MUTED));
        }
    }

    /// PC nuovi da approvare e PC già approvati.
    fn disegna_pc(&mut self, ui: &mut egui::Ui) {
        let (attesa, approvati): (Vec<_>, Vec<_>) = self
            .visto
            .pc
            .clone()
            .into_iter()
            .partition(|p| p.approvato.is_empty());
        egui::Grid::new("campo-madre")
            .num_columns(2)
            .spacing([12.0, 8.0])
            .show(ui, |ui| {
                campo(
                    ui,
                    "Chiave madre",
                    "cartella della chiave madre, per esempio E:\\",
                    &mut self.madre_path,
                );
            });
        ui.label(
            RichText::new("Serve per approvare un PC e per aggiungere o sostituire una chiave.")
                .size(13.0)
                .color(MUTED),
        );
        ui.add_space(12.0);
        ui.label(
            RichText::new("PC da approvare")
                .size(16.0)
                .color(TEXT)
                .strong(),
        );
        if attesa.is_empty() {
            ui.label(RichText::new("Nessuno").color(MUTED));
        } else {
            ui.label(
                RichText::new("Approva solo se il codice è uguale a quello letto sul PC.")
                    .size(13.0)
                    .color(MUTED),
            );
        }
        for p in attesa {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(&p.codice).monospace().size(18.0).color(TEXT));
                ui.label(
                    RichText::new(format!("{} {} · {}", p.ruolo, p.nome, p.cliente)).color(TEXT),
                );
                if ui.button("Approva").clicked() {
                    let madre = PathBuf::from(self.madre_path.trim());
                    self.esegui(|live| live.approva_pc(&p.impronta, &madre));
                }
                if ui.button("Rifiuta").clicked() {
                    self.esegui(|live| live.azione(&Domanda::TogliPc(p.impronta)));
                }
            });
        }
        if !approvati.is_empty() {
            ui.add_space(8.0);
            ui.collapsing(format!("PC approvati ({})", approvati.len()), |ui| {
                for p in approvati {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(&p.codice).monospace().color(TEXT));
                        ui.label(RichText::new(format!("{} {}", p.ruolo, p.nome)).color(TEXT));
                        ui.label(
                            RichText::new(format!("dal {}", p.approvato))
                                .size(13.0)
                                .color(MUTED),
                        );
                        if ui.button("Togli…").clicked() {
                            self.conferma = Some(Conferma::TogliPc {
                                impronta: p.impronta,
                                nome: format!("{} ({})", p.nome, p.codice),
                            });
                        }
                    });
                }
            });
        }
        ui.add_space(8.0);
    }

    fn chiedi_conferma(&mut self, ui: &mut egui::Ui) {
        let Some(c) = self.conferma.clone() else {
            return;
        };
        let (testo, si) = match &c {
            Conferma::Sostituisci => (
                "Sostituire? Tutte le chiavi precedenti di questa persona o macchina, riserva compresa, smettono di valere e le sue sessioni si chiudono.".to_owned(),
                "Sostituisci",
            ),
            Conferma::Rimuovi { id, nome } => (
                format!("Rimuovere {nome} ({id})? Le sue sessioni si chiudono. Per riusarla servirà la chiave madre."),
                "Rimuovi",
            ),
            Conferma::TogliPc { nome, .. } => (
                format!("Togliere il PC di {nome}? Le sessioni si chiudono. Per usarlo di nuovo va approvato."),
                "Togli",
            ),
            Conferma::Blocca { id, nome } => (
                format!("Bloccare {nome} ({id})? Le sue sessioni si chiudono subito. Si può sbloccare."),
                "Blocca",
            ),
        };
        ui.add_space(8.0);
        ui.label(RichText::new(testo).size(14.0).color(DANGER));
        if matches!(c, Conferma::Blocca { .. }) {
            egui::Grid::new("motivo-blocco")
                .num_columns(2)
                .show(ui, |ui| {
                    campo(ui, "Motivo", "facoltativo, resta nel log", &mut self.motivo);
                });
        }
        ui.horizontal(|ui| {
            if ui.button("Annulla").clicked() {
                self.conferma = None;
            }
            let rosso = egui::Button::new(RichText::new(si).color(BG)).fill(DANGER);
            if ui.add(rosso).clicked() {
                self.conferma = None;
                match c {
                    Conferma::Sostituisci => self.aggiungi(true),
                    Conferma::TogliPc { impronta, .. } => {
                        self.esegui(|live| live.azione(&Domanda::TogliPc(impronta)));
                    }
                    Conferma::Rimuovi { id, .. } => {
                        self.esegui(|live| live.azione(&Domanda::Rimuovi(id)));
                    }
                    Conferma::Blocca { id, .. } => {
                        let d = Domanda::Blocca {
                            id,
                            motivo: self.motivo.clone(),
                            autore: chi(),
                        };
                        self.esegui(|live| live.azione(&d));
                    }
                }
            }
        });
    }

    fn esegui(&mut self, azione: impl FnOnce(&Live) -> Result<String, String>) {
        self.messaggio = azione(&self.live).unwrap_or_else(|e| e);
        self.visto.quando = None;
    }

    fn aggiungi(&mut self, sostituisci: bool) {
        let cert = PathBuf::from(self.cert_path.trim());
        let madre = PathBuf::from(self.madre_path.trim());
        self.esegui(|live| live.carica(&cert, &madre, sostituisci));
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn server_non_crea_la_ca() {
        let dir =
            std::env::temp_dir().join(format!("ters-industry-server-lab-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let mut cfg = Config {
            ascolta: "127.0.0.1:1".into(),
            cert_server: dir.join("server.der"),
            radice: dir.join("manca.anchor"),
            revoche: dir.join("manca.crl"),
            dati: dir.join("dati"),
            abbandono_secs: 1,
            profilo: "laboratorio".into(),
            per_sede: 256,
        };
        let err = rifiuta_creazione_ca(&cfg).unwrap_err();
        assert!(err.contains("TERS Industry"), "{err}");
        assert!(
            err.contains("chiave madre") || err.contains("mother key"),
            "{err}"
        );
        std::fs::write(&cfg.radice, b"x").unwrap();
        std::fs::write(&cfg.revoche, b"x").unwrap();
        assert!(rifiuta_creazione_ca(&cfg).is_ok());
        cfg.radice = dir.join("ancora-manca.anchor");
        assert!(rifiuta_creazione_ca(&cfg).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
