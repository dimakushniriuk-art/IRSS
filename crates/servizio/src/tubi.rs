//! Tubi del servizio: comandi solo SYSTEM/rete, «ferma» dal cliente.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;
use ters_industry_sessione_nt::{
    Risposta, TUBO_COMANDI, TUBO_FERMA, connetti_tubo, crea_tubo_solo, sddl_ferma,
    sddl_system_e_rete,
};

/// Apre i tubi e legge l'identità dal token. Si ferma quando `stop` è vero.
pub fn ciclo(stop: Arc<AtomicBool>) {
    let mut ascoltatori = Vec::new();
    for _ in 0..4 {
        let stop_c = Arc::clone(&stop);
        ascoltatori.push(thread::spawn(move || {
            ascolta(TUBO_COMANDI, sddl_comandi, &stop_c)
        }));
        let stop_f = Arc::clone(&stop);
        ascoltatori.push(thread::spawn(move || {
            ascolta(TUBO_FERMA, sddl_stop, &stop_f)
        }));
    }
    while !stop.load(Ordering::SeqCst) {
        thread::sleep(Duration::from_millis(100));
    }
    for _ in 0..4 {
        let _ = connetti_tubo(TUBO_COMANDI);
        let _ = connetti_tubo(TUBO_FERMA);
    }
    for t in ascoltatori {
        let _ = t.join();
    }
}

fn sddl_comandi() -> String {
    sddl_system_e_rete().unwrap_or_else(|_| "D:(A;;GA;;;SY)".into())
}

fn sddl_stop() -> String {
    sddl_ferma().unwrap_or_else(|_| "D:(A;;GA;;;SY)(A;;GA;;;AU)".into())
}

fn gestisci_comando(chi: ters_industry_sessione_nt::Identita, msg: &[u8]) -> String {
    if chi != ters_industry_sessione_nt::Identita::Rete
        && chi != ters_industry_sessione_nt::Identita::System
    {
        return "NO".into();
    }
    let testo = String::from_utf8_lossy(msg);
    if testo.trim() == "SAS" {
        return gestisci_sas(chi);
    }
    if let Some(resto) = testo.strip_prefix("RIAVVIO ") {
        return gestisci_riavvio(chi, resto.trim());
    }
    if let Some(resto) = testo.strip_prefix("RIPRESA ") {
        return gestisci_ripresa(chi, resto.trim());
    }
    let (nome, solo_vista) = if let Some(n) = testo.strip_prefix("CONSENTI ") {
        (n.trim(), false)
    } else if let Some(n) = testo.strip_prefix("VISTA ") {
        (n.trim(), true)
    } else {
        return "NO".into();
    };
    if nome.is_empty() {
        return "NO".into();
    }
    if !crate::consenti_ammesso(crate::fase()) {
        return "NO".into();
    }
    if !crate::prendi_consenti() {
        return "NO".into();
    }
    let giro = crate::giro();
    let risposta = esegui_consenti(nome, solo_vista);
    crate::lascia_consenti();
    if crate::concedi(giro, risposta) {
        risposta.testo().into()
    } else {
        "NO".into()
    }
}

fn base_biglietto() -> std::path::PathBuf {
    ters_industry_sessione_nt::base_programdata()
}

