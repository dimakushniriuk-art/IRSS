//! Cellulare del cliente nella finestra del tecnico: crea l'invito, lo manda
//! al PC del cliente (che mostra il QR), riceve video e audio e manda la voce
//! del tecnico.

use std::sync::Arc;
use ters_industry_ui_common::lingua::{t, tm};

use eframe::egui;
use ters_industry_phone::tecnico::{self, Cellulare, Notizia};
use ters_industry_transport::RelayClient;
use ters_industry_ui_common::forma::{self, Comando, icone};
use ters_industry_ui_common::{ChatAction, ChatLog, theme};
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
    revokes: u32,
    /// Il telefono si è appena collegato: la finestra va mostrata.
    pub open: bool,
    /// Ultima immagine, per la foto.
    ultima: Option<egui::ColorImage>,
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

/// Che cosa ha chiesto il tecnico nella finestra del telefono.
#[derive(Default)]
pub struct EsitoTel {
    /// Messaggi per il cliente.
    pub azioni: Vec<ChatAction>,
    /// Telefono grande, o di nuovo piccolo.
    pub ingrandisci: bool,
    /// Foto da mettere in chat.
    pub foto: Option<egui::ColorImage>,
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
            return vec![ChatAction::PhoneState(true)];
        }
        if let Some(u) = &self.url {
            let life =
                std::time::Duration::from_secs(ters_industry_phone::invito::DURATA_SECONDI - 30);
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
            self.note = Some(t("The phone is not available with this broker.").into());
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
        self.ultima = None;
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
            self.note = Some(t("The customer disconnected the phone.").into());
        }
        if st.revokes > self.revokes {
            // Chiude il tunnel: il centralino dimentica l'invito e il QR vecchio è rifiutato.
            self.revokes = st.revokes;
            self.reset();
            self.note = Some(t("The customer revoked the phone code.").into());
        }
        if let Some(rx) = &mut self.starting {
            match rx.try_recv() {
                Ok(Ok(c)) => {
                    self.starting = None;
                    match c.indirizzo() {
                        Some(u) if ters_industry_chat::valid_phone_url(&u) => {
                            out.push(ChatAction::PhoneInvite(u.clone()));
                            self.url = Some(u);
                            self.url_since = Some(std::time::Instant::now());
                            self.cell = Some(c);
                        }
                        _ => {
                            self.note = Some(
                                t("The broker has no HTTPS address for the phone page.").into(),
                            );
                        }
                    }
                }
                Ok(Err(e)) => {
                    self.starting = None;
                    self.note = Some(tm(&format!("Phone not available: {e}")));
                }
                Err(oneshot::error::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(100));
                }
                Err(oneshot::error::TryRecvError::Closed) => {
                    self.starting = None;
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
            self.ultima = Some(img.clone());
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
            self.note = Some(tm(&format!("Phone: {m}.")));
            out.push(ChatAction::PhoneState(false));
        }
        out
    }

    /// Comandi nella testata, disegnati da destra a sinistra.
    pub fn comandi(&mut self, ui: &mut egui::Ui, grande: bool, e: &mut EsitoTel) {
        if (Comando {
            nome: "QR",
            aiuto: t("Show the QR to the customer"),
            scritta: true,
            alto: 26.0,
            ..Default::default()
        })
        .show(ui)
        .clicked()
        {
            if self.connected {
                e.azioni.extend(self.stop());
            }
            e.azioni.extend(self.start());
        }
        if forma::icona(
            ui,
            icone::INGRANDISCI,
            26.0,
            grande,
            if grande {
                t("Make the phone smaller")
            } else {
                t("Large phone, small PC")
            },
        )
        .clicked()
        {
            e.ingrandisci = true;
        }
        if let Some(a) = self.audio.as_ref().filter(|a| a.microfono) {
            let muto = a.muto();
            let (d, nome) = if muto {
                (icone::MUTO, t("Turn the microphone back on"))
            } else {
                (icone::MICROFONO, t("Turn the microphone off"))
            };
            if forma::icona(ui, d, 26.0, !muto, nome).clicked() {
                a.imposta_muto(!muto);
            }
        }
        if self.connected
            && self.ultima.is_some()
            && forma::icona(
                ui,
                icone::FOTO,
                26.0,
                false,
                t("Take a photo and put it in the chat"),
            )
            .clicked()
        {
            e.foto = self.ultima.clone();
        }
    }

    /// Video del telefono, oppure che cosa deve fare il cliente.
    pub fn corpo(&mut self, ui: &mut egui::Ui, e: &mut EsitoTel) {
        let r = ui.available_rect_before_wrap();
        if let (Some(tex), true) = (&self.tex, self.connected) {
            ui.painter().rect_filled(r, 0.0, egui::Color32::BLACK);
            let s = tex.resolution_vec2();
            let k = (r.width() / s.x).min(r.height() / s.y).max(0.01);
            ui.painter().image(
                tex.id(),
                egui::Rect::from_center_size(r.center(), s * k),
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
            let mut righe = vec![(t("Live").to_owned(), theme::ok(), false)];
            if let Some(a) = &self.audio {
                let (testo, guasto) = stato_audio(a.microfono, a.muto(), &a.avvisi);
                if guasto || a.muto() || !a.microfono {
                    righe.push((testo, theme::FERMO, guasto));
                }
            }
            let mut y = r.top() + 8.0;
            for (testo, c, _) in righe {
                let g = ui.painter().layout(
                    testo,
                    egui::FontId::proportional(12.0),
                    egui::Color32::WHITE,
                    (r.width() - 40.0).max(60.0),
                );
                let q = egui::Rect::from_min_size(
                    egui::pos2(r.left() + 8.0, y),
                    g.size() + egui::vec2(27.0, 6.0),
                );
                ui.painter().rect_filled(
                    q,
                    egui::CornerRadius::same(8),
                    egui::Color32::from_black_alpha(185),
                );
                ui.painter()
                    .circle_filled(egui::pos2(q.left() + 11.0, q.center().y), 3.5, c);
                ui.painter()
                    .galley(q.min + egui::vec2(19.0, 3.0), g, egui::Color32::WHITE);
                y = q.bottom() + 6.0;
            }
            return;
        }
        ui.vertical_centered(|ui| {
            ui.add_space(((r.height() - 190.0) / 2.0).max(8.0));
            let (q, _) = ui.allocate_exact_size(egui::vec2(44.0, 44.0), egui::Sense::hover());
            forma::dipingi(ui.painter(), q, icone::TELEFONO, theme::muted(), 1.3);
            let invito = self.url.is_some();
            ui.label(ters_industry_ui_common::bold(
                if invito {
                    t("The QR is on the customer's screen")
                } else if self.pending() {
                    t("Preparing the QR...")
                } else {
                    t("Not connected")
                },
                16.0,
            ));
            if invito {
                ui.label(
                    egui::RichText::new(t(
                        "They scan it with the phone and allow camera and microphone. It lasts 2 minutes.",
                    ))
                    .color(theme::muted()),
                );
            }
            if let Some(n) = &self.note {
                ui.label(egui::RichText::new(n).color(theme::muted()));
            }
            ui.add_space(4.0);
            if self.pending() {
                if ui.add(forma::normale(t("Disconnect"), 32.0)).clicked() {
                    e.azioni.extend(self.stop());
                }
            } else if ui
                .add(forma::primario(t("Show the QR to the customer"), 32.0))
                .clicked()
            {
                e.azioni.extend(self.start());
            }
        });
    }
}

