//! Cellulare del cliente nella finestra del tecnico: crea l'invito, lo manda
//! al PC del cliente (che mostra il QR), riceve video e audio e manda la voce
//! del tecnico.

use std::sync::Arc;

use eframe::egui;
use irss_phone::tecnico::{self, Cellulare, Notizia};
use irss_transport::RelayClient;
use irss_ui_common::art::{self, Icon};
use irss_ui_common::{ChatAction, ChatLog, theme};
use tokio::sync::oneshot;

use crate::audio::Audio;

/// Quanto serve per aprire il tunnel del cellulare.
#[derive(Clone)]
pub struct PhoneLink {
    /// Runtime della rete.
    pub rt: tokio::runtime::Handle,
    /// Collegamento al centralino.
    pub client: Arc<RelayClient>,
    /// Sessione in corso.
    pub session: [u8; 16],
    /// Accesso del tecnico al centralino.
    pub token: [u8; 16],
}

impl std::fmt::Debug for PhoneLink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PhoneLink").finish_non_exhaustive()
    }
}

/// Stato del cellulare nella finestra del tecnico.
#[derive(Default)]
pub struct PhonePanel {
    link: Option<PhoneLink>,
    starting: Option<oneshot::Receiver<Result<Cellulare, String>>>,
    cell: Option<Cellulare>,
    /// Indirizzo mandato al cliente (contiene il segreto: solo in memoria).
    url: Option<String>,
    /// Quando è nato l'invito in `url`.
    url_since: Option<std::time::Instant>,
    connected: bool,
    tex: Option<egui::TextureHandle>,
    images: u64,
    audio: Option<Audio>,
    asks: u32,
    stops: u32,
    /// Finestra del video aperta.
    pub open: bool,
    /// Ultimo avviso da mostrare.
    pub note: Option<String>,
}

impl std::fmt::Debug for PhonePanel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PhonePanel")
            .field("connected", &self.connected)
            .field("images", &self.images)
            .finish_non_exhaustive()
    }
}

impl PhonePanel {
    /// Pannello per una sessione; senza `link` il cellulare non è disponibile.
    pub fn new(link: Option<PhoneLink>) -> Self {
        PhonePanel {
            link,
            ..Default::default()
        }
    }

    /// Il centralino della sessione permette il cellulare.
    pub fn available(&self) -> bool {
        self.link.is_some()
    }

    /// Cellulare collegato.
    pub fn connected(&self) -> bool {
        self.connected
    }

    /// Invito in preparazione o in attesa del telefono.
    pub fn pending(&self) -> bool {
        self.starting.is_some() || (self.cell.is_some() && !self.connected)
    }

    /// Fa comparire il QR sul PC del cliente: crea l'invito o rimanda quello
    /// ancora valido.
    pub fn start(&mut self) -> Vec<ChatAction> {
        if self.connected {
            self.open = true;
            return vec![ChatAction::PhoneState(true)];
        }
        if let Some(u) = &self.url {
            let life = std::time::Duration::from_secs(irss_phone::invito::DURATA_SECONDI - 30);
            if self.url_since.is_some_and(|t| t.elapsed() < life) {
                return vec![ChatAction::PhoneInvite(u.clone())];
            }
            // Scaduto o quasi: il centralino rifiuterebbe quel QR.
            self.reset();
        }
        if self.starting.is_some() {
            return Vec::new();
        }
        let Some(l) = self.link.clone() else {
            self.note = Some("The phone is not available with this broker.".into());
            return Vec::new();
        };
        let (tx, rx) = oneshot::channel();
        l.rt.spawn(async move {
            let r = tecnico::avvia(&l.client, l.session, l.token).await;
            let _ = tx.send(r);
        });
        self.starting = Some(rx);
        self.note = None;
        Vec::new()
    }

    /// Stacca il cellulare (dal tecnico o perché il cliente l'ha chiesto).
    pub fn stop(&mut self) -> Vec<ChatAction> {
        let was = self.cell.is_some() || self.starting.is_some();
        self.reset();
        if was {
            vec![ChatAction::PhoneState(false)]
        } else {
            Vec::new()
        }
    }

    /// Spegne il microfono: la sessione non è più quella visibile e il tecnico
    /// parla con un altro cliente.
    pub fn mute(&self) {
        if let Some(a) = &self.audio {
            a.imposta_muto(true);
        }
    }

    fn reset(&mut self) {
        if let Some(mut c) = self.cell.take() {
            c.chiudi();
        }
        self.starting = None;
        self.url = None;
        self.connected = false;
        self.audio = None;
    }

