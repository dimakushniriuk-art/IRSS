//! Catalogo dei testi di sicurezza pre-approvati.
//!
//! BOZZA: le traduzioni vanno approvate da un traduttore e dal responsabile
//! della sicurezza prima dell'uso in produzione (vedi docs/piano.md, passo 10).

/// Lingue con i testi di sicurezza approvati (e i testi del programma).
pub const LANGUAGES: [&str; 5] = ["it", "en", "de", "fr", "es"];

/// Lingue che si possono scegliere nella chat (stesse di `ters_industry_translate::LANGS`).
/// Per quelle senza testi approvati i testi di sicurezza arrivano in inglese.
pub const CHAT_LANGUAGES: [&str; 15] = [
    "en", "it", "de", "fr", "es", "pt", "pl", "ro", "nl", "ru", "uk", "tr", "zh", "hi", "sw",
];

/// Vero se per la lingua c'è il testo di sicurezza approvato.
pub fn has_safety_texts(lang: &str) -> bool {
    LANGUAGES.contains(&lang)
}

/// Un testo di sicurezza con le sue traduzioni.
#[derive(Debug)]
pub struct SafetyText {
    /// Codice breve.
    pub code: &'static str,
    /// Testi nell'ordine di [`LANGUAGES`].
    pub texts: [&'static str; 5],
}

/// Testi disponibili.
pub const SAFETY_TEXTS: &[SafetyText] = &[
    SafetyText {
        code: "STOP",
        texts: [
            "Fermare subito la macchina e attendere istruzioni.",
            "Stop the machine immediately and wait for instructions.",
            "Maschine sofort anhalten und auf Anweisungen warten.",
            "Arrêtez immédiatement la machine et attendez les instructions.",
            "Detenga la máquina de inmediato y espere instrucciones.",
        ],
    },
    SafetyText {
        code: "LOTO",
        texts: [
            "Prima di intervenire: macchina ferma, energia sezionata e lucchetto applicato.",
            "Before any intervention: machine stopped, energy isolated and padlock applied.",
            "Vor jedem Eingriff: Maschine stillsetzen, Energie trennen und Schloss anbringen.",
            "Avant toute intervention : machine arrêtée, énergie consignée et cadenas posé.",
            "Antes de intervenir: máquina parada, energía aislada y candado colocado.",
        ],
    },
    SafetyText {
        code: "ZONA",
        texts: [
            "Non avvicinarsi alle parti in movimento durante la prova.",
            "Keep away from moving parts during the test.",
            "Während des Tests Abstand zu beweglichen Teilen halten.",
            "Ne vous approchez pas des pièces en mouvement pendant l'essai.",
            "No se acerque a las partes en movimiento durante la prueba.",
        ],
    },
    SafetyText {
        code: "RIAVVIO",
        texts: [
            "Sto per riavviare la macchina: allontanarsi dall'area di lavoro e confermare.",
            "I am about to restart the machine: leave the working area and confirm.",
            "Ich starte die Maschine gleich neu: Arbeitsbereich verlassen und bestätigen.",
            "Je vais redémarrer la machine : quittez la zone de travail et confirmez.",
            "Voy a reiniciar la máquina: salga del área de trabajo y confirme.",
        ],
    },
    SafetyText {
        code: "PARAMETRI",
        texts: [
            "Sto per modificare i parametri della macchina: confermare che nessuno è nell'area di lavoro.",
            "I am about to change the machine parameters: confirm that nobody is in the working area.",
            "Ich ändere gleich die Maschinenparameter: bestätigen, dass niemand im Arbeitsbereich ist.",
            "Je vais modifier les paramètres de la machine : confirmez que personne n'est dans la zone de travail.",
            "Voy a modificar los parámetros de la máquina: confirme que nadie está en el área de trabajo.",
        ],
    },
    SafetyText {
        code: "FINE",
        texts: [
            "Intervento remoto concluso: verificare il funzionamento prima di riprendere la produzione.",
            "Remote intervention completed: check operation before resuming production.",
            "Ferneingriff abgeschlossen: Funktion prüfen, bevor die Produktion wieder aufgenommen wird.",
            "Intervention à distance terminée : vérifiez le fonctionnement avant de reprendre la production.",
            "Intervención remota finalizada: compruebe el funcionamiento antes de reanudar la producción.",
        ],
    },
];

/// Testo approvato nella lingua richiesta (inglese se per quella lingua non
/// c'è un testo approvato: mai tradotto in automatico).
pub fn safety_text(code: &str, lang: &str) -> Option<&'static str> {
    let s = SAFETY_TEXTS.iter().find(|s| s.code == code)?;
    let i = LANGUAGES
        .iter()
        .position(|l| *l == lang)
        .or_else(|| LANGUAGES.iter().position(|l| *l == "en"))?;
    s.texts.get(i).copied()
}
