//! Stanze con al massimo 3 tecnici: tutti comandano insieme, uno è responsabile.

use crate::{Broker, BrokerError, Id, Request, RequestState};
use std::io::{Read, Seek, SeekFrom};
use ters_industry_proto::{CertBody, CertKind, Participant, PartyOp, PartyView};

/// Validità di un invito (secondi).
pub const INVITE_TTL: u64 = 10 * 60;

/// Stanza: il primo tecnico e i colleghi accettati.
#[derive(Debug, Clone)]
pub struct Room {
    /// Macchina.
    pub machine: String,
    /// Sessione del tecnico responsabile.
    pub responsible: Option<Id>,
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
}

impl Room {
    /// Esce questa sessione: se era il responsabile, lo diventa chi è entrato
    /// prima tra i rimasti. I permessi non cambiano.
    pub(crate) fn eredita(&mut self, uscita: &Id) {
        if self.responsible == Some(*uscita) {
            self.responsible = self.members.first().map(|m| m.session_id);
        }
    }
}

/// Senza battito della macchina oltre questo tempo la stanza non è viva. Il
/// battito parte ogni 2 secondi.
const STANZA_VIVA: u64 = 20;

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
                        responsible: Some(id),
                        members: vec![Member {
                            name: req.view.technician.clone(),
                            org: req.view.technician_org.clone(),
                            session_id: id,
                        }],
                        // Dopo un riavvio resta solo l'archivio. Il collegamento
                        // vecchio non esiste più: ogni stanza è del nuovo.
                        connect: true,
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
                && !room.members.iter().any(|m| m.session_id == id)
            {
                room.members.push(Member {
                    name: req.view.technician,
                    org: req.view.technician_org,
                    session_id: id,
                });
            }
        }
    }

    /// Stanza viva per questa macchina: il suo programma manda ancora il battito.
    /// Una sessione interrotta (programma chiuso, corrente tolta) non conta: chi
    /// arriva dopo apre un'assistenza nuova, non entra come collega.
    pub(crate) fn live_connect_room(&self, machine: &str, now: u64) -> Option<(Id, usize)> {
        self.rooms.iter().find_map(|(id, room)| {
            let viva = room.connect
                && room.machine == machine
                && room.members.iter().any(|m| {
                    self.requests.get(&m.session_id).is_some_and(|r| {
                        !r.closed
                            && r.pulse_machine
                                .or(r.accepted_at)
                                .is_some_and(|t| now <= t + STANZA_VIVA)
                    })
                });
            viva.then_some((*id, room.members.len()))
        })
    }

    /// Dopo l'«Accetta»: apre la stanza o aggiunge il collega.
    pub(crate) fn on_accepted(&mut self, request_id: &Id, now: u64) {
        let Some(req) = self.requests.get(request_id).cloned() else {
            return;
        };
        if let Some(room_id) = req.room {
            if let Some(room) = self.rooms.get_mut(&room_id)
                && !room.members.iter().any(|m| m.session_id == *request_id)
            {
                room.members.push(Member {
                    name: req.view.technician.clone(),
                    org: req.view.technician_org.clone(),
                    session_id: *request_id,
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
                    responsible: Some(*request_id),
                    members: vec![Member {
                        name: req.view.technician.clone(),
                        org: req.view.technician_org.clone(),
                        session_id: *request_id,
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
            responsible: room.responsible,
            participants: room
                .members
                .iter()
                .map(|m| Participant {
                    name: m.name.clone(),
                    org: m.org.clone(),
                    session_id: m.session_id,
                })
                .collect(),
        })
    }

    /// Sessione di questa persona nella stanza. Conta la chiave, non il nome:
    /// un omonimo non prende il posto di un altro.
    fn sessione_di(&self, room_id: &Id, who: &CertBody) -> Option<Id> {
        self.rooms
            .get(room_id)?
            .members
            .iter()
            .find(|m| {
                m.name == who.subject
                    && self
                        .connects
                        .get(&m.session_id)
                        .is_none_or(|c| c.chiave_tecnico() == who.key_serial)
            })
            .map(|m| m.session_id)
    }

    /// Crea un invito. Solo un tecnico già nella stanza.
    pub fn create_invite(
        &mut self,
        token: &Id,
        session: &Id,
        now: u64,
    ) -> Result<(String, u64), BrokerError> {
        let _ = (token, session, now);
        Err(BrokerError::BadInvite)
    }

    /// Il collega presenta l'invito: nasce una richiesta in attesa di «Accetta».
    pub fn join_invite(&mut self, token: &Id, invite: &str, now: u64) -> Result<Id, BrokerError> {
        let _ = (token, invite, now);
        Err(BrokerError::BadInvite)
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
            CertKind::Machine | CertKind::Master => room.machine == who.subject,
            CertKind::Technician => self.sessione_di(&room_id, &who).is_some(),
            CertKind::Administrator => false,
        };
        if !allowed {
            return self.fail(now, "partecipanti", BrokerError::NotInRoom);
        }
        self.party_view(&room_id)
    }

    /// Il cliente toglie un tecnico, oppure il responsabile passa la responsabilità.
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
            return self.fail(now, "partecipanti", BrokerError::UnknownRequest);
        };
        let (machine, responsible) = self
            .rooms
            .get(&room_id)
            .map(|r| (r.machine.clone(), r.responsible))
            .ok_or(BrokerError::UnknownRequest)?;
        let is_operator = who.kind.opens_machine() && who.subject == machine;
        let own = if who.kind == CertKind::Technician {
            self.sessione_di(&room_id, &who)
        } else {
            None
        };
        if !is_operator && own.is_none() {
            return self.fail(now, "partecipanti", BrokerError::NotInRoom);
        }
        let nome_di = |b: &Self, id: &Id| {
            b.rooms
                .get(&room_id)?
                .members
                .iter()
                .find(|m| m.session_id == *id)
                .map(|m| m.name.clone())
        };
        match op {
            PartyOp::Handover { to } => {
                let Some(own) = own else {
                    return self.fail(now, "passaggio", BrokerError::WrongRole);
                };
                if responsible != Some(own) || to == own {
                    return self.fail(now, "passaggio", BrokerError::CommandDenied);
                }
                let Some(name) = nome_di(self, &to) else {
                    return self.fail(now, "passaggio", BrokerError::NotInRoom);
                };
                if let Some(room) = self.rooms.get_mut(&room_id) {
                    room.responsible = Some(to);
                }
                self.record(
                    now,
                    format!(
                        "{} passa la responsabilità a {name}, macchina={machine}",
                        who.subject
                    ),
                );
            }
            PartyOp::Kick { session: target } => {
                if !is_operator {
                    return self.fail(now, "rimozione", BrokerError::WrongRole);
                }
                let Some(name) = nome_di(self, &target) else {
                    // Già tolto: la seconda richiesta non annulla la prima.
                    return self.party_view(&room_id);
                };
                self.shut(&target, now);
                self.record(now, format!("il cliente toglie {name} dalla sessione"));
            }
        }
        self.persist_or_flag();
        if !self.rooms.contains_key(&room_id) {
            return Ok(PartyView {
                room: room_id,
                machine,
                responsible: None,
                participants: Vec::new(),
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
