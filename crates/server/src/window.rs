//! Finestra del centralino: si apre senza argomenti, come cliente e tecnico.
//! Mostra se il server è acceso, l'indirizzo e i conteggi. Chiudere la
//! finestra ferma il centralino.

use crate::config::Config;
use eframe::egui::{self, Color32, RichText};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const BG: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF);
const TEXT: Color32 = Color32::from_rgb(0x0D, 0x0D, 0x0D);
const MUTED: Color32 = Color32::from_rgb(0x67, 0x67, 0x67);
const OK: Color32 = Color32::from_rgb(0x10, 0x84, 0x62);
const DANGER: Color32 = Color32::from_rgb(0xC5, 0x2E, 0x32);
const PANEL: Color32 = Color32::from_rgb(0xF9, 0xF9, 0xF9);
const LINE: Color32 = Color32::from_rgb(0xE5, 0xE5, 0xE5);

/// Stato condiviso fra il centralino e la finestra.
#[derive(Clone)]
pub struct Live {
    inner: Arc<Mutex<LiveInner>>,
}

struct LiveInner {
    phase: Phase,
    broker: Option<Arc<Mutex<ters_industry_server::Broker>>>,
}

#[derive(Clone)]
enum Phase {
    Starting,
    Listening { addr: String, dati: String },
    Ready { addr: String, dati: String },
    Failed(String),
}

impl Live {
    /// Nuovo stato: avvio in corso.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(LiveInner {
                phase: Phase::Starting,
                broker: None,
            })),
        }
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
            g.broker = Some(broker);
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
            g.broker = None;
        }
    }

    fn snapshot(&self) -> (Phase, Vec<(String, String)>) {
        let Ok(g) = self.inner.lock() else {
            return (Phase::Failed("stato non leggibile".into()), Vec::new());
        };
        let rows = g
            .broker
            .as_ref()
            .and_then(|b| b.lock().ok())
            .map(|b| {
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                b.health_view(now)
            })
            .unwrap_or_default()
            .into_iter()
            .filter(|(k, _)| k != "errori")
            .collect();
        (g.phase.clone(), rows)
    }

    fn broker(&self) -> Option<Arc<Mutex<ters_industry_server::Broker>>> {
        self.inner.lock().ok().and_then(|g| g.broker.clone())
    }

    fn elenco(&self, q: &str) -> Vec<(String, String, String, bool)> {
        self.broker()
            .and_then(|b| {
                b.lock()
                    .ok()
                    .map(|g| ters_industry_server::it::cerca(&g, q))
            })
            .unwrap_or_default()
    }

    fn registro(&self) -> Vec<String> {
        self.broker()
            .and_then(|b| {
                b.lock().ok().map(|g| {
                    g.log()
                        .iter()
                        .rev()
                        .take(12)
                        .map(|e| format!("{} {}", e.at, e.what))
                        .collect()
                })
            })
            .unwrap_or_default()
    }

    fn aggiungi(&self, cert: ters_industry_proto::Certificate, madre: &Path, now: u64) -> String {
        let Some(b) = self.broker() else {
            return "TERS Industry: centralino non pronto. / TERS Industry: server not ready."
                .into();
        };
        let Ok(mut g) = b.lock() else {
            return "TERS Industry: centralino occupato. / TERS Industry: server busy.".into();
        };
        match ters_industry_server::it::aggiungi(&mut g, cert, madre, now) {
            Ok(id) => format!("Chiave aggiunta: {id}"),
            Err(e) => e,
        }
    }

    fn blocca(&self, subject: &str, now: u64) -> String {
        let Some(b) = self.broker() else {
            return "TERS Industry: centralino non pronto. / TERS Industry: server not ready."
                .into();
        };
        let Ok(mut g) = b.lock() else {
            return "TERS Industry: centralino occupato. / TERS Industry: server busy.".into();
        };
        match ters_industry_server::it::blocca(&mut g, subject, now) {
            Ok(()) => format!("Bloccata: {subject}"),
            Err(e) => e,
        }
    }

    fn sblocca(&self, subject: &str, now: u64) -> String {
        let Some(b) = self.broker() else {
            return "TERS Industry: centralino non pronto. / TERS Industry: server not ready."
                .into();
        };
        let Ok(mut g) = b.lock() else {
            return "TERS Industry: centralino occupato. / TERS Industry: server busy.".into();
        };
        match g.unblock(subject, now) {
            Ok(()) => format!("Sbloccata: {subject}"),
            Err(e) => e,
        }
    }

    fn rimuovi(&self, subject: &str, now: u64) -> String {
        let Some(b) = self.broker() else {
            return "TERS Industry: centralino non pronto. / TERS Industry: server not ready."
                .into();
        };
        let Ok(mut g) = b.lock() else {
            return "TERS Industry: centralino occupato. / TERS Industry: server busy.".into();
        };
        match g.remove_key(subject, now) {
            Ok(()) => format!("Rimossa: {subject}"),
            Err(e) => e,
        }
    }
}

