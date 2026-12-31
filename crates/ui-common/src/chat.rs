//! Chat dell'assistenza: passo da fare in cima, persone, messaggi, risposta.
//! Uguale per tecnico e cliente; cambia solo chi può scrivere i passi.

use egui::{Color32, CornerRadius, RichText, Stroke, Ui, vec2};
use std::collections::HashMap;
use std::path::PathBuf;

use crate::forma::{self, Comando, icone};
use crate::{
    ChatAction, ChatLog, Entry, FilesPanel, FilesUi, LANG_CHOICES, Line, MAX_FULL_SIDE, Passo,
    PhoneLine, Role, art, bold, is_image, lang_native, lingua, load_image, load_image_max,
    open_receive_folder, testi, theme,
};
use ters_industry_chat::{MAX_PASSI, MAX_TESTO_PASSO, SAFETY_TEXTS, safety_text};

/// Una persona dell'assistenza con cui si può scrivere in privato.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Persona {
    /// Sessione, oppure [`crate::CLIENTE`].
    pub id: [u8; 16],
    /// Nome per intero.
    pub nome: String,
    /// Azienda o ruolo.
    pub ruolo: String,
    /// Chi guarda può scollegarla (cliente).
    pub si_toglie: bool,
    /// Chi guarda può passarle la responsabilità (tecnico responsabile).
    pub si_passa: bool,
}

impl Persona {
    fn corto(&self) -> &str {
        // «Linea 04» è il nome di una macchina: va letto intero.
        if self.id == crate::CLIENTE {
            return &self.nome;
        }
        self.nome.split_whitespace().next().unwrap_or(&self.nome)
    }
}

/// Chat della sessione.
#[derive(Debug)]
pub struct ChatWindow {
    role: Role,
    peer: String,
    /// Aperta (chiusa resta la linguetta sul bordo).
    pub open: bool,
    /// Persona da scollegare, scelta e confermata dal cliente.
    pub scollega: Option<[u8; 16]>,
    /// Persona a cui passare la responsabilità.
    pub passa: Option<[u8; 16]>,
    bozze: HashMap<[u8; 16], String>,
    /// Con chi si scrive; tutti zeri con [`Self::a_tutti`] vero: tutti.
    con: [u8; 16],
    a_tutti: bool,
    in_passi: bool,
    frasi: bool,
    critico: bool,
    nuovo_passo: String,
    chiede_via: Option<[u8; 16]>,
    seen: usize,
    letti: HashMap<[u8; 16], usize>,
    zoom: Option<Zoom>,
    fuoco: bool,
    /// Altezza della parte sotto i messaggi, misurata al disegno precedente.
    sotto: f32,
    /// Conferme sospese (lato cliente: il tecnico sta usando mouse e tastiera
    /// e non deve poter confermare al suo posto).
    pub lock_confirm: bool,
    tx: &'static testi::Testi,
    lang: String,
    files: FilesUi,
    panel: FilesPanel,
    pick: Option<std::sync::mpsc::Receiver<PickEsito>>,
}

/// Frasi pronte oltre ai testi di sicurezza, in inglese (chiave) e italiano.
const FRASI: [&str; 4] = [
    "Point your phone at the part I tell you.",
    "Tell me what you read on the screen.",
    "Restart the machine software.",
    "Wait, I check and tell you.",
];

enum PickEsito {
    Files(Vec<PathBuf>),
    Dest(PathBuf),
}

enum PickKind {
    Files,
    Folder,
    Dest,
}

/// Immagine aperta a grandezza piena (clic sull'anteprima).
struct Zoom {
    path: PathBuf,
    texture: Option<egui::TextureHandle>,
    real_size: bool,
}

impl std::fmt::Debug for Zoom {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Zoom").field("path", &self.path).finish()
    }
}

impl ChatWindow {
    /// Nuova chat, aperta.
    pub fn new(role: Role, peer: &str) -> Self {
        ChatWindow {
            role,
            peer: peer.into(),
            open: true,
            scollega: None,
            passa: None,
            bozze: HashMap::new(),
            con: [0; 16],
            a_tutti: true,
            in_passi: false,
            frasi: false,
            critico: false,
            nuovo_passo: String::new(),
            chiede_via: None,
            seen: 0,
            letti: HashMap::new(),
            zoom: None,
            fuoco: false,
            sotto: 96.0,
            lock_confirm: false,
            tx: &testi::EN,
            lang: "it".into(),
            files: FilesUi {
                allowed: true,
                ..FilesUi::default()
            },
            panel: FilesPanel::default(),
            pick: None,
        }
    }

    /// Aggiorna coda, cartella e permesso file.
    pub fn set_files(&mut self, files: FilesUi) {
        self.files = files;
    }

    fn filo(&self) -> [u8; 16] {
        // Il filo «tutti» ha una chiave che nessuna sessione può avere uguale
        // a quella del cliente (tutti zeri).
        if self.a_tutti { [0xFF; 16] } else { self.con }
    }

    /// Svuota la casella se contiene ancora il testo appena partito.
    pub fn clear_sent(&mut self, text: &str) {
        let f = self.filo();
        if let Some(b) = self.bozze.get_mut(&f)
            && b.trim() == text.trim()
        {
            b.clear();
        }
    }

    /// Rimette nella casella un testo che non è partito.
    pub fn restore_text(&mut self, text: String) {
        let f = self.filo();
        let b = self.bozze.entry(f).or_default();
        *b = if b.trim().is_empty() {
            text
        } else {
            format!("{text} {b}")
        };
    }

    /// Lingua dei pulsanti e degli avvisi, se diversa da quella della chat.
    pub fn lingua_finestra(&mut self, lang: &str) {
        self.tx = testi::ui(lang);
    }

    /// Lingua iniziale della chat. Se la finestra è in italiano o inglese,
    /// anche i comandi della chat seguono quella lingua.
    pub fn with_lang(mut self, lang: &str) -> Self {
        self.lang = lang.into();
        if self.role == Role::Customer && (lang == "it" || lang == "en") {
            self.tx = testi::ui(lang);
        }
        self
    }

