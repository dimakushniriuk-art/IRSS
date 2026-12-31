//! Gestore file a due colonne: cartelle di questo PC e cartella di arrivo
//! dell'altro capo. Resta dentro la cartella di arrivo remota.

use crate::ChatAction;
use crate::lingua::come;
use crate::link::FilesUi;
use crate::{forma, theme};
use egui::{Align2, CornerRadius, FontId, Rect, RichText, Sense, Ui, pos2, vec2};
use std::path::PathBuf;
use ters_industry_files::{DirEntry, list_dir};

/// Finestra del gestore file.
#[derive(Debug)]
pub struct FilesPanel {
    /// Aperta.
    pub open: bool,
    local: PathBuf,
    remote: String,
    local_sel: Option<String>,
    remote_sel: Option<String>,
    asked: String,
}

impl Default for FilesPanel {
    fn default() -> Self {
        FilesPanel {
            open: false,
            local: home_dir(),
            remote: String::new(),
            local_sel: None,
            remote_sel: None,
            asked: String::new(),
        }
    }
}

impl FilesPanel {
    /// Dialogo sopra la sessione.
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        files: &FilesUi,
        tx: &crate::testi::Testi,
    ) -> Vec<ChatAction> {
        let mut actions = Vec::new();
        if !self.open {
            return actions;
        }
        let chiudi = forma::dialogo(ctx, "scambio-file", 860.0, 20, |ui| {
            actions = self.corpo(ui, files, tx);
        });
        if chiudi {
            self.open = false;
        }
        actions
    }

    /// Le due colonne, la coda e i trasferimenti fatti.
    pub fn corpo(
        &mut self,
        ui: &mut Ui,
        files: &FilesUi,
        tx: &crate::testi::Testi,
    ) -> Vec<ChatAction> {
        let mut actions = Vec::new();
        if files.allowed && self.asked != self.remote {
            self.asked = self.remote.clone();
            actions.push(ChatAction::ListRemote(self.remote.clone()));
        }
        ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
        ui.horizontal(|ui| {
            ui.label(crate::bold(tx.file_gestore, 18.0));
            forma::a_destra(ui, 32.0, |ui| {
                let nome = come(tx.lang, "Close");
                if forma::icona(ui, forma::icone::CHIUDI, 32.0, false, nome).clicked() {
                    self.open = false;
                }
            });
        });
        if !files.allowed {
            ui.label(tx.file_trasferimento_negato);
            return actions;
        }
        let stretto = ui.available_width() < 560.0;
        if stretto {
            self.locale(ui, tx, &mut actions);
            ui.add_space(8.0);
            self.remoto(ui, tx, files, &mut actions);
        } else {
            ui.columns(2, |c| {
                self.locale(&mut c[0], tx, &mut actions);
                self.remoto(&mut c[1], tx, files, &mut actions);
            });
        }
        ui.add_space(6.0);
        for e in &files.esiti {
            ui.horizontal(|ui| {
                let verso = if e.outgoing {
                    tx.file_uscita
                } else {
                    tx.file_entrata
                };
                ui.add(egui::Label::new(crate::bold(&e.name, 13.0)).truncate())
                    .on_hover_text(e.path.display().to_string());
                ui.label(
                    RichText::new(format!("{verso} · {}", e.stato.testo(tx)))
                        .size(13.0)
                        .color(theme::muted()),
                );
                if let Some(p) = &e.riprova
                    && ui.add(forma::normale(tx.riprova, 26.0)).clicked()
                {
                    actions.push(ChatAction::File(p.clone()));
                }
            });
        }
        ui.horizontal(|ui| {
            ui.add(
                egui::Label::new(
                    RichText::new(format!(
                        "{}: {}",
                        tx.cartella_ricevuti,
                        files.dest.display()
                    ))
                    .size(12.0)
                    .color(theme::muted()),
                )
                .truncate(),
            );
            if !files.dest.as_os_str().is_empty()
                && ui.add(forma::normale(tx.apri_cartella, 26.0)).clicked()
            {
                open_folder(&files.dest);
            }
        });
        actions
    }

    fn locale(&mut self, ui: &mut Ui, tx: &crate::testi::Testi, actions: &mut Vec<ChatAction>) {
        ui.label(crate::bold(tx.file_questo_pc, 14.0));
        percorso(ui, &self.local.display().to_string());
        ui.horizontal(|ui| {
            if ui.add(forma::normale(tx.file_su, 28.0)).clicked()
                && let Some(p) = self.local.parent()
            {
                self.local = p.to_path_buf();
                self.local_sel = None;
            }
            if ui.add(forma::normale(tx.file_casa, 28.0)).clicked() {
                self.local = home_dir();
                self.local_sel = None;
            }
        });
        let entries = list_dir(&self.local).unwrap_or_default();
        if let Some(cartella) = elenco(ui, "locale", &entries, &mut self.local_sel, tx) {
            self.local.push(cartella);
            self.local_sel = None;
        }
        let scelto = self.local_sel.clone();
        let invia = ui.add_enabled(
            scelto.is_some(),
            forma::primario(tx.file_invia_scelto, 32.0),
        );
        if invia.clicked()
            && let Some(name) = scelto
        {
            actions.push(ChatAction::File(self.local.join(name)));
        }
    }

    fn remoto(
        &mut self,
        ui: &mut Ui,
        tx: &crate::testi::Testi,
        files: &FilesUi,
        actions: &mut Vec<ChatAction>,
    ) {
        ui.label(crate::bold(tx.file_altro_pc, 14.0));
        percorso(ui, &format!("/{}", self.remote));
        ui.horizontal(|ui| {
            if ui.add(forma::normale(tx.file_su, 28.0)).clicked() && !self.remote.is_empty() {
                self.remote = self
                    .remote
                    .rsplit_once('/')
                    .map(|(p, _)| p.to_string())
                    .unwrap_or_default();
                self.remote_sel = None;
                self.asked = String::new();
            }
            if ui.add(forma::normale(tx.file_aggiorna, 28.0)).clicked() {
                self.asked = String::new();
            }
        });
        if let Some(err) = &files.list_error {
            ui.colored_label(theme::danger_text(), err);
        }
        let entries: &[DirEntry] = if files.listed_path == self.remote {
            &files.listed
        } else {
            &[]
        };
        if let Some(cartella) = elenco(ui, "remoto", entries, &mut self.remote_sel, tx) {
            if !self.remote.is_empty() {
                self.remote.push('/');
            }
            self.remote.push_str(&cartella);
            self.remote_sel = None;
            self.asked = String::new();
        }
        let scelto = self.remote_sel.clone();
        let prendi = ui.add_enabled(
            scelto.is_some(),
            forma::primario(tx.file_prendi_scelto, 32.0),
        );
        if prendi.clicked()
            && let Some(name) = scelto
        {
            actions.push(ChatAction::Pull(if self.remote.is_empty() {
                name
            } else {
                format!("{}/{name}", self.remote)
            }));
        }
    }
}

