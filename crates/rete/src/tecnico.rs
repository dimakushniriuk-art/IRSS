//! Identità del tecnico: verifica locale, il centralino non è fidato.

use std::collections::HashSet;
use ters_industry_core_crypto::PublicKey;
use ters_industry_proto::{
    CertKind, Certificate, ConnectClaim, ConnectRole, RevocationList, TrustAnchor,
};

/// Dati che `ters-industry-rete` verifica da sé, senza credere al server.
pub struct RichiestaTecnico {
    /// Certificato del tecnico, byte per byte.
    pub cert: Certificate,
    /// Nome che il centralino ha scritto (può essere falso).
    pub nome_dal_server: Option<String>,
    /// Firma della chiave del tecnico su sessione e codice.
    pub claim: ConnectClaim,
    /// Firma hardware (o simulata) sul claim.
    pub firma: Vec<u8>,
}

/// Campi che la richiesta deve ripetere. Un valore diverso si rifiuta.
pub struct AttesiTecnico {
    /// Nome del messaggio.
    pub message: String,
    /// Versione.
    pub version: u8,
    /// Ruolo atteso.
    pub role: ConnectRole,
    /// Seriale della chiave.
    pub key_serial: String,
    /// Installazione.
    pub install_id: String,
    /// Sessione.
    pub session: String,
    /// Codice monouso.
    pub codice: String,
    /// Nonce atteso.
    pub nonce: [u8; 32],
}

/// Nonce già accettati: ciascuno vale una volta sola.
#[derive(Default)]
pub struct NonceUsati {
    visti: HashSet<[u8; 32]>,
}

impl NonceUsati {
    /// Segna il nonce. Falso se era già usato.
    pub fn usa(&mut self, nonce: [u8; 32]) -> bool {
        self.visti.insert(nonce)
    }
}

fn claim_coincide(claim: &ConnectClaim, attesi: &AttesiTecnico) -> bool {
    claim.message == attesi.message
        && claim.version == attesi.version
        && claim.role == attesi.role
        && claim.key_serial == attesi.key_serial
        && claim.install_id == attesi.install_id
        && claim.session == attesi.session
        && claim.nonce == attesi.nonce
        && claim.fields.first().is_some_and(|c| c == &attesi.codice)
}

