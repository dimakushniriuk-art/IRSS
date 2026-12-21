//! Vista della sessione sul PC del cliente: chi è collegato, mouse e tastiera
//! del tecnico (bloccati finché il cliente non li abilita), permessi, chat,
//! conferme delle istruzioni critiche, «Termina» e riepilogo finale.

use crate::session::{UserCmd, tech_input_recent};
use eframe::egui;
use egui::RichText;
use irss_proto::Profile;
use irss_ui_common::{ChatAction, ChatLog, ChatWindow, Role, bold, save_pasted_image, theme};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

/// Larghezza della colonna della chat.
const CHAT_WIDTH: f32 = 380.0;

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

/// Scelta del cliente a sessione finita.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndChoice {
    /// Torna al codice di assistenza.
    New,
    /// Chiude il programma.
    Exit,
}

/// Chi assiste e con quali permessi.
#[derive(Debug, Clone)]
pub struct SessionInfo {
    /// Nome verificato del tecnico.
    pub technician: String,
    /// Ruolo o azienda del tecnico (dal certificato).
    pub technician_org: String,
    /// Questa macchina.
    pub machine: String,
    /// Profilo accettato dal cliente.
    pub profile: Profile,
}

/// La vista della sessione.
pub struct SessionView {
    shared: Arc<Mutex<ClientShared>>,
    cmds: mpsc::Sender<UserCmd>,
    chat: ChatWindow,
    info: SessionInfo,
    started: Instant,
    closed_after: Option<Duration>,
    ended: bool,
    pasted: u32,
    /// Richiesta di mouse e tastiera da mostrare in primo piano.
    prompt: bool,
    asks_seen: u32,
    /// Il cliente ha abilitato mouse e tastiera almeno una volta.
    ever_enabled: bool,
    /// Messaggi di fine sessione (registro); `None` mentre si salva.
    pub notes: Option<Vec<String>>,
    /// Offrire «Nuova assistenza» a fine sessione.
    pub offer_new: bool,
}

