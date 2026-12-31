//! Modulo del rapporto di fine sessione: tre campi brevi e l'esito. Il resto
//! (data, cliente, macchina, tecnico, immagini della chat) lo mette il
//! programma.

use eframe::egui;
use std::path::{Path, PathBuf};
use ters_industry_chat::ReportText;
use ters_industry_ui_common::lingua::t;
use ters_industry_ui_common::{forma, theme};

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
        ui.spacing_mut().item_spacing.y = 8.0;
        let field = |ui: &mut egui::Ui, label: &str, hint: &str, text: &mut String, rows| {
            ui.horizontal_top(|ui| {
                nome(ui, label);
                ui.add(
                    egui::TextEdit::multiline(text)
                        .hint_text(hint)
                        .desired_rows(rows)
                        .desired_width(ui.available_width() - 4.0)
                        .char_limit(ters_industry_chat::MAX_REPORT_FIELD)
                        .background_color(theme::fill())
                        .margin(egui::Margin::symmetric(10, 8)),
                );
            });
        };
        field(
            ui,
            t("Problem"),
            t("What was not working"),
            &mut self.text.problem,
            1,
        );
        field(
            ui,
            t("Cause"),
            t("Why it happened"),
            &mut self.text.cause,
            2,
        );
        field(
            ui,
            t("Solution"),
            t("What you did"),
            &mut self.text.solution,
            2,
        );
        ui.horizontal(|ui| {
            nome(ui, t("Outcome"));
            let voci = [(t("Solved"), ""), (t("Not solved"), "")];
            let attiva = match self.outcome {
                Some(true) => 0,
                Some(false) => 1,
                None => usize::MAX,
            };
            let colore = if self.outcome == Some(false) {
                theme::FERMO
            } else {
                theme::ok()
            };
            if let Some(i) = forma::scelta(ui, &voci, attiva, colore) {
                self.outcome = Some(i == 0);
            }
        });
        if self.outcome.is_none() {
            ui.label(
                egui::RichText::new(t("Choose the outcome to save the report."))
                    .size(12.0)
                    .color(theme::muted()),
            );
        }
    }
}

/// Nome del campo, a sinistra e sempre della stessa larghezza.
fn nome(ui: &mut egui::Ui, testo: &str) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(84.0, 34.0), egui::Sense::hover());
    ui.painter().text(
        r.left_center(),
        egui::Align2::LEFT_CENTER,
        testo,
        forma::medio(14.0),
        theme::muted(),
    );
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
