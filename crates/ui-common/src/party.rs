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
            let role = if party.together {
                "together"
            } else if p.command {
                "command"
            } else {
                "view only"
            };
            let label = format!("{} · {role}", p.name);
            ui.label(egui::RichText::new(label).color(if p.command {
                theme::ACCENT()
            } else {
                theme::TEXT()
            }));
            if operator {
                if !party.together && !p.command && ui.small_button("Give command").clicked() {
                    click = Some(PartyClick::Grant(p.name.clone()));
                }
                if ui.small_button("Remove").clicked() {
                    click = Some(PartyClick::Kick(p.name.clone()));
                }
            } else if !party.together
                && p.command
                && p.name == me
                && ui.small_button("Release").clicked()
            {
                click = Some(PartyClick::ReleaseCommand);
            } else if !party.together
                && !operator
                && party.commander.as_deref() == Some(me)
                && p.name != me
                && ui.small_button(format!("Pass to {}", p.name)).clicked()
            {
                click = Some(PartyClick::Pass(p.name.clone()));
            } else if !party.together
                && !operator
                && party.commander.as_deref() == Some(me)
                && p.name != me
                && ui
                    .small_button(format!("Hand over to {}", p.name))
                    .clicked()
            {
                click = Some(PartyClick::Handover(p.name.clone()));
            }
        }
        if !party.together
            && operator
            && party.commander.is_some()
            && ui.small_button("Take command").clicked()
        {
            click = Some(PartyClick::Revoke);
        }
        if !party.together
            && !operator
            && party.commander.as_deref() != Some(me)
            && ui.small_button("Ask command").clicked()
        {
            click = Some(PartyClick::RequestCommand);
        }
        if !operator && ui.small_button("Invite colleague").clicked() {
            click = Some(PartyClick::Invite);
        }
    });
    click
}
