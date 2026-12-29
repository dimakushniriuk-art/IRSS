//! Barra dei partecipanti di una sessione condivisa.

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

/// Disegna l'elenco: chi guarda, chi comanda.
pub fn bar(ui: &mut egui::Ui, party: &PartyView, operator: bool, me: &str) -> Option<PartyClick> {
    let mut click = None;
    ui.horizontal_wrapped(|ui| {
        ui.label(bold("Participants", 13.0).color(theme::MUTED()));
        for p in &party.participants {
            let role = "together";
            let label = format!("{} · {role}", p.name);
            ui.label(egui::RichText::new(label).color(if p.command {
                theme::ACCENT()
            } else {
                theme::TEXT()
            }));
            if operator && ui.small_button("Remove").clicked() {
                click = Some(PartyClick::Kick(p.name.clone()));
            }
            let _ = me;
        }
        if !operator && ui.small_button("Invite colleague").clicked() {
            click = Some(PartyClick::Invite);
        }
    });
    click
}
