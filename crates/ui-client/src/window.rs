//! Vista della sessione sul PC del cliente: chi è collegato, mouse e tastiera
//! del tecnico (accesi se il consenso li ha concessi), permessi, chat,
//! «Termina» e riepilogo finale.

use crate::session::{UserCmd, tech_input_recent};
use eframe::egui;
use egui::RichText;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ters_industry_proto::Profile;
use ters_industry_ui_common::art::{self, Icon};
use ters_industry_ui_common::party::PartyClick;
use ters_industry_ui_common::testi::{self, Testi, f1, f2};
use ters_industry_ui_common::{
    ChatAction, ChatLog, ChatWindow, PhoneStatus, Role, bold, save_pasted_image, theme,
};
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
    /// Stato dei file della sessione.
    pub files: Arc<Mutex<ters_industry_ui_common::FilesUi>>,
    /// Partecipanti della sessione condivisa.
    pub party: Option<ters_industry_proto::PartyView>,
    /// Richiesta di un collega in attesa di «Accetta».
    pub pending: Option<ters_industry_proto::PendingView>,
    /// Risposta all'invito, con la richiesta che il cliente aveva davanti.
    pub invite_answer: Option<(ters_industry_proto::PendingView, bool)>,
    /// Azioni dell'operatore sulla barra, nell'ordine in cui sono state premute.
    pub party_clicks: Vec<PartyClick>,
    /// Canali dei tecnici invitati.
    pub hub: Option<crate::session::GuestHub>,
    /// Comandi di sessione applicati (video, privacy, mouse locale, file).
    pub session: ters_industry_screen::SessionWant,
    /// Ultimo tecnico sul puntatore: nome e posizione 0..=65535.
    pub actor: Option<(String, u16, u16)>,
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
    /// Chi ha il comando adesso.
    commander: String,
    /// Il cliente ha avuto mouse e tastiera accesi almeno una volta.
    ever_enabled: bool,
    /// Messaggi di fine sessione (registro); `None` mentre si salva.
    pub notes: Option<Vec<String>>,
    /// Offrire «Nuova assistenza» a fine sessione.
    pub offer_new: bool,
    /// Testi nella lingua del cliente.
    t: &'static Testi,
    /// QR del cellulare già disegnato (indirizzo, immagine).
    phone_qr: Option<(String, egui::TextureHandle)>,
    /// Schermo di privacy già applicato alla finestra.
    privacy_on: bool,
    /// La barra di sessione è stata disegnata e non è coperta né ridotta a icona.
    bar_shown: bool,
    /// Errore di «Ferma» verso il servizio, se c'è.
    ferma_errore: Option<String>,
    /// Nomi già visti nella stanza. Il primo elenco non è un nuovo ingresso.
    seen_party: Vec<String>,
    /// Avviso del tecnico appena entrato: nome, azienda, presenti.
    join_notice: Option<(String, String, usize)>,
    /// Esiti delle rimozioni, ciascuno con il proprio numero.
    party_notes: Vec<String>,
    party_op: u32,
    /// Persone già tolte su questo PC, anche se il centralino non ha ancora risposto.
    kicked: Vec<String>,
    /// File in attesa di conferma: percorso, nome, dimensione.
    pending_files: Vec<(std::path::PathBuf, String, u64)>,
    /// Avviso se un file è arrivato senza permesso.
    file_notice: Option<String>,
    /// Azione non partita, da riprovare.
    unsent: Option<ChatAction>,
    /// Dati ancora aperti quando la sessione è finita.
    sospesi: Option<Sospesi>,
    /// Il cliente ha revocato i file.
    files_revoked: bool,
    /// Percorso appena confermato, da inviare senza una seconda domanda.
    send_now: Option<std::path::PathBuf>,
}

/// Scelta nella scheda del cellulare.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PhoneUi {
    Ask,
    Hide,
    Revoke,
    Stop,
}

/// Ciò che non era finito quando la sessione si è chiusa.
struct Sospesi {
    files: Vec<String>,
    istruzioni: usize,
    incoming: Option<String>,
    queued: Vec<String>,
}

fn session_bar_id() -> egui::ViewportId {
    egui::ViewportId::from_hash_of("ters-customer-bar")
}

