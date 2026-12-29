//! Barra dei partecipanti di una sessione condivisa.

use crate::testi::{self, Testi};
use crate::{bold, theme};
use egui;
use ters_industry_proto::PartyView;

/// Cosa ha premuto l'utente sulla barra. Le persone si indicano con la sessione.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PartyClick {
    /// Il responsabile passa la responsabilità a questo collega.
    Handover([u8; 16]),
    /// Il cliente toglie questa persona.
    Kick([u8; 16]),
}

/// Chi guarda la barra.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Viewer {
    /// Il cliente, con la sessione che tiene aperta l'assistenza.
    Customer {
        /// Sessione del primo tecnico.
        first: [u8; 16],
    },
    /// Un tecnico, con la propria sessione.
    Technician {
        /// Sessione di questo tecnico.
        me: [u8; 16],
    },
}

/// Etichetta del pulsante: un collega si toglie da solo, il primo tecnico
/// chiude tutti.
pub fn etichetta_azione(is_first: bool, n: usize, t: &Testi) -> String {
    if is_first {
        testi::f1(t.termina_per_tutti, n)
    } else {
        t.rimuovi_persona.to_string()
    }
}

/// Riga di una persona: nome distinto dagli omonimi, «tu», responsabile.
pub fn etichetta_persona(party: &PartyView, session: &[u8; 16], me: bool, t: &Testi) -> String {
    let mut label = party.label(session);
    if me {
        label.push_str(&format!(" ({})", t.tu));
    }
    if party.responsible == Some(*session) {
        label.push_str(&format!(" · {}", t.responsabile));
    }
    label
}

/// Vero se questo tecnico può passare la responsabilità.
pub fn puo_passare(party: &PartyView, me: &[u8; 16]) -> bool {
    party.responsible == Some(*me) && party.participants.len() > 1
}

/// Disegna l'elenco: chi c'è, chi è responsabile.
pub fn bar(ui: &mut egui::Ui, party: &PartyView, who: Viewer, t: &Testi) -> Option<PartyClick> {
    let mut click = None;
    let n = party.participants.len();
    ui.horizontal_wrapped(|ui| {
        ui.label(bold(t.partecipanti, 13.0).color(theme::MUTED()));
        for p in &party.participants {
            let id = p.session_id;
            let me = who == Viewer::Technician { me: id };
            ui.push_id(id, |ui| {
                ui.label(
                    egui::RichText::new(etichetta_persona(party, &id, me, t)).color(
                        if party.responsible == Some(id) {
                            theme::ACCENT()
                        } else {
                            theme::TEXT()
                        },
                    ),
                )
                .on_hover_text(&p.org);
                match who {
                    Viewer::Customer { first } => {
                        if ui
                            .small_button(etichetta_azione(id == first, n, t))
                            .clicked()
                        {
                            click = Some(PartyClick::Kick(id));
                        }
                    }
                    Viewer::Technician { me: mine } => {
                        if !me
                            && puo_passare(party, &mine)
                            && ui
                                .small_button(t.rendi_responsabile)
                                .on_hover_text(t.rendi_responsabile_aiuto)
                                .clicked()
                        {
                            click = Some(PartyClick::Handover(id));
                        }
                    }
                }
            });
        }
    });
    click
}

#[cfg(test)]
mod tests {
    use super::*;
    use ters_industry_proto::Participant;

    fn vista() -> PartyView {
        let p = |name: &str, org: &str, id: u8| Participant {
            name: name.into(),
            org: org.into(),
            session_id: [id; 16],
        };
        PartyView {
            room: [1; 16],
            machine: "MAC-1".into(),
            responsible: Some([1; 16]),
            participants: vec![p("Elena B", "Alfa", 1), p("Elena B", "Beta", 2)],
        }
    }

    #[test]
    fn invitato_e_responsabile_hanno_etichette_diverse() {
        let it = testi::ui("it");
        assert_eq!(etichetta_azione(false, 3, it), "Rimuovi questa persona");
        assert_eq!(etichetta_azione(true, 3, it), "Termina per tutti (3)");
        assert_eq!(
            etichetta_azione(true, 2, testi::ui("en")),
            "End for everyone (2)"
        );
    }

    #[test]
    fn omonimi_e_responsabile_si_vedono() {
        let v = vista();
        let en = testi::ui("en");
        assert_eq!(
            etichetta_persona(&v, &[1; 16], true, en),
            "Elena B · Alfa (you) · in charge"
        );
        assert_eq!(etichetta_persona(&v, &[2; 16], false, en), "Elena B · Beta");
    }

    #[test]
    fn passa_solo_il_responsabile_e_solo_se_c_e_un_collega() {
        let mut v = vista();
        assert!(puo_passare(&v, &[1; 16]));
        assert!(!puo_passare(&v, &[2; 16]));
        v.participants.truncate(1);
        assert!(!puo_passare(&v, &[1; 16]));
    }
}