fn clock(d: Duration) -> String {
    let s = d.as_secs();
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

impl SessionView {
    /// Nuova vista. Se il profilo accettato comprende il controllo, la
    /// richiesta di abilitare mouse e tastiera compare subito.
    pub fn new(
        shared: Arc<Mutex<ClientShared>>,
        cmds: mpsc::Sender<UserCmd>,
        info: SessionInfo,
    ) -> Self {
        let mut chat = ChatWindow::new(Role::Customer, &info.technician);
        chat.open = false;
        SessionView {
            shared,
            cmds,
            chat,
            prompt: info.profile.control,
            info,
            started: Instant::now(),
            closed_after: None,
            ended: false,
            pasted: 0,
            asks_seen: 0,
            ever_enabled: false,
            notes: None,
            offer_new: false,
        }
    }

    fn end(&mut self) {
        if !self.ended {
            self.ended = true;
            let _ = self.cmds.try_send(UserCmd::End);
        }
    }

    fn set_control(&mut self, on: bool) {
        let _ = self.cmds.try_send(UserCmd::Chat(ChatAction::Control(on)));
        self.prompt = false;
    }

    /// Disegna la vista. A sessione chiusa restituisce la scelta del cliente.
    pub fn draw(&mut self, ui: &mut egui::Ui) -> Option<EndChoice> {
        let ctx = ui.ctx().clone();
        let shared_arc = self.shared.clone();
        let Ok(mut shared) = shared_arc.lock() else {
            return None;
        };
        let closed = shared.closed.clone();
        let active = closed.is_none();
        if !active && self.closed_after.is_none() {
            self.closed_after = Some(self.started.elapsed());
            self.prompt = false;
        }
        if ctx.input(|i| i.viewport().close_requested()) {
            // Chiudere la finestra chiude la sessione, senza domande.
            self.end();
        }
        let elapsed = self.closed_after.unwrap_or_else(|| self.started.elapsed());
        if let Some(reason) = &closed {
            let (_, _, files_in, files_out) = shared.log.summary();
            let summary = (shared.log.confirmed_received(), files_in, files_out);
            drop(shared);
            let used = self.ever_enabled;
            return self.summary(ui, reason, elapsed, summary, used);
        }
        let control_on = shared.log.control_enabled();
        self.ever_enabled |= control_on;
        let asks = shared.log.control_requests();
        if asks > self.asks_seen {
            self.asks_seen = asks;
            if !control_on && self.info.profile.control {
                self.prompt = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(
                    egui::UserAttentionType::Critical,
                ));
            }
        }
        // Un clic arrivato mentre il tecnico usa mouse e tastiera potrebbe
        // essere suo: niente conferme e niente consensi in quel momento.
        let locked = control_on && tech_input_recent();
        self.chat.lock_confirm = locked;
        let pending = shared.log.pending_confirmations().len();
        let unread = self.chat.unread(&shared.log);

        egui::Panel::top("barra-cliente")
            .frame(
                egui::Frame::new()
                    .fill(theme::SIDE)
                    .inner_margin(egui::Margin::symmetric(16, 10)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    theme::dot(ui, theme::OK, 5.0);
                    ui.label(bold("Sessione attiva", 15.0).color(theme::OK));
                    ui.label(
                        RichText::new(clock(elapsed))
                            .monospace()
                            .color(theme::MUTED),
                    )
                    .on_hover_text("Durata della sessione");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(theme::danger("Termina").min_size(egui::vec2(110.0, 34.0)))
                            .on_hover_text("Chiude subito la sessione")
                            .clicked()
                        {
                            self.end();
                        }
                        let chat = if unread > 0 && !self.chat.open {
                            RichText::new(format!("Chat ({unread})")).color(theme::ACCENT)
                        } else {
                            RichText::new("Chat")
                        };
                        if ui.selectable_label(self.chat.open, chat).clicked() {
                            self.chat.open = !self.chat.open;
                        }
                    });
                });
            });

        let mut actions = Vec::new();
        if self.chat.open {
            egui::Panel::right("chat-cliente")
                .resizable(false)
                .exact_size(CHAT_WIDTH)
                .frame(
                    egui::Frame::new()
                        .fill(theme::SIDE)
                        .inner_margin(egui::Margin::same(12)),
                )
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(bold("Chat", 16.0));
                        ui.label(
                            RichText::new(format!("con {}", self.info.technician))
                                .small()
                                .color(theme::MUTED),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("Chiudi").clicked() {
                                self.chat.open = false;
                            }
                        });
                    });
                    ui.separator();
                    actions = self.chat.show_in(ui, &mut shared.log, true);
                });
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::BG).inner_margin(egui::Margin::same(24)))
            .show(ui, |ui| {
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                self.who(ui);
                ui.add_space(12.0);
                self.control_card(ui, control_on, locked);
                ui.add_space(12.0);
                self.permissions(ui, control_on);
                if pending > 0 {
                    ui.add_space(12.0);
                    theme::card(theme::DANGER_SOFT, theme::DANGER).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(bold(
                            if pending == 1 {
                                "Hai 1 istruzione da confermare nella chat.".to_string()
                            } else {
                                format!("Hai {pending} istruzioni da confermare nella chat.")
                            },
                            15.0,
                        )
                        .color(theme::DANGER_TEXT));
                        if !self.chat.open && ui.button("Apri la chat").clicked() {
                            self.chat.open = true;
                        }
                    });
                }
                ui.add_space(14.0);
                ui.label(
                    RichText::new(
                        "Togliendo la chiave IRSS la sessione si chiude all'istante. Tutto ciò che accade è nel registro della sessione.",
                    )
                    .small()
                    .color(theme::MUTED),
                );
            });
        });
        drop(shared);

        if self.prompt && active {
            self.consent_modal(&ctx, locked);
        }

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
        // File trascinati nella finestra (la chat li raccoglie anche chiusa).
        for a in actions {
            let _ = self.cmds.try_send(UserCmd::Chat(a));
        }
        ctx.request_repaint_after(Duration::from_millis(200));
        None
    }

    /// Chi è collegato, verificato dal certificato IRSS.
    fn who(&self, ui: &mut egui::Ui) {
        ui.label(theme::kicker("Assistenza remota IRSS", theme::ACCENT));
        ui.label(bold(self.info.technician.clone(), 30.0));
        ui.horizontal(|ui| {
            ui.label(RichText::new(&self.info.technician_org).color(theme::MUTED));
            theme::dot(ui, theme::OK, 4.0);
            ui.label(RichText::new("identità verificata dal certificato IRSS").color(theme::OK))
                .on_hover_text(
                    "Nome e ruolo vengono dal certificato del tecnico, firmato dall'autorità IRSS e controllato da questo PC.",
                );
        });
        ui.label(
            RichText::new(format!(
                "sta assistendo questo PC ({}) e vede il tuo schermo.",
                self.info.machine
            ))
            .color(theme::TEXT),
        );
    }

    /// Scheda grande: mouse e tastiera del tecnico, con il solo pulsante che
    /// li abilita o li blocca.
    fn control_card(&mut self, ui: &mut egui::Ui, on: bool, locked: bool) {
        if !self.info.profile.control {
            theme::card(theme::PANEL, theme::LINE).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(theme::kicker("Mouse e tastiera", theme::MUTED));
                ui.label(bold("Solo visualizzazione", 22.0));
                ui.label(
                    RichText::new(
                        "Il tecnico vede il tuo schermo ma non può usare mouse e tastiera di questo PC.",
                    )
                    .color(theme::MUTED),
                );
            });
            return;
        }
        let (fill, stroke, title) = if on {
            (theme::ACCENT_SOFT, theme::ACCENT, theme::ACCENT)
        } else {
            (theme::PANEL, theme::LINE, theme::MUTED)
        };
        egui::Frame::new()
            .fill(fill)
            .stroke(egui::Stroke::new(if on { 2.0 } else { 1.0 }, stroke))
            .corner_radius(egui::CornerRadius::same(16))
            .inner_margin(egui::Margin::same(18))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(theme::kicker("Mouse e tastiera del tecnico", title));
                if on {
                    ui.label(bold("ABILITATI", 30.0).color(theme::ACCENT));
                    ui.label(format!(
                        "{} può muovere il mouse, cliccare e scrivere su questo PC.",
                        self.info.technician
                    ));
                    ui.add_space(8.0);
                    let r = ui
                        .add(
                            egui::Button::new((
                                egui::Atom::grow(),
                                bold("BLOCCA MOUSE E TASTIERA", 18.0).color(egui::Color32::WHITE),
                                egui::Atom::grow(),
                            ))
                            .fill(theme::DANGER)
                            .corner_radius(egui::CornerRadius::same(12))
                            .min_size(egui::vec2(ui.available_width(), 54.0)),
                        )
                        .on_hover_text("Da questo momento nessun movimento del tecnico arriva al PC");
                    if r.clicked() {
                        self.set_control(false);
                    }
                    if locked {
                        ui.label(
                            RichText::new("Il tecnico sta usando mouse e tastiera adesso.")
                                .small()
                                .color(theme::ACCENT),
                        );
                    }
                } else {
                    ui.label(bold("BLOCCATI", 30.0));
                    ui.label(
                        RichText::new(
                            "Il tecnico vede lo schermo ma non può muovere il mouse né scrivere. Abilitali solo quando serve: potrai bloccarli in ogni momento.",
                        )
                        .color(theme::MUTED),
                    );
                    ui.add_space(8.0);
                    if ui
                        .add(
                            theme::primary("ABILITA MOUSE E TASTIERA", 18.0)
                                .min_size(egui::vec2(ui.available_width(), 54.0)),
                        )
                        .clicked()
                    {
                        self.set_control(true);
                    }
                }
            });
    }

    fn permissions(&self, ui: &mut egui::Ui, control_on: bool) {
        let p = self.info.profile;
        ui.label(theme::kicker("Permessi di questa sessione", theme::MUTED));
        ui.columns(3, |cols| {
            tile(&mut cols[0], "Vedere", "lo schermo", true, theme::OK);
            tile(
                &mut cols[1],
                "Comandare",
                if !p.control {
                    "non concesso"
                } else if control_on {
                    "abilitato ora"
                } else {
                    "bloccato"
                },
                p.control && control_on,
                theme::ACCENT,
            );
            tile(
                &mut cols[2],
                "File",
                if p.files { "concessi" } else { "non concessi" },
                p.files,
                theme::INFO,
            );
        });
    }

    /// Richiesta in primo piano: il tecnico chiede mouse e tastiera.
    fn consent_modal(&mut self, ctx: &egui::Context, locked: bool) {
        let mut choice = None;
        egui::Modal::new(egui::Id::unique("consenso-comando"))
            .frame(
                egui::Frame::new()
                    .fill(theme::PANEL)
                    .stroke(egui::Stroke::new(2.0, theme::ACCENT))
                    .corner_radius(egui::CornerRadius::same(18))
                    .inner_margin(egui::Margin::same(24)),
            )
            .show(ctx, |ui| {
                ui.set_width(480.0);
                ui.label(theme::kicker("Richiesta del tecnico", theme::ACCENT));
                ui.label(bold(
                    format!("{} chiede di usare mouse e tastiera di questo PC.", self.info.technician),
                    22.0,
                ));
                ui.add_space(6.0);
                ui.label(
                    "Potrà muovere il mouse, cliccare e scrivere come se fosse seduto al tuo posto.",
                );
                ui.label(
                    RichText::new(
                        "Puoi bloccarlo in qualunque momento con «Blocca mouse e tastiera», con «Termina» o togliendo la chiave IRSS.",
                    )
                    .color(theme::MUTED),
                );
                ui.add_space(14.0);
                if ui
                    .add_enabled(
                        !locked,
                        theme::primary("ABILITA MOUSE E TASTIERA", 18.0)
                            .min_size(egui::vec2(ui.available_width(), 54.0)),
                    )
                    .clicked()
                {
                    choice = Some(true);
                }
                ui.add_space(4.0);
                if ui
                    .add(
                        egui::Button::new((egui::Atom::grow(), "Non ora", egui::Atom::grow()))
                            .min_size(egui::vec2(ui.available_width(), 40.0)),
                    )
                    .clicked()
                {
                    choice = Some(false);
                }
            });
        match choice {
            Some(true) => self.set_control(true),
            Some(false) => self.prompt = false,
            None => {}
        }
    }

    /// Riepilogo a fine sessione.
    fn summary(
        &mut self,
        ui: &mut egui::Ui,
        reason: &str,
        elapsed: Duration,
        (confirmed, files_in, files_out): (usize, usize, usize),
        control_used: bool,
    ) -> Option<EndChoice> {
        let mut choice = None;
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(theme::BG)
                    .inner_margin(egui::Margin::same(28)),
            )
            .show(ui, |ui| {
                ui.add_space(12.0);
                ui.label(theme::kicker("Sessione terminata", theme::MUTED));
                ui.label(bold("L'assistenza è finita.", 32.0));
                ui.label(RichText::new(reason).color(theme::MUTED));
                ui.add_space(10.0);
                theme::card(theme::PANEL, theme::LINE).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let row = |ui: &mut egui::Ui, k: &str, v: String| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(k).color(theme::MUTED));
                            ui.label(bold(v, 14.5));
                        });
                    };
                    row(
                        ui,
                        "Tecnico",
                        format!("{} ({})", self.info.technician, self.info.technician_org),
                    );
                    row(ui, "Durata", clock(elapsed));
                    row(
                        ui,
                        "Mouse e tastiera",
                        if !self.info.profile.control {
                            "non concessi".into()
                        } else if control_used {
                            "abilitati da te durante la sessione".into()
                        } else {
                            "mai abilitati".into()
                        },
                    );
                    row(ui, "Istruzioni confermate", confirmed.to_string());
                    row(
                        ui,
                        "File",
                        format!("{files_in} ricevuti, {files_out} inviati"),
                    );
                });
                ui.add_space(8.0);
                match &self.notes {
                    None => {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(
                                RichText::new("Salvo il registro della sessione...")
                                    .color(theme::MUTED),
                            );
                        });
                    }
                    Some(n) => {
                        for m in n {
                            ui.label(RichText::new(m).small().color(theme::MUTED));
                        }
                    }
                }
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    if self.offer_new
                        && ui
                            .add_enabled(
                                self.notes.is_some(),
                                theme::primary("NUOVA ASSISTENZA", 17.0)
                                    .min_size(egui::vec2(220.0, 48.0)),
                            )
                            .clicked()
                    {
                        choice = Some(EndChoice::New);
                    }
                    if ui
                        .add_enabled(
                            self.notes.is_some(),
                            egui::Button::new("Chiudi IRSS").min_size(egui::vec2(160.0, 48.0)),
                        )
                        .clicked()
                    {
                        choice = Some(EndChoice::Exit);
                    }
                });
            });
        ui.ctx().request_repaint_after(Duration::from_millis(250));
        choice
    }
}

/// Riquadro di un permesso.
fn tile(ui: &mut egui::Ui, title: &str, sub: &str, on: bool, color: egui::Color32) {
    let (fill, stroke) = if on {
        (theme::PANEL, color)
    } else {
        (theme::PANEL, theme::LINE)
    };
    theme::card(fill, stroke).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            theme::dot(ui, if on { color } else { theme::LINE }, 5.0);
            ui.label(bold(title, 15.0).color(if on { theme::TEXT } else { theme::MUTED }));
        });
        ui.label(RichText::new(sub).small().color(theme::MUTED));
    });
}

/// Finestra della sola sessione (comando `attendi`): la vista dentro una app.
pub struct SessionApp {
    view: SessionView,
}

impl SessionApp {
    /// Nuova finestra.
    pub fn new(view: SessionView) -> Self {
        SessionApp { view }
    }
}

impl eframe::App for SessionApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if self.view.notes.is_none() && self.view.closed_after.is_some() {
            self.view.notes = Some(vec![
                "Il registro di sessione viene salvato alla chiusura della finestra.".into(),
            ]);
        }
        if self.view.draw(ui).is_some() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}
