//! Lingua delle finestre del tecnico. Il testo nel codice è in inglese; qui c'è
//! l'italiano. Un testo senza traduzione resta in inglese, non sparisce.
//!
//! Le righe scritte dalla sessione (chat, avvisi) restano in inglese nei dati e
//! si traducono quando si mostrano: così il cambio di lingua vale subito.

use std::collections::HashMap;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicBool, Ordering};

static ITALIANO: AtomicBool = AtomicBool::new(false);

/// Sceglie la lingua delle finestre di questo programma: `it` oppure inglese.
pub fn imposta(lang: &str) {
    ITALIANO.store(lang == "it", Ordering::Relaxed);
}

/// Codice della lingua in uso.
pub fn attuale() -> &'static str {
    if ITALIANO.load(Ordering::Relaxed) {
        "it"
    } else {
        "en"
    }
}

/// Testo fisso nella lingua in uso.
pub fn t(en: &'static str) -> &'static str {
    if attuale() == "it" {
        FISSI.get(en).copied().unwrap_or(en)
    } else {
        en
    }
}

/// Testo fisso nella lingua indicata, per le parti comuni ai due programmi.
pub fn come(lang: &str, en: &'static str) -> &'static str {
    if lang == "it" {
        FISSI.get(en).copied().unwrap_or(en)
    } else {
        en
    }
}

/// Testo composto nella lingua in uso.
pub fn tm(en: &str) -> String {
    if attuale() == "it" {
        traduci(en)
    } else {
        en.to_owned()
    }
}

/// In italiano un testo inglese già composto: prima esatto, poi con i `{}`.
pub fn traduci(en: &str) -> String {
    if let Some(it) = FISSI.get(en) {
        return (*it).to_owned();
    }
    MODELLI
        .iter()
        .find_map(|(m, it)| {
            let valori = estrai(m, en)?;
            Some(
                valori
                    .iter()
                    .fold((*it).to_owned(), |s, v| s.replacen("{}", nome_lingua(v), 1)),
            )
        })
        .unwrap_or_else(|| en.to_owned())
}

/// I nomi delle lingue compaiono dentro i testi composti.
fn nome_lingua(v: &str) -> &str {
    match v {
        "Italian" => "italiano",
        "English" => "inglese",
        "German" => "tedesco",
        "French" => "francese",
        "Spanish" => "spagnolo",
        "Portuguese" => "portoghese",
        "Polish" => "polacco",
        "Romanian" => "rumeno",
        "Dutch" => "olandese",
        "Russian" => "russo",
        "Ukrainian" => "ucraino",
        "Turkish" => "turco",
        "Arabic" => "arabo",
        "Chinese" => "cinese",
        _ => v,
    }
}

/// I valori al posto dei `{}`, se `testo` segue il modello. L'ultimo prende
/// tutto ciò che resta: di solito è un percorso o un errore.
fn estrai<'a>(modello: &str, testo: &'a str) -> Option<Vec<&'a str>> {
    let mut parti = modello.split("{}");
    let mut resto = testo.strip_prefix(parti.next()?)?;
    let mut valori = Vec::new();
    let parti: Vec<&str> = parti.collect();
    for (i, p) in parti.iter().enumerate() {
        let taglio = if i + 1 == parti.len() {
            resto.strip_suffix(p)?.len()
        } else {
            resto.find(p)?
        };
        valori.push(resto.get(..taglio)?);
        resto = resto.get(taglio + p.len()..)?;
    }
    Some(valori)
}

static FISSI: LazyLock<HashMap<&'static str, &'static str>> =
    LazyLock::new(|| TESTI.iter().copied().collect());

/// Modelli con `{}`, dal più lungo: vince il più preciso.
static MODELLI: LazyLock<Vec<(&'static str, &'static str)>> = LazyLock::new(|| {
    let mut v: Vec<_> = TESTI
        .iter()
        .copied()
        .filter(|(en, _)| en.contains("{}"))
        .collect();
    v.sort_by_key(|(en, _)| std::cmp::Reverse(en.len()));
    v
});

