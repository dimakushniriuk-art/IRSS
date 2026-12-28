//! Modulo del rapporto di fine sessione: tre campi brevi e l'esito. Il resto
//! (data, cliente, macchina, tecnico, immagini della chat) lo mette il
//! programma.

use eframe::egui;
use std::path::{Path, PathBuf};
use ters_industry_chat::ReportText;
use ters_industry_ui_common::theme;

/// Testi del rapporto mentre il tecnico li scrive.
#[derive(Debug, Clone)]
pub struct ReportForm {
    /// Testi e esito.
    pub text: ReportText,
    /// Il problema è già stato proposto dal primo messaggio del cliente.
    pub prefilled: bool,
    /// Esito del salvataggio sul PC del tecnico.
    pub saved: Option<Result<PathBuf, String>>,
}

impl Default for ReportForm {
    fn default() -> Self {
        ReportForm {
            text: ReportText {
                solved: true,
                ..ReportText::default()
            },
            prefilled: false,
            saved: None,
        }
    }
}

impl ReportForm {
    /// Propone come problema il primo messaggio del cliente (una volta sola,
    /// e solo se il tecnico non ha già scritto qualcosa).
    pub fn prefill(&mut self, first: Option<String>) {
        if self.prefilled {
            return;
        }
        self.prefilled = true;
        if self.text.problem.is_empty()
            && let Some(f) = first
        {
            self.text.problem = f
                .chars()
                .take(ters_industry_chat::MAX_REPORT_FIELD)
                .collect();
        }
    }

    /// Disegna i campi del modulo.
    pub fn fields(&mut self, ui: &mut egui::Ui) {
        let w = ui.available_width();
        let field = |ui: &mut egui::Ui, label: &str, hint: &str, text: &mut String, rows| {
            ui.label(theme::kicker(label, theme::MUTED()));
            ui.add(
                egui::TextEdit::multiline(text)
                    .hint_text(hint)
                    .desired_rows(rows)
                    .desired_width(w)
                    .char_limit(ters_industry_chat::MAX_REPORT_FIELD)
                    .margin(egui::Margin::symmetric(10, 8)),
            );
            ui.add_space(6.0);
        };
        field(
            ui,
            "PROBLEM",
            "What was not working",
            &mut self.text.problem,
            1,
        );
        field(ui, "CAUSE", "Why it happened", &mut self.text.cause, 2);
        field(ui, "SOLUTION", "What you did", &mut self.text.solution, 2);
        ui.horizontal(|ui| {
            ui.label(theme::kicker("OUTCOME", theme::MUTED()));
            ui.add_space(8.0);
            let pill = |ui: &mut egui::Ui, on: bool, text: &str, color: egui::Color32| {
                let (fill, fg) = if on {
                    (color, egui::Color32::WHITE)
                } else {
                    (theme::PANEL(), theme::TEXT())
                };
                ui.add(
                    egui::Button::new(ters_industry_ui_common::bold(text, 13.5).color(fg))
                        .fill(fill)
                        .stroke(egui::Stroke::new(
                            1.5,
                            if on { color } else { theme::LINE() },
                        ))
                        .corner_radius(egui::CornerRadius::same(14))
                        .min_size(egui::vec2(110.0, 32.0)),
                )
                .clicked()
            };
            if pill(ui, self.text.solved, "Solved", theme::OK()) {
                self.text.solved = true;
            }
            if pill(ui, !self.text.solved, "Not solved", theme::ACCENT()) {
                self.text.solved = false;
            }
        });
    }
}

/// Apre la cartella del file nel gestore dei file.
pub fn open_folder(path: &Path) {
    let dir = path.parent().unwrap_or(path);
    let program = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let _ = std::process::Command::new(program).arg(dir).spawn();
}