fn gestisci_riavvio(chi: ters_industry_sessione_nt::Identita, resto: &str) -> String {
    if crate::valuta(crate::fase(), chi, crate::Richiesta::Comando) != crate::Esito::Ok {
        return "NO".into();
    }
    #[cfg(not(feature = "sim-usb"))]
    {
        let _ = resto;
        let _ = ters_industry_hwkey_client::ChiaveMacchina::apri(None);
        "NO".into()
    }
    #[cfg(feature = "sim-usb")]
    {
        let mut parti = resto.split_whitespace();
        let (Some(sessione), Some(tecnico), Some(macchina)) =
            (parti.next(), parti.next(), parti.next())
        else {
            return "NO".into();
        };
        let Ok(exe) = std::env::current_exe() else {
            return "NO".into();
        };
        let Some(usb) = ters_industry_sessione_nt::usb_da_cfg(&exe) else {
            return "NO".into();
        };
        let Ok(key) = ters_industry_hwkey_client::ChiaveMacchina::apri(Some(&usb)) else {
            return "NO".into();
        };
        let nonce = match ters_industry_core_crypto::random_nonce() {
            Ok(n) => n,
            Err(_) => return "NO".into(),
        };
        let Ok(blob) = crate::crea(&key, macchina, sessione, tecnico, nonce) else {
            return "NO".into();
        };
        let Ok(soft) = key.chiave_software() else {
            return "NO".into();
        };
        let Ok(chiuso) = crate::cifra(&soft, &blob) else {
            return "NO".into();
        };
        let base = base_biglietto();
        let _ = std::fs::create_dir_all(ters_industry_sessione_nt::dati_servizio(&base));
        if std::fs::write(crate::percorso(&base), chiuso).is_err() {
            return "NO".into();
        }
        if ters_industry_sessione_nt::riavvia_windows().is_err() {
            let _ = std::fs::remove_file(crate::percorso(&base));
            return "NO".into();
        }
        "SI".into()
    }
}

fn gestisci_ripresa(chi: ters_industry_sessione_nt::Identita, resto: &str) -> String {
    if chi != ters_industry_sessione_nt::Identita::Rete
        && chi != ters_industry_sessione_nt::Identita::System
    {
        return "NO".into();
    }
    if !crate::consenti_ammesso(crate::fase()) {
        return "NO".into();
    }
    #[cfg(not(feature = "sim-usb"))]
    {
        let _ = resto;
        let _ = ters_industry_hwkey_client::ChiaveMacchina::apri(None);
        "NO".into()
    }
    #[cfg(feature = "sim-usb")]
    {
        let giro = crate::giro();
        let mut parti = resto.split_whitespace();
        let (Some(tecnico), Some(macchina)) = (parti.next(), parti.next()) else {
            return "NO".into();
        };
        let base = base_biglietto();
        let Ok(chiuso) = std::fs::read(crate::percorso(&base)) else {
            return "NO".into();
        };
        let Ok(exe) = std::env::current_exe() else {
            return "NO".into();
        };
        let Some(usb) = ters_industry_sessione_nt::usb_da_cfg(&exe) else {
            return "NO".into();
        };
        let Ok(key) = ters_industry_hwkey_client::ChiaveMacchina::apri(Some(&usb)) else {
            return "NO".into();
        };
        let Ok(soft) = key.chiave_software() else {
            return "NO".into();
        };
        let Ok(blob) = crate::decifra(&soft, &chiuso) else {
            return "NO".into();
        };
        let aperto = crate::verifica(Some(&key), &blob, macchina, tecnico, false);
        let Ok(b) = aperto else {
            return "NO".into();
        };
        if crate::gia_usato(&base, &b.nonce) {
            return "NO".into();
        }
        if crate::consuma(&base, &b.nonce).is_err() {
            return "NO".into();
        }
        if crate::concedi(giro, Risposta::Completo) {
            "SI".into()
        } else {
            "NO".into()
        }
    }
}

fn gestisci_sas(chi: ters_industry_sessione_nt::Identita) -> String {
    if crate::valuta(crate::fase(), chi, crate::Richiesta::Sas) != crate::Esito::Ok {
        return "NO".into();
    }
    if crate::stop_chiesto() {
        return "NO".into();
    }
    match ters_industry_sessione_nt::applica_sas() {
        Ok(()) => "SI".into(),
        Err("vietato") => "VIETATO".into(),
        Err(_) => "NO".into(),
    }
}

