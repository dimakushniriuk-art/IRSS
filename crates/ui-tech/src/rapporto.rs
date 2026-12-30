//! Modulo del rapporto di fine sessione: tre campi brevi e l'esito. Il resto
//! (data, cliente, macchina, tecnico, immagini della chat) lo mette il
//! programma.

use eframe::egui;
use std::path::{Path, PathBuf};
use ters_industry_chat::ReportText;
use ters_industry_ui_common::lingua::t;
use ters_industry_ui_common::theme;

/// Testi del rapporto mentre il tecnico li scrive.
#[derive(Debug, Clone, Default)]
pub struct ReportForm {
    /// Testi del rapporto.
    pub text: ReportText,
    /// Risolto o no: lo sceglie il tecnico, niente è già scelto.
    pub outcome: Option<bool>,
    /// Il rapporto è partito verso il PC del cliente.
    pub sent: bool,
    /// Il problema è già stato proposto dal primo messaggio del cliente.
    pub prefilled: bool,
    /// Esito del salvataggio sul PC del tecnico.
    pub saved: Option<Result<PathBuf, String>>,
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

    /// Il rapporto completo, oppure niente finché manca l'esito.
    pub fn ready(&self) -> Option<ReportText> {
        let solved = self.outcome?;
        Some(ReportText {
            solved,
            ..self.text.clone()
        })
    }

    /// Vero se il tecnico ha scritto o scelto qualcosa che non è salvato. Il
    /// problema proposto dalla chat da solo non conta.
    pub fn pending(&self) -> bool {
        !matches!(self.saved, Some(Ok(_)))
            && (self.outcome.is_some()
                || !self.text.cause.trim().is_empty()
                || !self.text.solution.trim().is_empty())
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
            t("PROBLEM"),
            t("What was not working"),
            &mut self.text.problem,
            1,
        );
        field(
            ui,
            t("CAUSE"),
            t("Why it happened"),
            &mut self.text.cause,
            2,
        );
        field(
            ui,
            t("SOLUTION"),
            t("What you did"),
            &mut self.text.solution,
            2,
        );
        ui.horizontal(|ui| {
            ui.label(theme::kicker(t("OUTCOME"), theme::MUTED()));
            ui.add_space(8.0);
            let pill = |ui: &mut egui::Ui, on: bool, text: &str, color: egui::Color32| {
                let (fill, fg) = if on {
                    (color, theme::on_fill(color))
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
            if pill(ui, self.outcome == Some(true), t("Solved"), theme::OK()) {
                self.outcome = Some(true);
            }
            if pill(
                ui,
                self.outcome == Some(false),
                t("Not solved"),
                theme::ACCENT(),
            ) {
                self.outcome = Some(false);
            }
        });
        if self.outcome.is_none() {
            ui.label(
                egui::RichText::new(t("Choose the outcome to save the report."))
                    .small()
                    .color(theme::MUTED()),
            );
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn l_esito_lo_sceglie_il_tecnico() {
        let mut f = ReportForm::default();
        f.prefill(Some("Il mandrino non parte".into()));
        assert!(f.ready().is_none(), "nessun esito già scelto");
        assert!(
            !f.pending(),
            "la proposta dalla chat non è un rapporto scritto"
        );
        f.outcome = Some(false);
        let r = f.ready();
        assert!(r.is_some_and(|r| !r.solved && r.problem == "Il mandrino non parte"));
    }

    #[test]
    fn un_rapporto_scritto_non_si_perde_in_silenzio() {
        let mut f = ReportForm::default();
        f.text.solution = "Cambiato il sensore".into();
        assert!(f.pending());
        f.saved = Some(Err("disco pieno".into()));
        assert!(f.pending(), "salvataggio fallito: resta da salvare");
        f.saved = Some(Ok(PathBuf::from("rapporto.pdf")));
        assert!(!f.pending());
    }
}
