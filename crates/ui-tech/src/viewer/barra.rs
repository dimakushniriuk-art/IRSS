//! Barra in alto, menu «Altro», linea della storia in basso, avvisi, conferma
//! dei movimenti.

use super::{Viewer, Vista, clock, etichetta_schermo, passo_zoom, rate_text, testo_scala};
use crate::stato::{self, Comando as Stato};
use eframe::egui;
use egui::{Color32, CornerRadius, Rect, Sense, Stroke, pos2, vec2};
use std::time::Duration;
use ters_industry_ui_common::forma::{self, Comando, icone};
use ters_industry_ui_common::lingua::{self, t, tm};
use ters_industry_ui_common::{ChatAction, Parte, Tono, aspetto, bold, nome_parte, scena, theme};

/// Altezza della barra in alto.
pub(crate) const BARRA: f32 = 52.0;
/// Altezza della linea della storia.
const STORIA: f32 = 36.0;

/// Una macchina aperta, per la barra.
#[derive(Debug, Clone)]
pub struct Scheda {
    /// Macchina.
    pub nome: String,
    /// Cliente.
    pub cliente: String,
    /// Stato per esteso.
    pub aiuto: String,
    /// Messaggi nuovi.
    pub nuovi: usize,
    /// È quella in vista.
    pub attiva: bool,
}

/// Che cosa si è scelto nella barra oltre alla sessione.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SceltaBarra {
    /// Passare a un'altra macchina (posto nell'elenco).
    Apri(usize),
    /// Collegarsi a un'altra macchina.
    Nuova,
    /// Nascondere i dati e lasciare aperte le sessioni.
    Blocca,
    /// Cambiare la lingua del programma.
    Lingua,
}

fn tinta(tono: Tono) -> Color32 {
    match tono {
        Tono::Neutro => theme::muted(),
        Tono::Bene => theme::ok(),
        Tono::Attenzione => theme::FERMO,
        Tono::Rosso => Color32::from_rgb(0xFF, 0x5A, 0x52),
        Tono::Dato => theme::text(),
    }
}

impl Viewer {
    /// Il movimento chiesto aspetta il cliente: il comando resta fermo.
    pub(super) fn movimento_in_attesa(&self) -> bool {
        self.link.movimento_in_attesa()
    }

    /// Colore dello stato: blu comando io, giallo tutto fermo, grigio guardo.
    pub(super) fn colore_stato(&self) -> Color32 {
        if self.movimento_in_attesa() {
            theme::FERMO
        } else if self.control_on && !self.guarda {
            theme::COMANDA
        } else if self.info.granted.control && !self.control_on {
            theme::FERMO
        } else {
            theme::GUARDA
        }
    }

