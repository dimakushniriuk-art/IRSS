//! Barra dei partecipanti di una sessione condivisa.

use crate::testi::{self, Testi};
use crate::{bold, theme};
use egui;
use ters_industry_proto::PartyView;

/// Cosa ha premuto l'utente sulla barra.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PartyClick {
    /// Invita un collega (solo tecnico).
    Invite,
    /// Chiede il gettone.
    RequestCommand,
    /// Rilascia il gettone.
    ReleaseCommand,
    /// Passa il gettone a questo collega.
    Pass(String),
    /// Passa la sessione a un collega.
    Handover(String),
    /// L'operatore toglie il comando.
    Revoke,
    /// L'operatore caccia questa persona.
    Kick(String),
    /// L'operatore dà il comando a questa persona.
    Grant(String),
}

/// Etichetta del pulsante: un invitato si toglie da solo, il primo tecnico
/// chiude tutti.
pub fn etichetta_azione(name: &str, first: &str, n: usize, t: &Testi) -> String {
    if name == first {
        testi::f1(t.termina_per_tutti, n)
    } else {
        t.rimuovi_persona.to_string()
    }
}

/// Disegna l'elenco: chi guarda, chi comanda.
pub fn bar(
    ui: &mut egui::Ui,
    party: &PartyView,
    operator: bool,
    me: &str,
    t: &Testi,
    first: &str,
) -> Option<PartyClick> {
    let mut click = None;
    let n = party.participants.len();
    ui.horizontal_wrapped(|ui| {
        ui.label(bold(t.partecipanti, 13.0).color(theme::MUTED()));
        for p in &party.participants {
            let label = format!("{} · {}", p.name, t.insieme);
            ui.label(egui::RichText::new(label).color(if p.command {
                theme::ACCENT()
            } else {
                theme::TEXT()
            }));
            if operator
                && ui
                    .small_button(etichetta_azione(&p.name, first, n, t))
                    .clicked()
            {
                click = Some(PartyClick::Kick(p.name.clone()));
            }
            let _ = me;
        }
        if !operator && ui.small_button(t.invita_collega).clicked() {
            click = Some(PartyClick::Invite);
        }
    });
    click
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invitato_e_responsabile_hanno_etichette_diverse() {
        let it = testi::ui("it");
        assert_eq!(
            etichetta_azione("Bruno L", "Elena B", 3, &it),
            "Rimuovi questa persona"
        );
        assert_eq!(
            etichetta_azione("Elena B", "Elena B", 3, &it),
            "Termina per tutti (3)"
        );
        let en = testi::ui("en");
        assert_eq!(
            etichetta_azione("Elena B", "Elena B", 2, &en),
            "End for everyone (2)"
        );
    }
}
