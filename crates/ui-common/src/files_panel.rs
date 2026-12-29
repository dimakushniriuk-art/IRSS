//! Gestore file a due colonne: cartelle di questo PC e cartella di arrivo
//! dell'altro capo. Resta dentro la cartella di arrivo remota.

use crate::ChatAction;
use crate::link::FilesUi;
use crate::theme;
use egui::RichText;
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
    /// Disegna la finestra e restituisce le azioni.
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
        if files.allowed && self.asked != self.remote {
            self.asked = self.remote.clone();
            actions.push(ChatAction::ListRemote(self.remote.clone()));
        }
        let mut open = self.open;
        egui::Window::new(tx.file_gestore)
            .open(&mut open)
            .default_size([720.0, 420.0])
            .min_size([280.0, 240.0])
            .resizable(true)
            .show(ctx, |ui| {
                crate::theme::modal_body(ui, |ui| {
                    ui.label(
                        RichText::new(format!(
                            "{}: {}",
                            tx.cartella_ricevuti,
                            files.dest.display()
                        ))
                        .small()
                        .weak(),
                    );
                    if ui.button(tx.apri_cartella).clicked() && !files.dest.as_os_str().is_empty() {
                        open_folder(&files.dest);
                    }
                    for e in &files.esiti {
                        let verso = if e.outgoing {
                            tx.file_uscita
                        } else {
                            tx.file_entrata
                        };
                        ui.horizontal_wrapped(|ui| {
                            ui.label(format!(
                                "{} · {verso} · {} · {}",
                                e.name,
                                e.stato.testo(tx),
                                e.path.display()
                            ));
                            if let Some(p) = &e.riprova
                                && ui
                                    .add_enabled(files.allowed, egui::Button::new(tx.riprova))
                                    .clicked()
                            {
                                actions.push(ChatAction::File(p.clone()));
                            }
                        });
                    }
                    if !files.allowed {
                        ui.label(tx.file_trasferimento_negato);
                        return;
                    }
                    if crate::theme::stacked(ui, 560.0) {
                        local_col(ui, tx, &mut self.local, &mut self.local_sel, &mut actions);
                        ui.separator();
                        remote_col(
                            ui,
                            tx,
                            files,
                            &mut self.remote,
                            &mut self.remote_sel,
                            &mut self.asked,
                            &mut actions,
                        );
                    } else {
                        ui.columns(2, |cols| {
                            local_col(
                                &mut cols[0],
                                tx,
                                &mut self.local,
                                &mut self.local_sel,
                                &mut actions,
                            );
                            remote_col(
                                &mut cols[1],
                                tx,
                                files,
                                &mut self.remote,
                                &mut self.remote_sel,
                                &mut self.asked,
                                &mut actions,
                            );
                        });
                    }
                });
            });
        self.open = open;
        actions
    }
}

fn local_col(
    ui: &mut egui::Ui,
    tx: &crate::testi::Testi,
    local: &mut PathBuf,
    sel: &mut Option<String>,
    actions: &mut Vec<ChatAction>,
) {
    ui.label(RichText::new(tx.file_questo_pc).strong());
    ui.label(RichText::new(local.display().to_string()).small().weak());
    ui.horizontal_wrapped(|ui| {
        if ui.button(tx.file_su).clicked()
            && let Some(p) = local.parent()
        {
            *local = p.to_path_buf();
            *sel = None;
        }
        if ui.button(tx.file_casa).clicked() {
            *local = home_dir();
            *sel = None;
        }
    });
    let entries = list_dir(local).unwrap_or_default();
    egui::ScrollArea::vertical()
        .id_salt("locale")
        .max_height(280.0)
        .show(ui, |ui| {
            for e in &entries {
                let label = entry_label(e);
                if ui
                    .selectable_label(sel.as_deref() == Some(&e.name), label)
                    .clicked()
                {
                    *sel = Some(e.name.clone());
                }
                if e.dir
                    && ui
                        .selectable_label(false, crate::testi::f1(tx.file_apri_voce, &e.name))
                        .clicked()
                {
                    local.push(&e.name);
                    *sel = None;
                }
            }
        });
    if ui.button(tx.file_invia_scelto).clicked()
        && let Some(name) = sel.clone()
    {
        actions.push(ChatAction::File(local.join(name)));
    }
}

fn remote_col(
    ui: &mut egui::Ui,
    tx: &crate::testi::Testi,
    files: &FilesUi,
    remote: &mut String,
    sel: &mut Option<String>,
    asked: &mut String,
    actions: &mut Vec<ChatAction>,
) {
    ui.label(RichText::new(tx.file_altro_pc).strong());
    let shown = if remote.is_empty() {
        "/".to_string()
    } else {
        format!("/{remote}")
    };
    ui.label(RichText::new(shown).small().weak());
    ui.horizontal_wrapped(|ui| {
        if ui.button(tx.file_su).clicked() && !remote.is_empty() {
            *remote = remote
                .rsplit_once('/')
                .map(|(p, _)| p.to_string())
                .unwrap_or_default();
            *sel = None;
            *asked = String::new();
        }
        if ui.button(tx.file_aggiorna).clicked() {
            *asked = String::new();
        }
    });
    if let Some(err) = &files.list_error {
        ui.colored_label(theme::DANGER_TEXT(), err);
    }
    let entries = if files.listed_path == *remote {
        files.listed.clone()
    } else {
        Vec::new()
    };
    egui::ScrollArea::vertical()
        .id_salt("remoto")
        .max_height(280.0)
        .show(ui, |ui| {
            for e in &entries {
                let label = entry_label(e);
                if ui
                    .selectable_label(sel.as_deref() == Some(&e.name), label)
                    .clicked()
                {
                    *sel = Some(e.name.clone());
                }
                if e.dir
                    && ui
                        .selectable_label(false, crate::testi::f1(tx.file_apri_voce, &e.name))
                        .clicked()
                {
                    if remote.is_empty() {
                        *remote = e.name.clone();
                    } else {
                        remote.push('/');
                        remote.push_str(&e.name);
                    }
                    *sel = None;
                    *asked = String::new();
                }
            }
        });
    if ui.button(tx.file_prendi_scelto).clicked()
        && let Some(name) = sel.clone()
    {
        let path = if remote.is_empty() {
            name
        } else {
            format!("{remote}/{name}")
        };
        actions.push(ChatAction::Pull(path));
    }
}

fn entry_label(e: &DirEntry) -> String {
    if e.dir {
        format!("[{}]", e.name)
    } else {
        format!("{}  {}", e.name, size_short(e.size))
    }
}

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
