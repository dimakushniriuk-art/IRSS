//! Stanze con fino a 10 tecnici: invito, «Accetta», gettone, caccia.

use crate::{
    Broker, BrokerError, DECISION_TIMEOUT, Id, REQUEST_TTL, Request, RequestState, RequestView,
};
use ters_industry_core_crypto::random_nonce;
use ters_industry_proto::{
    CertKind, MAX_TECHS, Participant, PartyOp, PartyView, Profile, invite_from_text, invite_to_text,
};
use std::io::{Read, Seek, SeekFrom};

/// Validità di un invito (secondi).
pub const INVITE_TTL: u64 = 10 * 60;

/// Stanza: il primo tecnico e i colleghi accettati.
#[derive(Debug, Clone)]
pub struct Room {
    /// Macchina.
    pub machine: String,
    /// Chi ha il gettone.
    pub commander: Option<String>,
    /// Partecipanti accettati.
    pub members: Vec<Member>,
    /// Stanza del nuovo collegamento: input insieme, uscita di uno solo.
    pub connect: bool,
}

/// Un tecnico nella stanza.
#[derive(Debug, Clone)]
pub struct Member {
    /// Nome.
    pub name: String,
    /// Organizzazione.
    pub org: String,
    /// Sessione sul relay.
    pub session_id: Id,
    /// Entrato in sola visione.
    pub view_only: bool,
}

/// Invito aperto.
#[derive(Debug, Clone)]
pub struct Invite {
    /// Stanza.
    pub room: Id,
    /// Chi ha invitato.
    pub from: String,
    /// Scadenza.
    pub expires: u64,
}

impl Broker {
    /// Ricostruisce le stanze dalle richieste accettate (dopo un riavvio).
    pub(crate) fn rebuild_rooms(&mut self) {
        self.rooms.clear();
        let mut accepted: Vec<(Id, Request)> = self
            .requests
            .iter()
            .filter(|(_, r)| matches!(r.state, RequestState::Accepted { .. }) && !r.closed)
            .map(|(id, r)| (*id, r.clone()))
            .collect();
        accepted.sort_by_key(|(_, r)| r.accepted_at.unwrap_or(0));
        for (id, req) in accepted {
            if req.room.is_none() {
                self.rooms.insert(
                    id,
                    Room {
                        machine: req.machine.clone(),
                        commander: Some(req.view.technician.clone()),
                        members: vec![Member {
                            name: req.view.technician.clone(),
                            org: req.view.technician_org.clone(),
                            session_id: id,
                            view_only: false,
                        }],
                        connect: self.connects.contains_key(&id),
                    },
                );
            }
        }
        let children: Vec<(Id, Request)> = self
            .requests
            .iter()
            .filter(|(_, r)| {
                r.room.is_some() && matches!(r.state, RequestState::Accepted { .. }) && !r.closed
            })
            .map(|(id, r)| (*id, r.clone()))
            .collect();
        for (id, req) in children {
            if let Some(room_id) = req.room
                && let Some(room) = self.rooms.get_mut(&room_id)
                && !room.members.iter().any(|m| m.name == req.view.technician)
            {
                room.members.push(Member {
                    name: req.view.technician,
                    org: req.view.technician_org,
                    session_id: id,
                    view_only: !self.connects.contains_key(&id),
                });
            }
        }
    }

    /// Stanza viva del nuovo collegamento per questa macchina.
    pub(crate) fn live_connect_room(&self, machine: &str) -> Option<(Id, usize)> {
        self.rooms.iter().find_map(|(id, room)| {
            (room.connect && room.machine == machine && !room.members.is_empty())
                .then_some((*id, room.members.len()))
        })
    }