    /// Barra intera, o solo tempo e «Termina» quando è nascosta.
    pub(super) fn barra(
        &mut self,
        ui: &mut egui::Ui,
        active: bool,
        elapsed: Duration,
        unread: usize,
        schede: &[Scheda],
    ) {
        if !self.barra {
            return;
        }
        egui::Panel::top("barra-sessione")
            .exact_size(BARRA)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(theme::bg())
                    .inner_margin(egui::Margin {
                        left: 14,
                        right: 6,
                        top: 8,
                        bottom: 8,
                    }),
            )
            .show(ui, |ui| {
                forma::trascina_finestra(ui, ui.max_rect().expand2(vec2(6.0, 8.0)));
                ui.horizontal(|ui| {
                    ui.set_height(36.0);
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let (r, _) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::hover());
                    forma::segno(ui.painter(), r, 0.0);
                    let largo = ui.ctx().content_rect().width();
                    self.schede(ui, schede, largo);
                    ui.add_space(6.0);
                    self.chi_comanda(ui, active);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        forma::comandi_finestra_al_contrario(ui);
                        ui.add_space(4.0);
                        if active {
                            if ui.add(forma::rosso(t("End"), 36.0)).clicked() {
                                self.confirm_end = true;
                            }
                        } else if ui.add(forma::primario(t("Summary"), 36.0)).clicked() {
                            self.show_summary = true;
                        }
                        ui.add_space(4.0);
                        if forma::icona(
                            ui,
                            icone::SU,
                            34.0,
                            false,
                            t("Hide the bars: time and End stay"),
                        )
                        .clicked()
                        {
                            self.barra = false;
                        }
                        self.strumenti(ui, active, unread, largo >= 1380.0);
                    });
                });
            });
        self.storia(ui, elapsed);
    }

    fn schede(&mut self, ui: &mut egui::Ui, schede: &[Scheda], largo: f32) {
        let tante = schede.len() as f32;
        let max = ((largo - 900.0) / tante.max(1.0)).clamp(70.0, 260.0);
        for (i, s) in schede.iter().enumerate() {
            let (corpo, c) = if s.attiva {
                (18.0, theme::text())
            } else {
                (14.0, theme::muted())
            };
            let g = ui
                .painter()
                .layout_no_wrap(s.nome.clone(), forma::forte(corpo), c);
            let mut lavoro = egui::text::LayoutJob::single_section(
                s.cliente.clone(),
                egui::TextFormat::simple(egui::FontId::proportional(14.0), theme::muted()),
            );
            let resto = max - g.size().x - 24.0;
            lavoro.wrap = egui::text::TextWrapping::truncate_at_width(resto.max(0.0));
            let g2 = (s.attiva && resto > 40.0).then(|| ui.painter().layout_job(lavoro));
            let w = 16.0
                + g.size().x
                + g2.as_ref().map_or(0.0, |g| g.size().x + 8.0)
                + if s.nuovi > 0 { 24.0 } else { 0.0 };
            let (r, resp) = ui.allocate_exact_size(vec2(w, 36.0), Sense::click());
            if resp.hovered() {
                ui.painter()
                    .rect_filled(r, CornerRadius::same(10), theme::fill());
            }
            let mut x = r.left() + 8.0;
            let gx = g.size();
            ui.painter()
                .galley(pos2(x, r.center().y - gx.y / 2.0), g, c);
            x += gx.x + 8.0;
            if let Some(g2) = g2 {
                let s = g2.size();
                ui.painter()
                    .galley(pos2(x, r.center().y - s.y / 2.0 + 1.0), g2, theme::muted());
                x += s.x + 8.0;
            }
            forma::contatore(ui.painter(), pos2(x + 8.0, r.center().y), s.nuovi);
            ters_industry_ui_common::art::accessibile(ui, &resp, &s.aiuto);
            if resp.clicked() && !s.attiva {
                self.scelta = Some(SceltaBarra::Apri(i));
            }
            resp.on_hover_text(&s.aiuto);
        }
        if forma::icona(ui, icone::PIU, 34.0, false, t("Open another machine")).clicked() {
            self.scelta = Some(SceltaBarra::Nuova);
        }
    }

    fn chi_comanda(&mut self, ui: &mut egui::Ui, active: bool) {
        let concesso = self.info.granted.control;
        let attesa = self.movimento_in_attesa();
        let comando = self.control_on && !self.guarda && !attesa;
        let colore = match self.colore_stato() {
            c if c == theme::FERMO => Color32::from_rgb(0xA8, 0x68, 0x00),
            c if c == theme::COMANDA => theme::accent(),
            _ => Color32::from_rgb(0x5D, 0x66, 0x75),
        };
        let aiuto = if !concesso {
            t("The customer did not grant mouse and keyboard")
        } else if attesa {
            t("Wait for the customer's confirmation")
        } else if self.control_on {
            t("Use the customer's mouse and keyboard")
        } else {
            t("The customer blocked the commands: press to ask")
        };
        ui.add_enabled_ui(active && concesso && !attesa, |ui| {
            match forma::scelta(
                ui,
                &[
                    (t("You control"), aiuto),
                    (t("View only"), t("You look without touching anything")),
                ],
                usize::from(!comando),
                colore,
            ) {
                Some(0) => {
                    self.guarda = false;
                    if !self.control_on {
                        self.ask_control();
                    }
                }
                Some(1) => {
                    self.guarda = true;
                    self.take_back();
                }
                _ => {}
            }
        });
    }

    /// Strumenti a destra. Si disegnano da destra a sinistra.
    fn strumenti(&mut self, ui: &mut egui::Ui, active: bool, unread: usize, scritta: bool) {
        let base = Comando {
            scritta,
            alto: 36.0,
            ..Default::default()
        };
        let altro = Comando {
            icona: icone::ALTRO,
            nome: t("More"),
            aiuto: t("Screen, windows, keys and settings"),
            ..base
        }
        .show(ui);
        egui::Popup::menu(&altro)
            .align(egui::RectAlign::BOTTOM_END)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .frame(forma::foglio(6).corner_radius(CornerRadius::same(16)))
            .show(|ui| self.menu_altro(ui, active));
        if (Comando {
            icona: icone::CHAT,
            nome: t("Chat"),
            aiuto: t("Show or hide chat and steps"),
            acceso: self.chat.open,
            nuovi: if self.chat.open { 0 } else { unread },
            ..base
        })
        .show(ui)
        .clicked()
        {
            self.chat.open = !self.chat.open;
        }
        ui.add_enabled_ui(active, |ui| {
            let rec = self.recording.is_some();
            if (Comando {
                icona: icone::REC,
                nome: if rec || self.record_wait.is_some() {
                    t("Stop recording")
                } else {
                    t("Record")
                },
                aiuto: t("The customer always sees that you are recording"),
                acceso: rec,
                colore: rec.then(theme::danger_text),
                ..base
            })
            .show(ui)
            .clicked()
            {
                self.toggle_record();
            }
        });
        let file = active && self.info.granted.files && self.link.files_ui().allowed;
        ui.add_enabled_ui(file, |ui| {
            if (Comando {
                icona: icone::FILE,
                nome: t("Files"),
                aiuto: t("Exchange files with the customer's PC"),
                acceso: self.chat.file_aperti(),
                ..base
            })
            .show(ui)
            .clicked()
            {
                self.take_back();
                self.chat.apri_file();
            }
        });
        let attesa = self.movimento_in_attesa();
        ui.add_enabled_ui(active && !attesa, |ui| {
            if (Comando {
                icona: icone::MOVIMENTO,
                nome: t("Movement"),
                aiuto: t("Ask for confirmation before moving the machine"),
                acceso: attesa,
                ..base
            })
            .show(ui)
            .clicked()
            {
                self.take_back();
                self.chiede_movimento = Some(Parte::Asse);
            }
        });
        if self.phone.available() {
            ui.add_enabled_ui(active, |ui| {
                if (Comando {
                    icona: icone::TELEFONO,
                    nome: t("Phone"),
                    aiuto: t("Show or hide the phone video"),
                    acceso: self.vista != Vista::Pc,
                    ..base
                })
                .show(ui)
                .clicked()
                {
                    self.phone_button();
                }
            });
        }
        ui.add_enabled_ui(active && self.tex.is_some(), |ui| {
            if (Comando {
                icona: icone::INDICA,
                nome: t("Point"),
                aiuto: t("Point and draw on the customer's screen"),
                acceso: self.disegno.acceso,
                ..base
            })
            .show(ui)
            .clicked()
            {
                self.take_back();
                if self.vista == Vista::Telefono {
                    self.vista = Vista::Insieme;
                }
                self.disegno.acceso = !self.disegno.acceso;
            }
        });
    }

    fn menu_altro(&mut self, ui: &mut egui::Ui, active: bool) {
        ui.set_width(280.0);
        ui.spacing_mut().item_spacing.y = 0.0;
        egui::ScrollArea::vertical()
            .max_height((ui.ctx().content_rect().height() - 100.0).max(160.0))
            .show(ui, |ui| {
                self.menu_cliente(ui, active);
                self.menu_schermo(ui, active);
                self.menu_finestre(ui);
                forma::gruppo(ui, t("Settings"));
                let scuro = theme::is_dark();
                let nome = if scuro {
                    t("Light theme")
                } else {
                    t("Dark theme")
                };
                if forma::voce(ui, false, nome, "") {
                    aspetto::metti_scuro(ui.ctx(), !scuro);
                }
                if forma::voce(
                    ui,
                    aspetto::effetti(),
                    t("3D effects"),
                    t("If the PC is slow, turn them off"),
                ) {
                    aspetto::metti_effetti(!aspetto::effetti());
                }
                if forma::voce(
                    ui,
                    aspetto::bordi(),
                    t("Windows borders"),
                    t("Use the title bar of Windows"),
                ) {
                    aspetto::metti_bordi(!aspetto::bordi());
                    ui.ctx()
                        .send_viewport_cmd(egui::ViewportCommand::Decorations(aspetto::bordi()));
                }
                let altra = if lingua::attuale() == "it" {
                    "English"
                } else {
                    "Italiano"
                };
                if forma::voce(ui, false, altra, t("The chat language is separate")) {
                    self.scelta = Some(SceltaBarra::Lingua);
                }
                if forma::voce(ui, false, t("Lock the console"), t("Sessions stay open")) {
                    self.scelta = Some(SceltaBarra::Blocca);
                    ui.close();
                }
            });
    }

    fn menu_cliente(&mut self, ui: &mut egui::Ui, active: bool) {
        let s = self.stato_sessione();
        let (invito, g) = (
            self.shared.lock().ok().and_then(|s| s.invite.clone()),
            self.info.granted,
        );
        forma::gruppo(ui, t("Customer's PC"));
        ui.add_enabled_ui(active, |ui| {
            if self.remote_focus
                && forma::voce(
                    ui,
                    false,
                    t("Release mouse and keyboard"),
                    t("Ctrl+Shift+F9 does the same"),
                )
            {
                self.take_back();
                ui.close();
            }
            let pieno = self.info.complete;
            ui.add_enabled_ui(pieno, |ui| {
                if forma::voce(
                    ui,
                    false,
                    if lingua::attuale() == "it" {
                        "Ctrl + Alt + Canc"
                    } else {
                        "Ctrl + Alt + Del"
                    },
                    t("Send Ctrl+Alt+Del to the customer's PC"),
                ) {
                    self.chiedi_sas();
                    ui.close();
                }
                if forma::voce(
                    ui,
                    s.local_lock,
                    t("Block the customer's mouse and keyboard"),
                    t("Stopping always stays in their hands"),
                ) {
                    self.toggle_session(|s| s.local_lock = !s.local_lock);
                }
                if forma::voce(
                    ui,
                    s.privacy,
                    t("Black out the customer's screen"),
                    t("They see only your name and End"),
                ) {
                    self.toggle_session(|s| s.privacy = !s.privacy);
                }
            });
            if forma::voce(
                ui,
                !s.video,
                t("Pause video"),
                t("The connection stays open"),
            ) {
                self.toggle_session(|s| s.video = !s.video);
            }
            ui.add_enabled_ui(g.files, |ui| {
                if forma::voce(
                    ui,
                    g.files && s.files,
                    t("File transfer"),
                    t("On or paused, both ways"),
                ) {
                    self.toggle_session(|s| s.files = !s.files);
                }
            });
            if let Some(c) = invito
                && forma::voce(
                    ui,
                    false,
                    &tm(&format!("Code for a colleague: {c}")),
                    t("Press to copy it"),
                )
            {
                ui.ctx().copy_text(c);
                self.avvisa(t("Code copied"));
                ui.close();
            }
            ui.add_enabled_ui(pieno, |ui| {
                if forma::voce(
                    ui,
                    false,
                    t("Restart the PC"),
                    t("Restart the customer's PC. One resume only, within 10 minutes."),
                ) {
                    self.chiede_riavvio = true;
                    ui.close();
                }
            });
        });
    }

    fn menu_schermo(&mut self, ui: &mut egui::Ui, active: bool) {
        forma::gruppo(ui, t("Screen"));
        let (monitors, ora) = self
            .shared
            .lock()
            .map(|s| (s.monitors.clone(), s.monitor))
            .unwrap_or_default();
        if monitors.len() > 1 {
            for m in &monitors {
                if forma::voce(ui, m.id == ora, &etichetta_schermo(m), "") && active {
                    self.scegli_schermo(m);
                }
            }
        }
        ui.add_enabled_ui(self.tex.is_some(), |ui| {
            let cento = self.zoom == 100;
            for (on, nome, aiuto, reale, piena) in [
                (
                    cento && !self.real_size && !self.fill,
                    t("Fit to window"),
                    "",
                    false,
                    false,
                ),
                (
                    cento && self.fill,
                    t("Fill window"),
                    t("Fill crops the edges"),
                    false,
                    true,
                ),
                (
                    cento && self.real_size,
                    t("Actual size (1:1)"),
                    "",
                    true,
                    false,
                ),
            ] {
                if forma::voce(ui, on, nome, aiuto) {
                    self.zoom = 100;
                    self.real_size = reale;
                    self.fill = piena;
                }
            }
            ui.horizontal(|ui| {
                ui.add_space(24.0);
                for (su, nome) in [(false, "−"), (true, "+")] {
                    if ui.add(forma::normale(nome, 28.0)).clicked() {
                        self.zoom = passo_zoom(self.zoom, su);
                        self.real_size = false;
                        self.fill = false;
                    }
                }
                ui.label(testo_scala(self.zoom, self.real_size, self.fill));
            });
        });
    }

    fn menu_finestre(&mut self, ui: &mut egui::Ui) {
        forma::gruppo(ui, t("Windows"));
        let azzera = |v: &mut Self| {
            for f in [&mut v.f_chat, &mut v.f_tel, &mut v.f_pc] {
                *f = forma::Libera::default();
            }
        };
        if forma::voce(ui, !self.lato && !self.a_destra, t("In the corners"), "") {
            self.lato = false;
            self.a_destra = false;
            azzera(self);
        }
        if forma::voce(ui, !self.lato && self.a_destra, t("All on the right"), "") {
            self.lato = false;
            self.a_destra = true;
            azzera(self);
        }
        if forma::voce(
            ui,
            self.lato,
            t("Chat beside the PC"),
            t("The PC gets smaller, nothing covers it"),
        ) {
            self.lato = !self.lato;
            self.chat.open = true;
        }
        if forma::voce(ui, false, t("Hide all"), "") {
            self.chat.open = false;
            self.vista = Vista::Pc;
            ui.close();
        }
    }

    /// Linea della storia dell'intervento, con stato e rete.
    fn storia(&mut self, ui: &mut egui::Ui, elapsed: Duration) {
        egui::Panel::bottom("storia")
            .exact_size(STORIA)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(theme::bg())
                    .inner_margin(egui::Margin::symmetric(20, 0)),
            )
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.label(bold(clock(elapsed), 16.0));
                    ui.add_space(16.0);
                    let (testo, rete, fatti) = self
                        .shared
                        .lock()
                        .map(|mut s| {
                            let (a, tasti) = {
                                let st = stato::comando(&s, self.info.granted);
                                let collega = s.actor.is_some_and(|a| a != s.me);
                                let (e, tasti) = st.etichetta(collega, self.remote_focus);
                                (
                                    match st {
                                        Stato::Pronto | Stato::DaConfermare => e.to_owned(),
                                        _ => st.avviso(self.disegno.acceso, self.remote_focus),
                                    },
                                    tasti,
                                )
                            };
                            (
                                if self.remote_focus {
                                    format!("{a} · {tasti}")
                                } else {
                                    a
                                },
                                rate_text(s.rx_rate()),
                                s.log.fatti().to_vec(),
                            )
                        })
                        .unwrap_or_default();
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(egui::RichText::new(rete).size(13.0).color(theme::muted()));
                        ui.label(egui::RichText::new(testo).size(13.0).color(
                            if self.remote_focus {
                                theme::accent_text()
                            } else {
                                theme::muted()
                            },
                        ));
                        ui.add_space(16.0);
                        self.linea(ui, &fatti);
                    });
                });
            });
    }

    fn linea(&mut self, ui: &mut egui::Ui, fatti: &[ters_industry_ui_common::Fatto]) {
        let largo = ui.available_width();
        if largo < 120.0 {
            return;
        }
        let (r, _) = ui.allocate_exact_size(vec2(largo, 30.0), Sense::hover());
        let y = r.center().y;
        let ora = r.left() + r.width() * 0.96;
        ui.painter()
            .hline(r.x_range(), y, Stroke::new(2.0, theme::fill2()));
        ui.painter().hline(
            r.left()..=ora,
            y,
            Stroke::new(2.0, theme::COMANDA.gamma_multiply(0.7)),
        );
        // Solo gli ultimi, se non ci stanno tutti.
        let max = ((r.width() / 36.0) as usize).max(1);
        let da = fatti.len().saturating_sub(max);
        let n = fatti.len() - da;
        for (i, f) in fatti[da..].iter().enumerate() {
            let vuole = r.left() + 6.0 + i as f32 / n as f32 * (ora - r.left() - 6.0);
            let x = ui.ctx().animate_value_with_time(
                egui::Id::unique(("fatto", da + i, self.started)),
                vuole,
                if aspetto::effetti() { 0.5 } else { 0.0 },
            );
            let q = Rect::from_center_size(pos2(x, y), vec2(22.0, 30.0));
            let resp = ui.interact(q, ui.scope_id().with(("fatto", da + i)), Sense::click());
            let scelto = self.fatto_scelto == Some(da + i);
            let raggio = if resp.hovered() || scelto { 6.5 } else { 4.5 };
            ui.painter()
                .circle_filled(q.center(), raggio + 4.0, theme::bg());
            ui.painter()
                .circle_filled(q.center(), raggio, tinta(f.tono));
            let testo = format!("{} · {}", f.ora, tm(&f.testo));
            ters_industry_ui_common::art::accessibile(ui, &resp, &testo);
            if resp.clicked() {
                self.fatto_scelto = if scelto { None } else { Some(da + i) };
            }
            resp.on_hover_text(testo);
        }
        let c = pos2(ora, y);
        if aspetto::effetti() {
            let k = (ui.input(|i| i.time) / 1.8).fract() as f32;
            ui.painter().circle_filled(
                c,
                5.0 + 9.0 * k,
                theme::COMANDA.gamma_multiply((1.0 - k) * 0.55),
            );
        }
        ui.painter().circle_filled(c, 5.0, theme::text());
    }

    /// Tempo e «Termina» quando le barre sono nascoste.
    pub(super) fn barra_ridotta(&mut self, ctx: &egui::Context, campo: Rect, elapsed: Duration) {
        if self.barra {
            return;
        }
        egui::Area::new(egui::Id::unique("barra-ridotta"))
            .order(egui::Order::Foreground)
            .pivot(egui::Align2::CENTER_TOP)
            .fixed_pos(campo.center_top())
            .show(ctx, |ui| {
                forma::foglio(4)
                    .corner_radius(CornerRadius {
                        nw: 0,
                        ne: 0,
                        sw: 12,
                        se: 12,
                    })
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.add_space(8.0);
                            ui.label(bold(self.info.machine.clone(), 14.0));
                            ui.label(egui::RichText::new(clock(elapsed)).color(theme::muted()));
                            if ui.add(forma::rosso(t("End"), 32.0)).clicked() {
                                self.confirm_end = true;
                            }
                            if (Comando {
                                nome: t("Bar"),
                                aiuto: t("Show the bar"),
                                icona: icone::GIU,
                                scritta: true,
                                ..Default::default()
                            })
                            .show(ui)
                            .clicked()
                            {
                                self.barra = true;
                            }
                        });
                    });
            });
    }

    /// Avvisi attivi in alto al centro, uno per ogni stato fuori dal normale.
    pub(super) fn avvisi(&mut self, ctx: &egui::Context, campo: Rect, active: bool) {
        if !active {
            return;
        }
        let s = self.stato_sessione();
        let (esito, bloccato, rete, input_giu) = self
            .shared
            .lock()
            .map(|x| {
                (
                    x.log.esito_movimento(),
                    self.info.granted.control && !x.log.control_enabled(),
                    x.reconnecting,
                    x.input_down,
                )
            })
            .unwrap_or_default();
        let alto = if self.barra { 12.0 } else { 52.0 };
        let mut agire = None;
        egui::Area::new(egui::Id::unique("avvisi"))
            .order(egui::Order::Foreground)
            .pivot(egui::Align2::CENTER_TOP)
            .fixed_pos(campo.center_top() + vec2(0.0, alto))
            .constrain_to(campo)
            .show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    let mut a = |ui: &mut egui::Ui, c, testo: &str, azione: Option<&str>, n: u8| {
                        if forma::avviso(ui, c, testo, azione) {
                            agire = Some(n);
                        }
                    };
                    let giallo = theme::FERMO;
                    let rosso = Color32::from_rgb(0xFF, 0x5A, 0x52);
                    if rete {
                        a(
                            ui,
                            rosso,
                            t("Network lost: trying again. Clicks and keys do not reach the customer."),
                            None,
                            0,
                        );
                    }
                    if input_giu {
                        a(
                            ui,
                            giallo,
                            t("Mouse and keyboard are not available on this PC. View only."),
                            None,
                            0,
                        );
                    }
                    if self.movimento_in_attesa() {
                        a(
                            ui,
                            giallo,
                            t("The customer is checking that nobody is near"),
                            Some(t("Withdraw")),
                            1,
                        );
                    } else if let Some((p, ok)) = esito {
                        let parte = t(nome_parte(p));
                        if ok {
                            a(
                                ui,
                                theme::ok(),
                                &format!("{} {parte}", t("The customer confirmed:")),
                                Some(t("Done")),
                                2,
                            );
                        } else {
                            a(
                                ui,
                                rosso,
                                t("The customer said: not now"),
                                Some(t("Close")),
                                2,
                            );
                        }
                    }
                    if bloccato && !self.movimento_in_attesa() && !input_giu {
                        a(
                            ui,
                            giallo,
                            t("The customer blocked mouse and keyboard"),
                            Some(t("Ask to turn them on")),
                            3,
                        );
                    }
                    if self.recording.is_some() {
                        a(ui, rosso, t("Recording"), Some(t("Stop recording")), 4);
                    } else if self.record_wait.is_some() {
                        a(ui, giallo, t("Waiting for REC on the customer's screen"), None, 0);
                    }
                    if s.privacy {
                        a(
                            ui,
                            giallo,
                            t("Customer's screen blacked out"),
                            Some(t("Remove")),
                            5,
                        );
                    }
                    if s.local_lock {
                        a(
                            ui,
                            giallo,
                            t("Customer's mouse and keyboard blocked"),
                            Some(t("Unblock")),
                            6,
                        );
                    }
                    if !s.video {
                        a(
                            ui,
                            giallo,
                            t("Video paused · connection still open"),
                            Some(t("Resume video")),
                            7,
                        );
                    }
                });
            });
        match agire {
            Some(1) => self.da_mandare.push(ChatAction::AnnullaMovimento),
            Some(2) => {
                if let Ok(mut s) = self.shared.lock() {
                    s.log.togli_esito_movimento();
                }
            }
            Some(3) => self.ask_control(),
            Some(4) => self.toggle_record(),
            Some(5) => self.toggle_session(|s| s.privacy = false),
            Some(6) => self.toggle_session(|s| s.local_lock = false),
            Some(7) => self.toggle_session(|s| s.video = true),
            _ => {}
        }
        if let Some((testo, da)) = &self.nota {
            if da.elapsed() > Duration::from_millis(2600) {
                self.nota = None;
            } else {
                egui::Area::new(egui::Id::unique("nota"))
                    .order(egui::Order::Tooltip)
                    .pivot(egui::Align2::CENTER_BOTTOM)
                    .fixed_pos(campo.center_bottom() - vec2(0.0, 72.0))
                    .show(ctx, |ui| {
                        forma::avviso(ui, theme::ok(), testo, None);
                    });
            }
        }
    }

    /// «Che cosa stai per muovere?» e la conferma del riavvio.
    pub(super) fn dialoghi(&mut self, ctx: &egui::Context) {
        if let Some(mut parte) = self.chiede_movimento {
            let mut chiudi = false;
            let mut chiedi = false;
            chiudi |= forma::dialogo(ctx, "movimento", 440.0, 20, |ui| {
                scena::macchina(ui, vec2(ui.available_width(), 200.0), parte);
                ui.add_space(6.0);
                ui.label(bold(t("What are you about to move?"), 16.0));
                ui.label(
                    egui::RichText::new(t(
                        "The customer must confirm that nobody is near. Until then your control stays stopped.",
                    ))
                    .color(theme::muted()),
                );
                ui.add_space(4.0);
                for p in [Parte::Asse, Parte::Mandrino, Parte::Ciclo] {
                    let on = p == parte;
                    let b = egui::Button::new(egui::RichText::new(t(nome_parte(p))).color(if on {
                        Color32::WHITE
                    } else {
                        theme::text()
                    }))
                    .fill(if on {
                        theme::accent()
                    } else {
                        Color32::TRANSPARENT
                    })
                    .corner_radius(CornerRadius::same(8))
                    .min_size(vec2(ui.available_width(), 32.0));
                    if ui.add(b).clicked() {
                        parte = p;
                    }
                }
                ui.label(
                    egui::RichText::new(t(
                        "It does not replace the guards and the emergency stop of the machine.",
                    ))
                    .size(12.0)
                    .color(theme::muted()),
                );
                ui.add_space(8.0);
                forma::a_destra(ui, 32.0, |ui| {
                    chiedi = ui
                        .add(forma::primario(t("Ask the customer"), 32.0))
                        .clicked();
                    chiudi |= ui.add(forma::normale(t("Cancel"), 32.0)).clicked();
                });
            });
            self.chiede_movimento = (!chiudi && !chiedi).then_some(parte);
            if chiedi {
                self.release_all();
                self.remote_focus = false;
                self.da_mandare.push(ChatAction::Movimento(parte));
            }
        }
        if self.chiede_riavvio {
            let mut chiudi = false;
            let mut si = false;
            chiudi |= forma::dialogo(ctx, "riavvio", 390.0, 20, |ui| {
                ui.label(bold(t("Restart the customer's PC?"), 16.0));
                ui.label(t(
                    "Unsaved work is lost. Warn the customer before you go on.",
                ));
                ui.add_space(12.0);
                forma::a_destra(ui, 32.0, |ui| {
                    si = ui.add(forma::rosso(t("Restart"), 32.0)).clicked();
                    chiudi |= ui.add(forma::normale(t("Cancel"), 32.0)).clicked();
                });
            });
            if si {
                self.chiedi_riavvio();
                self.avvisa(t("Restart sent"));
            }
            if si || chiudi {
                self.chiede_riavvio = false;
            }
        }
    }
}