    /// Lingua della chat scelta da chi usa la finestra.
    pub fn lang(&self) -> &str {
        &self.lang
    }

    /// Messaggi non letti.
    pub fn unread(&self, log: &ChatLog) -> usize {
        log.unread.saturating_sub(self.seen)
    }

    /// Mostra la lista dei passi (o torna ai messaggi).
    pub fn mostra_passi(&mut self, si: bool) {
        self.in_passi = si;
    }

    /// Apre il gestore dei file.
    pub fn apri_file(&mut self) {
        self.panel.open = !self.panel.open;
    }

    /// Chiude il gestore dei file.
    pub fn chiudi_file(&mut self) {
        self.panel.open = false;
    }

    /// Il gestore dei file è aperto.
    pub fn file_aperti(&self) -> bool {
        self.panel.open
    }

    fn c(&self, en: &'static str) -> &'static str {
        lingua::come(self.tx.lang, en)
    }

    /// Altezza con il solo passo da fare (senza testata). `None` se non ci sono passi.
    pub fn alta_ridotta(&self, log: &ChatLog) -> Option<f32> {
        (!log.passi().is_empty()).then_some(if self.role == Role::Customer {
            146.0
        } else {
            92.0
        })
    }

    /// File trascinati sul programma (anche a chat chiusa) e immagine aperta.
    fn common(&mut self, ctx: &egui::Context, enabled: bool) -> Vec<ChatAction> {
        let mut actions = Vec::new();
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        if enabled && self.files.allowed {
            for p in dropped {
                actions.push(ChatAction::File(p));
            }
        }
        if let Some(rx) = &self.pick {
            match rx.try_recv() {
                Ok(PickEsito::Files(paths)) => {
                    self.pick = None;
                    for p in paths {
                        actions.push(ChatAction::File(p));
                    }
                }
                Ok(PickEsito::Dest(p)) => {
                    self.pick = None;
                    actions.push(ChatAction::SetDest(p));
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint();
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.pick = None;
                }
            }
        }
        self.zoom_window(ctx);
        actions
    }

    fn avvia_scelta(&mut self, kind: PickKind) {
        if self.pick.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.pick = Some(rx);
        std::thread::spawn(move || {
            let esito = match kind {
                PickKind::Files => rfd::FileDialog::new().pick_files().map(PickEsito::Files),
                PickKind::Folder => rfd::FileDialog::new()
                    .pick_folder()
                    .map(|p| PickEsito::Files(vec![p])),
                PickKind::Dest => rfd::FileDialog::new().pick_folder().map(PickEsito::Dest),
            };
            if let Some(esito) = esito {
                let _ = tx.send(esito);
            }
        });
    }

    /// Gestore file dentro una finestra già aperta.
    pub fn file_corpo(&mut self, ui: &mut Ui) -> Vec<ChatAction> {
        self.panel.corpo(ui, &self.files, self.tx)
    }

    /// Gestore file, anche a chat chiusa.
    pub fn file_actions(&mut self, ctx: &egui::Context) -> Vec<ChatAction> {
        self.panel.show(ctx, &self.files, self.tx)
    }

    /// Finestra con l'immagine a grandezza piena: si sposta, si ridimensiona,
    /// si chiude; «Dimensione reale» mostra i pixel 1:1 con lo scorrimento.
    fn zoom_window(&mut self, ctx: &egui::Context) {
        let tx = self.tx;
        let Some(z) = &mut self.zoom else {
            return;
        };
        if z.texture.is_none() {
            z.texture = load_image_max(&z.path, MAX_FULL_SIDE, MAX_FULL_SIDE).map(|img| {
                ctx.load_texture(
                    format!("zoom-{}", z.path.display()),
                    img,
                    Default::default(),
                )
            });
        }
        let name = z
            .path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("immagine")
            .to_string();
        let mut open = true;
        egui::Window::new(crate::testi::f1(tx.immagine_titolo, &name))
            .open(&mut open)
            .collapsible(true)
            .resizable(true)
            .default_size([720.0, 540.0])
            .show(ctx, |ui| {
                let Some(t) = &z.texture else {
                    ui.label(tx.immagine_ko);
                    return;
                };
                let [w, h] = t.resolution();
                ui.horizontal(|ui| {
                    ui.label(format!("{w} × {h} pixel"));
                    ui.checkbox(&mut z.real_size, tx.dimensione_reale);
                });
                ui.label(RichText::new(z.path.display().to_string()).small().weak());
                egui::ScrollArea::both()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let size = t.resolution_vec2();
                        let size = if z.real_size {
                            size
                        } else {
                            let avail = ui.available_size();
                            let k = (avail.x / size.x).min(avail.y / size.y).min(1.0);
                            size * k.max(0.05)
                        };
                        ui.image((t.id(), size));
                    });
            });
        if !open {
            self.zoom = None;
        }
    }

    /// Tutta la chat nello spazio dato. `ridotta`: solo il passo da fare.
    pub fn contenuto(
        &mut self,
        ui: &mut Ui,
        log: &mut ChatLog,
        enabled: bool,
        persone: &[Persona],
        ridotta: bool,
    ) -> Vec<ChatAction> {
        let mut actions = self.common(ui.ctx(), enabled);
        // Chi era scelto se n'è andato: si torna a scrivere a tutti.
        if !self.a_tutti && !persone.iter().any(|p| p.id == self.con) {
            self.a_tutti = true;
        }
        ui.spacing_mut().item_spacing = vec2(6.0, 4.0);
        self.eroe(ui, log, enabled, persone, &mut actions);
        if ridotta {
            return actions;
        }
        if self.in_passi {
            self.lista_passi(ui, log, enabled, &mut actions);
            return actions;
        }
        self.persone(ui, log, enabled, persone, &mut actions);
        self.messaggi(ui, log, enabled, persone, &mut actions);
        let y = ui.cursor().top();
        self.scrivi(ui, log, enabled, persone, &mut actions);
        let usati = ui.cursor().top() - y;
        if (usati - self.sotto).abs() > 0.5 {
            self.sotto = usati;
            ui.ctx().request_repaint();
        }
        actions
    }

    fn padding(ui: &mut Ui, x: i8, y: i8, add: impl FnOnce(&mut Ui)) {
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(x, y))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                add(ui);
            });
    }

    /// Il passo da fare adesso, grande, in cima.
    fn eroe(
        &mut self,
        ui: &mut Ui,
        log: &ChatLog,
        enabled: bool,
        persone: &[Persona],
        actions: &mut Vec<ChatAction>,
    ) {
        let passi = log.passi();
        let tecnico = self.role == Role::Technician;
        if passi.is_empty() {
            // Senza passi il tecnico ha solo il comando per scriverne uno.
            if tecnico {
                Self::padding(ui, 14, 4, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(self.c("No steps for the customer"))
                                .size(13.0)
                                .color(theme::muted()),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let (nome, d) = if self.in_passi {
                                (self.c("Back to chat"), icone::SU)
                            } else {
                                (self.c("Write steps"), icone::GIU)
                            };
                            if (Comando {
                                nome,
                                icona: d,
                                scritta: true,
                                acceso: self.in_passi,
                                alto: 26.0,
                                ..Default::default()
                            })
                            .show(ui)
                            .clicked()
                            {
                                self.in_passi = !self.in_passi;
                            }
                        });
                    });
                });
            } else {
                self.in_passi = false;
            }
            return;
        }
        let prossimo = passi.iter().position(|p| !p.fatto);
        let giro = forma::cambio(
            ui.ctx(),
            egui::Id::unique(("eroe", tecnico)),
            prossimo.map_or(99, |p| p as u64),
            0.5,
        );
        Self::padding(ui, 16, 2, |ui| {
            ui.horizontal(|ui| {
                let chi = match (prossimo, tecnico) {
                    (None, _) => self.c("Support").to_owned(),
                    (_, false) => self.c("Your turn").to_owned(),
                    (_, true) => testi::f1(
                        self.c("Now, {}"),
                        persone
                            .iter()
                            .find(|p| p.id == crate::CLIENTE)
                            .map_or(self.peer.as_str(), |p| p.nome.as_str()),
                    ),
                };
                ui.label(RichText::new(chi).size(13.0).color(theme::muted()));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let quale = prossimo.map_or_else(
                        || self.c("Steps").to_owned(),
                        |p| testi::f2(self.c("Step {} of {}"), p + 1, passi.len()),
                    );
                    if (Comando {
                        nome: &quale,
                        aiuto: self.c("Show all the steps"),
                        icona: icone::GIU,
                        scritta: true,
                        acceso: self.in_passi,
                        alto: 26.0,
                        ..Default::default()
                    })
                    .show(ui)
                    .clicked()
                    {
                        self.in_passi = !self.in_passi;
                    }
                    if tecnico
                        && let Some(n) = prossimo
                        && ui
                            .add_enabled(enabled, forma::normale(self.c("Done"), 26.0))
                            .on_hover_text(self.c("Mark this step as done"))
                            .clicked()
                    {
                        actions.push(segna(passi, n, true));
                    }
                });
            });
            let titolo = prossimo.map_or_else(
                || self.c("All the steps are done").to_owned(),
                |p| {
                    if tecnico {
                        passi[p].testo.clone()
                    } else {
                        passi[p].per_il_cliente().to_owned()
                    }
                },
            );
            // Il titolo nuovo sale girando su se stesso.
            let (r, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), 28.0), egui::Sense::hover());
            let g = ui.painter().layout(
                titolo.clone(),
                forma::forte(if tecnico { 18.0 } else { 21.0 }),
                theme::text(),
                r.width(),
            );
            let k = 1.0 - (1.0 - giro).powi(3);
            let mut job = (*g.job).clone();
            job.wrap = egui::text::TextWrapping::truncate_at_width(r.width());
            let g = ui.painter().layout_job(job);
            ui.painter().galley_with_override_text_color(
                r.left_center() - vec2(0.0, g.size().y / 2.0 - 12.0 * (1.0 - k)),
                g,
                theme::text().gamma_multiply(k),
            );
            crate::art::accessibile(
                ui,
                &ui.interact(r, ui.scope_id().with("eroe"), egui::Sense::hover()),
                &titolo,
            );
            ui.interact(r, ui.scope_id().with("eroe-t"), egui::Sense::hover())
                .on_hover_text(titolo);
            ui.add_space(2.0);
            let (r, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), 4.0), egui::Sense::hover());
            let n = passi.len() as f32;
            let w = (r.width() - 4.0 * (n - 1.0)) / n;
            for (i, p) in passi.iter().enumerate() {
                let q = egui::Rect::from_min_size(
                    r.min + vec2(i as f32 * (w + 4.0), 0.0),
                    vec2(w.max(1.0), 4.0),
                );
                let c = if p.fatto {
                    theme::ok()
                } else if Some(i) == prossimo {
                    theme::accent()
                } else {
                    theme::fill2()
                };
                ui.painter().rect_filled(q, CornerRadius::same(2), c);
            }
            if !tecnico {
                ui.add_space(8.0);
                if ui
                    .add_enabled(
                        enabled && prossimo.is_some() && !self.lock_confirm,
                        forma::primario(self.c("Done"), 46.0)
                            .min_size(vec2(ui.available_width(), 46.0)),
                    )
                    .on_disabled_hover_text(self.tx.conferma_sospesa)
                    .clicked()
                    && let Some(n) = prossimo
                {
                    actions.push(ChatAction::PassoFatto(n as u32, true));
                }
            }
            ui.add_space(6.0);
        });
    }

    fn lista_passi(
        &mut self,
        ui: &mut Ui,
        log: &ChatLog,
        enabled: bool,
        actions: &mut Vec<ChatAction>,
    ) {
        let tecnico = self.role == Role::Technician;
        let passi = log.passi();
        egui::ScrollArea::vertical()
            .id_salt("passi")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                Self::padding(ui, 16, 4, |ui| {
                    if !passi.is_empty() {
                        let t = if passi.iter().all(|p| p.fatto) {
                            "All the steps are done"
                        } else if tecnico {
                            "You and the customer can both mark them."
                        } else {
                            "Do one step at a time and tick it when done."
                        };
                        ui.label(RichText::new(self.c(t)).color(theme::muted()));
                    }
                    for (i, p) in passi.iter().enumerate() {
                        ui.push_id(i, |ui| {
                            ui.horizontal_top(|ui| {
                                let mut ok = p.fatto;
                                let abil = enabled && (tecnico || !self.lock_confirm);
                                let x = ui.add_enabled(abil, egui::Checkbox::without_text(&mut ok));
                                let testo = if tecnico {
                                    &p.testo
                                } else {
                                    p.per_il_cliente()
                                };
                                crate::art::accessibile(ui, &x, testo);
                                if x.changed() {
                                    actions.push(if tecnico {
                                        segna(passi, i, ok)
                                    } else {
                                        ChatAction::PassoFatto(i as u32, ok)
                                    });
                                }
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::TOP),
                                    |ui| {
                                        if tecnico
                                            && !p.fatto
                                            && forma::icona(
                                                ui,
                                                icone::CHIUDI,
                                                26.0,
                                                false,
                                                self.c("Remove this step"),
                                            )
                                            .clicked()
                                        {
                                            let mut v = passi.to_vec();
                                            v.remove(i);
                                            actions.push(ChatAction::Passi(v));
                                        }
                                        ui.with_layout(
                                            egui::Layout::top_down(egui::Align::Min),
                                            |ui| {
                                                ui.add_space(4.0);
                                                ui.label(format!("{}. {testo}", i + 1));
                                                if let Some(Some(o)) = log.fatti_alle.get(i) {
                                                    ui.label(
                                                        RichText::new(testi::f1(
                                                            self.c("Done at {}"),
                                                            o,
                                                        ))
                                                        .size(12.0)
                                                        .color(theme::ok_text()),
                                                    );
                                                }
                                            },
                                        );
                                    },
                                );
                            });
                            ui.separator();
                        });
                    }
                    if tecnico {
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let add = ui
                                        .add_enabled(
                                            enabled && passi.len() < MAX_PASSI,
                                            forma::normale(self.c("Add"), 32.0),
                                        )
                                        .clicked();
                                    let invito = self.c("Add a step");
                                    let r = ui.add(
                                        egui::TextEdit::singleline(&mut self.nuovo_passo)
                                            .hint_text(invito)
                                            .char_limit(MAX_TESTO_PASSO)
                                            .desired_width(ui.available_width())
                                            .min_size(vec2(0.0, 32.0))
                                            .margin(egui::Margin::symmetric(10, 7)),
                                    );
                                    let invio = r.lost_focus()
                                        && ui.input(|i| i.key_pressed(egui::Key::Enter));
                                    if (add || invio)
                                        && passi.len() < MAX_PASSI
                                        && let Ok(p) = Passo::nuovo(&self.nuovo_passo)
                                    {
                                        let mut v = passi.to_vec();
                                        v.push(p);
                                        actions.push(ChatAction::Passi(v));
                                        self.nuovo_passo.clear();
                                        r.request_focus();
                                    }
                                },
                            );
                        });
                    } else {
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new(
                                self.c("If a step is not clear, stop and write in the chat."),
                            )
                            .color(theme::muted()),
                        );
                    }
                });
            });
    }

    /// Persone con cui scrivere, lingua della propria chat, scollegare.
    fn persone(
        &mut self,
        ui: &mut Ui,
        log: &ChatLog,
        enabled: bool,
        persone: &[Persona],
        actions: &mut Vec<ChatAction>,
    ) {
        if self.a_tutti {
            self.seen = log.unread;
        } else {
            self.letti.insert(self.con, riservati(log, self.con));
        }
        let mut lingua_scelta = self.lang.clone();
        Self::padding(ui, 8, 2, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                if persone.len() > 1 {
                    let mut scegli = None;
                    let scheda = |ui: &mut Ui, nome: &str, aiuto: &str, on: bool, nuovi| {
                        Comando {
                            nome,
                            aiuto,
                            scritta: true,
                            acceso: on,
                            nuovi,
                            alto: 28.0,
                            colore: on.then(theme::text),
                            ..Default::default()
                        }
                        .show(ui)
                        .clicked()
                    };
                    if scheda(ui, self.c("Everyone"), "", self.a_tutti, 0) {
                        scegli = Some(None);
                    }
                    for p in persone {
                        let on = !self.a_tutti && self.con == p.id;
                        let nuovi = riservati(log, p.id)
                            .saturating_sub(self.letti.get(&p.id).copied().unwrap_or(0));
                        let aiuto = format!("{} · {}", p.nome, p.ruolo);
                        if scheda(ui, p.corto(), &aiuto, on, nuovi) {
                            scegli = Some(Some(p.id));
                        }
                    }
                    if let Some(s) = scegli {
                        self.a_tutti = s.is_none();
                        self.con = s.unwrap_or_default();
                        self.fuoco = true;
                        self.chiede_via = None;
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_enabled_ui(enabled && !self.lock_confirm, |ui| {
                        egui::ComboBox::from_id_salt("lingua-chat")
                            .selected_text(self.lang.to_uppercase())
                            .width(48.0)
                            .height(320.0)
                            .show_ui(ui, |ui| {
                                for (code, name) in LANG_CHOICES {
                                    ui.selectable_value(&mut lingua_scelta, code.to_string(), name);
                                }
                            })
                            .response
                            .on_hover_text(match log.peer_lang() {
                                Some(p) if self.role == Role::Technician => format!(
                                    "{} · {}",
                                    self.tx.lingua_aiuto,
                                    testi::f1(self.c("customer: {}"), lang_native(p))
                                ),
                                _ => self.tx.lingua_aiuto.to_owned(),
                            });
                    });
                    if !self.a_tutti
                        && let Some(p) = persone.iter().find(|p| p.id == self.con)
                    {
                        if p.si_toglie
                            && ui
                                .add_enabled(
                                    !self.lock_confirm,
                                    egui::Button::new(
                                        forma::scritta(self.c("Disconnect person"), 13.0)
                                            .color(theme::danger_text()),
                                    )
                                    .fill(Color32::TRANSPARENT),
                                )
                                .clicked()
                        {
                            self.chiede_via = Some(p.id);
                        }
                        if p.si_passa
                            && ui
                                .add(forma::normale(self.tx.rendi_responsabile, 26.0))
                                .on_hover_text(self.tx.rendi_responsabile_aiuto)
                                .clicked()
                        {
                            self.passa = Some(p.id);
                        }
                    }
                });
            });
        });
        if lingua_scelta != self.lang {
            self.lang.clone_from(&lingua_scelta);
            actions.push(ChatAction::Lang(lingua_scelta));
        }
        ui.painter().hline(
            ui.max_rect().x_range(),
            ui.cursor().top(),
            Stroke::new(1.0, theme::filo()),
        );
        ui.add_space(2.0);
        if let Some(id) = self.chiede_via
            && let Some(p) = persone.iter().find(|p| p.id == id)
        {
            egui::Frame::new()
                .fill(theme::danger_soft())
                .corner_radius(CornerRadius::same(8))
                .inner_margin(egui::Margin::same(12))
                .outer_margin(egui::Margin::same(8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(bold(testi::f1(self.c("Disconnect {}?"), &p.nome), 14.0));
                    ui.label(self.c("The support continues with the others."));
                    ui.horizontal(|ui| {
                        let si = ui.add_enabled(
                            !self.lock_confirm,
                            forma::rosso(self.c("Disconnect person"), 32.0),
                        );
                        if si.clicked() {
                            self.scollega = Some(id);
                            self.chiede_via = None;
                        }
                        if ui.add(forma::normale(self.tx.annulla, 32.0)).clicked() {
                            self.chiede_via = None;
                        }
                    });
                });
        }
    }

    fn messaggi(
        &mut self,
        ui: &mut Ui,
        log: &mut ChatLog,
        enabled: bool,
        persone: &[Persona],
        actions: &mut Vec<ChatAction>,
    ) {
        let mut zoom = None;
        let alto = (ui.available_height() - self.sotto).max(40.0);
        let conferma = enabled && !self.lock_confirm;
        egui::ScrollArea::vertical()
            .id_salt(("messaggi", self.filo()))
            .auto_shrink([false, false])
            .stick_to_bottom(true)
            .max_height(alto)
            .show(ui, |ui| {
                Self::padding(ui, 14, 6, |ui| {
                    if !self.a_tutti
                        && let Some(p) = persone.iter().find(|p| p.id == self.con)
                    {
                        ui.vertical_centered(|ui| {
                            ui.label(
                                RichText::new(testi::f1(
                                    self.c(
                                        "Only you and {} see these messages in the chat. They stay in the support log.",
                                    ),
                                    p.corto(),
                                ))
                                .size(12.0)
                                .color(theme::muted()),
                            );
                        });
                    }
                    for e in &mut log.entries {
                        let suo = match &e.line {
                            Line::Riservato { con, .. } => !self.a_tutti && *con == self.con,
                            _ => self.a_tutti,
                        };
                        if suo {
                            entry_ui(
                                ui,
                                e,
                                &self.peer,
                                (self.role, self.tx),
                                conferma,
                                actions,
                                &mut zoom,
                            );
                        }
                    }
                });
            });
        if let Some(path) = zoom {
            self.zoom = Some(Zoom {
                path,
                texture: None,
                real_size: false,
            });
        }
    }

    /// Casella per scrivere. Alt+Invio manda, Invio va a capo.
    fn scrivi(
        &mut self,
        ui: &mut Ui,
        log: &ChatLog,
        enabled: bool,
        persone: &[Persona],
        actions: &mut Vec<ChatAction>,
    ) {
        ui.painter().hline(
            ui.max_rect().x_range(),
            ui.cursor().top(),
            Stroke::new(1.0, theme::filo()),
        );
        Self::padding(ui, 10, 8, |ui| {
            self.queue_ui(ui, actions);
            if self.frasi {
                self.frasi_pronte(ui, log, enabled, actions);
            }
            egui::Frame::new()
                .fill(theme::fill())
                .corner_radius(CornerRadius::same(12))
                .inner_margin(egui::Margin::same(4))
                .show(ui, |ui| {
                    ui.add_enabled_ui(enabled, |ui| {
                        let invito = if self.a_tutti {
                            if persone.len() > 1 {
                                self.c("Write to everyone").to_owned()
                            } else {
                                self.tx.scrivi_messaggio.to_owned()
                            }
                        } else {
                            testi::f1(
                                self.c("Write to {}"),
                                persone
                                    .iter()
                                    .find(|p| p.id == self.con)
                                    .map_or("", |p| p.corto()),
                            )
                        };
                        let filo = self.filo();
                        // Prima della casella: altrimenti Alt+Invio andrebbe a capo.
                        let id = ui.make_persistent_id("casella");
                        let manda_tasto = ui.memory(|m| m.has_focus(id))
                            && ui.input_mut(|i| {
                                i.consume_key(egui::Modifiers::ALT, egui::Key::Enter)
                            });
                        let bozza = self.bozze.entry(filo).or_default();
                        let righe = bozza.split('\n').count().clamp(1, 6);
                        let r = ui.add(
                            egui::TextEdit::multiline(bozza)
                                .id(id)
                                .frame(egui::Frame::NONE)
                                .hint_text(invito)
                                .desired_rows(righe)
                                .desired_width(ui.available_width())
                                .margin(egui::Margin::symmetric(8, 5)),
                        );
                        if std::mem::take(&mut self.fuoco) {
                            r.request_focus();
                        }
                        let mut manda = manda_tasto;
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            self.menu_allega(ui);
                            if self.role == Role::Technician
                                && self.a_tutti
                                && (Comando {
                                    nome: self.c("Phrases"),
                                    aiuto: self.c("Ready phrases"),
                                    scritta: true,
                                    acceso: self.frasi,
                                    ..Default::default()
                                })
                                .show(ui)
                                .clicked()
                            {
                                self.frasi = !self.frasi;
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    manda |= ui.add(forma::primario(self.tx.invia, 32.0)).clicked();
                                    ui.add_space(8.0);
                                    ui.label(
                                        RichText::new(if self.critico && self.a_tutti {
                                            self.c("to be confirmed")
                                        } else {
                                            self.c("Alt + Enter")
                                        })
                                        .size(12.0)
                                        .color(
                                            if self.critico && self.a_tutti {
                                                theme::warning()
                                            } else {
                                                theme::muted()
                                            },
                                        ),
                                    );
                                },
                            );
                        });
                        let testo = self.bozze.entry(filo).or_default();
                        if manda && !testo.trim().is_empty() {
                            let text = std::mem::take(testo);
                            actions.push(if self.a_tutti {
                                ChatAction::Text {
                                    text,
                                    critical: std::mem::take(&mut self.critico),
                                }
                            } else {
                                ChatAction::Riservato {
                                    a: self.con,
                                    testo: text,
                                }
                            });
                            self.fuoco = true;
                        }
                    });
                });
        });
    }

    fn menu_allega(&mut self, ui: &mut Ui) {
        let r = forma::icona(ui, icone::PIU, 32.0, false, self.c("Attach"));
        let mut scelta = None;
        egui::Popup::menu(&r).frame(forma::foglio(4)).show(|ui| {
            ui.set_width(250.0);
            ui.add_enabled_ui(self.files.allowed, |ui| {
                if forma::voce(ui, false, self.tx.scegli_file, "") {
                    scelta = Some(PickKind::Files);
                    ui.close();
                }
                if forma::voce(ui, false, self.tx.scegli_cartella, "") {
                    scelta = Some(PickKind::Folder);
                    ui.close();
                }
                if forma::voce(ui, false, self.tx.file_gestore, "") {
                    self.panel.open = true;
                    ui.close();
                }
                if forma::voce(
                    ui,
                    false,
                    self.tx.cartella_ricevuti,
                    &self.files.dest.display().to_string(),
                ) {
                    scelta = Some(PickKind::Dest);
                    ui.close();
                }
                if !self.files.dest.as_os_str().is_empty()
                    && forma::voce(ui, false, self.tx.apri_cartella, "")
                {
                    open_receive_folder(&self.files.dest);
                    ui.close();
                }
            });
            if self.role == Role::Technician
                && self.a_tutti
                && forma::voce(
                    ui,
                    self.critico,
                    self.c("Ask for confirmation"),
                    self.c("The customer must press «I understand»"),
                )
            {
                self.critico = !self.critico;
                ui.close();
            }
        });
        if let Some(k) = scelta {
            self.avvia_scelta(k);
        }
    }

    /// Testi di sicurezza approvati (da confermare) e frasi di servizio.
    fn frasi_pronte(
        &mut self,
        ui: &mut Ui,
        log: &ChatLog,
        enabled: bool,
        actions: &mut Vec<ChatAction>,
    ) {
        let loro = log.peer_lang().unwrap_or("en").to_owned();
        egui::Frame::new()
            .fill(theme::bg_deep())
            .corner_radius(CornerRadius::same(12))
            .inner_margin(egui::Margin::same(6))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                egui::ScrollArea::vertical()
                    .id_salt("frasi")
                    .max_height(210.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.add_enabled_ui(enabled, |ui| {
                            forma::gruppo(ui, self.c("Safety, to be confirmed by the customer"));
                            for s in SAFETY_TEXTS {
                                let mio = safety_text(s.code, self.tx.lang).unwrap_or_default();
                                let suo = safety_text(s.code, &loro).unwrap_or_default();
                                if frase(ui, mio, if suo == mio { "" } else { suo }) {
                                    actions.push(ChatAction::Safety(s.code.into()));
                                    self.frasi = false;
                                }
                            }
                            forma::gruppo(ui, self.c("Service"));
                            for en in FRASI {
                                let mio = lingua::come(&self.lang, en);
                                let suo = lingua::come(&loro, en);
                                if frase(ui, mio, if suo == mio { "" } else { suo }) {
                                    actions.push(ChatAction::Text {
                                        text: mio.into(),
                                        critical: false,
                                    });
                                    self.frasi = false;
                                }
                            }
                        });
                    });
            });
    }

    fn queue_ui(&self, ui: &mut egui::Ui, actions: &mut Vec<ChatAction>) {
        if let Some(name) = &self.files.incoming {
            ui.label(crate::testi::f2(
                self.tx.in_ricezione,
                name,
                self.files.incoming_pct,
            ));
        }
        if let Some(last) = self.files.esiti.last()
            && last.stato == crate::link::StatoFile::Completato
        {
            ui.label(format!("{}: {}", self.tx.file_completato, last.name));
        }
        if self.files.queue.is_empty() {
            return;
        }
        let total = self.files.queue.len();
        let done_pct: u64 = self.files.queue.iter().map(|q| q.percent).sum::<u64>() / total as u64;
        ui.label(crate::testi::f2(self.tx.in_invio_n, total, done_pct));
        for q in &self.files.queue {
            let stato = if q.active {
                self.tx.in_invio
            } else {
                self.tx.in_coda
            };
            let mark = if q.active { "▸" } else { "·" };
            ui.label(format!("{mark} {}  {}% · {stato}", q.name, q.percent));
        }
        ui.horizontal(|ui| {
            if ui
                .add(forma::normale(self.tx.annulla_corrente, 28.0))
                .clicked()
            {
                actions.push(ChatAction::CancelCurrent);
            }
            if ui
                .add(forma::normale(self.tx.annulla_tutti, 28.0))
                .clicked()
            {
                actions.push(ChatAction::CancelAll);
            }
        });
    }
}