/// Inglese e italiano.
pub const TESTI: &[(&str, &str)] = &[
    ("Session closed: {}", "Sessione chiusa: {}"),
    (
        "Mouse and keyboard are not available on this PC. View only.",
        "Mouse e tastiera non disponibili su questo PC. Solo visione.",
    ),
    (
        "Network lost: reconnecting · mouse and keyboard off",
        "Rete assente: ripresa in corso · mouse e tastiera spenti",
    ),
    (
        "Waiting for an updated image · mouse and keyboard off",
        "In attesa di un'immagine aggiornata · mouse e tastiera spenti",
    ),
    (
        "Command sent · waiting for the machine to apply it",
        "Comando inviato · in attesa che la macchina lo applichi",
    ),
    (
        "View only: another technician has the command",
        "Solo visione: comanda un altro tecnico",
    ),
    (
        "View only: the customer did not grant mouse and keyboard",
        "Solo visione: il cliente non ha concesso mouse e tastiera",
    ),
    (
        "Annotating · mouse stays on this PC",
        "Annotazioni · il mouse resta su questo PC",
    ),
    (
        "Mouse blocked · Ask for control",
        "Mouse bloccato · chiedi il controllo",
    ),
    (
        "Controlling · click outside to take back",
        "Stai comandando · clicca fuori per riprendere il mouse",
    ),
    (
        "Click the screen to control",
        "Clicca sullo schermo per comandare",
    ),
    ("Code for a colleague: {}", "Codice per un collega: {}"),
    ("Ask for control", "Chiedi il controllo"),
    ("Select and move", "Seleziona e sposta"),
    ("Arrow", "Freccia"),
    ("Rectangle", "Rettangolo"),
    ("Ellipse", "Ellisse"),
    ("Freehand", "Mano libera"),
    ("Text", "Testo"),
    ("Numbered step", "Passo numerato"),
    ("Change color", "Cambia colore"),
    ("Undo", "Annulla l'ultima"),
    ("Delete selected", "Elimina la selezione"),
    ("Clear", "Cancella"),
    ("Clear all annotations", "Cancella tutte le annotazioni"),
    ("Clear annotations", "Cancella le annotazioni"),
    ("Finish annotating", "Fine annotazioni"),
    ("Type here…", "Scrivi qui…"),
    (
        "Waiting for the customer's screen...",
        "In attesa dello schermo del cliente...",
    ),
    ("No image received.", "Nessuna immagine ricevuta."),
    (
        "Video paused · connection still open",
        "Video in pausa · il collegamento resta aperto",
    ),
    ("End the session?", "Terminare la sessione?"),
    (
        "PDF report in Documents\\Assistenza.",
        "Rapporto PDF in Documenti\\Assistenza.",
    ),
    (
        "Report not saved: {}. The session is still open: try again or end without report.",
        "Rapporto non salvato: {}. La sessione è ancora aperta: riprova o termina senza rapporto.",
    ),
    ("Continue", "Continua"),
    ("End without report", "Termina senza rapporto"),
    (
        "You can still save the report from the summary, on your PC only.",
        "Potrai ancora salvare il rapporto dal riepilogo, solo sul tuo PC.",
    ),
    ("Save report and end", "Salva il rapporto e termina"),
    (
        "Customer and machine verified by the machine certificate (TERS Industry CA)",
        "Cliente e macchina verificati con il certificato della macchina (CA TERS Industry)",
    ),
    ("Confirmed", "Verificato"),
    ("Release", "Rilascia"),
    (
        "Returns mouse and keyboard to this PC. Ctrl+Shift+F9 does the same",
        "Riporta mouse e tastiera su questo PC. Come Ctrl+Maiusc+F9",
    ),
    ("Less", "Meno"),
    ("More", "Altro"),
    (
        "Ctrl+Shift+B switches the compact bar",
        "Ctrl+Maiusc+B cambia la barra compatta",
    ),
    ("Phone", "Telefono"),
    (
        "Pause video: stop the screen transfer, keep the connection",
        "Pausa video: ferma l'invio dello schermo, il collegamento resta",
    ),
    ("Resume video", "Riprendi il video"),
    (
        "Privacy screen on: click to show the customer's desktop again",
        "Schermo oscurato: clicca per mostrare di nuovo il desktop del cliente",
    ),
    (
        "Privacy screen: black screen on the customer's PC",
        "Oscura lo schermo del PC del cliente",
    ),
    (
        "Local mouse and touch locked: click to unlock",
        "Mouse e tocco locali bloccati: clicca per sbloccare",
    ),
    (
        "Lock local mouse and touch on the customer's PC",
        "Blocca mouse e tocco sul PC del cliente",
    ),
    ("Files: not granted", "File: non concessi"),
    (
        "Files on: click to pause transfer both ways",
        "File attivi: clicca per sospendere l'invio nei due sensi",
    ),
    (
        "Files paused: click to allow transfer again",
        "File sospesi: clicca per riattivare l'invio",
    ),
    ("Screen", "Schermo"),
    ("Reset view", "Ripristina la vista"),
    ("Waiting for the new screen", "In attesa del nuovo schermo"),
    ("Fit to window", "Adatta alla finestra"),
    ("Actual size (1:1)", "Dimensione reale (1:1)"),
    ("Fill window", "Riempi la finestra"),
    ("Fill crops the edges", "Riempi taglia i bordi"),
    ("Stop annotating", "Smetti di annotare"),
    ("Annotate screen", "Annota sullo schermo"),
    ("Chat", "Chat"),
    (
        "Customer's phone connected: show or hide the video",
        "Telefono del cliente collegato: mostra o nascondi il video",
    ),
    (
        "Customer's phone: shows the QR on their PC (video and voice)",
        "Telefono del cliente: mostra il QR sul suo PC (video e voce)",
    ),
    ("Send a file", "Invia un file"),
    (
        "Asks the customer to enable mouse and keyboard",
        "Chiede al cliente di abilitare mouse e tastiera",
    ),
    ("End", "Termina"),
    ("Summary", "Riepilogo"),
    ("PDF report saved", "Rapporto PDF salvato"),
    (
        "Also sent to the customer. Delivery is not confirmed.",
        "Inviato anche al cliente. La consegna non è confermata.",
    ),
    (
        "On this PC only: not sent to the customer.",
        "Solo su questo PC: non inviato al cliente.",
    ),
    ("Open folder", "Apri la cartella"),
    ("Report not saved: {}", "Rapporto non salvato: {}"),
    ("PDF report", "Rapporto PDF"),
    (
        "The session is closed: the report is saved on your PC only.",
        "La sessione è chiusa: il rapporto si salva solo sul tuo PC.",
    ),
    ("Save report", "Salva il rapporto"),
    ("Support finished", "Assistenza terminata"),
    ("{} in · {} out", "{} ricevuti · {} inviati"),
    (
        "Signing, encrypting and delivering the log...",
        "Firma, cifratura e consegna del registro...",
    ),
    ("New session", "Nuova sessione"),
    ("Review the chat", "Rivedi la chat"),
    ("Exit", "Esci"),
    (
        "Stop and save the recording",
        "Ferma e salva la registrazione",
    ),
    ("Record the screen", "Registra lo schermo"),
    (
        "REC: click to stop and save the recording",
        "REC: clicca per fermare e salvare la registrazione",
    ),
    (
        "REC: record what you see and save it automatically",
        "REC: registra quello che vedi e lo salva da solo",
    ),
    ("Fill", "Riempi"),
    ("Fit", "Adatta"),
    ("You are controlling", "Stai comandando"),
    ("Keys: customer", "Tasti: cliente"),
    ("Colleague controlling", "Comanda un collega"),
    ("Keys: this PC", "Tasti: questo PC"),
    ("You can control", "Puoi comandare"),
    ("View only", "Solo visione"),
    (" (closed)", " (chiusa)"),
    (" · Ready", " · Pronta"),
    (" · control", " · controllo"),
    (" · call", " · chiamata"),
    (
        "{} closed. Recording saved.",
        "{} chiusa. Registrazione salvata.",
    ),
    ("{} closed.", "{} chiusa."),
    (
        "The chosen key is no longer inserted.",
        "La chiave scelta non è più inserita.",
    ),
    (
        "WARNING: simulated technician key, for development only.",
        "ATTENZIONE: chiave del tecnico simulata, solo per sviluppo.",
    ),
    ("no answer", "nessuna risposta"),
    ("internal error: {}", "errore interno: {}"),
    ("The report is not saved", "Il rapporto non è salvato"),
    (
        "If you exit now, what you wrote is lost.",
        "Se esci adesso, perdi quello che hai scritto.",
    ),
    ("Go back", "Torna indietro"),
    ("Exit without saving", "Esci senza salvare"),
    (
        "Other sessions are still open",
        "Ci sono altre sessioni aperte",
    ),
    ("End them and exit", "Terminale ed esci"),
    ("no image selected", "nessuna immagine scelta"),
    (
        "TERS Industry key unlocked",
        "Chiave TERS Industry sbloccata",
    ),
    ("Key not unlocked", "Chiave non sbloccata"),
    ("days of certificate", "giorni di certificato"),
    ("key to unlock", "chiave da sbloccare"),
    ("broker · {} ms", "server · {} ms"),
    ("broker unreachable", "server non raggiungibile"),
    ("Recent sessions", "Sessioni recenti"),
    (
        "No support sessions on this PC yet.",
        "Ancora nessuna assistenza su questo PC.",
    ),
    (
        "New code needed to reconnect.",
        "Per ricollegarti serve un codice nuovo.",
    ),
    ("Hello, {}", "Ciao, {}"),
    ("Technician", "Tecnico"),
    ("Your key", "La tua chiave"),
    ("Connecting", "Collegamento"),
    ("Key unlocked", "Chiave sbloccata"),
    ("Opening the key", "Apertura della chiave"),
    ("Insert the key", "Inserisci la chiave"),
    ("Configuration", "Configurazione"),
    ("Program not configured", "Programma non configurato"),
    (
        "Put {} next to the program. Example:",
        "Metti {} accanto al programma. Esempio:",
    ),
    ("Machine", "Macchina"),
    ("You · key ok", "Tu · chiave ok"),
    ("Code verified", "Codice verificato"),
    ("Cancel  (Esc)", "Annulla  (Esc)"),
    ("You", "Tu"),
    ("TERS Industry broker", "Server TERS Industry"),
    ("Customer's machine", "Macchina del cliente"),
    ("Click to ask for it or not", "Clicca per chiederlo o no"),
    (
        "Viewing the screen is always needed",
        "Vedere lo schermo serve sempre",
    ),
    ("control, files", "controllo, file"),
    ("view, files", "visione, file"),
    ("view only", "solo visione"),
    ("Open another machine", "Apri un'altra macchina"),
    ("Open sessions:", "Sessioni aperte:"),
    (
        "Development version: technician key simulated on a USB stick.",
        "Versione di sviluppo: chiave del tecnico simulata su chiavetta USB.",
    ),
    (
        "The phone is not available with this broker.",
        "Il telefono non è disponibile con questo server.",
    ),
    (
        "The customer disconnected the phone.",
        "Il cliente ha staccato il telefono.",
    ),
    (
        "The customer revoked the phone code.",
        "Il cliente ha revocato il codice del telefono.",
    ),
    (
        "The broker has no HTTPS address for the phone page.",
        "Il server non ha un indirizzo HTTPS per la pagina del telefono.",
    ),
    ("Phone not available: {}", "Telefono non disponibile: {}"),
    ("Phone: {}.", "Telefono: {}."),
    ("Customer's phone", "Telefono del cliente"),
    ("Live video and audio", "Video e audio in diretta"),
    (
        "The customer must scan the QR",
        "Il cliente deve inquadrare il QR",
    ),
    ("Not connected", "Non collegato"),
    ("Disconnect", "Stacca"),
    ("Show the QR to the customer", "Mostra il QR al cliente"),
    ("Turn the microphone back on", "Riaccendi il microfono"),
    ("Turn the microphone off", "Spegni il microfono"),
    (
        "Microphone on: the customer hears you",
        "Microfono acceso: il cliente ti sente",
    ),
    (
        "Microphone off: the customer does not hear you",
        "Microfono spento: il cliente non ti sente",
    ),
    (
        "The customer cannot hear you",
        "Il cliente non può sentirti",
    ),
    ("What was not working", "Che cosa non funzionava"),
    ("Why it happened", "Perché è successo"),
    ("What you did", "Che cosa hai fatto"),
    ("Solved", "Risolto"),
    ("Not solved", "Non risolto"),
    (
        "Choose the outcome to save the report.",
        "Scegli l'esito per salvare il rapporto.",
    ),
    (
        "Microphone not available: {}",
        "Microfono non disponibile: {}",
    ),
    (
        "No microphone on this PC.",
        "Nessun microfono su questo PC.",
    ),
    (
        "Speaker not available: {}",
        "Altoparlante non disponibile: {}",
    ),
    (
        "No speaker on this PC.",
        "Nessun altoparlante su questo PC.",
    ),
    ("just now", "adesso"),
    ("{} min ago", "{} min fa"),
    ("1 hour ago", "1 ora fa"),
    ("{} hours ago", "{} ore fa"),
    ("{} days ago", "{} giorni fa"),
    (
        "The customer granted less than requested: {}.",
        "Il cliente ha concesso meno di quanto chiesto: {}.",
    ),
    (
        "Recording did not start: REC was not shown.",
        "Registrazione non partita: la scritta REC non è comparsa al cliente.",
    ),
    (
        "Recording stopped: REC confirmation lost.",
        "Registrazione fermata: persa la conferma della scritta REC.",
    ),
    ("Recording started.", "Registrazione partita."),
    ("Recording saved: {}", "Registrazione salvata: {}"),
    ("Recording not saved: {}", "Registrazione non salvata: {}"),
    ("Signed in as {}.", "Accesso come {}."),
    (
        "Waiting for the customer's permission...",
        "In attesa del permesso del cliente...",
    ),
    (
        "Connected: identities verified ({}).",
        "Collegato: identità verificate ({}).",
    ),
    (
        "Connection lost. Resuming...",
        "Collegamento perso. Ripresa in corso...",
    ),
    (
        "Reconnected with new session keys.",
        "Ricollegato con chiavi di sessione nuove.",
    ),
    ("Reconnected.", "Ricollegato."),
    ("Reconnect failed.", "Ripresa non riuscita."),
    (
        "Network lost: reconnecting to the same session…",
        "Rete assente: ripresa della stessa sessione…",
    ),
    ("technician key removed", "chiave del tecnico tolta"),
    ("Technician key removed.", "Chiave del tecnico tolta."),
    (
        "Translation package refused: {}",
        "Pacchetto di traduzione rifiutato: {}",
    ),
    (
        "Translation: {} models in {} ({} glossary entries).",
        "Traduzione: {} modelli in {} ({} voci di glossario).",
    ),
    (
        "participants: {}; in charge: {}",
        "partecipanti: {}; responsabile: {}",
    ),
    (
        "The colleague was not put in charge. Try again.",
        "Il collega non è diventato responsabile. Riprova.",
    ),
    ("Screen: {}", "Schermo: {}"),
    (
        "Session log not saved: {}",
        "Registro della sessione non salvato: {}",
    ),
    (
        "Session log signed and encrypted.",
        "Registro della sessione firmato e cifrato.",
    ),
    (
        "No log key configured: log saved only on this PC.",
        "Nessuna chiave dei registri: registro salvato solo su questo PC.",
    ),
    ("Sending: {}", "Invio: {}"),
    (
        "File transfer revoked on this PC.",
        "Trasferimento file tolto su questo PC.",
    ),
    ("Message ignored: {}", "Messaggio ignorato: {}"),
    ("Incoming file: {}", "File in arrivo: {}"),
    ("File failed: {}: {}", "File non riuscito: {}: {}"),
    ("Receive folder: {}", "Cartella dei file ricevuti: {}"),
    ("Remote folder: {}", "Cartella remota: {}"),
    (
        "The invited technician is no longer connected: confirmation not delivered.",
        "Il tecnico invitato non è più collegato: conferma non consegnata.",
    ),
    (
        "You write in the customer's language ({}): no translation.",
        "Scrivi nella lingua del cliente ({}): nessuna traduzione.",
    ),
    (
        "The customer writes in {}, like you: no translation.",
        "Il cliente scrive in {}, come te: nessuna traduzione.",
    ),
    (
        "The customer writes in {}: translation models {} not installed, messages stay in their original language.",
        "Il cliente scrive in {}: modelli di traduzione {} non installati, i messaggi restano nella lingua originale.",
    ),
    (
        "The customer writes in {}: translation not active (no models folder).",
        "Il cliente scrive in {}: traduzione non attiva (manca la cartella dei modelli).",
    ),
    (
        "translation failed ({}): the customer receives only the original",
        "traduzione non riuscita ({}): il cliente riceve solo l'originale",
    ),
    (
        "translation not available: {}",
        "traduzione non disponibile: {}",
    ),
    ("translation not active", "traduzione non attiva"),
    (
        "Invalid code. Check it or ask for a new one.",
        "Codice non valido. Controllalo o chiedine uno nuovo.",
    ),
    (
        "This is an old invite. Ask the colleague for the current code.",
        "Questo è un vecchio invito. Chiedi al collega il codice attuale.",
    ),
    (
        "The image has no readable code. Choose another image or paste the text.",
        "L'immagine non ha un codice leggibile. Scegline un'altra o incolla il testo.",
    ),
    (
        "Too many attempts. Try again in 15 minutes.",
        "Troppi tentativi. Riprova tra 15 minuti.",
    ),
    (
        "Server not reachable. Check the network or contact IT.",
        "Server non raggiungibile. Controlla la rete o contatta l'IT.",
    ),
    (
        "This computer is not authorized yet. Contact support.",
        "Questo computer non è ancora autorizzato. Contatta l'assistenza.",
    ),
    (
        "The customer did not authorize the connection.",
        "Il cliente non ha autorizzato il collegamento.",
    ),
    (
        "No answer from the customer: request expired.",
        "Nessuna risposta dal cliente: richiesta scaduta.",
    ),
    ("Ctrl+Alt+Del sent.", "Ctrl+Alt+Canc inviato."),
    (
        "Windows does not allow remote Ctrl+Alt+Del.",
        "Windows non consente Ctrl+Alt+Canc da remoto.",
    ),
    ("Ctrl+Alt+Del not sent.", "Ctrl+Alt+Canc non inviato."),
    (
        "Restart requested. Resume once, within 10 minutes.",
        "Riavvio chiesto. Una sola ripresa, entro 10 minuti.",
    ),
    ("Restart not performed.", "Riavvio non eseguito."),
    (
        "Send Ctrl+Alt+Del to the customer's PC",
        "Invia Ctrl+Alt+Canc al PC del cliente",
    ),
    ("Restart", "Riavvia"),
    (
        "Restart the customer's PC. One resume only, within 10 minutes.",
        "Riavvia il PC del cliente. Una sola ripresa, entro 10 minuti.",
    ),
    (
        "Invalid log key ({}).",
        "Chiave dei registri non valida ({}).",
    ),
    (
        "Message from {} ignored: {}",
        "Messaggio di {} ignorato: {}",
    ),
    (
        "report: translation failed, the customer gets the original",
        "rapporto: traduzione non riuscita, il cliente riceve l'originale",
    ),
    (
        "Automatic translation. Original: {}",
        "Traduzione automatica. Originale: {}",
    ),
    (
        "Uncertain automatic translation: ask the technician to confirm. Original: {}",
        "Traduzione automatica incerta: chiedi conferma al tecnico. Originale: {}",
    ),
    (
        "translated from {}. Original: {}",
        "tradotto da {}. Originale: {}",
    ),
    (
        "translated from {} via English. Original: {}",
        "tradotto da {} passando dall'inglese. Originale: {}",
    ),
    (
        "translated from {}, uncertain translation. Original: {}",
        "tradotto da {}, traduzione incerta. Originale: {}",
    ),
    (
        "translated from {} via English, uncertain translation. Original: {}",
        "tradotto da {} passando dall'inglese, traduzione incerta. Originale: {}",
    ),
    ("also sent in {}: {}", "inviato anche in {}: {}"),
    (
        "also sent in {} (uncertain translation): {}",
        "inviato anche in {} (traduzione incerta): {}",
    ),
    (
        "The customer writes in {}: automatic translation active on this PC (OPUS-MT models by Helsinki-NLP, licence in ATTRIBUZIONE.txt). The customer always sees your original text too.",
        "Il cliente scrive in {}: traduzione automatica attiva su questo PC (modelli OPUS-MT di Helsinki-NLP, licenza in ATTRIBUZIONE.txt). Il cliente vede sempre anche il tuo testo originale.",
    ),
    (
        "The customer writes in {}: there is no approved safety text for this language, they receive it in English (never machine-translated).",
        "Il cliente scrive in {}: non c'è un testo di sicurezza approvato in questa lingua, lo riceve in inglese (mai tradotto in automatico).",
    ),
    (
        "WARNING: this is an executable program, open it only if you are sure.",
        "ATTENZIONE: è un programma eseguibile, aprilo solo se sei sicuro.",
    ),
    (
        "Incoming file: {}. WARNING: this is an executable program, open it only if you are sure.",
        "File in arrivo: {}. ATTENZIONE: è un programma eseguibile, aprilo solo se sei sicuro.",
    ),
    ("customer: {}", "cliente: {}"),
    ("You now write in {}.", "Adesso scrivi in {}."),
    (
        "Waiting for the customer's confirmation",
        "In attesa della conferma del cliente",
    ),
    (
        "Technician's mouse and keyboard enabled by the customer",
        "Mouse e tastiera del tecnico abilitati dal cliente",
    ),
    (
        "Technician's mouse and keyboard blocked by the customer",
        "Mouse e tastiera del tecnico bloccati dal cliente",
    ),
    (
        "You asked the customer for mouse and keyboard",
        "Hai chiesto mouse e tastiera al cliente",
    ),
    (
        "The customer wants to connect the phone",
        "Il cliente vuole collegare il telefono",
    ),
    (
        "Customer's phone connected",
        "Telefono del cliente collegato",
    ),
    (
        "Customer's phone disconnected",
        "Telefono del cliente scollegato",
    ),
    (
        "The customer disconnected the phone",
        "Il cliente ha staccato il telefono",
    ),
    (
        "The customer revoked the phone code",
        "Il cliente ha revocato il codice del telefono",
    ),
    ("Light theme", "Tema chiaro"),
    ("Dark theme", "Tema scuro"),
    (
        "Session closed: session ended on this side",
        "Sessione chiusa da questo PC",
    ),
    (
        "Session closed: closed by the other side: {}",
        "Sessione chiusa dal cliente: {}",
    ),
    (
        "Session closed: customer key removed",
        "Sessione chiusa: tolta la chiave del cliente",
    ),
    (
        "Session closed: no answer from the other side",
        "Sessione chiusa: il cliente non risponde più",
    ),
    (
        "Session closed: error: {}",
        "Sessione chiusa per un errore: {}",
    ),
    (
        "Session closed: closed by the broker: {}",
        "Sessione chiusa dal server: {}",
    ),
    (
        "session ended on this side",
        "sessione terminata da questo PC",
    ),
    ("closed by the other side: {}", "chiusa dal cliente: {}"),
    ("customer key removed", "tolta la chiave del cliente"),
    (
        "no answer from the other side",
        "il cliente non risponde più",
    ),
    ("error: {}", "errore: {}"),
    ("closed by the broker: {}", "chiusa dal server: {}"),
    ("control", "controllo"),
    (
        "Configuration {} not found ({}). Ask whoever installed TERS Industry to prepare it.",
        "Configurazione {} non trovata ({}). Chiedi a chi ha installato TERS Industry di prepararla.",
    ),
    ("{}: line {}: missing «=»", "{}: riga {}: manca «=»"),
    (
        "{}: line {}: unknown key «{}»",
        "{}: riga {}: voce sconosciuta «{}»",
    ),
    ("{}: line {}: «{}» repeated", "{}: riga {}: «{}» ripetuta"),
    (
        "{}: line {}: «{}» has no value",
        "{}: riga {}: «{}» senza valore",
    ),
    ("{}: missing «{} = ...»", "{}: manca «{} = ...»"),
    (
        "{}: unsupported window language: {} (it, en)",
        "{}: lingua delle finestre non prevista: {} (it, en)",
    ),
    (
        "{}: «rilascia»: write a shortcut such as ctrl+shift+f9",
        "{}: «rilascia»: scrivi una scorciatoia come ctrl+shift+f9",
    ),
    (
        "{}: «rilascia»: one key only",
        "{}: «rilascia»: un solo tasto",
    ),
    (
        "{}: «rilascia»: unknown key «{}»",
        "{}: «rilascia»: tasto sconosciuto «{}»",
    ),
    (
        "{}: «rilascia»: add ctrl, shift or alt",
        "{}: «rilascia»: aggiungi ctrl, shift o alt",
    ),
    (
        "This PC is waiting for IT approval",
        "Questo PC aspetta l'approvazione dell'IT",
    ),
    (
        "This PC is waiting for IT approval. PC code: {}",
        "Questo PC aspetta l'approvazione dell'IT. Codice del PC: {}",
    ),
    (
        "New PC for this key. Read this code to IT, who approves it on the server. The window updates by itself.",
        "PC nuovo per questa chiave. Leggi questo codice all'IT, che lo approva sul server. La finestra si aggiorna da sola.",
    ),
    ("PROBLEM", "PROBLEMA"),
    ("CAUSE", "CAUSA"),
    ("SOLUTION", "SOLUZIONE"),
    ("OUTCOME", "ESITO"),
    ("duration", "durata"),
    ("closed", "chiusa"),
    (
        "files: {} received, {} sent",
        "file: {} ricevuti, {} inviati",
    ),
    (
        "Session log signed and encrypted. ({})",
        "Registro della sessione firmato e cifrato. ({})",
    ),
    (
        "No log key configured: log saved only on this PC. ({})",
        "Nessuna chiave dei registri: registro salvato solo su questo PC. ({})",
    ),
    ("Closed", "Chiusa"),
    ("Reconnecting", "Ripresa in corso"),
    ("Waiting for the image", "In attesa dell'immagine"),
    ("Mouse blocked", "Mouse bloccato"),
    ("Command sent", "Comando inviato"),
];

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn ogni_testo_ha_traduzione_e_stessi_valori() {
        for (en, it) in TESTI {
            assert!(!it.trim().is_empty(), "{en}");
            assert_eq!(en.matches("{}").count(), it.matches("{}").count(), "{en}");
        }
        assert_eq!(FISSI.len(), TESTI.len(), "testo ripetuto");
    }

    #[test]
    fn i_valori_restano_e_lo_sconosciuto_resta_inglese() {
        assert_eq!(
            traduci("File failed: a.pdf: disk full: 3"),
            "File non riuscito: a.pdf: disk full: 3"
        );
        assert_eq!(
            traduci("Recording saved: /tmp/x"),
            "Registrazione salvata: /tmp/x"
        );
        assert_eq!(traduci("3 hours ago"), "3 ore fa");
        assert_eq!(traduci("Something new"), "Something new");
        // Il nome di una persona o di un file non si traduce.
        assert_eq!(traduci("Sending: Exit"), "Invio: Exit");
    }
}
