//! Finestra del centralino: si apre senza argomenti, come cliente e tecnico.
//! Mostra se il server è acceso, l'indirizzo e i conteggi. Chiudere la
//! finestra ferma il centralino.

use crate::config::{self, Config};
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
            .with_inner_size([640.0, 560.0])
            .with_min_inner_size([480.0, 400.0]),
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
            Ok(Box::new(ServerApp { live }))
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

/// Prepara CA di sviluppo, elenco di revoca e cartella dati se mancano.
/// In produzione non crea nulla di laboratorio.
fn prepare_lab(cfg: &Config) -> Result<(), String> {
    let dir = config::exe_dir();
    if let Some(parent) = cfg.dati.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::create_dir_all(&cfg.dati).map_err(|e| format!("{}: {e}", cfg.dati.display()))?;

    if !crea_ca_laboratorio_ammessa(ters_industry_proto::laboratorio_ammesso().is_ok(), cfg)? {
        return Ok(());
    }

    let ca_dir = cfg
        .radice
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| dir.join("ca"));
    if !cfg.radice.is_file() {
        let tool = config::find_ca_tool(&dir).ok_or_else(|| {
            format!(
                "Manca {}. Metti ters-industry-ca-tool.exe nella stessa cartella, oppure crea la CA e riapri.",
                cfg.radice.display()
            )
        })?;
        run_tool(&tool, &["init", "--ca", &ca_dir.to_string_lossy(), "--dev"])?;
    }
    if !cfg.revoche.is_file() {
        let tool = config::find_ca_tool(&dir).ok_or_else(|| {
            format!(
                "Manca {}. Metti ters-industry-ca-tool.exe nella stessa cartella e riapri.",
                cfg.revoche.display()
            )
        })?;
        run_tool(&tool, &["revoca", "--ca", &ca_dir.to_string_lossy()])?;
    }
    Ok(())
}

/// In produzione non si crea una CA di laboratorio. `true` = si può creare.
fn crea_ca_laboratorio_ammessa(laboratorio: bool, cfg: &Config) -> Result<bool, String> {
    if laboratorio {
        return Ok(true);
    }
    if !cfg.radice.is_file() || !cfg.revoche.is_file() {
        return Err(
            "TERS Industry: in produzione la CA di laboratorio non si crea. Servono radice e revoche già firmate. / TERS Industry: production does not create a laboratory CA. Signed root and revocation list are required."
                .into(),
        );
    }
    Ok(false)
}

fn run_tool(tool: &Path, args: &[&str]) -> Result<(), String> {
    let out = std::process::Command::new(tool)
        .args(args)
        .output()
        .map_err(|e| format!("{}: {e}", tool.display()))?;
    if out.status.success() {
        Ok(())
    } else {
        let err = String::from_utf8_lossy(&out.stderr);
        let stdout = String::from_utf8_lossy(&out.stdout);
        Err(format!(
            "{} {}: {}",
            tool.display(),
            args.first().copied().unwrap_or(""),
            if err.trim().is_empty() {
                stdout.trim()
            } else {
                err.trim()
            }
        ))
    }
}

struct ServerApp {
    live: Live,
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
                match &phase {
                    Phase::Starting => {
                        ui.label(RichText::new("Avvio del centralino…").size(18.0).color(TEXT));
                    }
                    Phase::Listening { addr, dati } => {
                        ui.label(
                            RichText::new("Centralino acceso")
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
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn produzione_non_crea_ca_di_laboratorio() {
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
        };
        assert!(crea_ca_laboratorio_ammessa(true, &cfg).unwrap());
        let err = crea_ca_laboratorio_ammessa(false, &cfg).unwrap_err();
        assert!(err.contains("TERS Industry"), "{err}");
        std::fs::write(&cfg.radice, b"x").unwrap();
        std::fs::write(&cfg.revoche, b"x").unwrap();
        assert!(!crea_ca_laboratorio_ammessa(false, &cfg).unwrap());
        cfg.radice = dir.join("ancora-manca.anchor");
        assert!(crea_ca_laboratorio_ammessa(false, &cfg).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