/// Lista dei passi con uno segnato: il tecnico manda sempre la lista intera.
fn segna(passi: &[Passo], n: usize, fatto: bool) -> ChatAction {
    let mut v = passi.to_vec();
    if let Some(p) = v.get_mut(n) {
        p.fatto = fatto;
    }
    ChatAction::Passi(v)
}

/// Messaggi riservati ricevuti da una persona.
fn riservati(log: &ChatLog, id: [u8; 16]) -> usize {
    log.entries
        .iter()
        .filter(|e| matches!(&e.line, Line::Riservato { con, mio: false, .. } if *con == id))
        .count()
}

fn frase(ui: &mut Ui, mia: &str, sua: &str) -> bool {
    let r = ui.add(
        egui::Button::new(egui::RichText::new(mia))
            .fill(Color32::TRANSPARENT)
            .wrap()
            .min_size(vec2(ui.available_width(), 28.0)),
    );
    if !sua.is_empty() {
        egui::Frame::new()
            .inner_margin(egui::Margin {
                left: 8,
                right: 8,
                top: 0,
                bottom: 4,
            })
            .show(ui, |ui| {
                ui.label(RichText::new(sua).size(12.0).color(theme::muted()));
            });
    }
    r.clicked()
}

fn evento(ui: &mut Ui, ora: &str, testo: &str) {
    ui.vertical_centered(|ui| {
        ui.label(
            RichText::new(format!("{ora} · {testo}"))
                .size(12.0)
                .color(theme::muted()),
        );
    });
}

