//! Finestra del cliente durante la sessione: «Sessione attiva», chat libera,
//! conferme delle istruzioni critiche e «Termina».

use crate::session::UserCmd;
use eframe::egui;
use irss_ui_common::{ChatAction, ChatLog, ChatWindow, Role, save_pasted_image};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::mpsc;

/// Stato condiviso tra la sessione e la finestra.
#[derive(Debug, Default)]
pub struct ClientShared {
    /// Chat.
    pub log: ChatLog,
    /// Motivo di chiusura.
    pub closed: Option<String>,
    /// Per ridisegnare la finestra.
    pub ctx: Option<egui::Context>,
}

impl ClientShared {
    /// Chiede un nuovo disegno.
    pub fn repaint(&self) {
        if let Some(c) = &self.ctx {
            c.request_repaint();
        }
    }
}

/// La finestra.
pub struct ClientApp {
    shared: Arc<Mutex<ClientShared>>,
    cmds: mpsc::Sender<UserCmd>,
    chat: ChatWindow,
    technician: String,
    permissions: Vec<&'static str>,
    ended: bool,
    pasted: u32,
}

impl ClientApp {
    /// Nuova finestra.
    pub fn new(
        shared: Arc<Mutex<ClientShared>>,
        cmds: mpsc::Sender<UserCmd>,
        technician: String,
        permissions: Vec<&'static str>,
    ) -> Self {
        ClientApp {
            shared,
            cmds,
            chat: ChatWindow::new(Role::Customer, &technician),
            technician,
            permissions,
            ended: false,
            pasted: 0,
        }
    }

    fn end(&mut self) {
        if !self.ended {
            self.ended = true;
            let _ = self.cmds.try_send(UserCmd::End);
        }
    }
}

impl eframe::App for ClientApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if ctx.input(|i| i.viewport().close_requested()) {
            self.end();
        }
        let shared_arc = self.shared.clone();
        let Ok(mut shared) = shared_arc.lock() else {
            return;
        };
        let closed = shared.closed.clone();
        let pending = shared.log.pending_confirmations().len();

        egui::Panel::top("barra").show(ui, |ui| {
            ui.horizontal(|ui| {
                match &closed {
                    None => ui.label(
                        egui::RichText::new(format!("● Sessione attiva con {}", self.technician))
                            .strong()
                            .color(egui::Color32::from_rgb(0, 140, 60)),
                    ),
                    Some(r) => ui.label(
                        egui::RichText::new(format!("Sessione chiusa: {r}"))
                            .strong()
                            .color(egui::Color32::from_rgb(180, 30, 30)),
                    ),
                };
                self.chat.toggle_button(ui, &shared.log);
                if closed.is_none() && ui.button(egui::RichText::new("Termina").strong()).clicked()
                {
                    self.end();
                }
            });
        });

        egui::CentralPanel::default_margins().show(ui, |ui| {
            ui.heading("Assistenza remota IRSS");
            ui.add_space(8.0);
            if closed.is_none() {
                ui.label(format!("{} ti sta assistendo.", self.technician));
                for p in &self.permissions {
                    ui.label(format!("• {p}"));
                }
                ui.add_space(8.0);
                ui.label("Togliendo la chiave IRSS la sessione si chiude subito.");
                if pending > 0 {
                    ui.add_space(8.0);
                    ui.label(
                        egui::RichText::new(format!(
                            "Hai {pending} istruzioni da confermare nella chat."
                        ))
                        .strong()
                        .color(egui::Color32::from_rgb(200, 40, 40)),
                    );
                    if !self.chat.open && ui.button("Apri la chat").clicked() {
                        self.chat.open = true;
                    }
                }
            } else {
                ui.label("La sessione è finita. Puoi chiudere questa finestra.");
            }
        });

        let actions = self.chat.show(&ctx, &mut shared.log, closed.is_none());
        drop(shared);
        let mut actions = actions;
        if ctx.egui_wants_keyboard_input() {
            for ev in ctx.input(|i| i.events.clone()) {
                if let egui::Event::PasteImage(img) = ev {
                    self.pasted += 1;
                    let dir = std::env::temp_dir().join("irss-incollate");
                    if let Some(p) = save_pasted_image(&img, &dir, self.pasted) {
                        actions.push(ChatAction::File(p));
                    }
                }
            }
        }
        for a in actions {
            let _ = self.cmds.try_send(UserCmd::Chat(a));
        }
        ctx.request_repaint_after(Duration::from_millis(250));
    }
}
