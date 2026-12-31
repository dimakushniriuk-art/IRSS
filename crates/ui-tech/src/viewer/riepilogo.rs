//! Fine dell'assistenza: conferma con il rapporto e riepilogo.

use super::{EndChoice, Viewer, clock};
use crate::rapporto::open_folder;
use eframe::egui;
use egui::{CornerRadius, Margin, RichText, vec2};
use std::time::Duration;
use ters_industry_ui_common::forma;
use ters_industry_ui_common::lingua::{t, tm};
use ters_industry_ui_common::scena::{self, Anello};
use ters_industry_ui_common::{bold, theme};

impl Viewer {
    /// «Terminare l'assistenza?», con il rapporto già pronto da compilare.
    pub(super) fn conferma_fine(&mut self, ctx: &egui::Context) {
        if !self.confirm_end {
            return;
        }
        self.report.prefill(self.link.first_peer_message());
        let mut close = false;
        let esc = forma::dialogo(ctx, "conferma-termina", 560.0, 22, |ui| {
            ui.label(bold(t("End the support?"), 18.0));
            ui.label(
                RichText::new(t(
                    "The screen closes at once for everyone. To come back you need a new code and a new consent.",
                ))
                .color(theme::muted()),
            );
            ui.add_space(10.0);
            self.report.fields(ui);
            ui.label(
                RichText::new(t("The PDF also reaches the customer, in their language."))
                    .size(12.0)
                    .color(theme::muted()),
            );
            if let Some(Err(e)) = &self.report.saved {
                ui.label(
                    RichText::new(tm(&format!(
                        "Report not saved: {e}. The session is still open: try again or end without report."
                    )))
                    .color(theme::danger_text()),
                );
            }
            ui.add_space(12.0);
            forma::a_destra(ui, 32.0, |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let salva = ui
                    .add_enabled(
                        self.report.outcome.is_some(),
                        forma::primario(t("Save report and end"), 36.0),
                    )
                    .on_disabled_hover_text(t("Choose the outcome to save the report."));
                if salva.clicked() {
                    self.release_all();
                    close = self.end_with_report();
                }
                if ui
                    .add(forma::rosso(t("End without report"), 36.0))
                    .on_hover_text(t(
                        "You can still save the report from the summary, on your PC only.",
                    ))
                    .clicked()
                {
                    close = true;
                    self.release_all();
                    self.end();
                }
                if ui.add(forma::normale(t("Cancel"), 36.0)).clicked() {
                    self.confirm_end = false;
                }
            });
        });
        if close || esc {
            self.confirm_end = false;
        }
    }

    /// Riepilogo a sinistra, rapporto a destra.
    pub(super) fn summary(
        &mut self,
        ui: &mut egui::Ui,
        reason: &str,
        elapsed: Duration,
        files_in: usize,
        files_out: usize,
    ) -> Option<EndChoice> {
        let mut choice = None;
        super::super::app::testata(ui, |_| {});
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::bg()))
            .show(ui, |ui| {
                theme::page(ui, |ui| {
                    let k = forma::entrata(ui.ctx(), egui::Id::unique("riepilogo"), 0.4);
                    ui.multiply_opacity(k);
                    let largo = (ui.available_width() - 32.0).min(880.0);
                    let stretto = largo < 700.0;
                    ui.add_space(
                        ((ui.available_height() - 470.0) * 0.4).max(16.0) + 26.0 * (1.0 - k),
                    );
                    ui.vertical_centered(|ui| {
                        forma::foglio(0).show(ui, |ui| {
                            ui.set_width(largo);
                            let sinistra = |ui: &mut egui::Ui, v: &mut Self| {
                                v.riassunto(ui, reason, elapsed, files_in + files_out);
                            };
                            if stretto {
                                sinistra(ui, self);
                                choice = self.modulo(ui);
                            } else {
                                ui.horizontal_top(|ui| {
                                    ui.spacing_mut().item_spacing.x = 0.0;
                                    ui.vertical(|ui| {
                                        ui.set_width(310.0);
                                        sinistra(ui, self);
                                    });
                                    ui.vertical(|ui| {
                                        ui.set_width(largo - 310.0);
                                        choice = self.modulo(ui);
                                    });
                                });
                            }
                        });
                    });
                    ui.add_space(24.0);
                });
            });
        ui.ctx().request_repaint_after(Duration::from_millis(250));
        choice
    }

    fn riassunto(&mut self, ui: &mut egui::Ui, reason: &str, elapsed: Duration, file: usize) {
        egui::Frame::new()
            .inner_margin(Margin::same(24))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let (r, _) = ui.allocate_exact_size(vec2(84.0, 52.0), egui::Sense::hover());
                scena::anello(
                    ui,
                    r.expand2(vec2(8.0, 4.0)),
                    "rapporto",
                    Anello {
                        distanza: 0.34,
                        ampiezza: 0.9,
                        via: 0.0,
                    },
                );
                ui.label(bold(t("Support finished"), 20.0));
                ui.label(RichText::new(t("Nobody is connected any more.")).color(theme::ok_text()));
                ui.add_space(8.0);
                let g = self.info.granted;
                let permessi = match (self.info.complete, g.control, g.files) {
                    (true, ..) => t("Full access"),
                    (_, true, true) => t("Control and files"),
                    (_, true, false) => t("Control"),
                    (_, false, true) => t("View and files"),
                    _ => t("View only"),
                };
                for (a, b) in [
                    (t("Customer"), self.info.customer.clone()),
                    (t("Machine"), self.info.machine.clone()),
                    (t("Duration"), clock(elapsed)),
                    (t("Permissions"), permessi.to_owned()),
                    (t("Files"), file.to_string()),
                    (
                        t("Recording file"),
                        if self.record_saved {
                            t("Saved").to_owned()
                        } else {
                            t("None").to_owned()
                        },
                    ),
                    (t("Reason"), tm(reason)),
                ] {
                    ui.horizontal_top(|ui| {
                        ui.label(RichText::new(a).color(theme::muted()));
                        forma::a_destra(ui, 20.0, |ui| {
                            ui.add(egui::Label::new(b).wrap().halign(egui::Align::RIGHT));
                        });
                    });
                }
                ui.add_space(8.0);
                match &self.notes {
                    None => {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(
                                RichText::new(t("Signing, encrypting and delivering the log..."))
                                    .size(12.0),
                            );
                        });
                    }
                    Some(n) => {
                        for riga in n {
                            ui.label(RichText::new(tm(riga)).size(12.0).color(theme::muted()));
                        }
                    }
                }
            });
    }

    fn modulo(&mut self, ui: &mut egui::Ui) -> Option<EndChoice> {
        let mut choice = None;
        egui::Frame::new()
            .fill(theme::bg_deep())
            .corner_radius(CornerRadius {
                nw: 0,
                ne: 20,
                sw: 0,
                se: 20,
            })
            .inner_margin(Margin::same(24))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(bold(t("Report"), 20.0));
                let salvato = matches!(self.report.saved, Some(Ok(_)));
                if let Some(Ok(path)) = &self.report.saved {
                    let path = path.clone();
                    ui.label(RichText::new(t("PDF report saved")).color(theme::ok_text()));
                    ui.label(
                        RichText::new(path.display().to_string())
                            .size(12.0)
                            .color(theme::muted()),
                    );
                    ui.label(RichText::new(if self.report.sent {
                        t("Also sent to the customer. Delivery is not confirmed.")
                    } else {
                        t("On this PC only: not sent to the customer.")
                    }));
                    if ui.add(forma::normale(t("Open folder"), 32.0)).clicked() {
                        open_folder(&path);
                    }
                } else {
                    if let Some(Err(e)) = &self.report.saved {
                        ui.label(
                            RichText::new(tm(&format!("Report not saved: {e}")))
                                .color(theme::danger_text()),
                        );
                    }
                    self.report.prefill(self.link.first_peer_message());
                    self.report.fields(ui);
                    ui.label(
                        RichText::new(t(
                            "The session is closed: the report is saved on your PC only.",
                        ))
                        .size(12.0)
                        .color(theme::muted()),
                    );
                }
                ui.add_space(14.0);
                let pronto = self.notes.is_some();
                forma::a_destra(ui, 32.0, |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if !salvato
                        && ui
                            .add_enabled(
                                self.report.outcome.is_some(),
                                forma::primario(t("Save report"), 32.0),
                            )
                            .clicked()
                        && let Some(text) = self.report.ready()
                    {
                        self.report.saved = Some(self.link.save_report(&text));
                    }
                    if self.offer_new
                        && ui
                            .add_enabled(
                                pronto,
                                if salvato {
                                    forma::primario(t("New support"), 32.0)
                                } else {
                                    forma::normale(t("New support"), 32.0)
                                },
                            )
                            .clicked()
                    {
                        choice = Some(EndChoice::New);
                    }
                    if ui
                        .add_enabled(pronto, forma::normale(t("Exit"), 32.0))
                        .clicked()
                    {
                        choice = Some(EndChoice::Exit);
                    }
                    if ui.add(forma::normale(t("Review the chat"), 32.0)).clicked() {
                        self.show_summary = false;
                        self.chat.open = true;
                    }
                });
            });
        choice
    }
}