/// REC vale solo se la barra è stata disegnata e non è ridotta né coperta.
fn rec_bar_shown(drawn: bool, minimized: Option<bool>, occluded: Option<bool>) -> bool {
    drawn && minimized != Some(true) && occluded != Some(true)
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
    /// Nuova vista. Mouse e tastiera sono già quelli del consenso.
    pub fn new(
        shared: Arc<Mutex<ClientShared>>,
        cmds: mpsc::Sender<UserCmd>,
        info: SessionInfo,
        lang: &str,
    ) -> Self {
        let chat = ChatWindow::new(Role::Customer, &info.technician).with_lang(lang);
        theme::set_cliente(true);
        SessionView {
            shared,
            cmds,
            chat,
            commander: info.technician.clone(),
            info,
            started: Instant::now(),
            closed_after: None,
            ended: false,
            ever_enabled: false,
            notes: None,
            offer_new: false,
            t: testi::ui(lang),
            phone_qr: None,
            privacy_on: false,
            bar_shown: false,
            ferma_errore: None,
            seen_party: Vec::new(),
            join_notice: None,
            party_notes: Vec::new(),
            party_op: 0,
            kicked: Vec::new(),
            pending_files: Vec::new(),
            file_notice: None,
            unsent: None,
            files_revoked: false,
            send_now: None,
            sospesi: None,
        }
    }

    /// Riga arrivata dal tubo chat del servizio.
    pub(crate) fn push_chat(&self, text: String) {
        if let Ok(mut s) = self.shared.lock() {
            s.log.push(ters_industry_ui_common::Line::Peer(text));
            s.repaint();
        }
    }

    /// Errore di Ferma visibile in sessione.
    pub(crate) fn mostra_ferma_errore(&mut self, e: String) {
        self.ferma_errore = Some(e);
    }

    /// End chiesto da combinazione o chiusura, fuori dal disegno.
    pub(crate) fn chiudi_da_fuori(&mut self) {
        self.end();
    }

    /// Fine sessione visibile nella finestra.
    pub(crate) fn mostra_chiusura(&mut self, motivo: String) {
        if let Ok(mut s) = self.shared.lock() {
            s.closed = Some(motivo);
            s.repaint();
        }
        if self.notes.is_none() {
            self.notes = Some(Vec::new());
        }
    }

    fn end(&mut self) {
        // Percorso proprio: non dipende dalla coda della chat. Un secondo clic riprova.
        ters_industry_input::request_operator_stop();
        if let Err(e) = crate::servizio::ferma_se_pronto() {
            self.ferma_errore = Some(e);
        }
        let _ = self.cmds.try_send(UserCmd::End);
        self.ended = true;
    }

    fn local_end(hit: &egui::Response) -> bool {
        ters_industry_input::local_activation(
            hit.clicked(),
            hit.clicked_by(egui::PointerButton::Primary),
        )
    }

    fn publish_end(ui: &egui::Ui, rect: egui::Rect) {
        let ctx = ui.ctx();
        let ppp = ctx.pixels_per_point();
        let origin = ctx
            .input(|i| i.viewport().inner_rect)
            .map(|r| r.min)
            .unwrap_or(egui::Pos2::ZERO);
        let x0 = ((origin.x + rect.min.x) * ppp).round() as i32;
        let y0 = ((origin.y + rect.min.y) * ppp).round() as i32;
        let x1 = ((origin.x + rect.max.x) * ppp).round() as i32;
        let y1 = ((origin.y + rect.max.y) * ppp).round() as i32;
        ters_industry_input::set_end_rect(x0, y0, x1, y1);
    }

    fn publish_phone(ui: &egui::Ui, rect: egui::Rect) {
        let ctx = ui.ctx();
        let ppp = ctx.pixels_per_point();
        let origin = ctx
            .input(|i| i.viewport().inner_rect)
            .map(|r| r.min)
            .unwrap_or(egui::Pos2::ZERO);
        let x0 = ((origin.x + rect.min.x) * ppp).round() as i32;
        let y0 = ((origin.y + rect.min.y) * ppp).round() as i32;
        let x1 = ((origin.x + rect.max.x) * ppp).round() as i32;
        let y1 = ((origin.y + rect.max.y) * ppp).round() as i32;
        ters_industry_input::set_phone_rect(x0, y0, x1, y1);
    }

    fn set_control(&mut self, on: bool) {
        if on {
            crate::session::clear_customer_block();
        } else {
            crate::session::request_customer_block();
        }
        let _ = self.cmds.try_send(UserCmd::Chat(ChatAction::Control(on)));
    }

    /// Schermo nero chiesto dal tecnico. «End» resta visibile e raggiungibile.
    fn privacy_screen(&mut self, ui: &mut egui::Ui) -> Option<EndChoice> {
        let rect = ui.max_rect();
        ui.painter().rect_filled(rect, 0.0, egui::Color32::BLACK);
        ui.painter().text(
            rect.center_top() + egui::vec2(0.0, 36.0),
            egui::Align2::CENTER_TOP,
            &self.info.technician,
            egui::FontId::proportional(22.0),
            egui::Color32::WHITE,
        );
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            self.t.privacy_titolo,
            egui::FontId::proportional(28.0),
            egui::Color32::WHITE,
        );
        ui.painter().text(
            rect.center_bottom() - egui::vec2(0.0, 112.0),
            egui::Align2::CENTER_BOTTOM,
            self.t.stop_combinazione,
            egui::FontId::proportional(16.0),
            egui::Color32::WHITE,
        );
        self.paint_rec(ui, rect);
        let end = egui::Rect::from_center_size(
            rect.center_bottom() - egui::vec2(0.0, 56.0),
            egui::vec2(200.0, 48.0),
        );
        let hit = ui.put(end, theme::danger(self.t.termina_assistenza));
        if Self::local_end(&hit) {
            self.end();
        }
        ui.ctx().request_repaint_after(Duration::from_millis(250));
        None
    }

    /// Barra di sessione: sempre sopra, spostabile, non riducibile a icona.
    fn show_session_bar(&mut self, ctx: &egui::Context, recording: bool, commands_on: bool) {
        let id = session_bar_id();
        let tech = self.info.technician.clone();
        let mut drawn = false;
        let mut end_hit = false;
        ctx.show_viewport_immediate(
            id,
            egui::ViewportBuilder::default()
                .with_title("TERS Industry Client")
                .with_inner_size([760.0, 72.0])
                .with_min_inner_size([640.0, 64.0])
                .with_resizable(false)
                .with_minimize_button(false)
                .with_maximize_button(false)
                .with_close_button(false)
                .with_always_on_top()
                .with_decorations(true),
            |ui, _class| {
                if ui.input(|i| i.viewport().minimized) == Some(true) {
                    ui.ctx()
                        .send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                }
                if ui.input(|i| i.viewport().close_requested()) {
                    ui.ctx()
                        .send_viewport_cmd(egui::ViewportCommand::CancelClose);
                }
                egui::CentralPanel::default()
                    .frame(
                        egui::Frame::new()
                            .fill(theme::SIDE())
                            .inner_margin(egui::Margin::symmetric(12, 8)),
                    )
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(bold(tech.clone(), 15.0));
                            if recording {
                                ui.label(RichText::new("REC").strong().color(theme::DANGER()))
                                    .on_hover_text(self.t.rec_aiuto);
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let end = ui.add(
                                        theme::danger(self.t.termina_assistenza)
                                            .min_size(egui::vec2(168.0, 48.0)),
                                    );
                                    theme::focus_ring(ui, &end);
                                    Self::publish_end(ui, end.rect);
                                    if Self::local_end(&end) {
                                        end_hit = true;
                                    }
                                    if commands_on {
                                        let block = ui.add(
                                            egui::Button::new(self.t.blocca_comandi)
                                                .min_size(egui::vec2(148.0, 48.0)),
                                        );
                                        theme::focus_ring(ui, &block);
                                        if block.clicked() {
                                            self.set_control(false);
                                        }
                                    }
                                },
                            );
                        });
                    });
                drawn = true;
            },
        );
        if end_hit {
            self.end();
        }
        let (minimized, occluded) = ctx.input(|i| {
            i.raw
                .viewports
                .get(&id)
                .map(|v| (v.minimized, v.occluded))
                .unwrap_or((None, None))
        });
        self.bar_shown = rec_bar_shown(drawn, minimized, occluded);
    }

    /// Disegna la vista. A sessione chiusa restituisce la scelta del cliente.
    pub fn draw(&mut self, ui: &mut egui::Ui) -> Option<EndChoice> {
        ters_industry_input::poll_operator_stop();
        let ctx = ui.ctx().clone();
        let shared_arc = self.shared.clone();
        let Ok(mut shared) = shared_arc.lock() else {
            return None;
        };
        let closed = shared.closed.clone();
        let active = closed.is_none();
        if let Some(e) = &self.ferma_errore {
            ui.label(
                RichText::new(ters_industry_ui_common::testi::f1(self.t.ferma_errore, e))
                    .color(theme::DANGER_TEXT()),
            );
        }
        if !active && self.closed_after.is_none() {
            self.closed_after = Some(self.started.elapsed());
        }
        let session = shared.session;
        let privacy = active && session.privacy;
        if privacy != self.privacy_on {
            self.privacy_on = privacy;
            crate::privacy::exclude_from_capture(privacy);
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(privacy));
            ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(!privacy));
            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(if privacy {
                egui::WindowLevel::AlwaysOnTop
            } else {
                egui::WindowLevel::Normal
            }));
        } else if privacy {
            crate::privacy::exclude_from_capture(true);
        }
        let recording = shared.hub.as_ref().is_some_and(|h| h.recording_on());
        if !recording && let Some(h) = &shared.hub {
            h.clear_record_shown();
        }
        if privacy {
            let commands_on = self.info.profile.control
                && shared.log.control_enabled()
                && crate::session::input_fault().is_none();
            drop(shared);
            let choice = self.privacy_screen(ui);
            self.show_session_bar(&ctx, recording, commands_on);
            self.mark_rec_if_drawn();
            return choice;
        }
        if ctx.input(|i| i.viewport().close_requested()) && closed.is_none() {
            // Chiudere la finestra termina la sessione e lascia il riepilogo.
            self.end();
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        if closed.is_some() && self.sospesi.is_none() {
            let pending = shared.log.pending_confirmations().len();
            let (incoming, queued) = shared
                .files
                .lock()
                .map(|f| {
                    (
                        f.incoming.clone(),
                        f.queue.iter().map(|q| q.name.clone()).collect::<Vec<_>>(),
                    )
                })
                .unwrap_or((None, Vec::new()));
            self.sospesi = Some(Sospesi {
                files: self
                    .pending_files
                    .iter()
                    .map(|(_, name, _)| name.clone())
                    .collect(),
                istruzioni: pending,
                incoming,
                queued,
            });
        }
        let elapsed = self.closed_after.unwrap_or_else(|| self.started.elapsed());
        if let Some(reason) = &closed {
            let (_, _, files_in, files_out) = shared.log.summary();
            let summary = (files_in, files_out);
            drop(shared);
            let used = self.ever_enabled;
            self.bar_shown = false;
            ters_industry_input::set_end_rect(0, 0, 0, 0);
            return self.summary(ui, reason, elapsed, summary, used);
        }
        let input_fault = crate::session::input_fault();
        let control_on = shared.log.control_enabled() && input_fault.is_none();
        self.ever_enabled |= control_on;
        // Un clic arrivato mentre il tecnico usa mouse e tastiera potrebbe
        // essere suo: niente conferme e niente consensi in quel momento.
        let locked = control_on && tech_input_recent();
        // Chi userebbe mouse e tastiera: con più tecnici non è sempre il primo.
        self.commander = shared.party.as_ref().map_or_else(
            || self.info.technician.clone(),
            |p| {
                if p.together {
                    p.participants
                        .iter()
                        .map(|x| x.name.clone())
                        .collect::<Vec<_>>()
                        .join(", ")
                } else {
                    p.commander.clone().unwrap_or_else(|| self.t.nessuno.into())
                }
            },
        );
        let t = self.t;
        self.chat.lock_confirm = locked;
        let pending = shared.log.pending_confirmations().len();
        let unread = self.chat.unread(&shared.log);
        let phone = shared.log.phone().clone();
        let files_allowed = shared.files.lock().map(|f| f.allowed).unwrap_or(false);
        if let Ok(files) = shared.files.lock() {
            self.chat.set_files(files.clone());
        }
        let mut phone_ui = None;

        egui::Panel::top("barra-cliente")
            .frame(
                egui::Frame::new()
                    .fill(theme::SIDE())
                    .inner_margin(egui::Margin::symmetric(16, 10)),
            )
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    theme::dot(ui, theme::OK(), 5.0);
                    ui.label(bold(t.sessione_attiva, 15.0).color(theme::OK_TEXT()));
                    ui.label(
                        RichText::new(clock(elapsed))
                            .monospace()
                            .color(theme::MUTED()),
                    )
                    .on_hover_text(t.durata_aiuto);
                    let command_label = if ui.ctx().content_rect().width() < 560.0 {
                        self.commander.clone()
                    } else {
                        ters_industry_ui_common::testi::f1(t.con, &self.commander)
                    };
                    if ui.ctx().content_rect().width() >= 760.0 {
                        ui.label(RichText::new(t.termina_aiuto).small().color(theme::MUTED()));
                        ui.label(
                            RichText::new(command_label)
                                .small()
                                .color(theme::ACCENT_TEXT()),
                        );
                    }
                    if let Some((who, _, _)) = shared.actor.clone()
                        && !who.is_empty()
                    {
                        ui.label(
                            RichText::new(ters_industry_ui_common::testi::f1(
                                self.t.puntatore,
                                &who,
                            ))
                            .small()
                            .color(theme::MUTED()),
                        );
                    }
                    if ui.ctx().content_rect().width() >= 760.0 {
                        art::icon(
                            ui,
                            Icon::Cursor,
                            16.0,
                            if control_on {
                                theme::ACCENT()
                            } else {
                                theme::MUTED()
                            },
                        )
                        .on_hover_text(if control_on {
                            self.t.mouse_acceso
                        } else {
                            self.t.sola_visione
                        });
                        if self.info.profile.files {
                            art::icon(
                                ui,
                                Icon::Folder,
                                16.0,
                                if session.files {
                                    theme::FILES()
                                } else {
                                    theme::MUTED()
                                },
                            )
                            .on_hover_text(if session.files {
                                self.t.file_si
                            } else {
                                self.t.file_pausa_tecnico
                            });
                        }
                    }
                    if !session.video {
                        ui.label(
                            RichText::new(self.t.video_pausa)
                                .small()
                                .color(theme::MUTED()),
                        );
                    }
                    if session.local_lock {
                        ui.label(
                            RichText::new(self.t.mouse_locale_bloccato)
                                .small()
                                .color(theme::ACCENT_TEXT()),
                        );
                    }
                    if phone.connected {
                        art::icon(ui, Icon::Phone, 16.0, theme::OK())
                            .on_hover_text(self.t.telefono);
                    }
                    if recording {
                        ui.label(RichText::new("REC").strong().color(theme::DANGER()))
                            .on_hover_text(self.t.rec_aiuto);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let end = ui
                            .add(
                                theme::danger(t.termina_assistenza)
                                    .min_size(egui::vec2(168.0, 48.0)),
                            )
                            .on_hover_text(t.termina_aiuto);
                        theme::focus_ring(ui, &end);
                        if Self::local_end(&end) {
                            self.end();
                        }
                        if self.info.profile.control && control_on {
                            let block = ui
                                .add(
                                    egui::Button::new(t.blocca_comandi)
                                        .min_size(egui::vec2(148.0, 48.0)),
                                )
                                .on_hover_text(t.blocca_aiuto);
                            theme::focus_ring(ui, &block);
                            if block.clicked() {
                                self.set_control(false);
                            }
                        }
                        let chat_tip = if unread > 0 && !self.chat.open {
                            format!("{} ({unread})", t.chat)
                        } else {
                            t.chat.to_string()
                        };
                        if art::icon_button(
                            ui,
                            Icon::Chat,
                            if self.chat.open {
                                theme::NAVY()
                            } else {
                                theme::BG_DEEP()
                            },
                            if self.chat.open {
                                theme::ON_ACCENT()
                            } else {
                                theme::TEXT()
                            },
                            &chat_tip,
                        )
                        .clicked()
                        {
                            self.chat.open = !self.chat.open;
                        }
                    });
                });
            });

        // Il lucchetto è già tenuto: un secondo `lock` sulla stessa Mutex blocca la finestra.
        if let Some(mut party) = shared.party.clone() {
            party
                .participants
                .retain(|p| !self.kicked.iter().any(|n| n == &p.name));
            self.kicked.retain(|n| {
                shared
                    .party
                    .as_ref()
                    .is_some_and(|p| p.participants.iter().any(|x| x.name == *n))
            });
            let names: Vec<String> = party.participants.iter().map(|p| p.name.clone()).collect();
            if self.seen_party.is_empty() {
                self.seen_party = names.clone();
            } else {
                for p in &party.participants {
                    if !self.seen_party.iter().any(|n| n == &p.name) {
                        self.join_notice =
                            Some((p.name.clone(), p.org.clone(), party.participants.len()));
                    }
                }
                self.seen_party = names;
            }
            egui::Panel::top("partecipanti-cliente").show(ui, |ui| {
                // Come le conferme: mentre il tecnico usa il mouse il clic
                // potrebbe essere suo.
                let click = ui
                    .add_enabled_ui(!locked, |ui| {
                        ters_industry_ui_common::party::bar(
                            ui,
                            &party,
                            true,
                            &self.info.machine,
                            self.t,
                            &self.info.technician,
                        )
                    })
                    .inner;
                if let Some(click) = click {
                    // Togliere vale subito su questo PC, senza aspettare il centralino.
                    match &click {
                        PartyClick::Revoke => {
                            if let Some(h) = &shared.hub {
                                h.take_command();
                            }
                            self.set_control(false);
                        }
                        PartyClick::Kick(who) => {
                            let before = party.participants.len();
                            let guest = shared.hub.as_ref().is_some_and(|h| h.kick(who));
                            if guest {
                                if !self.kicked.iter().any(|n| n == who) {
                                    self.kicked.push(who.clone());
                                    self.party_op += 1;
                                    let left = before.saturating_sub(1);
                                    self.party_notes.push(format!(
                                        "{} · {}",
                                        self.party_op,
                                        testi::f2(self.t.rimosso_uno, who, left)
                                    ));
                                }
                            } else if *who == self.info.technician {
                                self.end();
                            }
                        }
                        _ => {}
                    }
                    shared.party_clicks.push(click);
                }
            });
        }
        if !self.party_notes.is_empty() {
            egui::Panel::top("esito-partecipanti").show(ui, |ui| {
                for note in &self.party_notes {
                    ui.label(format!("{note} · {}", self.t.attesa_locale));
                }
            });
        }
        if let Some((name, org, count)) = self.join_notice.clone() {
            egui::Panel::top("nuovo-tecnico").show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(ters_industry_ui_common::testi::f1(
                        &ters_industry_ui_common::testi::f2(self.t.nuovo_tecnico, &name, &org),
                        count,
                    ));
                    if ui.button(self.t.chiudi_avviso).clicked() {
                        self.join_notice = None;
                    }
                });
            });
        }
        if let Some(pending) = shared.pending.clone() {
            let present = shared
                .party
                .as_ref()
                .map(|p| p.participants.len())
                .unwrap_or(1);
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let left = pending.answer_by.saturating_sub(now);
            egui::Panel::top("invito-cliente").show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(ters_industry_ui_common::testi::f2(
                        self.t.invito_domanda,
                        &pending.technician,
                        &pending.technician_org,
                    ));
                    ui.label(ters_industry_ui_common::testi::f1(
                        self.t.invito_presenti,
                        present,
                    ));
                    if left > 0 {
                        ui.label(ters_industry_ui_common::testi::f1(
                            self.t.invito_scade,
                            left,
                        ));
                    }
                    if ui
                        .add_enabled(!locked, egui::Button::new(self.t.invito_accetta))
                        .clicked()
                    {
                        shared.invite_answer = Some((pending.clone(), true));
                        shared.pending = None;
                    }
                    if ui
                        .add_enabled(!locked, egui::Button::new(self.t.invito_rifiuta))
                        .clicked()
                    {
                        shared.invite_answer = Some((pending.clone(), false));
                        shared.pending = None;
                    }
                });
            });
        }

        if let Ok(files) = shared.files.lock() {
            self.chat.set_files(files.clone());
        }
        // Stesso modello della chat comune: colonna a destra, aperta all'avvio.
        let mut actions = if self.chat.open {
            let dock = ChatWindow::dock_width(ctx.content_rect().width());
            egui::Panel::right("chat-cliente")
                .resizable(true)
                .default_size(dock)
                .min_size(280.0)
                .max_size((ctx.content_rect().width() - 280.0).max(280.0))
                .frame(
                    egui::Frame::new()
                        .fill(theme::SIDE())
                        .inner_margin(egui::Margin::symmetric(12, 10)),
                )
                .show(ui, |ui| {
                    self.chat.show_dock(ui, &mut shared.log, true, |ui| {
                        ui.label(bold(self.info.technician.clone(), 14.0));
                        ui.label(
                            RichText::new(self.t.chat_sessione)
                                .small()
                                .color(theme::MUTED()),
                        );
                    })
                })
                .inner
        } else {
            egui::Panel::right("chat-rail-cliente")
                .resizable(false)
                .exact_size(ters_industry_ui_common::CHAT_RAIL)
                .frame(
                    egui::Frame::new()
                        .fill(theme::SIDE())
                        .inner_margin(egui::Margin::symmetric(6, 8)),
                )
                .show(ui, |ui| {
                    self.chat.show_rail(ui, &shared.log);
                });
            Vec::new()
        };

        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(theme::BG())
                    .inner_margin(egui::Margin::same(24)),
            )
            .show(ui, |ui| {
                theme::page(ui, |ui| {
                    self.who(ui);
                    ui.add_space(12.0);
                    self.control_card(ui, control_on, locked, input_fault.as_deref());
                    ui.add_space(12.0);
                    self.permissions(ui, control_on, input_fault.is_some(), session.files);
                    if self.info.profile.files
                        && !self.files_revoked
                        && ui.button(t.revoca_file).clicked()
                    {
                        self.files_revoked = true;
                        actions.push(ChatAction::RevokeFiles);
                    }
                    self.file_confirm(ui, &mut actions);
                    ui.add_space(12.0);
                    phone_ui = self.phone_card(ui, &phone, locked);
                    if pending > 0 {
                        ui.add_space(12.0);
                        theme::card(theme::DANGER_SOFT(), theme::DANGER()).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(
                                bold(
                                    if pending == 1 {
                                        t.istr_una.to_string()
                                    } else {
                                        f1(t.istr_n, pending)
                                    },
                                    15.0,
                                )
                                .color(theme::DANGER_TEXT()),
                            );
                            if !self.chat.open && ui.button(t.apri_chat).clicked() {
                                self.chat.open = true;
                            }
                        });
                    }
                    ui.add_space(14.0);
                    ui.label(
                        RichText::new(t.piede_sessione)
                            .small()
                            .color(theme::MUTED()),
                    );
                });
            });
        match phone_ui {
            Some(PhoneUi::Ask) => actions.push(ChatAction::PhoneAsk),
            Some(PhoneUi::Stop) => actions.push(ChatAction::PhoneStop),
            Some(PhoneUi::Hide) => shared.log.hide_phone_code(),
            Some(PhoneUi::Revoke) => {
                shared.log.revoke_phone_code();
                actions.push(ChatAction::PhoneRevoke);
            }
            None => {}
        }
        drop(shared);

        if ctx.egui_wants_keyboard_input() {
            for ev in ctx.input(|i| i.events.clone()) {
                if let egui::Event::PasteImage(img) = ev
                    && let Some(p) = save_pasted_image(&img)
                {
                    actions.push(ChatAction::File(p));
                }
            }
        }
        actions.extend(self.chat.file_actions(&ctx));
        // File trascinati o incollati: prima la conferma, poi l'invio.
        let files_ok = self.info.profile.files && !self.files_revoked && files_allowed;
        let mut kept = Vec::new();
        for a in actions {
            match a {
                ChatAction::File(p) if !files_ok => {
                    let _ = std::fs::remove_file(&p);
                    self.file_notice = Some(self.t.file_senza_permesso.to_string());
                }
                ChatAction::File(p) if self.send_now.as_ref() == Some(&p) => {
                    self.send_now = None;
                    kept.push(ChatAction::File(p));
                }
                ChatAction::File(p) => {
                    let name = p
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("file")
                        .to_string();
                    let size = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
                    self.pending_files.push((p, name, size));
                    self.file_notice = None;
                }
                other => kept.push(other),
            }
        }
        for a in kept {
            if let Some(held) = invia_o_tieni(&self.cmds, a.clone()) {
                if let ChatAction::Text { text, .. } = &held {
                    self.chat.restore_text(text.clone());
                }
                self.unsent = Some(held);
                break;
            }
            if let ChatAction::Text { text, .. } = &a {
                self.chat.clear_sent(text);
            }
        }
        ctx.request_repaint_after(Duration::from_millis(200));
        if active {
            self.show_session_bar(&ctx, recording, self.info.profile.control && control_on);
        } else {
            self.bar_shown = false;
            ters_industry_input::set_end_rect(0, 0, 0, 0);
        }
        self.mark_rec_if_drawn();
        None
    }

    /// REC sul PC del cliente, anche sopra lo schermo oscurato.
    fn paint_rec(&self, ui: &egui::Ui, rect: egui::Rect) {
        let on = self
            .shared
            .lock()
            .ok()
            .and_then(|s| s.hub.clone())
            .is_some_and(|h| h.recording_on());
        if !on {
            return;
        }
        ui.painter().text(
            rect.left_top() + egui::vec2(24.0, 24.0),
            egui::Align2::LEFT_TOP,
            "REC",
            egui::FontId::proportional(28.0),
            theme::DANGER(),
        );
    }

    /// Conferma REC solo se la barra di sessione è davvero mostrata.
    fn mark_rec_if_drawn(&self) {
        if let Ok(s) = self.shared.lock()
            && let Some(h) = &s.hub
        {
            if h.recording_on() && self.bar_shown {
                h.note_record_shown();
            } else {
                h.clear_record_shown();
            }
        }
    }

    /// Chi è collegato, verificato dal certificato TERS Industry Industry.
    fn who(&self, ui: &mut egui::Ui) {
        let t = self.t;
        ui.horizontal(|ui| {
            art::icon(ui, Icon::Shield, 22.0, theme::ACCENT());
            ui.vertical(|ui| {
                ui.label(theme::kicker(t.assistenza_remota, theme::ACCENT_TEXT()));
                ui.label(bold(self.info.technician.clone(), 26.0));
            });
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(&self.info.technician_org).color(theme::MUTED()));
            art::icon(ui, Icon::Check, 14.0, theme::OK());
            ui.label(RichText::new(t.identita).color(theme::OK_TEXT()))
                .on_hover_text(t.identita_aiuto);
        });
        ui.label(RichText::new(f1(t.sta_assistendo, &self.info.machine)).color(theme::TEXT()));
    }

    /// Scheda grande: mouse e tastiera del tecnico, con il solo pulsante che
    /// li abilita o li blocca.
    fn control_card(&mut self, ui: &mut egui::Ui, on: bool, locked: bool, fault: Option<&str>) {
        let t = self.t;
        if let Some(err) = fault {
            theme::card(theme::PANEL(), theme::LINE()).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(theme::kicker(t.mouse_tastiera_tecnico, theme::MUTED()));
                if self.info.profile.control {
                    ui.label(RichText::new(t.permesso_concesso).color(theme::TEXT()));
                }
                ui.label(bold(t.dispositivo_no, 22.0));
                ui.label(RichText::new(t.input_ko).color(theme::MUTED()));
                ui.label(RichText::new(f1(t.input_ko_errore, err)).color(theme::DANGER()));
            });
            return;
        }
        if !self.info.profile.control {
            theme::card(theme::PANEL(), theme::LINE()).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(theme::kicker(t.mouse_tastiera, theme::MUTED()));
                ui.label(bold(t.solo_vista, 22.0));
                ui.label(RichText::new(t.solo_vista_spiega).color(theme::MUTED()));
            });
            return;
        }
        let (fill, stroke, title) = if on {
            (theme::ACCENT_SOFT(), theme::ACCENT(), theme::ACCENT_TEXT())
        } else {
            (theme::PANEL(), theme::LINE(), theme::MUTED())
        };
        egui::Frame::new()
            .fill(fill)
            .stroke(egui::Stroke::new(if on { 2.0 } else { 1.0 }, stroke))
            .corner_radius(egui::CornerRadius::same(16))
            .inner_margin(egui::Margin::same(18))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(theme::kicker(t.mouse_tastiera_tecnico, title));
                if on {
                    ui.label(bold(t.abilitati, 30.0).color(theme::ACCENT_TEXT()));
                    ui.label(f1(t.puo_muovere, &self.commander));
                    ui.add_space(8.0);
                    let r = ui
                        .add(
                            egui::Button::new((
                                egui::Atom::grow(),
                                bold(t.blocca, 16.0).color(theme::on_fill(theme::DANGER())),
                                egui::Atom::grow(),
                            ))
                            .fill(theme::DANGER())
                            .corner_radius(egui::CornerRadius::same(255))
                            .wrap()
                            .min_size(egui::vec2(ui.available_width(), 48.0)),
                        )
                        .on_hover_text(t.blocca_aiuto);
                    theme::focus_ring(ui, &r);
                    if r.clicked() {
                        self.set_control(false);
                    }
                    if locked {
                        ui.label(
                            RichText::new(t.sta_usando)
                                .small()
                                .color(theme::ACCENT_TEXT()),
                        );
                    }
                } else {
                    ui.label(bold(t.bloccati, 30.0));
                    ui.label(RichText::new(t.bloccati_spiega).color(theme::MUTED()));
                    ui.add_space(8.0);
                    if ui
                        .add(
                            theme::primary(t.abilita, 16.0)
                                .wrap()
                                .min_size(egui::vec2(ui.available_width(), 48.0)),
                        )
                        .clicked()
                    {
                        self.set_control(true);
                    }
                }
            });
    }

    /// Scheda del cellulare: chiedere il codice, mostrarlo come QR, staccare.
    fn phone_card(&mut self, ui: &mut egui::Ui, st: &PhoneStatus, locked: bool) -> Option<PhoneUi> {
        let t = self.t;
        let mut out = None;
        let (fill, stroke) = if st.connected {
            (theme::OK_SOFT(), theme::OK())
        } else {
            (theme::PANEL(), theme::LINE())
        };
        theme::card(fill, stroke).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(theme::kicker(t.tel_titolo, theme::INFO()));
            if !st.connected {
                ters_industry_input::set_phone_rect(0, 0, 0, 0);
            }
            if st.connected {
                ui.horizontal(|ui| {
                    theme::dot(ui, theme::OK(), 5.0);
                    ui.label(bold(t.tel_collegato, 17.0).color(theme::OK_TEXT()));
                });
                ui.add_space(6.0);
                let detach = ui.add(theme::danger(t.tel_stacca));
                Self::publish_phone(ui, detach.rect);
                if ters_industry_input::local_activation(
                    detach.clicked(),
                    detach.clicked_by(egui::PointerButton::Primary),
                ) {
                    out = Some(PhoneUi::Stop);
                }
                return;
            }
            ui.label(RichText::new(t.tel_spiega).color(theme::MUTED()));
            ui.add_space(8.0);
            if let Some(url) = &st.url {
                let new_code = self.phone_qr.as_ref().is_none_or(|(u, _)| u != url);
                if new_code && let Ok(m) = crate::qr::QrMatrix::encode(url) {
                    let img = m.image(6);
                    let tex =
                        ui.ctx()
                            .load_texture("qr-cellulare", img, egui::TextureOptions::NEAREST);
                    self.phone_qr = Some((url.clone(), tex));
                }
                ui.label(bold(t.tel_scansiona, 16.0));
                if let Some((_, tex)) = &self.phone_qr {
                    let side = 260.0f32.min(ui.available_width());
                    let r = ui.add(egui::Image::new(tex).fit_to_exact_size(egui::vec2(side, side)));
                    // Codice nuovo (anche chiesto dal tecnico): si porta in vista.
                    if new_code {
                        r.scroll_to_me(Some(egui::Align::Center));
                    }
                }
                let host = url
                    .split("://")
                    .nth(1)
                    .and_then(|r| r.split('/').next())
                    .unwrap_or("");
                ui.label(
                    RichText::new(f1(t.tel_pagina, host))
                        .small()
                        .color(theme::MUTED()),
                );
                ui.horizontal(|ui| {
                    if ui.button(t.tel_nascondi).clicked() {
                        out = Some(PhoneUi::Hide);
                    }
                    if ui.button(t.tel_revoca).clicked() {
                        out = Some(PhoneUi::Revoke);
                    }
                });
            } else if st.waiting {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(t.tel_attesa);
                });
            } else if ui
                .add_enabled(!locked, theme::primary(t.tel_collega, 16.0))
                .clicked()
            {
                out = Some(PhoneUi::Ask);
            }
        });
        out
    }

    fn permissions(&self, ui: &mut egui::Ui, control_on: bool, input_down: bool, files_now: bool) {
        let p = self.info.profile;
        let t = self.t;
        ui.label(theme::kicker(t.permessi, theme::MUTED()));
        let control_sub = if !p.control {
            t.non_concesso
        } else if input_down {
            t.dispositivo_no
        } else if control_on {
            t.abilitato_ora
        } else {
            t.bloccato
        };
        if theme::stacked(ui, 640.0) {
            tile(ui, Icon::Eye, t.vedere, t.lo_schermo, true, theme::OK());
            tile(
                ui,
                Icon::Cursor,
                t.comandare,
                control_sub,
                p.control && control_on,
                theme::ACCENT(),
            );
            tile(
                ui,
                Icon::Folder,
                t.file,
                &self.file_sub(files_now),
                p.files && files_now && !self.files_revoked,
                theme::INFO(),
            );
        } else {
            ui.columns(3, |cols| {
                tile(
                    &mut cols[0],
                    Icon::Eye,
                    t.vedere,
                    t.lo_schermo,
                    true,
                    theme::OK(),
                );
                tile(
                    &mut cols[1],
                    Icon::Cursor,
                    t.comandare,
                    control_sub,
                    p.control && control_on,
                    theme::ACCENT(),
                );
                tile(
                    &mut cols[2],
                    Icon::Folder,
                    t.file,
                    &self.file_sub(files_now),
                    p.files && files_now && !self.files_revoked,
                    theme::INFO(),
                );
            });
        }
    }

    fn file_sub(&self, files_now: bool) -> String {
        let t = self.t;
        if !self.info.profile.files {
            return t.non_concessi.to_string();
        }
        let now = if self.files_revoked {
            t.file_revocati
        } else if files_now {
            t.file_attivo
        } else {
            t.file_pausa
        };
        format!("{} · {now}", t.file_inizio)
    }

    fn file_confirm(&mut self, ui: &mut egui::Ui, actions: &mut Vec<ChatAction>) {
        let t = self.t;
        if let Some(note) = &self.file_notice {
            ui.label(RichText::new(note).color(theme::DANGER_TEXT()));
        }
        if let Some(action) = self.unsent.clone() {
            ui.horizontal(|ui| {
                ui.label(t.non_inviato);
                if ui.button(t.riprova).clicked() {
                    self.unsent = None;
                    if let ChatAction::File(p) = &action {
                        self.send_now = Some(p.clone());
                    }
                    actions.push(action);
                }
            });
        }
        let Some((path, name, size)) = self.pending_files.first().cloned() else {
            return;
        };
        let cancel_path = path.clone();
        let who = self.info.technician.clone();
        ui.label(testi::f3(t.conferma_file, &name, size_label(size), &who));
        ui.horizontal(|ui| {
            if ui.button(t.invia_ok).clicked() {
                self.pending_files.remove(0);
                self.send_now = Some(path.clone());
                actions.push(ChatAction::File(path));
            }
            if ui.button(t.annulla_invio).clicked() {
                self.pending_files.remove(0);
                let _ = std::fs::remove_file(&cancel_path);
            }
        });
    }

    /// Riepilogo a fine sessione.
    fn summary(
        &mut self,
        ui: &mut egui::Ui,
        reason: &str,
        elapsed: Duration,
        (files_in, files_out): (usize, usize),
        control_used: bool,
    ) -> Option<EndChoice> {
        let mut choice = None;
        let t = self.t;
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(theme::BG())
                    .inner_margin(egui::Margin::same(28)),
            )
            .show(ui, |ui| {
                theme::page(ui, |ui| {
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        art::icon(ui, Icon::Check, 24.0, theme::OK());
                        ui.vertical(|ui| {
                            ui.label(theme::kicker(t.sessione_terminata, theme::MUTED()));
                            ui.label(bold(t.finita, 28.0));
                        });
                    });
                    ui.label(RichText::new(reason).color(theme::MUTED()));
                    ui.add_space(10.0);
                    theme::card(theme::PANEL(), theme::LINE()).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        let row = |ui: &mut egui::Ui, k: &str, v: String| {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new(k).color(theme::MUTED()));
                                ui.label(bold(v, 14.5));
                            });
                        };
                        row(
                            ui,
                            t.tecnico,
                            format!("{} ({})", self.info.technician, self.info.technician_org),
                        );
                        row(ui, t.durata, clock(elapsed));
                        row(
                            ui,
                            t.mouse_tastiera,
                            if !self.info.profile.control {
                                t.non_concessi.into()
                            } else if control_used {
                                t.abilitati_da_te.into()
                            } else {
                                t.mai_abilitati.into()
                            },
                        );
                        row(ui, t.file, f2(t.file_conti, files_in, files_out));
                        if let Some(s) = &self.sospesi {
                            for name in &s.files {
                                ui.label(
                                    RichText::new(format!("{}: {name}", t.file_non_inviato))
                                        .color(theme::DANGER_TEXT()),
                                );
                            }
                            if s.istruzioni > 0 {
                                ui.label(
                                    RichText::new(f1(t.istruzioni_aperte, s.istruzioni))
                                        .color(theme::DANGER_TEXT()),
                                );
                            }
                            if let Some(name) = &s.incoming {
                                ui.label(
                                    RichText::new(format!("{}: {name}", t.file_incompleto))
                                        .color(theme::DANGER_TEXT()),
                                );
                            }
                            for name in &s.queued {
                                ui.label(
                                    RichText::new(format!("{}: {name}", t.file_in_coda_fine))
                                        .color(theme::DANGER_TEXT()),
                                );
                            }
                        }
                        if let Ok(files) = self.shared.lock()
                            && let Ok(files) = files.files.lock()
                        {
                            ui.label(
                                RichText::new(files.dest.display().to_string())
                                    .small()
                                    .color(theme::MUTED()),
                            );
                            if ui.button(t.apri_cartella).clicked() {
                                open_receive_folder(&files.dest);
                            }
                            for e in &files.esiti {
                                ui.label(format!(
                                    "{} · {} · {}",
                                    e.name,
                                    e.stato,
                                    e.path.display()
                                ));
                            }
                        }
                    });
                    ui.add_space(8.0);
                    match &self.notes {
                        None => {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label(RichText::new(t.salvo_registro).color(theme::MUTED()));
                            });
                        }
                        Some(n) => {
                            for m in n {
                                ui.label(RichText::new(m).small().color(theme::MUTED()));
                            }
                        }
                    }
                    ui.add_space(14.0);
                    ui.horizontal_wrapped(|ui| {
                        if self.offer_new
                            && ui
                                .add_enabled(
                                    self.notes.is_some(),
                                    theme::primary(t.nuova_assistenza, 17.0).min_size(egui::vec2(
                                        theme::fit_width(220.0, ui.available_width()),
                                        48.0,
                                    )),
                                )
                                .clicked()
                        {
                            choice = Some(EndChoice::New);
                        }
                        if ui
                            .add_enabled(
                                self.notes.is_some(),
                                egui::Button::new(t.chiudi_ters_industry).min_size(egui::vec2(
                                    theme::fit_width(160.0, ui.available_width()),
                                    48.0,
                                )),
                            )
                            .clicked()
                        {
                            choice = Some(EndChoice::Exit);
                        }
                    });
                });
            });
        ui.ctx().request_repaint_after(Duration::from_millis(250));
        choice
    }
}