    /// Dopo l'«Accetta»: apre la stanza o aggiunge il collega.
    pub(crate) fn on_accepted(&mut self, request_id: &Id, now: u64) {
        let Some(req) = self.requests.get(request_id).cloned() else {
            return;
        };
        if let Some(room_id) = req.room {
            if let Some(room) = self.rooms.get_mut(&room_id)
                && !room.members.iter().any(|m| m.name == req.view.technician)
            {
                room.members.push(Member {
                    name: req.view.technician.clone(),
                    org: req.view.technician_org.clone(),
                    session_id: *request_id,
                    view_only: !self.connects.contains_key(request_id),
                });
            }
            let together = self.connects.contains_key(request_id);
            self.record(
                now,
                format!(
                    "{} entra {} nella sessione {}",
                    req.view.technician,
                    if together {
                        "insieme"
                    } else {
                        "in sola visione"
                    },
                    ters_industry_core_crypto::hex(&room_id)
                ),
            );
        } else {
            self.rooms.insert(
                *request_id,
                Room {
                    machine: req.machine.clone(),
                    commander: Some(req.view.technician.clone()),
                    members: vec![Member {
                        name: req.view.technician.clone(),
                        org: req.view.technician_org.clone(),
                        session_id: *request_id,
                        view_only: false,
                    }],
                    connect: self.connects.contains_key(request_id),
                },
            );
        }
        self.persist_or_flag();
    }

    fn room_of(&self, session: &Id) -> Option<Id> {
        if self.rooms.contains_key(session) {
            return Some(*session);
        }
        self.requests.get(session).and_then(|r| r.room).or_else(|| {
            self.rooms.iter().find_map(|(id, room)| {
                room.members
                    .iter()
                    .any(|m| m.session_id == *session)
                    .then_some(*id)
            })
        })
    }

    fn party_view(&self, room_id: &Id) -> Result<PartyView, BrokerError> {
        let room = self.rooms.get(room_id).ok_or(BrokerError::UnknownRequest)?;
        Ok(PartyView {
            room: *room_id,
            machine: room.machine.clone(),
            commander: if room.connect {
                None
            } else {
                room.commander.clone()
            },
            participants: room
                .members
                .iter()
                .map(|m| Participant {
                    name: m.name.clone(),
                    org: m.org.clone(),
                    session_id: m.session_id,
                    command: room.connect || room.commander.as_deref() == Some(m.name.as_str()),
                    view_only: if room.connect {
                        false
                    } else {
                        m.view_only || room.commander.as_deref() != Some(m.name.as_str())
                    },
                })
                .collect(),
            together: room.connect,
        })
    }

    fn ensure_member(&self, room_id: &Id, name: &str) -> Result<(), BrokerError> {
        let room = self.rooms.get(room_id).ok_or(BrokerError::UnknownRequest)?;
        if room.members.iter().any(|m| m.name == name) {
            Ok(())
        } else {
            Err(BrokerError::NotInRoom)
        }
    }

    fn member_session(&self, room_id: &Id, name: &str) -> Option<Id> {
        self.rooms
            .get(room_id)?
            .members
            .iter()
            .find(|m| m.name == name)
            .map(|m| m.session_id)
    }

    /// Crea un invito. Solo un tecnico già nella stanza.
    pub fn create_invite(
        &mut self,
        token: &Id,
        session: &Id,
        now: u64,
    ) -> Result<(String, u64), BrokerError> {
        let tech = self.tech(token, now)?;
        self.recheck(&tech, now)?;
        let Some(room_id) = self.room_of(session) else {
            return self.fail(now, "invito", BrokerError::UnknownRequest);
        };
        if let Err(e) = self.ensure_member(&room_id, &tech.subject) {
            return self.fail(now, "invito", e);
        }
        let n = self
            .rooms
            .get(&room_id)
            .map(|r| r.members.len())
            .unwrap_or(0);
        if n >= MAX_TECHS {
            return self.fail(now, "invito", BrokerError::RoomFull);
        }
        let id = random_nonce()?;
        let expires = now + INVITE_TTL;
        self.invites.insert(
            id,
            Invite {
                room: room_id,
                from: tech.subject.clone(),
                expires,
            },
        );
        self.record(
            now,
            format!("{} crea un invito per la sessione", tech.subject),
        );
        self.persist_or_flag();
        Ok((invite_to_text(&id), expires))
    }

