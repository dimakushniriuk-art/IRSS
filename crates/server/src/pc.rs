//! Approvazione dei PC. Una chiave lavora solo dai PC approvati dall'IT nella
//! finestra del server, con la chiave madre. Un PC nuovo chiede da solo e resta
//! in attesa; il suo codice si confronta con quello mostrato sul PC.

use serde::{Deserialize, Serialize};
use ters_industry_core_crypto::{PublicKey, hex};
use ters_industry_proto::connect::{ASK_INSTALL, codice_pc};
use ters_industry_proto::{CertBody, CertKind, ConnectClaim, ConnectRole};

use crate::assoc::Association;
use crate::{Broker, BrokerError, Id};

/// Richieste tenute in memoria. Oltre, si perde la più vecchia.
const MAX_ATTESA: usize = 64;
/// PC diversi che la stessa chiave può tenere in attesa.
const MAX_PER_CHIAVE: usize = 3;
/// Una richiesta non rinnovata sparisce dopo un giorno.
const ATTESA_SECS: u64 = 86_400;
/// Inizio della riga di registro di un PC tolto: serve dopo un ripristino.
pub(crate) const TOLTO: &str = "PC tolto: ";

/// PC che chiede di lavorare con una chiave.
#[derive(Debug, Clone)]
pub(crate) struct PcInAttesa {
    voce: Association,
    cliente: String,
    visto: u64,
}

/// Un PC nella finestra dell'IT.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PcVista {
    /// Impronta della voce, da firmare con la chiave madre.
    pub impronta: Id32,
    /// Codice da confrontare con quello mostrato sul PC.
    pub codice: String,
    /// Macchina, master o tecnico.
    pub ruolo: String,
    /// Nome nel certificato.
    pub nome: String,
    /// Cliente, o clienti che il tecnico può assistere.
    pub cliente: String,
    /// Seriale della chiave.
    pub chiave: String,
    /// Data dell'approvazione. Vuota: in attesa.
    pub approvato: String,
}

/// Impronta SHA-256.
pub type Id32 = [u8; 32];

/// Ruolo e soggetto con cui una chiave compare nell'elenco dei PC.
pub(crate) fn ruolo(role: ConnectRole, body: &CertBody) -> (&'static str, &str) {
    match (role, body.kind) {
        (ConnectRole::Customer, CertKind::Master) => ("master", body.organization.as_str()),
        (ConnectRole::Customer, _) => ("macchina", body.subject.as_str()),
        (ConnectRole::Technician, _) => ("tecnico", body.subject.as_str()),
    }
}

impl Broker {
    /// Un PC chiede se è approvato per la chiave con cui è entrato. Se non lo è,
    /// resta in attesa dell'IT. Vero solo se è già approvato.
    pub fn chiedi_pc(
        &mut self,
        token: &Id,
        install_id: &str,
        install_key: &[u8],
        nonce: &[u8; 32],
        install_sig: &[u8],
        now: u64,
    ) -> Result<bool, BrokerError> {
        self.expire_connect(now);
        let sfida = self
            .connect_nonces
            .remove(nonce)
            .filter(|c| c.token == *token && c.expires >= now)
            .ok_or(BrokerError::BadChallenge)?;
        let (role, body) = match self.who(&sfida.token, CertKind::Machine, now) {
            Ok(b) => (ConnectRole::Customer, b),
            Err(_) => (ConnectRole::Technician, self.tech(&sfida.token, now)?),
        };
        self.recheck(&body, now)?;
        if self.blocked(&body.subject) {
            return Err(BrokerError::Blocked);
        }
        let ammesso = !install_id.is_empty()
            && install_id.len() <= 64
            && install_id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-');
        let chiave = PublicKey::from_sec1(install_key).map_err(|_| BrokerError::BadChallenge)?;
        let claim = ConnectClaim {
            message: ASK_INSTALL.into(),
            version: 1,
            role,
            key_serial: body.key_serial.clone(),
            install_id: install_id.into(),
            session: String::new(),
            nonce: *nonce,
            fields: vec![hex(install_key)],
        };
        if !ammesso || claim.verify(&chiave, install_sig).is_err() {
            return Err(BrokerError::BadChallenge);
        }
        let (ruolo, soggetto) = ruolo(role, &body);
        if let Some(a) = self
            .assoc
            .find(ruolo, soggetto, &body.key_serial, install_id)
        {
            return Ok(a.install_key.to_sec1() == chiave.to_sec1());
        }
        let voce = Association {
            role: ruolo.into(),
            subject: soggetto.into(),
            key_serial: body.key_serial.clone(),
            install_id: install_id.into(),
            install_key: chiave,
            approvata: None,
        };
        let cliente = if role == ConnectRole::Technician {
            body.customers.join(", ")
        } else {
            body.organization.clone()
        };
        self.metti_in_attesa(voce, cliente, now);
        Ok(false)
    }

