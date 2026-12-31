//! Che cosa vede l'IT: stato del server, guasti veri, chiavi e assistenze.
//!
//! Un rifiuto previsto (codice sbagliato, chiave bloccata) non è un guasto. Un
//! lavoro periodico che non riesce sì, anche se il server risponde ancora.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};
use ters_industry_proto::{CertBody, CertKind};

use crate::{Broker, Event, MAX_SESSIONS, Request, RequestState, giorno::data_ora};

/// Rilettura dell'elenco di revoca.
pub const REVOCHE: &str = "elenco di revoca";
/// Firma periodica del registro.
pub const FIRMA: &str = "firma del registro";
/// Copia di sicurezza dell'archivio.
pub const COPIA: &str = "copia di sicurezza";
/// Misura della cartella dati.
pub const DISCO: &str = "misura del disco";
/// Pagina del telefono.
pub const TELEFONO: &str = "pagina del telefono";

/// Sotto questo spazio libero si avvisa.
pub const SPAZIO_BASSO: u64 = 1024 * 1024 * 1024;
/// Sotto questo spazio libero non si aprono nuove assistenze.
pub const SPAZIO_FINITO: u64 = 100 * 1024 * 1024;
/// Un PC che non dà segnali da più di così risulta muto.
const SEGNALE: u64 = 30;
/// L'elenco di revoca si segnala quando manca meno di così alla scadenza.
const AVVISO_REVOCHE: u64 = 2 * 86_400;

/// Un blocco con la sua storia.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Blocco {
    /// Perché.
    pub motivo: String,
    /// Chi l'ha messo, se noto.
    pub autore: String,
    /// Quando è nato. Manca nei blocchi salvati da versioni vecchie.
    pub da: Option<u64>,
    /// Ultima modifica del motivo, se diversa dalla nascita.
    pub cambiato: Option<u64>,
}

impl Blocco {
    /// Testo per l'elenco: data, autore, motivo.
    pub fn descrivi(&self) -> String {
        let quando = self.da.map_or_else(
            || "data non disponibile".into(),
            |t| format!("dal {}", data_ora(t)),
        );
        let mut t = format!("bloccata {quando}");
        if !self.autore.is_empty() {
            t.push_str(&format!(" da {}", self.autore));
        }
        if !self.motivo.is_empty() {
            t.push_str(&format!(": {}", self.motivo));
        }
        if let Some(c) = self.cambiato {
            t.push_str(&format!(" (modificato il {})", data_ora(c)));
        }
        t
    }
}

/// Ultimo giro di un lavoro periodico.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Lavoro {
    /// Ultimo tentativo.
    pub tentato: u64,
    /// Ultimo tentativo riuscito.
    pub riuscito: Option<u64>,
    /// Errore in corso e da quando.
    pub errore: Option<(u64, String)>,
}

/// Spazio usato e libero.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Spazio {
    /// Voci: nome e byte, sottocartelle comprese.
    pub voci: BTreeMap<String, u64>,
    /// Elementi non letti: il totale è parziale.
    pub non_letti: usize,
    /// Byte liberi sul disco, se il sistema li dice.
    pub libero: Option<u64>,
    /// Quando è stato misurato.
    pub misurato: u64,
}

/// Una chiave nell'elenco per l'IT.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChiaveVista {
    /// macchina, master o tecnico.
    pub ruolo: String,
    /// Identificativo stabile: quello da usare per bloccare o togliere.
    pub id: String,
    /// Nome mostrato.
    pub nome: String,
    /// Cliente o azienda.
    pub organizzazione: String,
    /// Bloccata su questo server.
    pub bloccata: bool,
    /// Data, autore e motivo del blocco.
    pub blocco: String,
    /// Certificato: valido, scaduto o revocato dalla chiave madre.
    pub certificato: String,
    /// Ultimo contatto osservato, oppure «mai vista».
    pub contatto: String,
}

/// Un'assistenza aperta.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssistenzaVista {
    /// Macchina.
    pub macchina: String,
    /// Cliente.
    pub cliente: String,
    /// Tecnico.
    pub tecnico: String,
    /// Inizio.
    pub dal: String,
    /// Chi è entrato e chi risponde.
    pub stato: String,
}

fn dimensione(n: u64) -> String {
    const M: u64 = 1024 * 1024;
    if n >= 1024 * M {
        format!("{:.1} GB", n as f64 / (1024 * M) as f64)
    } else if n >= M {
        format!("{} MB", n / M)
    } else {
        format!("{} KB", n.div_ceil(1024))
    }
}