    /// Il collega presenta l'invito: nasce una richiesta in attesa di «Accetta».
    pub fn join_invite(&mut self, token: &Id, invite: &str, now: u64) -> Result<Id, BrokerError> {
        let tech = self.tech(token, now)?;
        self.recheck(&tech, now)?;
        if self.blocked(&tech.subject) {
            return self.fail(now, "invito", BrokerError::Blocked);
        }
        let Some(invite_id) = invite_from_text(invite) else {
            return self.fail(now, "invito", BrokerError::BadInvite);
        };
        self.invites.retain(|_, i| i.expires >= now);
        let Some(inv) = self.invites.get(&invite_id).cloned() else {
            return self.fail(now, "invito", BrokerError::BadInvite);
        };
        let Some(room) = self.rooms.get(&inv.room).cloned() else {
            return self.fail(now, "invito", BrokerError::BadInvite);
        };
        if room.members.len() >= MAX_TECHS {
            return self.fail(now, "invito", BrokerError::RoomFull);
        }
        if room.members.iter().any(|m| m.name == tech.subject) {
            return self.fail(now, "invito", BrokerError::NotAuthorized);
        }
        if self.open_sessions() >= crate::MAX_SESSIONS {
            return self.fail(now, "invito", BrokerError::TooManySessions);
        }
        if self.blocked(&room.machine) {
            return self.fail(now, "invito", BrokerError::Blocked);
        }
        let Some(machine_cert) = self.machines.get(&room.machine).cloned() else {
            return self.fail(now, "invito", BrokerError::UnknownMachine);
        };
        let machine = machine_cert.peek().map_err(BrokerError::from)?;
        if !tech.customers.iter().any(|c| c == &machine.organization) {
            return self.fail(now, "invito", BrokerError::NotAuthorized);
        }
        let Some(primary) = self.requests.get(&inv.room).cloned() else {
            return self.fail(now, "invito", BrokerError::UnknownRequest);
        };
        if primary.closed || !matches!(primary.state, RequestState::Accepted { .. }) {
            return self.fail(now, "invito", BrokerError::UnknownRequest);
        }
        let id = random_nonce()?;
        self.requests.insert(
            id,
            Request {
                view: RequestView {
                    id,
                    technician: tech.subject.clone(),
                    technician_org: tech.organization.clone(),
                    requested: Profile::VIEW_ONLY,
                    answer_by: now + DECISION_TIMEOUT,
                },
                machine: room.machine.clone(),
                state: RequestState::Pending,
                expires: now + REQUEST_TTL,
                accepted_at: None,
                joined: [false, false],
                closed: false,
                machine_serial: primary.machine_serial,
                machine_until: primary.machine_until,
                tech_serial: tech.serial,
                tech_until: tech.not_after,
                last_pulse: None,
                pulse_machine: None,
                pulse_tech: None,
                room: Some(inv.room),
            },
        );
        self.invites.remove(&invite_id);
        self.record(
            now,
            format!(
                "{} chiede di entrare nella sessione di {} (invito di {})",
                tech.subject, room.machine, inv.from
            ),
        );
        self.persist_or_flag();
        Ok(id)
    }

    /// Elenco partecipanti. Macchina o tecnico della stanza.
    pub fn list_party(
        &mut self,
        token: &Id,
        session: &Id,
        now: u64,
    ) -> Result<PartyView, BrokerError> {
        let who = self.who_any(token, now)?;
        self.recheck(&who, now)?;
        let Some(room_id) = self.room_of(session) else {
            return self.fail(now, "partecipanti", BrokerError::UnknownRequest);
        };
        let room = self
            .rooms
            .get(&room_id)
            .ok_or(BrokerError::UnknownRequest)?;
        let allowed = match who.kind {
            CertKind::Machine => room.machine == who.subject,
            CertKind::Technician => room.members.iter().any(|m| m.name == who.subject),
            CertKind::Administrator => false,
        };
        if !allowed {
            return self.fail(now, "partecipanti", BrokerError::NotInRoom);
        }
        self.party_view(&room_id)
    }