/// Fumetto, a destra (miei) o a sinistra (degli altri), con l'ora.
fn bubble(ui: &mut Ui, mine: bool, ora: &str, add: impl FnOnce(&mut Ui)) {
    let layout = if mine {
        egui::Layout::right_to_left(egui::Align::TOP)
    } else {
        egui::Layout::left_to_right(egui::Align::TOP)
    };
    ui.with_layout(layout, |ui| {
        let max = (ui.available_width() * 0.88).max(120.0);
        egui::Frame::new()
            .fill(if mine {
                theme::accent()
            } else {
                theme::bg_deep()
            })
            .corner_radius(CornerRadius::same(12))
            .inner_margin(egui::Margin::symmetric(12, 7))
            .show(ui, |ui| {
                ui.set_max_width(max);
                if mine {
                    ui.visuals_mut().override_text_color = Some(Color32::WHITE);
                }
                ui.with_layout(egui::Layout::top_down(egui::Align::LEFT), |ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    add(ui);
                    ui.label(RichText::new(ora).size(11.0).color(if mine {
                        Color32::from_white_alpha(215)
                    } else {
                        theme::muted()
                    }));
                });
            });
    });
}

fn entry_ui(
    ui: &mut egui::Ui,
    e: &mut Entry,
    peer: &str,
    (role, tx): (Role, &testi::Testi),
    can_confirm: bool,
    actions: &mut Vec<ChatAction>,
    zoom: &mut Option<PathBuf>,
) {
    match &e.line {
        Line::Me(t) => bubble(ui, true, &e.ora, |ui| {
            ui.label(t);
        }),
        Line::Peer(t) => bubble(ui, false, &e.ora, |ui| {
            ui.label(RichText::new(peer).small().color(theme::MUTED()));
            ui.label(t);
        }),
        Line::Guest { name, text } => bubble(ui, false, &e.ora, |ui| {
            ui.label(RichText::new(name).small().color(theme::ACCENT_TEXT()));
            ui.label(text);
        }),
        Line::System(t) => {
            let shown = testi::riga_sistema(tx, t);
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new(format!("{} · {shown}", e.ora))
                        .small()
                        .color(theme::MUTED()),
                );
            });
        }
        Line::Lang { code, .. } => {
            let t = match role {
                Role::Customer => testi::f1(tx.lingua_ora, lang_native(code)),
                Role::Technician => testi::f1(
                    lingua::come(tx.lang, "You now write in {}."),
                    lang_native(code),
                ),
            };
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(t).small().color(theme::MUTED()));
            });
        }
        Line::Note(t) => {
            ui.add_space(-4.0);
            let shown = testi::riga_sistema(tx, t);
            ui.label(RichText::new(shown).small().color(theme::MUTED()));
        }
        Line::Critical {
            id,
            text,
            mine,
            safety,
        } => {
            let kind = if *safety {
                tx.testo_sicurezza
            } else {
                tx.istruzione_critica
            };
            let (fill, stroke) = if e.confirmed {
                (theme::OK_SOFT(), theme::OK())
            } else {
                (theme::DANGER_SOFT(), theme::DANGER())
            };
            egui::Frame::new()
                .fill(fill)
                .stroke(egui::Stroke::new(1.0, stroke))
                .corner_radius(egui::CornerRadius::same(12))
                .inner_margin(egui::Margin::same(12))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        // Scudo pieno: verde con la spunta se confermata, rosso con «!».
                        let (r, _) =
                            ui.allocate_exact_size(egui::vec2(30.0, 30.0), egui::Sense::hover());
                        let fill_c = if e.confirmed {
                            theme::OK()
                        } else {
                            theme::DANGER()
                        };
                        ui.painter()
                            .rect_filled(r, egui::CornerRadius::same(10), fill_c);
                        art::paint_icon(
                            ui.painter(),
                            r.shrink(7.0),
                            if e.confirmed {
                                art::Icon::Check
                            } else {
                                art::Icon::Alert
                            },
                            theme::on_fill(fill_c),
                        );
                        ui.label(theme::kicker(
                            &format!("{kind} no. {id}"),
                            if e.confirmed {
                                theme::OK_TEXT()
                            } else {
                                theme::DANGER_TEXT()
                            },
                        ));
                    });
                    ui.label(bold(text.clone(), 14.5));
                    if e.confirmed {
                        ui.label(RichText::new(tx.confermata).color(theme::OK_TEXT()));
                    } else if *mine {
                        ui.horizontal(|ui| {
                            theme::dot(ui, theme::ACCENT(), 4.0);
                            ui.label(
                                RichText::new(lingua::come(
                                    tx.lang,
                                    "Waiting for the customer's confirmation",
                                ))
                                .small()
                                .color(theme::ACCENT_TEXT()),
                            );
                        });
                    } else if role == Role::Customer
                        && ui
                            .add_enabled(can_confirm, forma::primario(tx.ho_capito, 40.0))
                            .on_disabled_hover_text(tx.conferma_sospesa)
                            .clicked()
                    {
                        actions.push(ChatAction::Confirm(*id));
                    }
                });
        }
        Line::Confirmed(id) => {
            ui.label(
                RichText::new(testi::f1(tx.istruzione_confermata, id)).color(theme::OK_TEXT()),
            );
        }
        Line::Control(on) => {
            let (t, c) = match (role, *on) {
                (Role::Customer, true) => (tx.ctl_on, theme::ACCENT_TEXT()),
                (Role::Customer, false) => (tx.ctl_off, theme::MUTED()),
                (Role::Technician, true) => (
                    lingua::come(
                        tx.lang,
                        "Technician's mouse and keyboard enabled by the customer",
                    ),
                    theme::ACCENT_TEXT(),
                ),
                (Role::Technician, false) => (
                    lingua::come(
                        tx.lang,
                        "Technician's mouse and keyboard blocked by the customer",
                    ),
                    theme::MUTED(),
                ),
            };
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(t).small().strong().color(c));
            });
        }
        Line::ControlRequest => {
            let t = match role {
                Role::Customer => testi::f1(tx.ctl_chiede, peer),
                Role::Technician => {
                    lingua::come(tx.lang, "You asked the customer for mouse and keyboard").into()
                }
            };
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new(t)
                        .small()
                        .strong()
                        .color(theme::ACCENT_TEXT()),
                );
            });
        }
        Line::Phone(p) => {
            let t = match (role, p) {
                (_, PhoneLine::Invite(_)) => return,
                (Role::Customer, PhoneLine::Ask) => tx.tel_chiesto,
                (Role::Customer, PhoneLine::State(true)) => tx.tel_collegato,
                (Role::Customer, PhoneLine::State(false) | PhoneLine::Stop) => tx.tel_staccato,
                (Role::Customer, PhoneLine::Revoke) => tx.tel_revocato,
                (Role::Technician, PhoneLine::Ask) => {
                    lingua::come(tx.lang, "The customer wants to connect the phone")
                }
                (Role::Technician, PhoneLine::State(true)) => {
                    lingua::come(tx.lang, "Customer's phone connected")
                }
                (Role::Technician, PhoneLine::State(false)) => {
                    lingua::come(tx.lang, "Customer's phone disconnected")
                }
                (Role::Technician, PhoneLine::Stop) => {
                    lingua::come(tx.lang, "The customer disconnected the phone")
                }
                (Role::Technician, PhoneLine::Revoke) => {
                    lingua::come(tx.lang, "The customer revoked the phone code")
                }
            };
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(t).small().strong().color(theme::TEXT()));
            });
        }
        Line::Movimento(p) => evento(
            ui,
            &e.ora,
            &testi::f1(
                lingua::come(tx.lang, "Confirmation asked before moving: {}"),
                lingua::come(tx.lang, crate::nome_parte(*p)),
            ),
        ),
        Line::MovimentoAnnullato => {
            evento(
                ui,
                &e.ora,
                lingua::come(tx.lang, "Movement request withdrawn"),
            );
        }
        Line::EsitoMovimento(ok) => evento(
            ui,
            &e.ora,
            lingua::come(
                tx.lang,
                if *ok {
                    "Movement confirmed"
                } else {
                    "Movement refused"
                },
            ),
        ),
        Line::Riservato { testo, mio, .. } => bubble(ui, *mio, &e.ora, |ui| {
            ui.label(testo);
        }),
        // Hanno il loro posto fuori dalla cronologia.
        Line::Passi(_) | Line::PassoFatto(..) | Line::Segni(..) => return,
        Line::FileIn(p) | Line::FileOut(p) => {
            let incoming = matches!(e.line, Line::FileIn(_));
            let name = p
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_string();
            let who = if incoming {
                testi::f1(tx.ha_inviato, peer)
            } else {
                tx.hai_inviato.to_string()
            };
            let image = is_image(p);
            let ctx = ui.ctx().clone();
            let tex = if image {
                e.texture
                    .get_or_insert_with(|| {
                        load_image(p).map(|img| {
                            ctx.load_texture(
                                format!("chat-{}", p.display()),
                                img,
                                Default::default(),
                            )
                        })
                    })
                    .clone()
            } else {
                None
            };
            bubble(ui, !incoming, &e.ora, |ui| {
                ui.label(RichText::new(who).small().color(theme::MUTED()));
                ui.label(RichText::new(&name));
                if let Some(t) = &tex {
                    let r = ui
                        .add(
                            egui::Image::new((t.id(), t.resolution_vec2()))
                                .sense(egui::Sense::click().union(egui::Sense::FOCUSABLE)),
                        )
                        .on_hover_cursor(egui::CursorIcon::ZoomIn)
                        .on_hover_text(tx.apri_immagine);
                    theme::focus_ring(ui, &r);
                    if r.clicked()
                        || (r.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                    {
                        *zoom = Some(p.clone());
                    }
                }
                if incoming {
                    ui.label(
                        RichText::new(p.display().to_string())
                            .small()
                            .color(theme::MUTED()),
                    );
                }
            });
        }
    }
    ui.add_space(4.0);
}