/// Apre la finestra e avvia il centralino.
pub fn run(cfg_path: PathBuf) -> Result<(), String> {
    let live = Live::new();
    let live_bg = live.clone();
    let cfg_bg = cfg_path.clone();
    std::thread::Builder::new()
        .name("ters-industry-server".into())
        .spawn(move || {
            if let Err(e) = boot(&cfg_bg, &live_bg) {
                live_bg.failed(e);
            }
        })
        .map_err(|e| e.to_string())?;

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("TERS Industry Server")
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
            cc.egui_ctx.set_visuals(visuals);
            Ok(Box::new(ServerApp {
                live,
                cerca: String::new(),
                cert_path: String::new(),
                madre_path: String::new(),
                messaggio: String::new(),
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
}

impl eframe::App for ServerApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(500));
        let (phase, rows) = self.live.snapshot();
        egui::CentralPanel::default()
            .frame(
                egui::Frame::NONE
                    .fill(BG)
                    .inner_margin(egui::Margin::same(24)),
            )
            .show(ui, |ui| {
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
                if let Phase::Ready { dati, .. } | Phase::Listening { dati, .. } = &phase {
                    let accessori = std::fs::read_to_string(std::path::Path::new(dati).join("accessori.txt"))
                        .unwrap_or_default();
                    if accessori.contains("telefono=errore") {
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new(
                                "TERS Industry: la pagina del telefono non è partita. Il centralino resta acceso. / The phone page did not start. The server stays on.",
                            )
                            .size(14.0)
                            .color(DANGER),
                        );
                    } else if accessori.contains("telefono=attivo") {
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new("Pagina del telefono: attiva")
                                .size(14.0)
                                .color(MUTED),
                        );
                    }
                }
                if rows.iter().any(|(_, v)| v.contains("non scrivibile")) {
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(
                            "TERS Industry: disco non scrivibile. Nessuna nuova assistenza. Chiusure e blocchi restano. / Disk not writable. No new assistance. Close and block still work.",
                        )
                        .size(14.0)
                        .color(DANGER),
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
                if matches!(phase, Phase::Ready { .. } | Phase::Listening { .. }) {
                    ui.add_space(16.0);
                    self.disegna_it(ui);
                }
            });
    }
}

impl ServerApp {
    fn disegna_it(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Chiavi").size(16.0).color(TEXT).strong());
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Cerca").color(MUTED));
            ui.text_edit_singleline(&mut self.cerca);
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new("Certificato").color(MUTED));
            ui.text_edit_singleline(&mut self.cert_path);
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new("Chiave madre").color(MUTED));
            ui.text_edit_singleline(&mut self.madre_path);
        });
        ui.horizontal(|ui| {
            if ui.button("Aggiungi").clicked() {
                self.messaggio = self.aggiungi();
            }
            if ui.button("Sostituisci").clicked() {
                self.messaggio = self.aggiungi();
            }
        });
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let rows = self.live.elenco(&self.cerca);
        for (ruolo, id, org, blocked) in rows {
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{ruolo} {id} · {org}")).color(TEXT));
                if blocked {
                    ui.label(RichText::new("bloccata").color(DANGER));
                    if ui.button("Sblocca").clicked() {
                        self.messaggio = self.live.sblocca(&id, now);
                    }
                } else if ui.button("Blocca").clicked() {
                    self.messaggio = self.live.blocca(&id, now);
                }
                if ui.button("Rimuovi").clicked() {
                    self.messaggio = self.live.rimuovi(&id, now);
                }
            });
        }
        if !self.messaggio.is_empty() {
            ui.add_space(6.0);
            ui.label(RichText::new(&self.messaggio).size(14.0).color(TEXT));
        }
        ui.add_space(8.0);
        ui.label(RichText::new("Registro").size(16.0).color(TEXT).strong());
        for line in self.live.registro() {
            ui.label(RichText::new(line).size(13.0).color(MUTED));
        }
    }

    fn aggiungi(&self) -> String {
        let bytes = match std::fs::read(&self.cert_path) {
            Ok(b) => b,
            Err(_) => {
                return "TERS Industry: certificato non letto. / TERS Industry: certificate not read."
                    .into();
            }
        };
        let cert = match ters_industry_proto::Certificate::from_bytes(&bytes) {
            Ok(c) => c,
            Err(_) => {
                return "TERS Industry: certificato non valido. / TERS Industry: invalid certificate."
                    .into();
            }
        };
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        self.live
            .aggiungi(cert, std::path::Path::new(&self.madre_path), now)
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
