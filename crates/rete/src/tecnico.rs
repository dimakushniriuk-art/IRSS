//! Identità del tecnico: verifica locale, il centralino non è fidato.

use ters_industry_core_crypto::PublicKey;
use ters_industry_proto::{CertKind, Certificate, ConnectClaim, RevocationList, TrustAnchor};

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

/// Nome da mostrare in Consenti: quello del certificato, non del server.
pub fn nome_da_certificato(
    req: &RichiestaTecnico,
    anchor: &TrustAnchor,
    crl: &RevocationList,
    now: u64,
) -> Result<String, &'static str> {
    let body = req
        .cert
        .verify(anchor, CertKind::Technician, crl, now)
        .map_err(|_| "identità rifiutata")?;
    if req
        .nome_dal_server
        .as_ref()
        .is_some_and(|n| n != &body.subject)
    {
        return Err("identità rifiutata");
    }
    let pk: PublicKey = Certificate::subject_key(&body).map_err(|_| "identità rifiutata")?;
    req.claim
        .verify(&pk, &req.firma)
        .map_err(|_| "identità rifiutata")?;
    Ok(body.subject)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use ters_industry_core_crypto::{Signer, SoftKey};
    use ters_industry_proto::{CertBody, ConnectRole, Env, FORMAT_VERSION};

    const NOW: u64 = 1_800_000_000;
    const DAY: u64 = 86_400;

    fn corpo(kind: CertKind, key: &SoftKey, nome: &str) -> CertBody {
        CertBody {
            v: FORMAT_VERSION,
            env: Env::Dev,
            kind,
            serial: [3; 16],
            subject: nome.into(),
            organization: "Lab".into(),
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

    #[test]
    fn tecnico_valido_nome_dal_certificato() {
        let ca = SoftKey::generate().unwrap();
        let tech = SoftKey::generate().unwrap();
        let anchor = TrustAnchor::new(Env::Dev, &ca.public_key());
        let crl = RevocationList::issue(Env::Dev, vec![], NOW - 60, NOW + DAY, &ca).unwrap();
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
        assert_eq!(
            nome_da_certificato(&req, &anchor, &crl, NOW).unwrap(),
            "Anna Rossi"
        );
    }

    #[test]
    fn nome_sostituito_dal_server_rifiutato() {
        let ca = SoftKey::generate().unwrap();
        let tech = SoftKey::generate().unwrap();
        let anchor = TrustAnchor::new(Env::Dev, &ca.public_key());
        let crl = RevocationList::issue(Env::Dev, vec![], NOW - 60, NOW + DAY, &ca).unwrap();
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
        assert_eq!(
            nome_da_certificato(&req, &anchor, &crl, NOW),
            Err("identità rifiutata")
        );
    }

    #[test]
    fn certificato_di_un_altra_ca_rifiutato() {
        let ca = SoftKey::generate().unwrap();
        let altra = SoftKey::generate().unwrap();
        let tech = SoftKey::generate().unwrap();
        let anchor = TrustAnchor::new(Env::Dev, &ca.public_key());
        let crl = RevocationList::issue(Env::Dev, vec![], NOW - 60, NOW + DAY, &ca).unwrap();
        let cert = Certificate::issue(corpo(CertKind::Technician, &tech, "Anna"), &altra).unwrap();
        let c = claim();
        let firma = c.sign(&tech).unwrap();
        let req = RichiestaTecnico {
            cert,
            nome_dal_server: None,
            claim: c,
            firma,
        };
        assert_eq!(
            nome_da_certificato(&req, &anchor, &crl, NOW),
            Err("identità rifiutata")
        );
    }

    #[test]
    fn firma_di_un_altra_chiave_rifiutata() {
        let ca = SoftKey::generate().unwrap();
        let tech = SoftKey::generate().unwrap();
        let altra = SoftKey::generate().unwrap();
        let anchor = TrustAnchor::new(Env::Dev, &ca.public_key());
        let crl = RevocationList::issue(Env::Dev, vec![], NOW - 60, NOW + DAY, &ca).unwrap();
        let cert = Certificate::issue(corpo(CertKind::Technician, &tech, "Anna"), &ca).unwrap();
        let c = claim();
        let firma = c.sign(&altra).unwrap();
        let req = RichiestaTecnico {
            cert,
            nome_dal_server: None,
            claim: c,
            firma,
        };
        assert_eq!(
            nome_da_certificato(&req, &anchor, &crl, NOW),
            Err("identità rifiutata")
        );
    }
}