/// Nome da mostrare in Consenti: quello del certificato, non del server.
pub fn nome_da_certificato(
    req: &RichiestaTecnico,
    anchor: &TrustAnchor,
    next_anchor: Option<&TrustAnchor>,
    crl: &RevocationList,
    now: u64,
    attesi: &AttesiTecnico,
    nonce: &mut NonceUsati,
) -> Result<String, &'static str> {
    let body = req
        .cert
        .verify_con_prossima(anchor, next_anchor, CertKind::Technician, crl, now)
        .map_err(|_| "identità rifiutata")?;
    if req
        .nome_dal_server
        .as_ref()
        .is_some_and(|n| n != &body.subject)
    {
        return Err("identità rifiutata");
    }
    if body.key_serial != attesi.key_serial {
        return Err("identità rifiutata");
    }
    if !claim_coincide(&req.claim, attesi) {
        return Err("identità rifiutata");
    }
    let pk: PublicKey = Certificate::subject_key(&body).map_err(|_| "identità rifiutata")?;
    req.claim
        .verify(&pk, &req.firma)
        .map_err(|_| "identità rifiutata")?;
    if !nonce.usa(req.claim.nonce) {
        return Err("identità rifiutata");
    }
    Ok(body.subject)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use ters_industry_core_crypto::{Signer, SoftKey};
    use ters_industry_proto::{CertBody, Env, FORMAT_VERSION};

    const NOW: u64 = 1_800_000_000;
    const DAY: u64 = 86_400;

    fn corpo(kind: CertKind, key: &SoftKey, nome: &str) -> CertBody {
        CertBody {
            v: FORMAT_VERSION,
            env: Env::Dev,
            kind,
            serial: [3; 16],
            subject: nome.into(),
            person_id: "prs-stabile".into(),
            organization: "Lab".into(),
            company: String::new(),
            customers: vec!["Cliente".into()],
            key_serial: "SIM-T".into(),
            public_key: key.public_key().to_sec1(),
            not_before: NOW - DAY,
            not_after: NOW + DAY,
            issuer: [0; 8],
        }
    }

    fn claim() -> ConnectClaim {
        ConnectClaim {
            message: "ConnectRequest".into(),
            version: FORMAT_VERSION,
            role: ConnectRole::Technician,
            key_serial: "SIM-T".into(),
            install_id: "inst-1".into(),
            session: "sess-1".into(),
            nonce: [9; 32],
            fields: vec!["codice".into()],
        }
    }

    fn attesi() -> AttesiTecnico {
        AttesiTecnico {
            message: "ConnectRequest".into(),
            version: FORMAT_VERSION,
            role: ConnectRole::Technician,
            key_serial: "SIM-T".into(),
            install_id: "inst-1".into(),
            session: "sess-1".into(),
            codice: "codice".into(),
            nonce: [9; 32],
        }
    }

    fn pki() -> (SoftKey, SoftKey, TrustAnchor, RevocationList) {
        let ca = SoftKey::generate().unwrap();
        let tech = SoftKey::generate().unwrap();
        let anchor = TrustAnchor::new(Env::Dev, &ca.public_key());
        let crl = RevocationList::issue(Env::Dev, vec![], NOW - 60, NOW + DAY, &ca).unwrap();
        (ca, tech, anchor, crl)
    }

    #[test]
    fn tecnico_valido_nome_dal_certificato() {
        let (ca, tech, anchor, crl) = pki();
        let cert =
            Certificate::issue(corpo(CertKind::Technician, &tech, "Anna Rossi"), &ca).unwrap();
        let c = claim();
        let firma = c.sign(&tech).unwrap();
        let req = RichiestaTecnico {
            cert,
            nome_dal_server: Some("Anna Rossi".into()),
            claim: c,
            firma,
        };
        let mut nonce = NonceUsati::default();
        assert_eq!(
            nome_da_certificato(&req, &anchor, None, &crl, NOW, &attesi(), &mut nonce).unwrap(),
            "Anna Rossi"
        );
    }

    #[test]
    fn nome_sostituito_dal_server_rifiutato() {
        let (ca, tech, anchor, crl) = pki();
        let cert =
            Certificate::issue(corpo(CertKind::Technician, &tech, "Anna Rossi"), &ca).unwrap();
        let c = claim();
        let firma = c.sign(&tech).unwrap();
        let req = RichiestaTecnico {
            cert,
            nome_dal_server: Some("Altro Nome".into()),
            claim: c,
            firma,
        };
        let mut nonce = NonceUsati::default();
        assert_eq!(
            nome_da_certificato(&req, &anchor, None, &crl, NOW, &attesi(), &mut nonce),
            Err("identità rifiutata")
        );
    }

    #[test]
    fn certificato_di_un_altra_ca_rifiutato() {
        let (_ca, tech, anchor, crl) = pki();
        let altra = SoftKey::generate().unwrap();
        let cert = Certificate::issue(corpo(CertKind::Technician, &tech, "Anna"), &altra).unwrap();
        let c = claim();
        let firma = c.sign(&tech).unwrap();
        let req = RichiestaTecnico {
            cert,
            nome_dal_server: None,
            claim: c,
            firma,
        };
        let mut nonce = NonceUsati::default();
        assert_eq!(
            nome_da_certificato(&req, &anchor, None, &crl, NOW, &attesi(), &mut nonce),
            Err("identità rifiutata")
        );
    }

    #[test]
    fn firma_di_un_altra_chiave_rifiutata() {
        let (ca, tech, anchor, crl) = pki();
        let altra = SoftKey::generate().unwrap();
        let cert = Certificate::issue(corpo(CertKind::Technician, &tech, "Anna"), &ca).unwrap();
        let c = claim();
        let firma = c.sign(&altra).unwrap();
        let req = RichiestaTecnico {
            cert,
            nome_dal_server: None,
            claim: c,
            firma,
        };
        let mut nonce = NonceUsati::default();
        assert_eq!(
            nome_da_certificato(&req, &anchor, None, &crl, NOW, &attesi(), &mut nonce),
            Err("identità rifiutata")
        );
    }

    fn rifiuta_claim(modifica: impl FnOnce(&mut ConnectClaim)) {
        let (ca, tech, anchor, crl) = pki();
        let cert = Certificate::issue(corpo(CertKind::Technician, &tech, "Anna"), &ca).unwrap();
        let mut c = claim();
        modifica(&mut c);
        let firma = c.sign(&tech).unwrap();
        let req = RichiestaTecnico {
            cert,
            nome_dal_server: None,
            claim: c,
            firma,
        };
        let mut nonce = NonceUsati::default();
        assert_eq!(
            nome_da_certificato(&req, &anchor, None, &crl, NOW, &attesi(), &mut nonce),
            Err("identità rifiutata")
        );
    }

    #[test]
    fn firma_di_altra_sessione_rifiutata() {
        rifiuta_claim(|c| c.session = "altra".into());
    }

    #[test]
    fn firma_di_altro_codice_rifiutata() {
        rifiuta_claim(|c| c.fields = vec!["altro".into()]);
    }

    #[test]
    fn firma_di_altro_ruolo_rifiutata() {
        rifiuta_claim(|c| c.role = ConnectRole::Customer);
    }

    #[test]
    fn firma_ripetuta_rifiutata() {
        let (ca, tech, anchor, crl) = pki();
        let cert = Certificate::issue(corpo(CertKind::Technician, &tech, "Anna"), &ca).unwrap();
        let c = claim();
        let firma = c.sign(&tech).unwrap();
        let req = RichiestaTecnico {
            cert,
            nome_dal_server: None,
            claim: c,
            firma,
        };
        let mut nonce = NonceUsati::default();
        assert!(nome_da_certificato(&req, &anchor, None, &crl, NOW, &attesi(), &mut nonce).is_ok());
        assert_eq!(
            nome_da_certificato(&req, &anchor, None, &crl, NOW, &attesi(), &mut nonce),
            Err("identità rifiutata")
        );
    }
}