    fn metti_in_attesa(&mut self, voce: Association, cliente: String, now: u64) {
        self.pc_in_attesa.retain(|p| p.visto + ATTESA_SECS >= now);
        let impronta = voce.impronta();
        if let Some(p) = self
            .pc_in_attesa
            .iter_mut()
            .find(|p| p.voce.impronta() == impronta)
        {
            p.visto = now;
            return;
        }
        self.record(
            now,
            format!(
                "PC in attesa: {} {} ({})",
                voce.role,
                voce.subject,
                codice_pc(&voce.install_key.to_sec1())
            ),
        );
        let stessa = |p: &PcInAttesa| {
            p.voce.role == voce.role
                && p.voce.subject == voce.subject
                && p.voce.key_serial == voce.key_serial
        };
        if self.pc_in_attesa.iter().filter(|p| stessa(p)).count() >= MAX_PER_CHIAVE
            && let Some(i) = self.pc_in_attesa.iter().position(stessa)
        {
            self.pc_in_attesa.remove(i);
        }
        if self.pc_in_attesa.len() >= MAX_ATTESA {
            self.pc_in_attesa.remove(0);
        }
        self.pc_in_attesa.push(PcInAttesa {
            voce,
            cliente,
            visto: now,
        });
    }

    /// PC in attesa, poi quelli approvati.
    pub fn pc_view(&self, now: u64) -> Vec<PcVista> {
        let vista = |a: &Association, cliente: String| PcVista {
            impronta: a.impronta(),
            codice: codice_pc(&a.install_key.to_sec1()),
            ruolo: a.role.clone(),
            nome: a.subject.clone(),
            cliente,
            chiave: a.key_serial.clone(),
            approvato: a
                .approvata
                .map(|at| crate::giorno::data_ora(at).chars().take(10).collect())
                .unwrap_or_default(),
        };
        self.pc_in_attesa
            .iter()
            .filter(|p| p.visto + ATTESA_SECS >= now)
            .map(|p| vista(&p.voce, p.cliente.clone()))
            .chain(self.assoc.approvate().map(|a| vista(a, String::new())))
            .collect()
    }

    /// Approva un PC in attesa. Chi chiama ha già verificato la chiave madre.
    pub(crate) fn approva_pc(&mut self, impronta: &Id32, now: u64) -> Result<String, String> {
        if !self.disco_ok() {
            return Err(BrokerError::AuditUnavailable.to_string());
        }
        let i = self
            .pc_in_attesa
            .iter()
            .position(|p| p.voce.impronta() == *impronta && p.visto + ATTESA_SECS >= now)
            .ok_or("TERS Industry: questo PC non è più in attesa. / TERS Industry: this PC is no longer waiting.")?;
        let mut voce = self.pc_in_attesa.remove(i).voce;
        voce.approvata = Some(now);
        let nome = format!(
            "{} {} ({})",
            voce.role,
            voce.subject,
            codice_pc(&voce.install_key.to_sec1())
        );
        self.assoc.approva(voce);
        self.record(now, format!("PC approvato: {nome}"));
        self.persist()?;
        Ok(format!("PC approvato: {nome}"))
    }

    /// Toglie un PC approvato o in attesa e chiude le sessioni di quella chiave.
    pub fn togli_pc(&mut self, impronta: &Id32, now: u64) -> Result<String, String> {
        if let Some(i) = self
            .pc_in_attesa
            .iter()
            .position(|p| p.voce.impronta() == *impronta)
        {
            let p = self.pc_in_attesa.remove(i);
            self.record(
                now,
                format!("PC rifiutato: {} {}", p.voce.role, p.voce.subject),
            );
            return Ok(format!("PC rifiutato: {}", p.voce.subject));
        }
        if !self.disco_ok() {
            return Err(BrokerError::AuditUnavailable.to_string());
        }
        let voce = self
            .assoc
            .approvate()
            .find(|a| a.impronta() == *impronta)
            .cloned()
            .ok_or("TERS Industry: PC non trovato. / TERS Industry: PC not found.")?;
        self.record(
            now,
            format!("{TOLTO}{} {} {}", hex(impronta), voce.role, voce.subject),
        );
        self.assoc.togli(impronta);
        self.close_sessions_of(&voce.subject, now, "PC tolto");
        self.persist()?;
        Ok(format!("PC tolto: {} {}", voce.role, voce.subject))
    }

    /// Il tecnico può assistere quel cliente? Con un PC approvato nella finestra
    /// vale l'elenco dei clienti firmato nel suo certificato.
    pub(crate) fn tecnico_ammesso(&self, tech: &CertBody, cliente: &str) -> bool {
        self.assoc.allowed(&tech.subject, cliente)
            || (tech.customers.iter().any(|c| c == cliente)
                && self.assoc.approvate().any(|a| {
                    a.role == "tecnico"
                        && a.subject == tech.subject
                        && a.key_serial == tech.key_serial
                }))
    }
}