fn percorso(ui: &mut Ui, testo: &str) {
    ui.add(egui::Label::new(RichText::new(testo).size(12.0).color(theme::muted())).truncate());
}

/// Elenco di una cartella: un clic sceglie, due clic (o la freccia) aprono.
/// Restituisce la cartella da aprire.
fn elenco(
    ui: &mut Ui,
    id: &str,
    voci: &[DirEntry],
    scelta: &mut Option<String>,
    tx: &crate::testi::Testi,
) -> Option<String> {
    let mut apri = None;
    let alto = (ui.ctx().content_rect().height() - 380.0).clamp(140.0, 300.0);
    egui::Frame::new()
        .fill(theme::fill())
        .corner_radius(CornerRadius::same(12))
        .inner_margin(egui::Margin::same(4))
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt(id)
                .auto_shrink([false, false])
                .max_height(alto)
                .min_scrolled_height(alto)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for e in voci {
                        let (r, resp) = ui
                            .allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::click());
                        if !ui.is_rect_visible(r) {
                            continue;
                        }
                        let on = scelta.as_deref() == Some(&e.name);
                        let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
                        if on || resp.hovered() || resp.has_focus() {
                            let c = if on { theme::accent() } else { theme::fill2() };
                            p.rect_filled(r, CornerRadius::same(8), c);
                        }
                        let c = if on {
                            egui::Color32::WHITE
                        } else {
                            theme::text()
                        };
                        let y = r.center().y;
                        let icona = if e.dir { CARTELLA } else { FOGLIO };
                        forma::dipingi(
                            &p,
                            Rect::from_center_size(pos2(r.left() + 16.0, y), vec2(16.0, 16.0)),
                            icona,
                            c,
                            1.6,
                        );
                        p.text(
                            pos2(r.left() + 32.0, y),
                            Align2::LEFT_CENTER,
                            &e.name,
                            FontId::proportional(14.0),
                            c,
                        );
                        if e.dir {
                            let q =
                                Rect::from_center_size(pos2(r.right() - 16.0, y), vec2(28.0, 28.0));
                            forma::dipingi(&p, q.shrink(8.0), forma::icone::DESTRA, c, 2.0);
                            let freccia = resp
                                .interact_pointer_pos()
                                .is_some_and(|m| q.contains(m) && resp.clicked());
                            if freccia || resp.double_clicked() {
                                apri = Some(e.name.clone());
                            }
                        } else {
                            let s = size_short(e.size);
                            let g = p.layout_no_wrap(s, FontId::proportional(12.0), c);
                            let q = Align2::RIGHT_CENTER
                                .anchor_size(pos2(r.right() - 10.0, y), g.size());
                            let fondo = if on {
                                theme::accent()
                            } else if resp.hovered() {
                                theme::fill2()
                            } else {
                                theme::fill()
                            };
                            p.rect_filled(q.expand(4.0), 0.0, fondo);
                            p.galley(q.min, g, c);
                        }
                        let nome = if e.dir {
                            crate::testi::f1(tx.file_apri_voce, &e.name)
                        } else {
                            e.name.clone()
                        };
                        crate::art::accessibile(ui, &resp, &nome);
                        if resp.clicked() {
                            *scelta = Some(e.name.clone());
                        }
                    }
                });
        });
    apri
}

const CARTELLA: &str = "M3 6h6l2 2h10v11H3Z";
const FOGLIO: &str = "M6 3h8l4 4v14H6ZM14 3v4h4";

fn size_short(b: u64) -> String {
    if b >= 1 << 20 {
        format!("{:.1} MB", b as f64 / f64::from(1 << 20))
    } else if b >= 1 << 10 {
        format!("{:.0} KB", b as f64 / 1024.0)
    } else {
        format!("{b} B")
    }
}

fn open_folder(path: &std::path::Path) {
    #[cfg(windows)]
    let cmd = "explorer";
    #[cfg(not(windows))]
    let cmd = "xdg-open";
    let _ = std::process::Command::new(cmd).arg(path).spawn();
}

fn home_dir() -> PathBuf {
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .unwrap_or_else(|| ".".into());
    PathBuf::from(home)
}