fn esegui_consenti(nome: &str, solo_vista: bool) -> Risposta {
    let Ok(exe) = std::env::current_exe() else {
        return Risposta::No;
    };
    let usb = ters_industry_sessione_nt::usb_da_cfg(&exe);
    if !ters_industry_sessione_nt::usb_macchina_presente(usb.as_deref()) {
        return Risposta::No;
    }
    let Ok((pid, processo)) =
        ters_industry_sessione_nt::lancia_consenti_alto(&exe, nome, solo_vista)
    else {
        return Risposta::No;
    };
    crate::set_consenti_pid(pid);
    let alta = ters_industry_sessione_nt::integrita_alta(pid).unwrap_or(false);
    let code = ters_industry_sessione_nt::attendi_processo_finche(processo, crate::stop_chiesto)
        .unwrap_or(1);
    if crate::stop_chiesto() {
        return Risposta::No;
    }
    let usb_dopo = ters_industry_sessione_nt::usb_macchina_presente(usb.as_deref());
    let c = crate::Consenti {
        usb: usb_dopo,
        integrita_alta: alta,
        iniettato: false,
        tocco: false,
        nome_certificato: nome.to_string(),
    };
    if crate::accetta_consenti(&c) {
        Risposta::da_codice(code, solo_vista)
    } else {
        Risposta::No
    }
}

fn usb_presente() -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let usb = ters_industry_sessione_nt::usb_da_cfg(&exe);
    ters_industry_sessione_nt::usb_macchina_presente(usb.as_deref())
}

fn gestisci_ferma(
    chi: ters_industry_sessione_nt::Identita,
    alla_console: bool,
    msg: &[u8],
) -> String {
    if !crate::ferma_dal_cliente_ammesso(chi) {
        return "NO".into();
    }
    if msg.starts_with(b"FERMA") {
        crate::chiedi_stop(crate::MotivoStop::Cliente);
        crate::applica_stop_vivo(crate::MotivoStop::Cliente);
        crate::annulla(&base_biglietto());
        "OK".into()
    } else if msg.starts_with(b"AVVIA") {
        // Fermare può farlo chiunque sia collegato al PC; avviare solo chi ci sta davanti.
        if alla_console && usb_presente() && !crate::stop_chiesto() {
            crate::chiedi_avvio();
            "OK".into()
        } else {
            "NO".into()
        }
    } else {
        "NO".into()
    }
}

fn ascolta(nome: &'static str, sddl: fn() -> String, stop: &AtomicBool) {
    let mut falliti = 0u32;
    while !stop.load(Ordering::SeqCst) {
        let Ok(tubo) = crea_tubo_solo(&sddl(), nome) else {
            falliti = falliti.saturating_add(1);
            if falliti > 20 {
                crate::chiedi_stop(crate::MotivoStop::Cliente);
                crate::applica_stop_vivo(crate::MotivoStop::Cliente);
            }
            thread::sleep(Duration::from_millis(200));
            continue;
        };
        falliti = 0;
        if tubo.accetta().is_err() {
            continue;
        }
        if stop.load(Ordering::SeqCst) {
            break;
        }
        let chi = tubo
            .identita_cliente()
            .unwrap_or(ters_industry_sessione_nt::Identita::Sconosciuto);
        let mut buf = [0u8; 256];
        let n = tubo
            .leggi_entro(&mut buf, Duration::from_secs(1))
            .unwrap_or(0);
        if nome == TUBO_COMANDI {
            let risposta = gestisci_comando(chi, &buf[..n]);
            let _ = tubo.scrivi(risposta.as_bytes());
        } else if nome == TUBO_FERMA {
            let risposta = gestisci_ferma(chi, tubo.cliente_alla_console(), &buf[..n]);
            let _ = tubo.scrivi(risposta.as_bytes());
        }
        // DisconnectNamedPipe scarta i byte non letti: si aspetta che il
        // client chiuda, al massimo un secondo, anche per SI/NO dei comandi.
        tubo.attendi_chiusura(Duration::from_secs(1));
        tubo.disconnetti();
    }
}