/// Misura la cartella dati, sottocartelle comprese. Non segue i collegamenti.
pub fn misura(dir: &Path, now: u64) -> Spazio {
    fn somma(p: &Path, non_letti: &mut usize) -> u64 {
        let Ok(rd) = std::fs::read_dir(p) else {
            *non_letti += 1;
            return 0;
        };
        rd.map(
            |e| match e.and_then(|e| Ok((e.path(), e.file_type()?, e.metadata()?))) {
                Ok((p, t, _)) if t.is_dir() => somma(&p, non_letti),
                Ok((_, t, m)) if t.is_file() => m.len(),
                Ok(_) => 0,
                Err(_) => {
                    *non_letti += 1;
                    0
                }
            },
        )
        .sum()
    }
    let mut s = Spazio {
        libero: fs4::available_space(dir).ok(),
        misurato: now,
        ..Spazio::default()
    };
    let Ok(rd) = std::fs::read_dir(dir) else {
        s.non_letti = 1;
        return s;
    };
    for e in rd {
        let Ok((path, tipo, meta)) = e.and_then(|e| Ok((e.path(), e.file_type()?, e.metadata()?)))
        else {
            s.non_letti += 1;
            continue;
        };
        let nome = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let (voce, byte) = if tipo.is_dir() {
            let voce = match nome.as_str() {
                "backup" => "copie",
                "registri-sessione" => "registri vecchi",
                "aggiornamenti" => "aggiornamenti",
                "TERS Industry Log" => "log giornaliero",
                _ => "altro",
            };
            (voce, somma(&path, &mut s.non_letti))
        } else if nome.starts_with("centralino.sqlite") {
            ("archivio", meta.len())
        } else if nome.starts_with("registro.") {
            ("registro", meta.len())
        } else {
            ("altro", meta.len())
        };
        *s.voci.entry(voce.into()).or_default() += byte;
    }
    s
}

impl Spazio {
    fn descrivi(&self) -> String {
        let totale: u64 = self.voci.values().sum();
        let voci = self
            .voci
            .iter()
            .map(|(n, b)| format!("{n} {}", dimensione(*b)))
            .collect::<Vec<_>>()
            .join(", ");
        let parziale = if self.non_letti > 0 {
            format!(", {} elementi non letti: totale parziale", self.non_letti)
        } else {
            String::new()
        };
        format!("{} ({voci}){parziale}", dimensione(totale))
    }
}

/// Un rifiuto previsto: serve nel registro, non accende un allarme.
fn e_rifiuto(e: &Event) -> bool {
    e.what.starts_with("RIFIUTO")
}

impl Broker {
    /// Esito di un lavoro periodico. Il registro riceve una riga quando il
    /// guasto nasce o cambia e una quando finisce, non a ogni tentativo.
    pub fn esito(&mut self, nome: &'static str, now: u64, esito: Result<(), String>) {
        let l = self.lavori.entry(nome).or_default();
        l.tentato = now;
        let riga = match esito {
            Ok(()) => {
                l.riuscito = Some(now);
                l.errore.take().map(|_| format!("RIPRESO {nome}"))
            }
            Err(e) => match &mut l.errore {
                Some((_, prima)) if *prima == e => None,
                Some((_, prima)) => {
                    prima.clone_from(&e);
                    Some(format!("GUASTO {nome}: {e}"))
                }
                None => {
                    l.errore = Some((now, e.clone()));
                    Some(format!("GUASTO {nome}: {e}"))
                }
            },
        };
        if let Some(r) = riga {
            self.record(now, r);
        }
    }

    /// Stato di un lavoro periodico, se è già partito.
    pub fn lavoro(&self, nome: &str) -> Option<&Lavoro> {
        self.lavori.get(nome)
    }

    /// Giro periodico: scadenze, richieste senza risposta, sessioni abbandonate.
    /// I posti si liberano anche se nessuno chiama il server.
    pub fn giro(&mut self, now: u64) {
        self.expire(now);
    }

    /// Righe sulla rete, misurate fuori dal centralino.
    pub fn segna_rete(&mut self, righe: Vec<(String, String)>) {
        self.rete = righe;
    }

    /// Misura della cartella dati. Senza spazio non si aprono nuove assistenze.
    pub fn segna_spazio(&mut self, s: Spazio) {
        let now = s.misurato;
        let esito = match s.libero {
            Some(l) if l < SPAZIO_FINITO => Err(format!(
                "restano {}: nessuna nuova assistenza",
                dimensione(l)
            )),
            Some(l) if l < SPAZIO_BASSO => Err(format!("restano solo {}", dimensione(l))),
            _ if s.non_letti > 0 => Err(format!("{} elementi non letti", s.non_letti)),
            _ => Ok(()),
        };
        self.disco_pieno = s.libero.is_some_and(|l| l < SPAZIO_FINITO);
        self.spazio = Some(s);
        self.esito(DISCO, now, esito);
    }