    /// Gettone, caccia, passaggio.
    pub fn party_action(
        &mut self,
        token: &Id,
        session: &Id,
        op: PartyOp,
        now: u64,
    ) -> Result<PartyView, BrokerError> {
        let who = self.who_any(token, now)?;
        self.recheck(&who, now)?;
        let Some(room_id) = self.room_of(session) else {
            return self.fail(now, "comando", BrokerError::UnknownRequest);
        };
        let machine = self
            .rooms
            .get(&room_id)
            .map(|r| r.machine.clone())
            .ok_or(BrokerError::UnknownRequest)?;
        let is_operator = who.kind == CertKind::Machine && who.subject == machine;
        let is_tech = who.kind == CertKind::Technician;
        if is_tech {
            self.ensure_member(&room_id, &who.subject)?;
        } else if !is_operator {
            return self.fail(now, "comando", BrokerError::NotInRoom);
        }
        let requested = matches!(op, PartyOp::RequestCommand);
        match op {
            PartyOp::RequestCommand => {
                if !is_tech {
                    return self.fail(now, "comando", BrokerError::WrongRole);
                }
                self.record(now, format!("{} chiede il gettone di comando", who.subject));
            }
            PartyOp::PassCommand { to } => {
                if !is_tech {
                    return self.fail(now, "comando", BrokerError::WrongRole);
                }
                let commander = self.rooms.get(&room_id).and_then(|r| r.commander.clone());
                if commander.as_deref() != Some(who.subject.as_str()) {
                    return self.fail(now, "comando", BrokerError::CommandDenied);
                }
                if self.ensure_member(&room_id, &to).is_err() {
                    return self.fail(now, "comando", BrokerError::NotInRoom);
                }
                if let Some(room) = self.rooms.get_mut(&room_id) {
                    room.commander = Some(to.clone());
                    for m in &mut room.members {
                        m.view_only = m.name != to;
                    }
                }
                self.record(now, format!("{} passa il comando a {to}", who.subject));
            }
            PartyOp::Handover { to } => {
                if !is_tech {
                    return self.fail(now, "comando", BrokerError::WrongRole);
                }
                let commander = self.rooms.get(&room_id).and_then(|r| r.commander.clone());
                if commander.as_deref() != Some(who.subject.as_str()) {
                    return self.fail(now, "comando", BrokerError::CommandDenied);
                }
                if to == who.subject {
                    return self.fail(now, "comando", BrokerError::CommandDenied);
                }
                if self.ensure_member(&room_id, &to).is_err() {
                    return self.fail(now, "comando", BrokerError::NotInRoom);
                }
                if let Some(room) = self.rooms.get_mut(&room_id) {
                    room.commander = Some(to.clone());
                    for m in &mut room.members {
                        m.view_only = m.name != to;
                    }
                }
                // Il collega resta. Chi passa la sessione esce, tranne il
                // primo tecnico: la sua sessione tiene aperto il canale
                // con la macchina, quindi resta in sola visione. Conta la
                // sessione di chi chiama, non quella scritta nella richiesta.
                let own = self
                    .member_session(&room_id, &who.subject)
                    .unwrap_or(room_id);
                if own != room_id {
                    self.shut(&own, now);
                    self.record(
                        now,
                        format!("{} passa la sessione a {to} e esce", who.subject),
                    );
                } else {
                    self.record(
                        now,
                        format!(
                            "{} passa la sessione a {to} e resta in sola visione",
                            who.subject
                        ),
                    );
                }
            }
            PartyOp::ReleaseCommand => {
                if !is_tech {
                    return self.fail(now, "comando", BrokerError::WrongRole);
                }
                let commander = self.rooms.get(&room_id).and_then(|r| r.commander.clone());
                if commander.as_deref() != Some(who.subject.as_str()) {
                    return self.fail(now, "comando", BrokerError::CommandDenied);
                }
                if let Some(room) = self.rooms.get_mut(&room_id) {
                    room.commander = None;
                    for m in &mut room.members {
                        m.view_only = true;
                    }
                }
                self.record(now, format!("{} rilascia il comando", who.subject));
            }
            PartyOp::RevokeCommand => {
                if !is_operator {
                    return self.fail(now, "comando", BrokerError::WrongRole);
                }
                if let Some(room) = self.rooms.get_mut(&room_id) {
                    let had = room.commander.clone();
                    room.commander = None;
                    for m in &mut room.members {
                        m.view_only = true;
                    }
                    if let Some(name) = had {
                        self.record(now, format!("l'operatore toglie il comando a {name}"));
                    }
                }
            }
            PartyOp::GrantCommand { to } => {
                if !is_operator {
                    return self.fail(now, "comando", BrokerError::WrongRole);
                }
                if self.ensure_member(&room_id, &to).is_err() {
                    return self.fail(now, "comando", BrokerError::NotInRoom);
                }
                if let Some(room) = self.rooms.get_mut(&room_id) {
                    room.commander = Some(to.clone());
                    for m in &mut room.members {
                        m.view_only = m.name != to;
                    }
                }
                self.record(now, format!("l'operatore dà il comando a {to}"));
            }
            PartyOp::Kick { who: ref target } => {
                if !is_operator {
                    return self.fail(now, "comando", BrokerError::WrongRole);
                }
                let target = target.clone();
                let Some(session_id) = self.member_session(&room_id, &target) else {
                    return self.fail(now, "comando", BrokerError::NotInRoom);
                };
                self.shut(&session_id, now);
                self.record(now, format!("l'operatore caccia {target} dalla sessione"));
            }
        }
        // L'operatore concede il gettone a chi l'ha chiesto: RequestCommand
        // da solo non lo assegna. L'assegnazione arriva da Pass/Handover
        // oppure, se nessuno comanda, dal primo RequestCommand accettato
        // implicitamente quando l'operatore chiama Grant via Pass?
        // Per la richiesta: se nessuno ha il gettone, il tecnico che chiede
        // lo ottiene solo dopo che l'operatore lo passa. Qui, se il gettone
        // è libero, RequestCommand lo assegna al richiedente: l'operatore
        // deve comunque abilitare mouse e tastiera come oggi.
        if requested
            && is_tech
            && self
                .rooms
                .get(&room_id)
                .is_some_and(|r| r.commander.is_none())
            && let Some(room) = self.rooms.get_mut(&room_id)
        {
            room.commander = Some(who.subject.clone());
            for m in &mut room.members {
                m.view_only = m.name != who.subject;
            }
            self.record(now, format!("{} prende il gettone libero", who.subject));
        }
        self.persist_or_flag();
        if !self.rooms.contains_key(&room_id) {
            // Cacciato il primo tecnico: la stanza è chiusa.
            return Ok(PartyView {
                room: room_id,
                machine,
                commander: None,
                participants: Vec::new(),
                together: false,
            });
        }
        self.party_view(&room_id)
    }