/// Che cosa sente il cliente e che cosa manca, in parole. Vero se c'è un guasto.
fn stato_audio(microfono: bool, muto: bool, avvisi: &[String]) -> (String, bool) {
    let voce = match (microfono, muto) {
        (true, false) => t("Microphone on: the customer hears you"),
        (true, true) => t("Microphone off: the customer does not hear you"),
        (false, _) => t("The customer cannot hear you"),
    };
    if avvisi.is_empty() {
        (voce.into(), false)
    } else {
        (
            format!(
                "{voce} · {}",
                avvisi.iter().map(|a| tm(a)).collect::<Vec<_>>().join(" · ")
            ),
            true,
        )
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn stato_audio_dice_chi_sente_e_tutti_i_guasti() {
        assert_eq!(
            super::stato_audio(true, false, &[]),
            ("Microphone on: the customer hears you".into(), false)
        );
        assert!(
            super::stato_audio(true, true, &[])
                .0
                .contains("does not hear")
        );
        let guasti = [
            "No microphone on this PC.".to_string(),
            "No speaker on this PC.".to_string(),
        ];
        let (t, guasto) = super::stato_audio(false, false, &guasti);
        assert!(
            guasto && t.contains("cannot hear") && t.contains("No speaker"),
            "{t}"
        );
    }
}