    /// Guasti in corso, con l'effetto e da quando. Vuoto = tutto bene.
    pub fn guasti(&self, now: u64) -> Vec<String> {
        let mut v = Vec::new();
        if !self.audit_ok {
            v.push("Registro non scrivibile: nessuna nuova assistenza. Chiusure e blocchi restano. Controllare spazio e permessi del disco.".into());
        }
        if !self.store_ok {
            v.push("Archivio non scrivibile: nessuna nuova assistenza. Chiusure e blocchi restano. Controllare spazio e permessi del disco.".into());
        }
        match self.verify_crl(&self.crl, now) {
            Err(_) => v.push("Elenco di revoca scaduto o non valido: nessuno può collegarsi. Serve un elenco nuovo dalla postazione della chiave madre.".into()),
            Ok(b) if b.next_update.saturating_sub(now) < AVVISO_REVOCHE => v.push(format!(
                "L'elenco di revoca scade il {}: dopo nessuno potrà collegarsi. Prepararne uno nuovo.",
                data_ora(b.next_update)
            )),
            Ok(_) => {}
        }
        for (nome, l) in &self.lavori {
            if let Some((da, e)) = &l.errore {
                let bene = l.riuscito.map_or_else(
                    || "mai riuscito".into(),
                    |t| format!("ultimo riuscito il {}", data_ora(t)),
                );
                v.push(format!("{nome}: {e}. Dal {}, {bene}.", data_ora(*da)));
            }
        }
        if self
            .lavori
            .get(FIRMA)
            .and_then(|l| l.riuscito)
            .is_some_and(|t| now.saturating_sub(t) > 3 * crate::audit::SEAL_EVERY)
            && self.lavori.get(FIRMA).is_some_and(|l| l.errore.is_none())
        {
            v.push("Il registro non viene firmato da più di 45 minuti.".into());
        }
        v
    }

    fn telefono(&self) -> String {
        match self.lavori.get(TELEFONO) {
            None => "non configurata".into(),
            Some(l) if l.errore.is_some() => "non partita, l'assistenza funziona lo stesso".into(),
            Some(_) => "pagina e video pronti".into(),
        }
    }

    /// Stato del server, voce per voce.
    pub fn health_view(&self, now: u64) -> Vec<(String, String)> {
        let scrivibile = |ok: bool| if ok { "scrivibile" } else { "non scrivibile" }.to_owned();
        let quando = |nome: &str| {
            self.lavori
                .get(nome)
                .and_then(|l| l.riuscito)
                .map_or_else(|| "non ancora".into(), data_ora)
        };
        let crl = match self.verify_crl(&self.crl, now) {
            Ok(b) => format!(
                "valido, {} revoche, emesso il {}, scade il {}",
                b.revoked.len(),
                data_ora(b.issued_at),
                data_ora(b.next_update)
            ),
            Err(e) => format!("non valido: {e}"),
        };
        let aperte: Vec<&Request> = self.requests.values().filter(|r| aperta(r)).collect();
        let mut macchine: Vec<&str> = aperte.iter().map(|r| r.machine.as_str()).collect();
        macchine.sort_unstable();
        macchine.dedup();
        let attesa = self
            .requests
            .values()
            .filter(|r| r.state == RequestState::Pending)
            .count();
        let rifiuti = self
            .log
            .iter()
            .rev()
            .take_while(|e| now.saturating_sub(e.at) <= 3600)
            .filter(|e| e_rifiuto(e))
            .count();
        let mut v: Vec<(String, String)> = [
            ("registro", scrivibile(self.audit_ok)),
            ("archivio", scrivibile(self.store_ok)),
            ("elenco di revoca", crl),
            ("ultima firma del registro", quando(FIRMA)),
            ("ultima copia di sicurezza", quando(COPIA)),
            ("pagina del telefono", self.telefono()),
            ("macchine conosciute", self.machines.len().to_string()),
            ("tecnici conosciuti", self.technicians.len().to_string()),
            ("chiavi bloccate", self.blocks.len().to_string()),
            ("macchine in assistenza", macchine.len().to_string()),
            (
                "posti occupati",
                format!(
                    "{} su {MAX_SESSIONS}, uno per ogni tecnico collegato",
                    aperte.len()
                ),
            ),
            ("richieste in attesa", attesa.to_string()),
            (
                "accessi rifiutati nell'ultima ora",
                format!("{rifiuti}, il motivo è nel log"),
            ),
        ]
        .into_iter()
        .map(|(k, t)| (k.to_owned(), t))
        .collect();
        v.extend(self.rete.iter().cloned());
        if let Some(s) = &self.spazio {
            v.push(("cartella dati".into(), s.descrivi()));
            v.push((
                "spazio libero".into(),
                s.libero.map_or_else(|| "non rilevato".into(), dimensione),
            ));
        }
        v
    }

