//! Vista della sessione sul PC del cliente: chi è collegato, mouse e tastiera
//! del tecnico (accesi se il consenso li ha concessi), permessi, chat,
//! «Termina» e riepilogo finale.

use crate::session::{UserCmd, tech_input_recent};
use eframe::egui;
use egui::RichText;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ters_industry_proto::Profile;
use ters_industry_ui_common::forma::{self, Comando, icone};
use ters_industry_ui_common::lingua::{t as tr, tm};
use ters_industry_ui_common::party::PartyClick;
use ters_industry_ui_common::testi::{self, Testi, f1, f2};
use ters_industry_ui_common::{
    ChatAction, ChatLog, ChatWindow, Parte, Persona, PhoneStatus, Role, aspetto, bold,
    save_pasted_image, scena, theme,
};
use tokio::sync::mpsc;

use crate::finestre::{self, Modo};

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
    kicked: Vec<[u8; 16]>,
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
    /// Barra ridotta a nome, REC e «Termina».
    barra_ridotta: bool,
    /// Scheda con chi assiste, permessi e file.
    dettagli: bool,
    /// Scheda del telefono con il QR.
    telefono: bool,
    /// Chat con il solo passo da fare.
    chat_ridotta: bool,
    /// La chat si è già aperta da sola una volta.
    chat_vista: bool,
    /// Le due domande prima di un movimento.
    controllato: [bool; 2],
    /// Risposta appena data a un movimento, da mostrare per un momento.
    esito_mov: Option<(bool, Instant)>,
    /// Altezza della chat sullo schermo, per la linguetta.
    chat_y: Option<f32>,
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
        let mut chat = ChatWindow::new(Role::Customer, &info.technician).with_lang(lang);
        chat.open = false;
        theme::set_cliente(true);
        SessionView {
            shared,
            cmds,
            chat,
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
            barra_ridotta: false,
            dettagli: false,
            telefono: false,
            chat_ridotta: true,
            chat_vista: false,
            controllato: [false; 2],
            esito_mov: None,
            chat_y: None,
        }
    }

    /// Schermata di prova per la vetrina.
    #[cfg(debug_assertions)]
    pub(crate) fn vetrina(&mut self, fase: &str) {
        self.started = Instant::now() - Duration::from_secs(684);
        self.dettagli = fase == "dettagli";
        if fase == "chat" {
            self.chat_vista = true;
            self.chat.open = true;
            self.chat_ridotta = false;
        }
        if matches!(fase, "nascosta" | "ridotta") {
            self.chat_vista = true;
            self.barra_ridotta = fase == "ridotta";
        }
        if fase == "file" {
            self.pending_files
                .push(("foto.jpg".into(), "cavo-sensore.jpg".into(), 1_240_000));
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

    /// Schermo nero chiesto dal tecnico. «Termina» resta visibile e raggiungibile.
    fn privacy_screen(&mut self, ui: &mut egui::Ui, recording: bool) {
        let rect = ui.max_rect();
        ui.painter()
            .rect_filled(rect, 0.0, egui::Color32::from_rgb(8, 9, 11));
        let bianco = egui::Color32::from_rgb(0xF1, 0xF2, 0xF4);
        let grigio = egui::Color32::from_rgb(0xC0, 0xC4, 0xCB);
        let mut c = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(egui::Rect::from_center_size(
                    rect.center(),
                    egui::vec2(rect.width().min(760.0), 300.0),
                ))
                .layout(egui::Layout::top_down(egui::Align::Center)),
        );
        let (r, _) = c.allocate_exact_size(egui::vec2(52.0, 52.0), egui::Sense::hover());
        for (lato, c2) in [(-1.0_f32, bianco), (1.0, theme::COMANDA)] {
            let v: Vec<egui::Pos2> = (0..=24)
                .map(|i| {
                    let a = std::f32::consts::PI * (0.5 + i as f32 / 24.0);
                    r.center() + egui::vec2(lato * (3.0 - a.cos() * 16.0), a.sin() * 16.0)
                })
                .collect();
            c.painter()
                .add(egui::Shape::line(v, egui::Stroke::new(6.0, c2)));
        }
        c.add_space(8.0);
        c.label(
            bold(
                testi::f1(tr("{} is working on this PC"), &self.info.technician),
                24.0,
            )
            .color(bianco),
        );
        c.label(
            RichText::new(tr(
                "The screen is blacked out. You can stop everything when you want.",
            ))
            .size(16.0)
            .color(grigio),
        );
        if recording {
            c.label(bold("REC", 18.0).color(egui::Color32::from_rgb(0xFF, 0x5A, 0x52)))
                .on_hover_text(self.t.rec_aiuto);
        }
        c.add_space(12.0);
        let hit =
            c.add(forma::rosso(self.t.termina_assistenza, 48.0).min_size(egui::vec2(230.0, 48.0)));
        Self::publish_end(&c, hit.rect);
        if Self::local_end(&hit) {
            self.end();
        }
        c.add_space(8.0);
        c.label(RichText::new(self.t.stop_combinazione).color(grigio));
        ui.ctx().request_repaint_after(Duration::from_millis(250));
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
        if !active && self.closed_after.is_none() {
            self.closed_after = Some(self.started.elapsed());
        }
        let session = shared.session;
        let privacy = active && session.privacy;
        if privacy != self.privacy_on {
            self.privacy_on = privacy;
            crate::privacy::exclude_from_capture(privacy);
        } else if privacy {
            crate::privacy::exclude_from_capture(true);
        }
        let recording = shared.hub.as_ref().is_some_and(|h| h.recording_on());
        if !recording && let Some(h) = &shared.hub {
            h.clear_record_shown();
        }
        if privacy {
            drop(shared);
            finestre::modo(&ctx, Modo::Nero);
            self.privacy_screen(ui, recording);
            self.barra_mostrata(&ctx);
            self.mark_rec_if_drawn();
            return None;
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
            finestre::modo(&ctx, Modo::Finestra);
            return self.summary(ui, reason, elapsed, summary, used);
        }
        let input_fault = crate::session::input_fault();
        let control_on = shared.log.control_enabled() && input_fault.is_none();
        self.ever_enabled |= control_on;
        // Un clic arrivato mentre il tecnico usa mouse e tastiera potrebbe
        // essere suo: niente conferme e niente consensi in quel momento.
        let locked = control_on && tech_input_recent();
        self.chat.lock_confirm = locked;
        let phone = shared.log.phone().clone();
        let files_allowed = shared.files.lock().map(|f| f.allowed).unwrap_or(false);
        if let Ok(files) = shared.files.lock() {
            self.chat.set_files(files.clone());
        }
        let mut actions = Vec::new();
        self.novita(&mut shared, &phone);
        let persone = self.persone(&shared);
        let movimento = shared.log.movimento();
        let stato = if movimento.is_some() || (self.info.profile.control && !control_on) {
            theme::FERMO
        } else if control_on {
            theme::COMANDA
        } else {
            theme::GUARDA
        };
        finestre::modo(&ctx, Modo::Barra);
        let q = Quadro {
            elapsed,
            recording,
            control_on,
            locked,
            fault: input_fault,
            phone,
            movimento,
            unread: self.chat.unread(&shared.log),
        };
        finestre::barra(ui, |ui| {
            self.barra(ui, &q);
            self.schede(ui, &q, &mut shared, &mut actions);
        });
        self.finestra_chat(&ctx, &mut shared.log, &persone, &mut actions);
        finestre::cornice(&ctx, stato);
        finestre::segni(&ctx, shared.log.segni(), self.nome_corto());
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
        if self.chat.file_aperti() {
            let chat = &mut self.chat;
            if finestre::gestore_file(&ctx, self.t.file, |ui| {
                actions.extend(chat.file_corpo(ui));
            }) {
                self.chat.chiudi_file();
            }
        }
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
        self.barra_mostrata(&ctx);
        self.mark_rec_if_drawn();
        None
    }

    /// La barra è la finestra stessa: conta se non è ridotta né coperta.
    fn barra_mostrata(&mut self, ctx: &egui::Context) {
        let (minimized, occluded) = ctx.input(|i| (i.viewport().minimized, i.viewport().occluded));
        if minimized == Some(true) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        }
        self.bar_shown = rec_bar_shown(true, minimized, occluded);
    }

    fn nome_corto(&self) -> &str {
        self.info
            .technician
            .split_whitespace()
            .next()
            .unwrap_or(&self.info.technician)
    }

    /// Apre da sé chat, passi e telefono quando c'è qualcosa da fare.
    fn novita(&mut self, s: &mut ClientShared, phone: &PhoneStatus) {
        let passi = !s.log.passi().is_empty();
        let da_confermare = !s.log.pending_confirmations().is_empty();
        if !self.chat_vista && (passi || self.chat.unread(&s.log) > 0) {
            self.chat_vista = true;
            self.chat.open = true;
            self.chat_ridotta = passi && self.chat.unread(&s.log) == 0;
        }
        if da_confermare && (!self.chat.open || self.chat_ridotta) {
            self.chat.open = true;
            self.chat_ridotta = false;
        }
        // Senza passi non c'è una versione ridotta da mostrare.
        self.chat_ridotta &= passi;
        if phone.url.is_some() {
            self.telefono = true;
        } else if phone.connected {
            self.telefono = false;
        }
        if s.log.movimento().is_none() {
            self.controllato = [false; 2];
        }
    }

    /// Tecnici presenti, con cui il cliente può scrivere anche da solo a solo.
    fn persone(&mut self, s: &ClientShared) -> Vec<Persona> {
        let Some(p) = &s.party else {
            return Vec::new();
        };
        let first = s.hub.as_ref().map_or(p.room, |h| h.host());
        p.participants
            .iter()
            .filter(|x| !self.kicked.contains(&x.session_id))
            .map(|x| Persona {
                id: x.session_id,
                nome: p.label(&x.session_id),
                ruolo: x.org.clone(),
                si_toglie: x.session_id != first,
                si_passa: false,
            })
            .collect()
    }

    /// Chi assiste, che cosa può fare, e «Termina» sempre a portata.
    fn barra(&mut self, ui: &mut egui::Ui, q: &Quadro) {
        finestre::scheda(ui, 20, 8, None, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.set_min_height(48.0);
                let chi = ui
                    .horizontal(|ui| {
                        ui.set_min_height(48.0);
                        let (r, _) =
                            ui.allocate_exact_size(egui::vec2(34.0, 34.0), egui::Sense::hover());
                        let apre = ui.ctx().animate_value_with_time(
                            egui::Id::unique("segno-barra"),
                            if q.control_on { 0.0 } else { 2.2 },
                            0.26,
                        );
                        forma::segno(ui.painter(), r, apre);
                        ui.add_space(4.0);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            ui.add_space(3.0);
                            ui.label(bold(
                                testi::f1(tr("{} is helping you"), self.nome_corto()),
                                16.0,
                            ));
                            let stato = if q.movimento.is_some() {
                                tr("Waits for your answer")
                            } else if !self.info.profile.control {
                                tr("Can only see the screen")
                            } else if q.fault.is_some() {
                                self.t.dispositivo_no
                            } else if q.control_on {
                                tr("Uses mouse and keyboard")
                            } else {
                                tr("Mouse and keyboard blocked")
                            };
                            ui.label(
                                RichText::new(format!("{stato} · {}", clock(q.elapsed)))
                                    .size(13.0)
                                    .color(theme::muted()),
                            );
                        });
                        ui.add_space(8.0);
                    })
                    .response;
                finestre::trascina(ui, chi.rect);
                if q.recording {
                    egui::Frame::new()
                        .fill(theme::danger_soft())
                        .corner_radius(egui::CornerRadius::same(8))
                        .inner_margin(egui::Margin::symmetric(8, 4))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                theme::dot(ui, egui::Color32::from_rgb(0xD3, 0x2F, 0x33), 4.0);
                                ui.label(bold("REC", 14.0).color(theme::danger_text()));
                            });
                        })
                        .response
                        .on_hover_text(self.t.rec_aiuto);
                }
                if !self.barra_ridotta {
                    self.comandi(ui, q);
                }
                let end = ui
                    .add(forma::rosso(self.t.termina, 48.0).min_size(egui::vec2(112.0, 48.0)))
                    .on_hover_text(self.t.stop_combinazione);
                Self::publish_end(ui, end.rect);
                if Self::local_end(&end) {
                    self.end();
                }
                let (d, nome) = if self.barra_ridotta {
                    (icone::GIU, tr("Show all the commands"))
                } else {
                    (icone::SU, tr("Make the bar smaller"))
                };
                if forma::icona(ui, d, 34.0, false, nome).clicked() {
                    self.barra_ridotta = !self.barra_ridotta;
                }
            });
        });
    }

    fn comandi(&mut self, ui: &mut egui::Ui, q: &Quadro) {
        let base = Comando {
            scritta: true,
            alto: 48.0,
            colore: Some(theme::text()),
            ..Default::default()
        };
        if self.info.profile.control && q.fault.is_none() {
            let (nome, aiuto) = if q.control_on {
                (self.t.blocca_comandi, self.t.blocca_aiuto)
            } else {
                (tr("Turn commands on"), self.t.bloccati_spiega)
            };
            if (Comando {
                nome,
                aiuto,
                ..base
            })
            .show(ui)
            .clicked()
            {
                self.set_control(!q.control_on);
            }
        }
        if (Comando {
            nome: tr("Phone"),
            aiuto: self.t.tel_spiega,
            acceso: self.telefono || q.phone.connected,
            ..base
        })
        .show(ui)
        .clicked()
        {
            self.telefono = !self.telefono;
        }
        if (Comando {
            nome: self.t.chat,
            acceso: self.chat.open && !self.chat_ridotta,
            nuovi: if self.chat.open && !self.chat_ridotta {
                0
            } else {
                q.unread
            },
            ..base
        })
        .show(ui)
        .clicked()
        {
            self.chat_vista = true;
            if self.chat.open && !self.chat_ridotta {
                self.chat.open = false;
            } else {
                self.chat.open = true;
                self.chat_ridotta = false;
            }
        }
        if (Comando {
            nome: tr("Details"),
            aiuto: tr("Who is helping you and what they can do"),
            acceso: self.dettagli,
            ..base
        })
        .show(ui)
        .clicked()
        {
            self.dettagli = !self.dettagli;
        }
    }

    /// Avvisi e domande sotto la barra: prima ciò che aspetta una risposta.
    fn schede(
        &mut self,
        ui: &mut egui::Ui,
        q: &Quadro,
        shared: &mut ClientShared,
        actions: &mut Vec<ChatAction>,
    ) {
        if let Some(parte) = q.movimento {
            self.scheda_movimento(ui, q, parte, actions);
        }
        if let Some((ok, da)) = self.esito_mov {
            if da.elapsed() < Duration::from_secs(4) {
                let testo = if ok {
                    tr("Confirmed. Stay away from the machine until it stops.")
                } else {
                    tr("Commands stay blocked. You can turn them on from the bar.")
                };
                finestre::riga(ui, if ok { theme::ok() } else { theme::FERMO }, testo, None);
            } else {
                self.esito_mov = None;
            }
        }
        let rosso = egui::Color32::from_rgb(0xFF, 0x5A, 0x52);
        if let Some(e) = self.ferma_errore.clone() {
            finestre::riga(ui, rosso, &f1(self.t.ferma_errore, e), None);
        }
        if let Some(e) = &q.fault {
            let testo = format!("{} {}", self.t.input_ko, f1(self.t.input_ko_errore, e));
            finestre::riga(ui, rosso, &testo, None);
        }
        self.invito(ui, q, shared);
        if shared.session.local_lock {
            finestre::riga(
                ui,
                theme::FERMO,
                &testi::f1(
                    tr("{} blocked your mouse and keyboard. End always works."),
                    self.nome_corto(),
                ),
                None,
            );
        }
        if !shared.session.video {
            finestre::riga(ui, theme::FERMO, self.t.video_pausa, None);
        }
        if let Some((name, org, count)) = self.join_notice.clone() {
            let testo = f1(&f2(self.t.nuovo_tecnico, &name, &org), count);
            if finestre::riga(ui, theme::COMANDA, &testo, Some(self.t.chiudi_avviso)) {
                self.join_notice = None;
            }
        }
        if let Some(nota) = self.party_notes.last().cloned() {
            let testo = format!("{nota} · {}", self.t.attesa_locale);
            if finestre::riga(ui, theme::muted(), &testo, Some(self.t.chiudi_avviso)) {
                self.party_notes.clear();
            }
        }
        if shared.log.segni().is_some() {
            let testo = testi::f1(
                tr("{} is pointing at something on the screen"),
                self.nome_corto(),
            );
            if finestre::riga(ui, theme::COMANDA, &testo, Some(tr("Hide the drawings"))) {
                shared.log.togli_segni();
            }
        }
        self.file_confirm(ui, actions);
        self.presenti(shared);
        if self.telefono || q.phone.connected {
            match self.scheda_telefono(ui, &q.phone, q.locked) {
                Some(PhoneUi::Ask) => actions.push(ChatAction::PhoneAsk),
                Some(PhoneUi::Stop) => actions.push(ChatAction::PhoneStop),
                Some(PhoneUi::Hide) => {
                    shared.log.hide_phone_code();
                    self.telefono = false;
                }
                Some(PhoneUi::Revoke) => {
                    shared.log.revoke_phone_code();
                    self.telefono = false;
                    actions.push(ChatAction::PhoneRevoke);
                }
                None => {}
            }
        } else {
            ters_industry_input::set_phone_rect(0, 0, 0, 0);
        }
        if self.dettagli {
            self.scheda_dettagli(ui, q, shared.session.files, actions);
        }
    }

    fn scheda_movimento(
        &mut self,
        ui: &mut egui::Ui,
        q: &Quadro,
        parte: Parte,
        actions: &mut Vec<ChatAction>,
    ) {
        let mut risposta = None;
        finestre::scheda(ui, 20, 20, Some(450.0), |ui| {
            scena::macchina(ui, egui::vec2(ui.available_width(), 180.0), parte);
            ui.add_space(8.0);
            ui.horizontal_top(|ui| {
                let (r, _) = ui.allocate_exact_size(egui::vec2(40.0, 40.0), egui::Sense::hover());
                let p = ui.painter();
                p.add(egui::Shape::convex_polygon(
                    vec![
                        r.center_top() + egui::vec2(0.0, 2.0),
                        r.right_bottom() - egui::vec2(1.0, 3.0),
                        r.left_bottom() + egui::vec2(1.0, -3.0),
                    ],
                    theme::FERMO,
                    egui::Stroke::new(3.0, theme::FERMO),
                ));
                p.text(
                    r.center() + egui::vec2(0.0, 5.0),
                    egui::Align2::CENTER_CENTER,
                    "!",
                    forma::forte(20.0),
                    egui::Color32::from_rgb(0x1A, 0x1C, 0x20),
                );
                ui.add_space(6.0);
                ui.vertical(|ui| {
                    ui.label(bold(tr("The machine is about to move"), 18.0));
                    let che = match parte {
                        Parte::Asse => tr("{} wants to move an axis. Check in person first."),
                        Parte::Mandrino => {
                            tr("{} wants to run the spindle. Check in person first.")
                        }
                        Parte::Ciclo => tr("{} wants to run a full cycle. Check in person first."),
                    };
                    ui.label(testi::f1(che, self.nome_corto()));
                    ui.add_space(4.0);
                    forma::spunta(
                        ui,
                        &mut self.controllato[0],
                        tr("Nobody is near the machine"),
                    );
                    forma::spunta(
                        ui,
                        &mut self.controllato[1],
                        tr("Doors and guards are closed"),
                    );
                });
            });
            ui.label(
                RichText::new(tr(
                    "In case of danger always use the emergency stop of the machine.",
                ))
                .size(12.0)
                .color(theme::muted()),
            );
            ui.add_space(6.0);
            forma::a_destra(ui, 40.0, |ui| {
                // Un clic simulato dal tecnico non deve poter rispondere.
                let tutto = self.controllato == [true; 2];
                let si = ui.add_enabled(
                    tutto && !q.locked,
                    forma::normale(tr("Confirm the movement"), 40.0),
                );
                if ters_industry_input::local_activation(
                    si.clicked(),
                    si.clicked_by(egui::PointerButton::Primary),
                ) {
                    risposta = Some(true);
                }
                if ui.add(forma::normale(tr("Not now"), 40.0)).clicked() {
                    risposta = Some(false);
                }
            });
        });
        if let Some(ok) = risposta {
            self.esito_mov = Some((ok, Instant::now()));
            self.controllato = [false; 2];
            actions.push(ChatAction::RispondiMovimento(ok));
        }
    }

    /// Un collega del tecnico chiede di entrare.
    fn invito(&mut self, ui: &mut egui::Ui, q: &Quadro, shared: &mut ClientShared) {
        let Some(pending) = shared.pending.clone() else {
            return;
        };
        let present = shared.party.as_ref().map_or(1, |p| p.participants.len());
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let left = pending.answer_by.saturating_sub(now);
        let mut risposta = None;
        finestre::scheda(ui, 20, 20, Some(420.0), |ui| {
            ui.label(bold(
                testi::f1(tr("Let {} in too?"), &pending.technician),
                16.0,
            ));
            ui.label(f2(
                self.t.invito_domanda,
                &pending.technician,
                &pending.technician_org,
            ));
            ui.label(f1(self.t.invito_presenti, present));
            if left > 0 {
                ui.label(
                    RichText::new(f1(self.t.invito_scade, left))
                        .size(12.0)
                        .color(theme::muted()),
                );
            }
            ui.add_space(8.0);
            forma::a_destra(ui, 40.0, |ui| {
                ui.add_enabled_ui(!q.locked, |ui| {
                    if ui
                        .add(forma::normale(self.t.invito_accetta, 40.0))
                        .clicked()
                    {
                        risposta = Some(true);
                    }
                    if ui
                        .add(forma::normale(self.t.invito_rifiuta, 40.0))
                        .clicked()
                    {
                        risposta = Some(false);
                    }
                });
            });
        });
        if let Some(si) = risposta {
            shared.invite_answer = Some((pending, si));
            shared.pending = None;
        }
    }

    /// Chi è entrato, chi è stato tolto. Togliere vale subito su questo PC.
    fn presenti(&mut self, shared: &mut ClientShared) {
        let Some(party) = shared.party.clone() else {
            return;
        };
        self.kicked
            .retain(|n| party.participants.iter().any(|x| x.session_id == *n));
        let names: Vec<String> = party.participants.iter().map(|p| p.name.clone()).collect();
        if !self.seen_party.is_empty() {
            for p in &party.participants {
                if !self.seen_party.contains(&p.name) {
                    self.join_notice =
                        Some((p.name.clone(), p.org.clone(), party.participants.len()));
                    shared
                        .log
                        .fatto("A technician joined", ters_industry_ui_common::Tono::Neutro);
                }
            }
        }
        self.seen_party = names;
        let first = shared.hub.as_ref().map_or(party.room, |h| h.host());
        if let Some(who) = self.chat.scollega.take() {
            // Togliere vale subito su questo PC, senza aspettare il centralino.
            let guest = shared.hub.as_ref().is_some_and(|h| h.kick(who));
            if guest {
                if !self.kicked.contains(&who) {
                    self.kicked.push(who);
                    self.party_op += 1;
                    let left = party.participants.len().saturating_sub(1);
                    self.party_notes.push(format!(
                        "{} · {}",
                        self.party_op,
                        f2(self.t.rimosso_uno, party.label(&who), left)
                    ));
                }
            } else if who == first {
                self.end();
            }
            shared.party_clicks.push(PartyClick::Kick(who));
        }
    }

    /// Chi assiste, permessi, file, aspetto.
    fn scheda_dettagli(
        &mut self,
        ui: &mut egui::Ui,
        q: &Quadro,
        files_now: bool,
        actions: &mut Vec<ChatAction>,
    ) {
        let t = self.t;
        finestre::scheda(ui, 20, 20, Some(420.0), |ui| {
            ui.label(bold(self.info.technician.clone(), 18.0));
            ui.label(
                RichText::new(format!(
                    "{} · {}",
                    self.info.technician_org, self.info.machine
                ))
                .color(theme::muted()),
            );
            ui.label(RichText::new(t.identita).color(theme::ok_text()))
                .on_hover_text(t.identita_aiuto);
            ui.add_space(6.0);
            let p = self.info.profile;
            let comandi = if !p.control {
                t.non_concesso
            } else if q.fault.is_some() {
                t.dispositivo_no
            } else if q.control_on {
                t.abilitato_ora
            } else {
                t.bloccato
            };
            for (a, b) in [
                (t.vedere, t.lo_schermo.to_owned()),
                (t.mouse_tastiera, comandi.to_owned()),
                (t.file, self.file_sub(files_now)),
            ] {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(a).color(theme::muted()));
                    forma::a_destra(ui, 22.0, |ui| {
                        ui.label(b);
                    });
                });
            }
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if p.files
                    && !self.files_revoked
                    && ui.add(forma::normale(t.revoca_file, 32.0)).clicked()
                {
                    self.files_revoked = true;
                    actions.push(ChatAction::RevokeFiles);
                }
                let scuro = theme::is_dark();
                let nome = if scuro {
                    tr("Light theme")
                } else {
                    tr("Dark theme")
                };
                if ui.add(forma::normale(nome, 32.0)).clicked() {
                    aspetto::metti_scuro(ui.ctx(), !scuro);
                }
                let mut e = aspetto::effetti();
                if forma::spunta(ui, &mut e, tr("3D effects")).changed() {
                    aspetto::metti_effetti(e);
                }
            });
            ui.label(
                RichText::new(t.piede_sessione)
                    .size(12.0)
                    .color(theme::muted()),
            );
        });
    }

    /// Finestra della chat, o la sua linguetta sul bordo.
    fn finestra_chat(
        &mut self,
        ctx: &egui::Context,
        log: &mut ChatLog,
        persone: &[Persona],
        actions: &mut Vec<ChatAction>,
    ) {
        if !self.chat.open {
            let n = self.chat.unread(log);
            if finestre::linguetta(ctx, self.t.chat, n, self.chat_y) {
                self.chat.open = true;
                self.chat_vista = true;
            }
            return;
        }
        let alta = self
            .chat_ridotta
            .then(|| self.chat.alta_ridotta(log))
            .flatten();
        let chat = &mut self.chat;
        let e = finestre::chat(ctx, self.t.chat, alta, |ui, ridotta| {
            actions.extend(chat.contenuto(ui, log, true, persone, ridotta));
        });
        if let Some(y) = e.y {
            self.chat_y = Some(y);
        }
        if e.nascondi {
            self.chat.open = false;
        }
        if e.riduci {
            self.chat_ridotta = !self.chat_ridotta && !log.passi().is_empty();
        }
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

    /// Telefono: chiedere il codice, mostrarlo come QR, staccare.
    fn scheda_telefono(
        &mut self,
        ui: &mut egui::Ui,
        st: &PhoneStatus,
        locked: bool,
    ) -> Option<PhoneUi> {
        let t = self.t;
        let mut out = None;
        if st.connected {
            finestre::scheda(ui, 16, 10, None, |ui| {
                ui.horizontal(|ui| {
                    theme::dot(ui, theme::ok(), 4.0);
                    ui.label(testi::f1(
                        tr("Phone connected: {} sees the video and you can talk"),
                        self.nome_corto(),
                    ));
                    let detach = ui.add(forma::normale(t.tel_stacca, 32.0));
                    Self::publish_phone(ui, detach.rect);
                    if ters_industry_input::local_activation(
                        detach.clicked(),
                        detach.clicked_by(egui::PointerButton::Primary),
                    ) {
                        out = Some(PhoneUi::Stop);
                    }
                });
            });
            return out;
        }
        ters_industry_input::set_phone_rect(0, 0, 0, 0);
        finestre::scheda(ui, 20, 24, Some(590.0), |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(270.0);
                    ui.label(bold(tr("Show the machine with the phone"), 18.0));
                    ui.add_space(4.0);
                    for riga in [
                        "1. Open the camera of the phone.",
                        "2. Point at the code and open the page.",
                        "3. Allow camera and microphone.",
                    ] {
                        ui.label(tm(riga));
                    }
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(testi::f1(
                            tr(
                                "Nothing to install. {} sees the video and you can talk. The code lasts 2 minutes.",
                            ),
                            self.nome_corto(),
                        ))
                        .color(theme::muted()),
                    );
                    if let Some(host) = st
                        .url
                        .as_deref()
                        .and_then(|u| u.split("://").nth(1))
                        .and_then(|r| r.split('/').next())
                    {
                        ui.label(
                            RichText::new(f1(t.tel_pagina, host))
                                .size(12.0)
                                .color(theme::muted()),
                        );
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.add(forma::normale(tr("Close"), 40.0)).clicked() {
                            out = Some(PhoneUi::Hide);
                        }
                        if st.url.is_some()
                            && ui.add(forma::normale(t.tel_revoca, 40.0)).clicked()
                        {
                            out = Some(PhoneUi::Revoke);
                        }
                    });
                });
                ui.add_space(12.0);
                if let Some(url) = &st.url {
                    if self.phone_qr.as_ref().is_none_or(|(u, _)| u != url)
                        && let Ok(m) = crate::qr::QrMatrix::encode(url)
                    {
                        let tex = ui.ctx().load_texture(
                            "qr-cellulare",
                            m.image(6),
                            egui::TextureOptions::NEAREST,
                        );
                        self.phone_qr = Some((url.clone(), tex));
                    }
                    if let Some((_, tex)) = &self.phone_qr {
                        egui::Frame::new()
                            .fill(egui::Color32::WHITE)
                            .corner_radius(egui::CornerRadius::same(10))
                            .inner_margin(egui::Margin::same(8))
                            .show(ui, |ui| {
                                ui.add(
                                    egui::Image::new(tex)
                                        .fit_to_exact_size(egui::vec2(226.0, 226.0)),
                                );
                            });
                    }
                } else if st.waiting {
                    ui.spinner();
                    ui.label(t.tel_attesa);
                } else if ui
                    .add_enabled(!locked, forma::primario(tr("Show the code"), 46.0))
                    .clicked()
                {
                    out = Some(PhoneUi::Ask);
                }
            });
        });
        out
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
        if let Some(note) = self.file_notice.clone()
            && finestre::riga(ui, theme::FERMO, &note, Some(t.chiudi_avviso))
        {
            self.file_notice = None;
        }
        if let Some(action) = self.unsent.clone()
            && finestre::riga(ui, theme::FERMO, t.non_inviato, Some(t.riprova))
        {
            self.unsent = None;
            if let ChatAction::File(p) = &action {
                self.send_now = Some(p.clone());
            }
            actions.push(action);
        }
        let Some((path, name, size)) = self.pending_files.first().cloned() else {
            return;
        };
        let mut scelta = None;
        finestre::scheda(ui, 20, 20, Some(420.0), |ui| {
            ui.label(bold(tr("Send this file?"), 16.0));
            ui.label(testi::f3(
                t.conferma_file,
                &name,
                size_label(size),
                &self.info.technician,
            ));
            ui.add_space(8.0);
            forma::a_destra(ui, 40.0, |ui| {
                if ui.add(forma::normale(t.invia_ok, 40.0)).clicked() {
                    scelta = Some(true);
                }
                if ui.add(forma::normale(t.annulla_invio, 40.0)).clicked() {
                    scelta = Some(false);
                }
            });
        });
        match scelta {
            Some(true) => {
                self.pending_files.remove(0);
                self.send_now = Some(path.clone());
                actions.push(ChatAction::File(path));
            }
            Some(false) => {
                self.pending_files.remove(0);
                let _ = std::fs::remove_file(&path);
            }
            None => {}
        }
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
        finestre::pagina(ui, |ui| {
            let (r, _) = ui.allocate_exact_size(egui::vec2(40.0, 40.0), egui::Sense::hover());
            forma::segno(ui.painter(), r, 3.0);
            ui.label(bold(t.finita, 20.0));
            ui.label(bold(tr("Nobody sees your screen any more."), 14.0).color(theme::ok_text()));
            ui.label(RichText::new(reason).color(theme::muted()));
            ui.add_space(8.0);
            let comandi = if !self.info.profile.control {
                t.non_concessi
            } else if control_used {
                t.abilitati_da_te
            } else {
                t.mai_abilitati
            };
            for (a, b) in [
                (
                    t.tecnico,
                    format!("{} ({})", self.info.technician, self.info.technician_org),
                ),
                (t.durata, clock(elapsed)),
                (t.mouse_tastiera, comandi.to_owned()),
                (t.file, f2(t.file_conti, files_in, files_out)),
            ] {
                ui.separator();
                ui.horizontal_top(|ui| {
                    ui.label(RichText::new(a).color(theme::muted()));
                    forma::a_destra(ui, 20.0, |ui| {
                        ui.add(egui::Label::new(b).wrap().halign(egui::Align::RIGHT));
                    });
                });
            }
            if let Some(s) = &self.sospesi {
                let mut righe: Vec<String> = s
                    .files
                    .iter()
                    .map(|n| format!("{}: {n}", t.file_non_inviato))
                    .collect();
                if s.istruzioni > 0 {
                    righe.push(f1(t.istruzioni_aperte, s.istruzioni));
                }
                righe.extend(
                    s.incoming
                        .iter()
                        .map(|n| format!("{}: {n}", t.file_incompleto)),
                );
                righe.extend(
                    s.queued
                        .iter()
                        .map(|n| format!("{}: {n}", t.file_in_coda_fine)),
                );
                for r in righe {
                    ui.label(RichText::new(r).color(theme::danger_text()));
                }
            }
            let mut apri = None;
            if let Ok(s) = self.shared.lock()
                && let Ok(files) = s.files.lock()
            {
                for e in &files.esiti {
                    ui.label(
                        RichText::new(format!("{} · {}", e.name, e.stato.testo(t))).size(12.0),
                    )
                    .on_hover_text(e.path.display().to_string());
                }
                if files_in > 0
                    && ui
                        .add(forma::normale(t.apri_cartella, 32.0))
                        .on_hover_text(files.dest.display().to_string())
                        .clicked()
                {
                    apri = Some(files.dest.clone());
                }
            }
            if let Some(p) = apri {
                open_receive_folder(&p);
            }
            ui.add_space(6.0);
            match &self.notes {
                None => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(RichText::new(t.salvo_registro).color(theme::muted()));
                    });
                }
                Some(n) => {
                    for m in n {
                        ui.label(RichText::new(tm(m)).size(12.0).color(theme::muted()));
                    }
                }
            }
            ui.add_space(12.0);
            forma::a_destra(ui, 40.0, |ui| {
                let pronto = self.notes.is_some();
                if self.offer_new
                    && ui
                        .add_enabled(pronto, forma::primario(tr("New support"), 40.0))
                        .clicked()
                {
                    choice = Some(EndChoice::New);
                }
                if ui
                    .add_enabled(pronto, forma::normale(tr("Close"), 40.0))
                    .on_hover_text(t.chiudi_ters_industry)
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

/// Stato della sessione per un fotogramma.
struct Quadro {
    elapsed: Duration,
    recording: bool,
    control_on: bool,
    locked: bool,
    fault: Option<String>,
    phone: PhoneStatus,
    movimento: Option<Parte>,
    unread: usize,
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