    /// Da chiamare a ogni disegno: richieste del cliente nella chat, invito
    /// pronto, notizie del telefono. Restituisce i messaggi per il cliente.
    pub fn poll(&mut self, ctx: &egui::Context, log: &ChatLog) -> Vec<ChatAction> {
        let mut out = Vec::new();
        let st = log.phone();
        if st.asks > self.asks {
            // Il cliente ha chiesto il codice: si risponde da soli.
            self.asks = st.asks;
            out.extend(self.start());
        }
        if st.stops > self.stops {
            self.stops = st.stops;
            self.reset();
            self.note = Some("The customer disconnected the phone.".into());
        }
        if let Some(rx) = &mut self.starting {
            match rx.try_recv() {
                Ok(Ok(c)) => {
                    self.starting = None;
                    match c.indirizzo() {
                        Some(u) if irss_chat::valid_phone_url(&u) => {
                            out.push(ChatAction::PhoneInvite(u.clone()));
                            self.url = Some(u);
                            self.url_since = Some(std::time::Instant::now());
                            self.cell = Some(c);
                        }
                        _ => {
                            self.note =
                                Some("The broker has no HTTPS address for the phone page.".into());
                            out.push(ChatAction::PhoneState(false));
                        }
                    }
                }
                Ok(Err(e)) => {
                    self.starting = None;
                    self.note = Some(format!("Phone not available: {e}"));
                    out.push(ChatAction::PhoneState(false));
                }
                Err(oneshot::error::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(100));
                }
                Err(oneshot::error::TryRecvError::Closed) => {
                    self.starting = None;
                    out.push(ChatAction::PhoneState(false));
                }
            }
        }
        let mut closed = None;
        let mut frame = None;
        if let Some(c) = &mut self.cell {
            while let Ok(n) = c.notizie.try_recv() {
                match n {
                    Notizia::Offerta => {}
                    Notizia::Collegato => {
                        if !self.connected {
                            self.connected = true;
                            self.open = true;
                            self.url = None;
                            let a = Audio::apri(c.microfono.clone());
                            if let Some(w) = a.avvisi.first() {
                                self.note = Some(w.clone());
                            }
                            self.audio = Some(a);
                            out.push(ChatAction::PhoneState(true));
                        }
                    }
                    Notizia::Immagine(f) => frame = Some(f),
                    Notizia::Audio(pcm) => {
                        if let Some(a) = &self.audio {
                            a.suona(&pcm);
                        }
                    }
                    Notizia::Chiuso(m) => closed = Some(m),
                }
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(40));
        }
        if let Some(f) = frame {
            self.images += 1;
            let img = egui::ColorImage::from_rgba_unmultiplied(
                [f.width as usize, f.height as usize],
                &f.rgba,
            );
            match &mut self.tex {
                Some(t) => t.set(img, egui::TextureOptions::LINEAR),
                None => {
                    self.tex =
                        Some(ctx.load_texture("cellulare", img, egui::TextureOptions::LINEAR))
                }
            }
        }
        if let Some(m) = closed {
            self.reset();
            self.note = Some(format!("Phone: {m}."));
            out.push(ChatAction::PhoneState(false));
        }
        out
    }

    /// Finestra spostabile e ridimensionabile con il video del telefono.
    pub fn window(&mut self, ctx: &egui::Context) -> Vec<ChatAction> {
        let mut out = Vec::new();
        if !self.open {
            return out;
        }
        let mut open = true;
        egui::Window::new("Customer's phone")
            .id(egui::Id::unique("finestra-cellulare"))
            .open(&mut open)
            .resizable(true)
            .default_size([360.0, 520.0])
            .min_size([200.0, 200.0])
            .default_pos(ctx.content_rect().right_top() + egui::vec2(-820.0, 90.0))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let (txt, col) = if self.connected {
                        ("Live video and audio", theme::OK)
                    } else if self.pending() {
                        ("The customer must scan the QR", theme::MUTED)
                    } else {
                        ("Not connected", theme::MUTED)
                    };
                    ui.label(egui::RichText::new(txt).color(col));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if self.cell.is_some() || self.starting.is_some() {
                            if ui
                                .add(
                                    egui::Button::new(
                                        irss_ui_common::bold("Disconnect", 13.0)
                                            .color(theme::DANGER_TEXT),
                                    )
                                    .fill(theme::DANGER_SOFT),
                                )
                                .clicked()
                            {
                                out.extend(self.stop());
                            }
                        } else if ui
                            .add(theme::primary("Show the QR to the customer", 13.0))
                            .clicked()
                        {
                            out.extend(self.start());
                        }
                        if let Some(a) = self.audio.as_ref().filter(|a| a.microfono) {
                            let muto = a.muto();
                            let (fill, fg, tip) = if muto {
                                (
                                    theme::DANGER_SOFT,
                                    theme::DANGER_TEXT,
                                    "Turn the microphone back on",
                                )
                            } else {
                                (theme::OK_SOFT, theme::OK, "Turn the microphone off")
                            };
                            if art::icon_button(ui, Icon::Mic, fill, fg, tip).clicked() {
                                a.imposta_muto(!muto);
                            }
                        }
                    });
                });
                if let Some(n) = &self.note {
                    ui.label(egui::RichText::new(n).small().color(theme::MUTED));
                }
                let r = ui.available_rect_before_wrap();
                match (&self.tex, self.connected) {
                    (Some(t), true) => {
                        let s = t.resolution_vec2();
                        let k = (r.width() / s.x).min(r.height() / s.y).max(0.01);
                        ui.centered_and_justified(|ui| {
                            ui.add(egui::Image::new((t.id(), s * k)));
                        });
                    }
                    _ => {
                        ui.allocate_ui(r.size(), |ui| {
                            ui.centered_and_justified(|ui| {
                                art::icon(ui, Icon::Phone, 64.0, theme::LINE);
                            });
                        });
                    }
                }
            });
        if !open {
            self.open = false;
        }
        out
    }
}