    /// Chiavi conosciute. «Conosciuta» non vuol dire collegata: l'ultimo
    /// contatto è una voce a parte.
    pub fn chiavi_view(&self, now: u64) -> Vec<ChiaveVista> {
        let revocati = self.verify_crl(&self.crl, now).map(|b| b.revoked);
        let mut v: Vec<_> = self
            .corpi()
            .map(|b| {
                let blocco = self
                    .blocks
                    .get(&b.person_id)
                    .or_else(|| self.blocks.get(&b.subject));
                ChiaveVista {
                    ruolo: match b.kind {
                        CertKind::Machine => "macchina",
                        CertKind::Master => "master",
                        CertKind::Technician | CertKind::Administrator => "tecnico",
                    }
                    .into(),
                    bloccata: self.blocks.contains_key(&b.person_id) || self.blocked(&b.subject),
                    blocco: blocco.map(Blocco::descrivi).unwrap_or_default(),
                    certificato: certificato(&b, &revocati, now),
                    contatto: self.contatto(&b),
                    id: Self::chiave_mappa(&b),
                    nome: b.subject,
                    organizzazione: b.organization,
                }
            })
            .collect();
        v.sort_by(|a, b| (&a.ruolo, &a.nome, &a.id).cmp(&(&b.ruolo, &b.nome, &b.id)));
        v
    }

    fn contatto(&self, b: &CertBody) -> String {
        self.visti.get(&Self::identita(b)).map_or_else(
            || "nessun contatto da quando il server è acceso".into(),
            |t| format!("ultimo contatto {}", data_ora(*t)),
        )
    }

    /// Assistenze aperte, con la presenza vera dei due PC.
    pub fn assistenze_aperte(&self, now: u64) -> Vec<AssistenzaVista> {
        let mut v: Vec<(u64, AssistenzaVista)> = self
            .requests
            .values()
            .filter(|r| aperta(r))
            .map(|r| {
                let dal = r.accepted_at.unwrap_or(0);
                (
                    dal,
                    AssistenzaVista {
                        macchina: r.machine.clone(),
                        cliente: self.cliente_della_macchina(&r.machine),
                        tecnico: r.view.technician.clone(),
                        dal: data_ora(dal),
                        stato: self.presenza(r, now),
                    },
                )
            })
            .collect();
        v.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.macchina.cmp(&b.1.macchina)));
        v.into_iter().map(|(_, a)| a).collect()
    }

    fn presenza(&self, r: &Request, now: u64) -> String {
        match r.joined {
            [false, false] => return "consenso dato, in attesa dei due PC".into(),
            [true, false] => return "entrata solo la macchina, manca il tecnico".into(),
            [false, true] => return "entrato solo il tecnico, manca la macchina".into(),
            [true, true] => {}
        }
        let capo = |nome: &str, t: Option<u64>| match t {
            // Un segnale salvato prima del riavvio non dice niente su adesso.
            Some(t) if t < self.avviato => format!("{nome} senza notizie dopo il riavvio"),
            None => format!("{nome} senza notizie"),
            Some(t) if now.saturating_sub(t) <= SEGNALE => format!("{nome} risponde"),
            Some(t) => format!("{nome} senza segnali da {} s", now.saturating_sub(t)),
        };
        format!(
            "{}, {}",
            capo("macchina", r.pulse_machine),
            capo("tecnico", r.pulse_tech)
        )
    }

    /// Perché una chiave sbloccata resta comunque fuori, se è così.
    pub(crate) fn ancora_fuori(&self, subject: &str, now: u64) -> Option<String> {
        let revocati = self.verify_crl(&self.crl, now).map(|b| b.revoked);
        let b = self
            .corpi()
            .find(|b| b.person_id == subject || b.subject == subject)?;
        let c = certificato(&b, &revocati, now);
        (!c.starts_with("valido")).then(|| {
            format!("Attenzione: l'accesso resta negato, certificato {c}. Serve la postazione della chiave madre.")
        })
    }
}

fn aperta(r: &Request) -> bool {
    matches!(r.state, RequestState::Accepted { .. }) && !r.closed
}

fn certificato<E>(b: &CertBody, revocati: &Result<Vec<[u8; 16]>, E>, now: u64) -> String {
    match revocati {
        Ok(r) if r.contains(&b.serial) => "revocato dalla chiave madre".into(),
        Err(_) => "non verificabile: elenco di revoca non valido".into(),
        Ok(_) if now > b.not_after => format!("scaduto il {}", data_ora(b.not_after)),
        Ok(_) => format!("valido fino al {}", data_ora(b.not_after)),
    }
}