    /// Manifesto firmato nella cartella aggiornamenti.
    pub fn fetch_update_manifest(&self, component: &str) -> Result<Option<Vec<u8>>, BrokerError> {
        if !matches!(component, "tecnico" | "cliente" | "centralino") {
            return Err(BrokerError::UnknownRequest);
        }
        let Some(dir) = &self.updates_dir else {
            return Ok(None);
        };
        let path = dir.join(component).join("manifesto.ters-industry");
        match std::fs::read(&path) {
            Ok(b) => Ok(Some(b)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(_) => Err(BrokerError::StoreUnavailable),
        }
    }

    /// Pezzo di file dell'aggiornamento (48 KiB).
    pub fn fetch_update_file(
        &self,
        component: &str,
        name: &str,
        offset: u64,
    ) -> Result<(Vec<u8>, bool), BrokerError> {
        if !matches!(component, "tecnico" | "cliente" | "centralino") {
            return Err(BrokerError::UnknownRequest);
        }
        if name.is_empty()
            || name.contains('/')
            || name.contains('\\')
            || name.contains(':')
            || name.contains("..")
            || name.len() > 120
        {
            return Err(BrokerError::UnknownRequest);
        }
        let Some(dir) = &self.updates_dir else {
            return Err(BrokerError::UnknownRequest);
        };
        // Solo il pezzo chiesto: chiunque può chiamare qui, a centralino fermo
        // sul lucchetto, e un programma intero pesa decine di MB.
        let read = || -> std::io::Result<Option<(Vec<u8>, bool)>> {
            let mut f = std::fs::File::open(dir.join(component).join(name))?;
            let len = f.metadata()?.len();
            if offset > len {
                return Ok(None);
            }
            f.seek(SeekFrom::Start(offset))?;
            let mut data = Vec::new();
            f.take(ters_industry_proto::api::LOG_PART as u64)
                .read_to_end(&mut data)?;
            let last = offset + data.len() as u64 >= len;
            Ok(Some((data, last)))
        };
        read().ok().flatten().ok_or(BrokerError::UnknownRequest)
    }
}