/// Riquadro di un permesso.
fn tile(ui: &mut egui::Ui, icon: Icon, title: &str, sub: &str, on: bool, color: egui::Color32) {
    let (fill, stroke) = if on {
        (theme::PANEL(), color)
    } else {
        (theme::PANEL(), theme::LINE())
    };
    theme::card(fill, stroke).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            art::icon(ui, icon, 20.0, if on { color } else { theme::MUTED() });
            ui.label(bold(title, 15.0).color(if on { theme::TEXT() } else { theme::MUTED() }));
        });
        ui.label(RichText::new(sub).small().color(theme::MUTED()));
    });
}

fn size_label(size: u64) -> String {
    if size >= 1 << 20 {
        format!("{:.1} MB", size as f64 / f64::from(1 << 20))
    } else if size >= 1 << 10 {
        format!("{:.0} KB", size as f64 / 1024.0)
    } else {
        format!("{size} B")
    }
}

/// Se la coda è piena, l'azione resta da riprovare.
fn invia_o_tieni(cmds: &mpsc::Sender<UserCmd>, action: ChatAction) -> Option<ChatAction> {
    match cmds.try_send(UserCmd::Chat(action)) {
        Ok(()) => None,
        Err(mpsc::error::TrySendError::Full(UserCmd::Chat(a))) => Some(a),
        Err(_) => None,
    }
}

