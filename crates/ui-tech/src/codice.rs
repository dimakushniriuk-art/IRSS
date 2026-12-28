//! Codice di assistenza incollato dal tecnico: pulizia e primo controllo.
//! Resta nel repository fino alla fase 7; la finestra usa il codice breve.
#![cfg_attr(feature = "sim-usb", allow(dead_code))]
//!
//! Il controllo qui è solo un aiuto (codice incompleto, scaduto, macchina):
//! la firma, il certificato, la revoca e l'uso unico li verifica il centralino.

use ters_industry_proto::SignedQr;
use ters_industry_proto::qr::TEXT_PREFIX;

/// Esito del primo controllo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CodeCheck {
    /// Campo vuoto.
    Empty,
    /// Non è un codice TERS Industry leggibile.
    Invalid,
    /// Leggibile; `remaining` = secondi alla scadenza secondo l'orologio di
    /// questo PC (negativo se già scaduto).
    Readable {
        /// Macchina dichiarata nel codice (non ancora verificata).
        machine: String,
        /// Secondi alla scadenza.
        remaining: i64,
    },
}

/// Ripulisce un codice copiato da una e-mail o da un messaggio: per la forma
/// testo (`IRSS1-…`) toglie a-capo, spazi e i «>» delle risposte citate.
/// La forma QR (base45) contiene spazi validi: si tolgono solo quelli ai bordi.
pub fn normalize(input: &str) -> String {
    let upper = input.to_ascii_uppercase();
    if let Some(i) = upper.find(ters_industry_proto::INVITE_PREFIX) {
        let rest: String = upper[i + ters_industry_proto::INVITE_PREFIX.len()..]
            .chars()
            .filter(|c| !c.is_whitespace() && *c != '>')
            .collect();
        let rest = rest.trim_end_matches(['.', ',', ';', ':', ')', '"', '»']);
        return format!("{}{rest}", ters_industry_proto::INVITE_PREFIX);
    }
    match upper.find(TEXT_PREFIX) {
        Some(i) => {
            let rest: String = upper[i + TEXT_PREFIX.len()..]
                .chars()
                .filter(|c| !c.is_whitespace() && *c != '>')
                .collect();
            // Punteggiatura finale di una frase («… IRSS1-ABC.»).
            let rest = rest.trim_end_matches(['.', ',', ';', ':', ')', '"', '»']);
            format!("{TEXT_PREFIX}{rest}")
        }
        None => input.trim().to_string(),
    }
}

/// Primo controllo del codice, con l'ora attuale `now` (secondi Unix).
pub fn check(input: &str, now: u64) -> CodeCheck {
    let code = normalize(input);
    if code.is_empty() {
        return CodeCheck::Empty;
    }
    if ters_industry_proto::invite_from_text(&code).is_some() {
        return CodeCheck::Readable {
            machine: "invite".into(),
            remaining: 600,
        };
    }
    let Ok(p) = SignedQr::parse(&code).and_then(|q| q.payload_unverified()) else {
        return CodeCheck::Invalid;
    };
    let remaining =
        i64::try_from(p.expires_at()).unwrap_or(i64::MAX) - i64::try_from(now).unwrap_or(i64::MAX);
    CodeCheck::Readable {
        machine: p.machine().to_string(),
        remaining,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use ters_industry_core_crypto::SoftKey;

    fn sample(now: u64) -> String {
        let key = SoftKey::generate().unwrap();
        SignedQr::create("MAC-0001", now, 600, &key)
            .unwrap()
            .to_text()
            .unwrap()
    }

    #[test]
    fn codice_da_email_ripulito() {
        let code = sample(1_000);
        let (a, b) = code.split_at(30);
        let mail = format!("> Ecco il codice:\n> {a}\n> {}\n", b.to_lowercase());
        assert_eq!(normalize(&mail), code);
        assert_eq!(normalize(&format!("codice: {code}.")), code);
        assert_eq!(
            check(&mail, 1_100),
            CodeCheck::Readable {
                machine: "MAC-0001".into(),
                remaining: 500
            }
        );
    }

    #[test]
    fn scaduto_vuoto_e_rotto() {
        let code = sample(1_000);
        assert!(matches!(
            check(&code, 2_000),
            CodeCheck::Readable { remaining, .. } if remaining < 0
        ));
        assert_eq!(check("   \n", 0), CodeCheck::Empty);
        assert_eq!(check("IRSS1-ABC", 0), CodeCheck::Invalid);
        assert_eq!(check(&code[..code.len() - 9], 1_000), CodeCheck::Invalid);
        assert_eq!(check("ciao", 0), CodeCheck::Invalid);
    }
}
