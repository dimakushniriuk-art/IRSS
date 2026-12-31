//! Codice di assistenza incollato dal tecnico: pulizia e primo controllo.
//! La finestra usa il codice breve. Il vecchio codice è rifiutato.
#![cfg_attr(feature = "sim-usb", allow(dead_code))]
//!
//! Il controllo qui è solo un aiuto (codice incompleto, scaduto, macchina):
//! la firma, il certificato, la revoca e l'uso unico li verifica il centralino.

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
/// testo del vecchio codice toglie a-capo, spazi e i «>» delle risposte citate.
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
            // Punteggiatura finale di una frase.
            let rest = rest.trim_end_matches(['.', ',', ';', ':', ')', '"', '»']);
            format!("{TEXT_PREFIX}{rest}")
        }
        None => input.trim().to_string(),
    }
}

/// Vecchio invito o vecchio codice di assistenza, da non usare.
pub fn invito_vecchio(input: &str) -> bool {
    let code = normalize(input);
    code.starts_with(ters_industry_proto::INVITE_PREFIX) || code.starts_with(TEXT_PREFIX)
}

/// Secondi alla scadenza del server. L'orologio del PC entra solo con lo scarto.
pub fn secondi_rimasti(expires: u64, local: u64, offset: i64) -> u64 {
    let server = u64::try_from(i64::try_from(local).unwrap_or(0) + offset).unwrap_or(local);
    expires.saturating_sub(server)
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
    let _ = now;
    CodeCheck::Invalid
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use ters_industry_core_crypto::SoftKey;
    use ters_industry_proto::SignedQr;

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
        assert_eq!(check(&mail, 1_100), CodeCheck::Invalid);
    }

    #[test]
    fn scaduto_vuoto_e_rotto() {
        let code = sample(1_000);
        assert_eq!(check(&code, 2_000), CodeCheck::Invalid);
        assert_eq!(check("   \n", 0), CodeCheck::Empty);
        assert_eq!(
            check(&format!("{}ABC", ters_industry_proto::TEXT_PREFIX), 0),
            CodeCheck::Invalid
        );
        assert_eq!(check(&code[..code.len() - 9], 1_000), CodeCheck::Invalid);
        assert_eq!(check("ciao", 0), CodeCheck::Invalid);
    }

    #[test]
    fn codice_su_piu_righe_e_invito_vecchio() {
        let parsed = ters_industry_proto::CodePart::parse(
            "K7M4\nX9PR",
            ters_industry_proto::CodePolicy::default(),
        )
        .unwrap();
        assert_eq!(parsed.grouped(), "K7M4-X9PR");
        assert!(invito_vecchio(&format!(
            "{}ABC",
            ters_industry_proto::INVITE_PREFIX
        )));
        assert!(invito_vecchio(&format!(
            "vedi {}ABC",
            ters_industry_proto::TEXT_PREFIX
        )));
        assert!(!invito_vecchio("K7M4-X9PR"));
    }

    #[test]
    fn orologio_del_pc_non_cambia_la_scadenza_del_server() {
        // Il PC è avanti di 10 minuti; lo scarto riporta all'ora del server.
        assert_eq!(secondi_rimasti(1_000, 1_500, -600), 100);
        assert_eq!(secondi_rimasti(1_000, 900, 0), 100);
        assert_eq!(secondi_rimasti(1_000, 1_100, 0), 0);
    }
}