fn open_receive_folder(path: &std::path::Path) {
    #[cfg(windows)]
    let cmd = "explorer";
    #[cfg(not(windows))]
    let cmd = "xdg-open";
    let _ = std::process::Command::new(cmd).arg(path).spawn();
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod bar_tests {
    use super::rec_bar_shown;

    #[test]
    fn rec_vale_solo_se_la_barra_e_mostrata() {
        assert!(rec_bar_shown(true, Some(false), Some(false)));
        assert!(rec_bar_shown(true, None, None));
        assert!(!rec_bar_shown(false, Some(false), Some(false)));
        assert!(!rec_bar_shown(true, Some(true), Some(false)));
        assert!(!rec_bar_shown(true, Some(false), Some(true)));
    }

    #[test]
    fn coda_piena_non_perde_il_messaggio() {
        let (tx, mut rx) = tokio::sync::mpsc::channel(1);
        let first = ters_industry_ui_common::ChatAction::Text {
            text: "uno".into(),
            critical: false,
        };
        let second = ters_industry_ui_common::ChatAction::Text {
            text: "due".into(),
            critical: false,
        };
        assert!(super::invia_o_tieni(&tx, first).is_none());
        let tenuto = super::invia_o_tieni(&tx, second).expect("coda piena");
        assert_eq!(
            tenuto,
            ters_industry_ui_common::ChatAction::Text {
                text: "due".into(),
                critical: false,
            }
        );
        assert!(rx.try_recv().is_ok());
        assert!(super::invia_o_tieni(&tx, tenuto).is_none());
        let again = rx.try_recv().expect("riprova");
        match again {
            crate::session::UserCmd::Chat(ters_industry_ui_common::ChatAction::Text {
                text,
                ..
            }) => assert_eq!(text, "due"),
            other => panic!("{other:?}"),
        }
    }
}
