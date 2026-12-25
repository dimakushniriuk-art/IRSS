# TERS — Design System e specifica UX/UI di implementazione

**Versione:** 1.0 · 25 dicembre 2026  
**Prodotto:** TERS — Technical Remote Support  
**Progetto in sviluppo:** TERS (Technical Remote Support)  
**Destinazione:** AI/coding agent incaricato di implementare la nuova identità sul software reale  
**Lingua:** specifica italiana; microcopy UI di riferimento in inglese  
**Stato:** identità e direzione grafica approvate; dettagli funzionali e token applicativi proposti, da validare sul repository.

---

## 0. Istruzioni iniziali per l'AI

Applicare la nuova identità al prodotto TERS preservando funzionalità, autorizzazioni, verifiche di sicurezza, compatibilità, prestazioni e architettura. Non generare un'app dimostrativa separata, non copiare il layout di software concorrenti e non inventare backend/API/stati/dati per replicare una schermata di concept.

1. Leggere l'intera specifica e aprire il pacchetto asset.
2. Ispezionare repository, AGENTS.md, documentazione, manifest Cargo, framework UI, design system esistente, finestre, localizzazioni, modelli di sessione e test.
3. Mappare le schermate effettive e verificare quali azioni siano realmente supportate.
4. Implementare prima token, logo, icone e componenti condivisi, poi migrare tutte le finestre per gradi.
5. Conservare il comportamento originale e trattare le regole di sicurezza come invarianti. Un refactoring grafico non cambia autorizzazioni, protocollo, chiavi o cifratura.
6. Usare gli SVG TERS esatti. Niente emoji, font-icon remoti, immagini AI come controlli, simulazioni grafiche spacciate per codice funzionante.
7. Se una possibilità descritta qui non è implementata, non mostrarla come attiva. Documentare separatamente il gap; eventuale sviluppo funzionale richiede autorizzazione.
8. Correggere conflitti fra concept e codice reale a favore del comportamento reale e delle regole di consenso. Le immagini sono riferimenti estetici, non specifiche funzionali.
9. Eseguire i test disponibili e visualizzare tutte le finestre; verificare ridimensionamento, DPI, accessibilità e localizzazioni. Consegnare screenshot prima/dopo e report esplicito sulle verifiche non effettuabili.

**Gerarchia:** (1) requisiti di sicurezza e comportamento autorizzato nel progetto, (2) identità TERS approvata: scudo, T, grafite/lime, SVG, (3) regole di questo documento e token, (4) rendering concettuali, (5) adattamenti tecnici minori motivati nel report.

## 1. Visione, posizionamento e personalità

TERS è il nuovo nome di prodotto del sistema proprietario TERS, software Rust per l'assistenza remota autorizzata ai PC Windows delle macchine industriali, sviluppato da Dima Kushniriuk come progetto personale. Il tecnico può assistere l'operatore da remoto: vedere lo schermo, richiedere mouse e tastiera, scambiare file, utilizzare chat e traduzione, ricevere video da un telefono e collaborare con altri tecnici, esclusivamente nei limiti del flusso di autenticazione e dei permessi reali. Il centralino coordina le connessioni e mostra soltanto i metadati consentiti.

**TERS non è un dispositivo di sicurezza**, non governa PLC, assi, relè, ripari o arresti di emergenza e non sostituisce le procedure di sicurezza né la valutazione dei rischi del costruttore. L'interfaccia non deve suggerire capacità di controllo industriale diretto o dichiarare che una macchina è sicura per via di una sessione TERS.

### Identità

- Nome commerciale: **TERS**. Descrizione: **Technical Remote Support**.
- Dominio scelto: **ters.it**; la disponibilità era stata verificata, ma registrazione, proprietà e configurazione del dominio non sono confermate da questa specifica.
- Posizionamento: enterprise, industriale, tecnico, affidabile, internazionale.
- Carattere: preciso, robusto, disciplinato, concreto, moderno. Futuristico mediante semplicità, non tramite effetti.
- Tagline facoltativa per materiale commerciale: Industrial remote support. Built for authorized access. Non inserirla nel software se non necessaria.
- Non dichiarare certificazioni, conformità, prestazioni o sicurezza non verificate.
- La reidentificazione riguarda testi utente, branding, tema, asset di distribuzione e supporto. Identificatori interni, crate, protocollo, prefissi delle chiavi (compresi eventuali TERS1), formato QR, cartelle dati e configurazioni non cambiano automaticamente con il marchio.

### Principi progettuali

1. **Chiarezza prima dell'estetica.** Una sessione, identità del peer e permessi devono essere comprensibili senza interpretare il colore. Un operatore distingue visione, controllo, file e video senza terminologia ambigua.
2. **Densità controllata.** Il tecnico lavora su più attività: tabelle compatte, colonne e dati contestuali. Le finestre operatore sono più semplici, leggibili e con bersagli più grandi.
3. **Coerenza cross-platform.** Una sola grammatica grafica fra desktop Windows, telefono e console HTTPS.
4. **Accesso autorizzato visibile.** In ogni vista remota mostrare il permesso effettivo e chi detiene il controllo. Stato autorizzato non significa macchina sicura.
5. **Operatività senza rumore.** Vietati glow neon, glassmorphism decorativo, gradienti gratuiti, sfondi illustrati, badge di marketing, animazioni continue, card annidate ovunque, grandi aree inutilizzate, icone gaming e testo ridondante.

## 2. Logo, simbolo e asset

Il logo consiste in uno scudo pieno color grafite con una T geometrica lime e traversa che termina in due terminali quadrati: tecnico e macchina e il collegamento autorizzato tra loro. Lo scudo evoca protezione delle comunicazioni, senza essere certificazione o indicatore dello stato fisico della macchina.

| Elemento | Regola |
|---|---|
| Master completo | assets/brand/TERS_Logo.svg: scudo e scritta TERS, vettoriale, trasparente |
| Master icona | assets/brand/TERS_Icon.svg: solo scudo e monogramma, trasparente |
| Grafite | #191D21, corpo scudo |
| Lime | #B5FF00, monogramma e connessione |
| Wordmark | TERS maiuscolo, forme geometriche originali; usare il tracciato, non ricostruire con font generico |
| Margine di rispetto | almeno 1/5 larghezza dello scudo; nessuna icona o testo a contatto |
| Proporzioni | preservare viewBox/aspect ratio; niente stiramenti, rotazioni o deformazioni |
| Dimensione minima orientativa | icona 16 px da testare otticamente; logo completo 105–120 px di larghezza come baseline |
| Sfondo chiaro | master originale grafite/lime |
| Sfondo scuro | trattamento derivato: scudo distinguibile con discreto bordo lime o superficie più chiara, monogramma lime; wordmark bianco. Conservare sagoma originale |
| Monocromatico | dove richiesto da sistema, stampa o contrasto: silhouette ottenuta dai master |
| App Windows | eventuale .ico multi-dimensione dal solo scudo, verificando 16, 20, 24, 32, 48, 64, 256 px e risorse eseguibile; l'ICO non è già fornito |

Il lockup orizzontale (scudo + TERS) può essere assemblato dai tracciati master rispettandone le proporzioni: icona 24–32 px, gap 8–12 px, scritta bianca sul dark o grafite sul light. Non usare il lockup verticale dentro una barra alta 44–56 px. Logo nel title bar o navigazione globale, schermata iniziale e pagina mobile; non in ogni pannello.

**Asset inclusi:** assets/brand/TERS_Logo.svg; assets/brand/TERS_Icon.svg; assets/icons/dark, light, mono (47 concetti, 141 SVG); assets/icons/manifest.json (mapping); assets/previews/TERS_Icon_Preview.svg e TERS_Icon_Render.png (tavola 2880 × 2378); design_tokens.json (token strutturati). Usare SVG originali, non bitmap ritagliate dall'anteprima.

## 3. Palette cromatica e token semantici

La UI proposta è prevalentemente scura, con modalità chiara coerente. Lime = accento per azione primaria, focus, selezione, permesso effettivamente concesso, elemento utile. Bianco = leggibilità. Neutri e colori di stato definiscono gerarchia e condizioni. Un accento verde non equivale a sicurezza macchina. Distribuzione indicativa: 75–85% superfici neutre/contenuto, 10–20% contrasto tipografico, 3–8% accento; adeguare al contenuto. Non colorare di lime un'intera vista o tutte le azioni.

### Palette comparata

| Token | Dark | Light | Funzione |
|---|---|---|---|
| brand.graphite | #191D21 | #191D21 | Identità, scudo |
| brand.lime | #B5FF00 | #B5FF00 | Identità |
| bg.canvas | #101417 | #F4F6F8 | Fondo app |
| bg.surface | #191D21 | #FFFFFF | Superficie/ title bar |
| bg.panel | #22292E | #FFFFFF | Pannelli, card |
| bg.elevated | #293238 | #E9EDF0 | Overlay/hover |
| bg.selected | #26351A | #EAF3D7 | Selezione a bassa saturazione |
| border.subtle | #343D44 | #D5DCE1 | Divisori |
| border.control | #65727C | #68747D | Bordi controlli |
| text.primary | #F4F6F8 | #191D21 | Testo principale |
| text.secondary | #B9C1C7 | #48535B | Descrizioni/metadati |
| text.muted | #89939D | #59656D | Timestamp, label secondarie |
| text.inverse | #191D21 | #191D21 | Testo sopra lime |
| accent.fg | #B5FF00 | #527500 | Accento foreground |
| accent.fill | #B5FF00 | #B5FF00 | Pulsante primario |
| accent.hover | #C6FF40 | #C6FF40 | Hover primario |
| accent.pressed | #9DE000 | #9DE000 | Pressed |
| focus.ring | #B5FF00 | #527500 | Focus tastiera |
| status.success.fg | #B5FF00 | #527500 | Conferma, con label |
| status.warning.fg | #FFC857 | #825500 | Avviso, pending |
| status.danger.fg | #FF5C62 | #B4232D | Errore, revoca |
| status.danger.fill | #C93645 | #B4232D | Azione distruttiva, testo #F4F6F8 |
| status.info.fg | #63B3FF | #075EA8 | Informazione |
| status.offline.fg | #89939D | #59656D | Offline/indisponibile |
| state.disabled.bg | #293238 | #E9EDF0 | Disabilitato |
| state.disabled.fg | #89939D | #59656D | Testo/icona non interattiva |
| overlay.scrim | #000000 56% | #191D21 40% | Dialogo |

Il lime puro ha contrasto insufficiente sul bianco per testo e linee informative. Per questo gli SVG light usano #527500; #B5FF00 resta colore brand e fondo pulsante con testo grafite. Gli SVG dark usano #F4F6F8 e #B5FF00. Gli SVG mono usano currentColor in contesti compatibili.

Contrasti sRGB calcolati: #B5FF00 su #191D21 ≈ 13,94:1; #F4F6F8 su #22292E ≈ 13,61:1; #89939D su #22292E ≈ 4,72:1; #527500 su bianco ≈ 5,38:1; #F4F6F8 su #C93645 ≈ 4,73:1. Queste coppie non certificano la conformità dell'app. Target testo ordinario almeno 4,5:1 e contorni funzionali/focus riconoscibili (target 3:1). Verificare combinazioni, opacità, sfondi e stati in runtime.

**Semantica:** Offline neutro+label. Pending/Request ambra+Clock; lime solo azione Accept. Cifratura confermata = Lock+testo. Errori e revoche rosso con testo utile; non lasciare uno stato positivo obsoleto. REC rosso e testo solo quando registrazione realmente attiva; streaming live non è registrazione. Info blu con testo. In high contrast adattare i ruoli semantici e gli SVG mono, non forzare lime irriconoscibile.

## 4. Tipografia, griglia e densità

### Font

Proposta: Segoe UI Variable / Segoe UI per Windows, fallback di sistema. Sul web Segoe UI, system-ui, sans-serif, senza download obbligatori; fallback con copertura dei caratteri delle lingue effettivamente supportate, ad esempio famiglia Noto Sans se già distribuibile. Cifre tabulari per valori tecnici; font monospace (Consolas o fallback) solo per impronte, identificatori tecnici e valori dove serve allineamento. Font UI non deve imitare il wordmark.

| Ruolo | Size logica (px/DIP o rem equivalente) | Weight | Line height | Dove |
|---|---:|---:|---:|---|
| Display | 32–36 | 700 | 1,15–1,25 | Schermate iniziali raramente |
| H1 vista | 26–28 | 650–700 | 1,2 | Machines, Health overview |
| H2 sezione | 20 | 600–650 | 1,3 | Pannelli principali |
| H3 card | 16 | 600 | 1,35 | Sottosezioni, dialoghi |
| Body | 14 | 400 | 1,45 | Testo e azioni |
| Body operatore | 16 | 400–500 | 1,45 | Istruzioni in fabbrica |
| Label/controllo | 13–14 | 500–600 | 1,35 | Campi, pulsanti, menu |
| Tabella | 13–14 | 400–500 | 1,4 | Desktop professionale |
| Metadata | 12 | 400–500 | 1,4 | Timestamp e hint |
| Valori operativi | 18–24 | 600 | 1,25 | Durata, conteggi, stato |

Non usare 10 px per informazioni operative; non creare grafiche con testo incorporato. Dimensioni logiche a 100% DPI; Windows e browser devono poter scalare il testo. Gestire titoli lunghi, parole senza spazi, RTL se supportato, alfabeti non latini, numeri/date localizzate. Maiuscole solo TERS, QR, REC e acronimi reali.

### Spaziatura e geometria

Scala 4, 8, 12, 16, 20, 24, 32, 40, 48. Correzioni ottiche minime ammesse per icone.

| Elemento | Raccomandazione logica |
|---|---|
| Margine contenuto desktop | 24; 16 nelle finestre compatte |
| Gap sezioni | 24 |
| Gap card/pannelli | 12–16 |
| Padding card | 16; 20 operatore |
| Gap icona/testo | 8 |
| Gap label/campo | 6–8 |
| Gap controlli | 8–12 |
| Titolo → contenuto | 12–16 |
| Separatore | 1 |
| Focus | ring 2, offset 1–2 se possibile |

Radius: 4 px piccolo, 6 px standard (pulsante/campo/menu), 8 px pannello, 10–12 px overlay. Pill solo badge compatti e semantici. Bordi sobri, ombre ridotte a casi di elevazione reale. In dark mode differenza superficie + bordo, non grandi ombre. Non moltiplicare card se divisore/tabella bastano.

| Componente | Desktop | Operatore/touch | Mobile |
|---|---:|---:|---:|
| Pulsante | 36–40 h | 44–48 h | 48 min |
| Pulsante primario operatore | 40–44 h | 48–56 h | 48–56 h |
| Icona azione | 20 | 24 | 24 |
| Hit area icona | 36 min | 44 min | 44–48 min |
| Campo input | 36–40 h | 44–48 h | 48 h |
| Riga tabella | 40–44 h | 48–52 se touch | card/lista |
| Barre principali | 48–56 h | 48–56 h | safe-area + 56 h |

Test DPI 100%, 125%, 150%, 175%, 200%, font di sistema maggiorati e monitor multipli. Progettare prioritariamente per 1920×1080; testare almeno 1366×768 e 1280×720 se supportate. Non introdurre minimi finestra eccessivi. Nessun controllo essenziale deve uscire dallo schermo.

## 5. Sistema iconografico TERS

Grammatica: vettoriale, prevalentemente lineare, geometrica, tratti uniformi, estremità/angoli lievemente arrotondati, forme robuste. Accento evidenzia un dettaglio semantico (pupilla dell'occhio, chiave, freccia, terminale, spunta); stesso peso ottico e area percepita. Icone UI su griglia 24×24, tratto base 1,8; simboli illustrativi 32×32, tratto base 2,2. Ridimensionare mantenendo proporzioni, senza aggiungere outline CSS sulle linee interne.

Varianti dark/light/mono. Per disabilitato, warning/errore, azioni distruttive utilizzare mono con colore semantico se possibile, non lime che contraddica lo stato. currentColor richiede inline SVG o renderer con tint/risoluzione del colore; standalone può risultare nero. Niente filtri CSS che alterino incoerentemente due colori.

Misure: 16 px metadata/inline, 20 px toolbar, 24 px navigazione/touch, 32–48 px simboli illustrativi. Testare a 16 px QR, clip, signal, machine, camera rotate; se un segno si chiude otticamente produrre una versione semplificata coerente, senza alterare semantica. Icon-only richiede nome accessibile e tooltip quando disponibile. Le azioni pericolose richiedono anche testo.

### 29 icone desktop — corrispondenza con enum Icon in art.rs

| Nome esatto | Aspetto | Utilizzo / regola |
|---|---|---|
| Home | Casa con porta evidenziata | Schermata iniziale, non logo |
| Clock | Orologio e lancette lime | Durata, storico, timeout; con valore |
| Key | Chiave geometrica | Identità/chiave hardware; distinguere rilevata e verificata |
| Eye | Occhio con pupilla | Screen view, sola lettura |
| Cursor | Freccia mouse | Mouse e keyboard; request, grant, controllo attivo distinti |
| Folder | Cartella con linea | Browser/file, non equivale a permesso di trasferire |
| Lock | Lucchetto | Cifratura, blocco, registro; accompagnare con testo |
| Check | Spunta | Completamento, consenso confermato; non sicurezza fisica |
| Shield | Scudo con spunta | Autorizzazione, richiesta, protezione; distinto da logo |
| Search | Lente | Ricerca esistente; shortcut solo se implementata |
| Power | Simbolo di alimentazione | Termina/disconnetti sessione, non spegne macchina e non E-stop |
| Upload | Freccia in alto e tray | Invia file con permesso |
| Expand | Quattro angoli | Adatta/espandi dimensione; tooltip/modalità |
| File | Foglio | Documento, report o file |
| Send | Aeroplanino | Invia messaggio quando collegato |
| Clip | Graffetta | Allega, valida permesso e limiti |
| Close | X | Chiudi pannello/annulla, non termina sessione ambiguamente |
| Plus | + | Nuovo; oggetto preciso in label |
| Chat | Fumetto | Messaggi, conteggio non letti se presente |
| Qr | Moduli QR stilizzati | Icona, non codice da scansione |
| Arrow | Freccia | Avanti/continua, adatta alla direzione testo |
| Alert | Triangolo ! | Attenzione; mono warning/danger con testo |
| Phone | Smartphone | Collegamento video da cellulare |
| Mic | Microfono | Audio, mostra anche off e permesso reale |
| Copy | Due fogli | Copia, feedback breve; non esporre segreti |
| Mail | Busta | Posta/messaggio/contatto secondo flusso reale |
| Refresh | Doppia freccia | Rinnova, aggiorna, riprova; bloccare mentre busy |
| Camera | Fotocamera | Video/fotocamera; REC solo da stato effettivo |
| Pause | Due barre | Pausa video; tooltip e stato ripresa |

Search, Send, Close e Plus sono dichiarate e disegnate ma, secondo inventario iniziale, non risultano utilizzate dalle finestre. Conservare mapping e risorse senza aggiungere azioni finte solo per utilizzarle. Verificare inventario attuale.

### Sei simboli illustrativi

| Nome | Design | Comportamento |
|---|---|---|
| person | Tecnico con cuffie | Avatar di ruolo, non autenticazione |
| vault | Centralino/rack con lucchetto | Coordinamento cifrato, non accesso ai contenuti |
| machine | Macchina con pannello e utensile | Identità dell'endpoint |
| check_badge | Cerchio e spunta | Conferma effettiva di evento |
| signal | Quattro tacche progressive | Livello qualità reale se disponibile, esempio statico |
| ring | Anello con progressione | Avanzamento; esempio statico |

Non sostituire signal/ring dinamici con immagini che mostrino sempre lo stesso livello. Conservare la logica real-time e collegare ai valori effettivi. Indicare valore o testo accanto se utile.

### Quattro icone telefono

| File | Utilizzo |
|---|---|
| Gira.svg | Cambia fotocamera, non ruota arbitrariamente video |
| Luce.svg | Torcia/flash, disabilita se hardware non supporta |
| Microfono.svg | Abilita/disabilita microfono in base al permesso |
| Chiudi.svg | Chiude collegamento video; distinguere da fine sessione desktop |

### Otto icone console

| Voce attuale | File | Significato |
|---|---|---|
| ◉ Salute | Salute.svg | Stato servizio |
| ▣ Macchine | Macchine.svg | Endpoint industriali registrati |
| ☺ Tecnici | Tecnici.svg | Identità gestite |
| ▶ Sessioni | Sessioni.svg | Metadati sessioni |
| ✉ Richieste | Richieste.svg | Richieste gestionali |
| ⊘ Revoche | Revoche.svg | Revoche autorizzazioni/chiavi |
| ☰ Registro | Registro.svg | Registro amministrativo consentito |
| ⎋ Esci | Esci.svg | Logout console |

Non sostituire caratteri Unicode con altre emoji. Usare SVG inline o incorporati secondo framework e packaging; mantenere label visibili, nomi accessibili, attivo/hover/focus.

## 6. Component library — specifica di ogni elemento

### 6.1 Finestra e title bar
- Superficie bg.surface, altezza 48–56 logica, bordo inferiore sottile.
- A sinistra lockup orizzontale TERS; a seguire titolo pagina o contesto macchina se utile.
- A destra: identità ruolo/tecnico, indicatori essenziali, controlli finestra secondo convenzioni Windows. Preferire title bar nativa o integrazione accessibile, non imitare chrome proprietario.
- Non duplicare il titolo del sistema operativo con un secondo heading inutile. A schermo intero preservare uscita/fullscreen e stato permessi.

### 6.2 Sidebar e navigazione
- Desktop tecnico 208–224 px espansa, 56–64 compatta. Operatore può evitare sidebar. Console 220–240 px, collapsible dove supportato.
- Riga 40–44 px, icona 20, testo 14, pad orizzontale 12–16, gap 8. Attivo: fondo a bassa saturazione e barra/outline lime discreto o fill lime con testo grafite per selezione singola; non due schemi incompatibili nella stessa vista.
- Hover neutro, focus visibile, attivo persistente, disabled esplicito, label reali. Footer Esci o stato servizio se utile, separato dalle altre voci.
- Collasso con tooltip e navigazione da tastiera; attivo leggibile anche senza colore.

### 6.3 Pulsanti
| Tipo | Visuale | Utilizzo |
|---|---|---|
| Primary | Lime pieno, testo grafite semibold, radius 6 | Una primaria per contesto: Request session, Accept, Connect se realmente supportate |
| Secondary | Pannello neutro, bordo control, testo primario | Azioni valide ma non dominanti |
| Tertiary / ghost | Trasparente, testo/icona; hover neutro | Menu toolbar, azioni poco prioritarie |
| Destructive | Rosso pieno o outline rosso, label inequivocabile | End session, Revoke; segregare dalle ordinarie |
| Icon-only | 20–24 dentro target 36–48, tooltip/nome accessibile | Expand, copy, close pannello |
| Disabled | Neutro disattivato, senza illusione di cliccabilità | Permesso assente, feature non disponibile, operazione pendente |

Stati default, hover, pressed, focus-visible (ring indipendente dal fill), busy, disabled. In busy normalmente disabilitare reinvio, mantenere altezza/larghezza; spinner o label progress solo se serve. Il backend resta autoritativo: non affidare permessi al solo disabled grafico.

### 6.4 Text field, ricerca e selettori
- Altezza 36–40 desktop; label sopra, testo primario, placeholder secondario mai sostitutivo di label.
- Bordo control e superficie contrastante; focus outline lime/dark green. Search all'inizio solo per ricerca.
- Validazione inline con messaggio preciso, evidenza rossa non solo colore; preservare input non sensibili quando appropriato.
- Menu dropdown bg.panel/elevated, riga selezionata con Check, navigazione tastiera.
- Ricerca machine/site/technician solo sui dati consentiti, senza invii esterni. Ctrl+K solo quando implementato e non in conflitto con forwarding remoto.
- Password/secret/key: pattern sicuri esistenti, nessun valore completo in tooltip, copia, log UI o screenshot.

### 6.5 Checkbox, radio, toggle
- Checkbox quadrata con spunta e label; radio per scelta esclusiva; toggle per on/off reale.
- In operator consent, distinguere scelta da richiesta e conferma del sistema. Mouse & keyboard Off, file transfer Off finché non confermati. Non passare On con optimistic UI quando serve conferma di endpoint.
- Mostrare On/Off, Allowed/Not allowed, Requested; non dipendere da posizione e colore.
- In read-only usare indicatori, non toggle che sembrino poter concedere permessi a un ruolo non autorizzato.

### 6.6 Card e pannelli
- bg.panel, separatore sottile, radius 8, padding 16–20.
- Header con titolo breve, azione contestuale a destra se utile; niente heading ridondante.
- Card metrica: label 13–14, valore 20–24, unità e stato; evitare grafici generici. Struttura allineata nelle dashboard.
- Dettaglio macchina: identity/status, dati consentiti, azione in basso; se nulla selezionato mostra stato vuoto.
- Workspace denso: pannelli divisibili/resizable se supportati, separatori chiari; non card per ogni singolo valore.

### 6.7 Tabelle / liste
- Header sticky se supportato, 12–13 semibold; righe 40–44, colonne stabili.
- Selezione riga bg.selected + indicator/border accent con testo leggibile.
- Stato: icona + label. Numeri/durata tabulari. Nomi macchina/ID leggibili; ellipsis con accesso valore completo non sensibile.
- Ordinamento esplicito, non simulato; colonne solo se dati disponibili. Filter chips cancellabili se utile.
- Su finestra stretta ridurre colonne secondarie o passare a dettagli, senza occultare macchina/sessione/stato. Non mescolare dati di macchine diverse.
- Gestire liste lunghe e anche 100 sessioni distinte senza bloccare UI; virtualizzazione, paginazione o batching esistenti se disponibili, senza imporre tecnica in conflitto col framework.

### 6.8 Badge, status chip e indicatori
- 20–24 h, padding 6–8, testo 12–13. Dot 6–8 accompagnato da label.
- Lime solo per stati/permessi effettivi (Connected, Granted). Warning ambra, danger rosso, offline e disabled neutri. Viewer neutro/info; Controller evidenza vera e univoca solo con controllo assegnato.
- Non usare tag "Secure", "Safe" se ambigui. Preferire End-to-end encrypted solo con stato confermato, Screen view, Control granted, Control active.
- Durata, qualità, count con unità e timestamp se pertinenti.

### 6.9 Toolbar, tab e menu
- Toolbar sessione alta 40–48; comandi raggruppati: visualizzazione, controllo, file/chat, fullscreen, connessione e fine sessione.
- Menu per frequenza e contesto; azioni pericolose distanziate/separate.
- Tab 36–40: testo + icona opzionale, linea attiva lime, focus e keyboard navigation.
- Tooltip per icon-only, permesso assente, stato dipendente. Non unico modo per mostrare dati essenziali.
- Menu chiudibili con Escape se non in conflitto col forwarding remoto; non catturare invio/key chord destinati all'HMI senza regole esplicite.

### 6.10 Dialoghi, conferme e notifiche
- Dialog a centro finestra, scrim moderato, titolo + breve conseguenza + bottoni. 400–560 px desktop, adattare operatore/mobile.
- Accept/Decline non accorpati in comando ambiguo; focus iniziale su opzione non distruttiva/elemento sicuro.
- Revoca e azioni irreversibili: oggetto, impatto, ruolo, conferma secondo logica reale.
- Fine sessione sempre raggiungibile, non dietro conferme che impediscono disconnessione/revoca immediata. Non ostacolare rimozione chiave o reazione urgente dell'operatore; seguire flusso esistente.
- Toast temporanei per copy/saved/transfer completed. Stati di sicurezza, disconnessione, permessi richiedono indicatori persistenti.
- Error banner inline con azione utile e stato reale; non esporre stack trace, token, QR completo o dati sensibili. Diagnostiche attraverso modalità di progetto.

### 6.11 Loading, empty, error, offline
- Skeleton statico discreto o spinner/ring con Connecting… solo durante vero caricamento; evitare finta percentuale.
- Empty state: icona, messaggio essenziale, azione disponibile (No sessions yet, Refresh).
- Disconnessione: placeholder o ultimo frame esplicitamente marcato, disabilitare input, non far sembrare live schermo congelato.
- Offline/timeout: mantenere contesto non sensibile, retry consentito, senza loop che violino autorizzazioni.
- Non inventare metriche, macchine, tecnici, QR o transcript per riempire schermate.

### 6.12 QR, codice e identità
- QR reale esclusivamente dal meccanismo esistente; Qr.svg è un simbolo, non QR da scansione.
- Fondo bianco, moduli scuri con quiet zone appropriata, alto contrasto; niente logo sovrapposto o inversione che comprometta scansione.
- Operatore: area QR proposta 180–240 px, Scan to connect, scadenza/validità soltanto se comunicata dal sistema.
- Eventuali codici, copy e rinnovo devono rispettare formato, scadenza e autorizzazioni. Non inserire segreti nei rendering finali.

### 6.13 Progress bar, segnale e indicatori performance
- Barra 4–6 px, track neutro, progress accent; file con byte/frazione e velocità quando disponibili.
- Signal/ring dinamici dai valori reali; stato sconosciuto diverso da zero.
- Non mostrare ping, FPS, bitrate, throughput, disponibilità inventati. Se assenti, omettere o segnare Unavailable.

### 6.14 Avatar, account e ruolo
- Avatar iniziali o person icon per persone reali identificate; nome e ruolo dal modello.
- Controller/Viewer espliciti. Tecnico connesso/autenticato non implica controllo.
- Non usare avatar fotorealistici dimostrativi nella UI reale. Non mostrare informazioni personali non necessarie.

## 7. Architettura delle schermate

| Superficie | Utente | Scopo |
|---|---|---|
| Avvio e identità | Operatore/tecnico | Preparare chiave e sessione |
| Dashboard tecnico | Tecnico autorizzato | Identificare macchina, stato, sessioni e contatti consentiti |
| Workspace remoto | Tecnico | Vedere schermo e lavorare nei limiti dei permessi |
| Finestra operatore | Operatore in macchina | QR, accettazione, gestione permessi, disconnessione |
| Console HTTPS | Gestore | Salute, macchine, tecnici, richieste, revoche, sessioni, registro consentito |
| Telefono | Utente autorizzato | Collegare fotocamera e gestirla |
| Storico, file, chat, report | Tecnico/ruoli abilitati | Funzioni sessione o post-sessione effettivamente presenti |

Mappare queste superfici alle finestre vere di TERS; non creare schermate in più se non previste. Le dimensioni suggerite si adattano al toolkit Rust e alla reale architettura.

### 7.1 Avvio / onboarding chiave
- Titolo TERS, identificativo ruolo e macchina se noto. Logo contenuto.
- Area principale con Key e stato della chiave hardware realmente rilevata: Not connected, Detected, Verified, Invalid/Revoked, o stato equivalente.
- Spiegazione breve dell'azione richiesta, retry/refresh solo se supportato, errore leggibile.
- Non usare il solo Connected per indicare validazione della chiave. Non abilitare connessione se condizioni reali non soddisfatte.
- Distinguere client key e technician key secondo UI pertinente senza esporre materiale segreto.
- Non usare mock machine fittizie.

### 7.2 Dashboard tecnico

**Composizione desktop (concept a 1440–1920 px):**
- Title bar 48–56 h.
- Sidebar sinistra circa 216.
- Content fluido, padding 24.
- Toolbar top: Machines, search se presente, filtro reale, eventuale nuova richiesta.
- Elenco macchine/sessioni secondo navigazione reale. Pannello dettaglio della selezione a destra, 320–360, collassabile o spostato se finestra stretta.

**Sidebar proposta:** Home, Machines, Sessions, History; altri moduli solo se esistenti. Evitare duplicazione se prodotto usa finestre dedicate.

**Tabella:** Machine name/ID, Site (se presente), Availability/Connection, Technician/Current access (se disponibile), Last session o timestamp. Online non deve suggerire una porta in ascolto: indicare disponibilità riportata dal centralino nello stato effettivo. Non presentare indirizzi IP/dettagli di rete se non già previsti e necessari.

**Dettaglio:** macchina, sito, stato, piattaforma/dati autorizzati, azioni. Prima di richiesta accettata: Operator approval required o equivalente. Non visualizzare Consent granted prima di Accept della specifica richiesta; consenso precedente non è autorizzazione permanente.

**Primary:** Request support session se il flusso supporta richiesta; feedback Requested/Awaiting operator. Sessione attiva soltanto completate le prove richieste. Se avvio basato su codice/QR, mantenere meccanismo e presentarlo come campo/scansione prevista, non inventare scoperta macchina.

### 7.3 Workspace di assistenza remota

Schermata di massima priorità. Viewport remoto occupa maggior parte finestra, senza elementi decorativi e senza controllo macchina incorporato da TERS.

**Ordine visuale:**
1. Titolo TERS / Remote assistance con macchina e sessione.
2. Session strip persistente: macchina, stato sessione, consenso, permesso di controllo, durata, indicatori connessione effettivi; End session a destra.
3. Toolbar locale: View/fit/expand, Control o Request control, Files, Chat, Phone/Camera se supportato, Full screen. Separare esplicitamente toolbar TERS da HMI remoto.
4. Viewport schermo remoto con canvas neutro e frame corretto; letterboxing quando necessario, proporzioni preservate.
5. Pannello laterale 300–360 px collapsible: tecnici, chat, transfer e/o video, usando tab/pannelli secondo struttura reale.

**Viewport**
- Nessuna cornice/overlay decorativo che riduca vista o copra barre endpoint.
- Adattata, dimensione reale, fullscreen solo se implementate: mostrare modalità attiva. Monitor multipli: selettore reale se supportato.
- Preservare mapping mouse/touch, DPI, coordinate, input e prestazioni pipeline; non cambiare encoding/frame capture per redesign.
- Senza frame: attesa/disconnessione; frame obsoleto segnalato e input bloccato.
- HMI delle immagini è esempio fittizio di schermo condiviso. Non riprodurlo come azione TERS, né aggiungere PLC, assi, spindle o emergency stop.

**Mouse e tastiera**
- Default Off / View only, Eye e label visibile.
- Request: pulsante, Awaiting operator, nessuna trasmissione input.
- Granted: permesso concesso da conferma reale, distinto da titolarità controllo attivo.
- Controller: solo tecnico che detiene realmente il controllo esclusivo secondo logica.
- Denied/Revoked: immediata transizione al corretto stato e blocco comandi; niente optimistic UI o badge positivo.
- Fino a dieci tecnici: renderizzare elenco 1–10, con ruoli, conteggio, ingresso/uscita e controller certo. Mai due indicatori controller contemporanei. Se permesso concesso ma controllo a un altro, Viewer/Waiting for control secondo modello reale.
- Indicare modalità inoltro tastiera; gestire shortcut locali/remoti senza alterare regole.

**End session**
- Pulsante rosso, testo End session o equivalente localizzato; sempre chiaramente accessibile.
- Non rappresentarlo come E-stop. In richiesta/rifiuto usare Decline/Cancel, non Power ambiguo.
- Key unplug/revoca/timeout: riflettere interruzione reale; input e contenuti secondo lifecycle esistente.

### 7.4 Collaborazione tra tecnici

Pannello Technicians (n/10) se limite reale è dieci. Riga con avatar/Person, nome, presenza/ruolo, badge Viewer o Controller. Utente corrente '(you)' localizzato. Mostrare richiesta/passaggio controllo solo se in codice. Non aggiungere chat privata, espulsione, invito o takeover non autorizzati.

Se molti tecnici connessi a macchine diverse, non aggregare stream in unico viewport. Eventuale console/lista isola ogni sessione da altre con nome macchina/session ID. Nessuna condivisione input/file trasversale alle sessioni.

### 7.5 Chat, traduzione e allegati

**Pannello chat**
- Header Chat con non letti se presente.
- Messaggi ordinati per autore con nome, timestamp, contenuto, stato/livello consentito. Bubble incoming neutra, outgoing neutra con accento discreto, non lime pieno per messaggi lunghi.
- Compose in basso con Type a message…, Send, Clip quando supportati e attivi. Enter/Shift+Enter solo secondo comportamento definito.
- Scroll automatico condizionale; se utente legge sopra, indicare nuovi messaggi senza trascinarlo in fondo.

**Traduzione locale**
- Non introdurre servizi esterni; rispettare traduzione locale nelle 15 lingue dichiarate.
- Lingua origine/destinazione quando utile, label Translated e accesso originale se supportato. Non spacciare traduzione incerta per originale.
- Lingua sistema, lingua chat e traduzione sono concetti distinti. Se modello/lingua indisponibili, stato reale.
- Non esporre chat a console centrale o registri non autorizzati.

### 7.6 Trasferimento file

Files/Transfer con tab/lista di stato e cronologia consentita. File icon, nome consentito, dimensione, direzione send/receive, progress, esito e Cancel/Retry ove supportati. Separare richiesta permesso dal trasferimento vero. Se file transfer Off, File transfer not allowed e azione disabilitata; nessun invio via chat come fallback non autorizzato.

Niente apertura/esecuzione automatica non prevista. Conservare validazione, percorsi, limiti, conferme, cancellazione e integrità del prodotto. Se connessione termina durante trasferimento, esito incompleto/annullato secondo dati reali. Nomi file non riportati automaticamente alla console se non parte autorizzata dei metadati.

### 7.7 Video da telefono

All'interno workspace, pane Video/Phone con stato collegamento, preview, qualità se realmente disponibile, azioni presenti (Pause/Camera secondo significato reale). Disporre separatamente stream schermo e stream cellulare. Fotogramma fermo esplicitamente marcato. REC solo registrazione autorizzata effettivamente in corso, visibile al ruolo appropriato. Non introdurre cattura/registrazione senza meccanismo di consenso previsto.

### 7.8 Operatore sulla macchina

Priorità: semplicità, comprensibilità su schermi HMI, distanza di visione e touch. Finestra compatta, senza sidebar complessa, logo in alto, identità macchina e stato hardware evidenti.

**Non connesso / pronto**
- TERS / Operator, Machine ID leggibile con label che impedisca confusione fra macchine.
- Key status con icona/testo e dettaglio pertinente.
- Area QR/codice reale + istruzioni sintetiche. In mancanza di chiave verificata non mostrare falsa disponibilità.
- QR scaduto e rinnovo supportato: expired e Refresh appropriato.
- Nessun controllo remoto attivo.

**Richiesta ricevuta**
- Card prioritaria con identità tecnico autenticato (se disponibile), macchina, richiesta specifica e permessi che verrebbero concessi.
- Access request from technician; distinguere contatto da tecnico verificato in base ai dati reali.
- Requested access: Screen view, eventuali richieste separate (mouse & keyboard, files). Non preselezionare permessi superiori.
- Due pulsanti ampi Accept e Decline. Accept lime con testo grafite; Decline neutro o semantico corretto, non meno leggibile.
- Non auto-accettare, non mascherare o ridurre rifiuto, non utilizzare countdown ingannevoli.
- Nota breve sulle conseguenze operative: seguire istruzioni costruttore e concedere accesso soltanto quando appropriato. Non dichiarare macchinario sicuro.

**Durante sessione**
- Banner persistente: sessione connessa, tecnico, ruolo e permessi effettivi.
- Blocchi Screen view, Mouse & keyboard, File transfer e video/chat se pertinenti. On/Off, Requested/Granted, controlli modifica soltanto se supportati e attribuiti all'operatore.
- Revoca accesso/disconnessione sempre accessibili. Remove hardware key to disconnect secondo comportamento dichiarato, da verificare su Windows/hardware reale.
- Chiave rimossa: terminazione secondo sistema, feedback chiaro; non prolungare indicatore sessione attiva.
- Evitare pannelli di analisi troppo densi.

**Chiusura:** Declined, expired, ended, hardware key removed, error, technician disconnected; spiegazione dal motivo realmente noto. Ritorno a pronto/nuova richiesta solo se compatibile con flusso. Nessun dato sensibile residuo.

### 7.9 Console HTTPS

Ruolo gestore centralino. Coerente col desktop ma per metadati/amministrazione, non controllo remoto.

**Layout:** sidebar 224 px con Salute, Macchine, Tecnici, Sessioni, Richieste, Revoche, Registro, Esci. Label localizzate. Header TERS / Admin console, titolo vista, account/ruolo, eventuale filtro data/refresh. Security note 'Session content is not visible to the console' coerente con architettura dichiarata; Lock. Non comunicare E2E verificata se non da stato/contesto reale.

**Health:** metriche supportate di servizio, conteggio macchine/tecnici, sessioni attive, richieste; card con valori effettivi. Stato servizi, timestamp ultima rilevazione se disponibile. Se nulla disponibile, Unknown/Unavailable, non finti uptime. Grafici solo da dati reali e con label/unità; altrimenti lista.

**Machines:** elenco endpoint consentiti, ID, nome, stato servizio/availability, timestamp, sessione associata se disponibile. Dettaglio amministrativo, non viewport. Non includere screenshot/chat/file/video/clipboard. Solo azioni gestionali presenti con autorizzazione/conferma previste.

**Technicians:** nome/ID, ruolo, stato chiave, validità/revoca secondo modello. Dati necessari, non segreti. Flussi emetti/revoca chiave se implementati: destinatario e conseguenza, proteggere segreti e non mostrare chiavi complete nei log.

**Sessions:** ID, macchina, tecnico/i autorizzati, stato, inizio/durata e altri soli metadati consentiti. Filtri reali. Non aggiungere Join/View screen per gestore.

**Requests:** requested/pending/handled e dati permessi dal modello. Azioni specifiche che non confondano richieste amministrative con Accept dell'operatore.

**Revocations:** oggetto revocabile, stato, data/motivo se previsto. Pulsante per revoca secondo policy reale, conferma specifica, esito verificato. Non simulare revoca UI.

**Audit log:** timestamp, attore/ruolo, evento, oggetto e risultato soli se consentiti. Filtri disponibili. Non leggere né riportare schermo/chat/file cifrati. Stato integrità/cifratura in base al modello; non garantire caratteristiche non verificate.

**Esci:** area separata, logout secondo comportamento esistente, senza processare dati segreti lato UI.

### 7.10 Telefono / companion camera

Pagina responsive essenziale: video da telefono per mostrare la macchina al tecnico durante sessione autorizzata.

- Header logo TERS, macchina/sessione, stato reale Camera linked / Waiting / Disconnected.
- Preview centrale predominante, proporzioni preservate, portrait/landscape, ricalcolo safe area senza coprire controlli browser/preview.
- Barra inferiore fissa o ancorata alla safe area: Gira, Luce, Microfono, Chiudi, SVG 24 px e label o nome accessibile, target 44–48.
- Stato On/Off torcia e microfono esplicito; non apparentemente attivi se permessi rifiutati.
- Gira cambia camera se supportato. Luce disabled se torcia indisponibile. Mic rispetta permesso browser e canale effettivo. Chiudi termina solo collegamento video salvo diversa semantica reale dichiarata.
- Autorizzazione browser camera/mic: istruzione sintetica e permission denied; nessun avvio video di nascosto.
- Caricamento, attesa connessione e accesso scaduto con messaggi reali.
- Il telefono del concept è mockup, non UI da copiare; non rendere chrome iPhone/Android finto.
- Non caricare font, asset o script esterni non previsti. Risorse incorporate/locali secondo implementazione.

### 7.11 Storico, fine sessione e report PDF

- Storico tecnico: tabella sessioni consentite, durata e stato; dettaglio non accessibile a ruoli non abilitati.
- A fine sessione: riepilogo macchina, tecnico/i, orari/durata, stato finale dal modello; report opzionale se implementato.
- Report PDF: brand TERS, header discreto, testo grafite su bianco, lime solo per segni leggibili, identificativi consentiti, campo descrizione, azioni/esito e note se previsti. Stampa A4, numerazione pagine e margini adeguati. Non includere dati o contenuti cifrati non disponibili/consentiti; non inventare informazioni.
- Date/durate da dati effettivi, non dal tempo di caricamento. Report e archivio di sessione non diventano automaticamente visibili alla console.

## 8. Stati, consenso e semantica critica

Questa tabella è una mappa UX, non un nuovo protocollo. Collegare ogni stato alle verità del dominio esistente, rinominando/adattando etichette ai reali enum. In nessun caso inventare o trasformare uno stato per semplificare la UI.

| Situazione | Copy possibile | Visuale | Azioni/limitazioni |
|---|---|---|---|
| Chiave cliente assente | Hardware key not connected | Key neutro + testo | Non dichiarare pronta una sessione |
| Chiave verificata | Hardware key verified | Key + Check lime | Indicare solo ciò che è verificato |
| Tecnico autenticato | Technician verified | Persona + conferma | Non implica consenso operatore |
| QR/codice in attesa | Ready for connection | Qr + stato | Solo codice valido |
| Richiesta inviata | Awaiting operator approval | Clock ambra | Attesa, cancel secondo regole |
| Operatore accetta visione | Screen view granted | Eye + testo | Viewer; nessun input automatico |
| Controllo non autorizzato | Mouse & keyboard off | Cursor neutro/disabled | Bloccare input, richiesta se consentita |
| Controllo richiesto | Control requested | Clock ambra | Non inoltrare input |
| Controllo effettivo | Controller / Control active | Lime + label persistente | Solo titolare reale |
| Permesso negato o revocato | Control not granted / revoked | Neutro/rosso + testo | Viewer, input bloccato |
| File transfer off | File transfer not allowed | Folder neutro | Invio/ricezione disabilitati secondo regola |
| File in corso | Transferring… | Progress + stato | Non inventare percentuale |
| Telefonino collegato | Camera linked | Phone + stato | Audio/video secondo permessi |
| Video in pausa | Video paused | Pause + testo | Non farlo sembrare live |
| Sessione attiva | Connected / End-to-end encrypted (quando confermato) | Stato con label | Contenuti solo agli endpoint autorizzati |
| Degrado/attesa rete | Reconnecting / Connection interrupted | Warning + testo | Non mantenere input se non consentito/valido |
| Rimozione chiave | Hardware key removed | Alert + motivo | Riflettere fine sessione secondo sistema |
| Sessione chiusa | Session ended | Neutro + riepilogo | Stop input/stream/permessi secondo lifecycle |
| Revoca identità | Key revoked | Danger + testo | UI non presenta uso consentito |
| Errore | Connection failed / motivo effettivo | Alert + testo | Retry solo se autorizzato |

### Invarianti da preservare
- Apertura sessione dichiarata solo con tre condizioni: chiave hardware cliente nella macchina, chiave tecnico, Accept dell'operatore. Mantenere logica effettiva, non riprodurla tramite soli stati grafici.
- PC di macchina non resta in ascolto; non introdurre suggerimenti o accesso non presidiato o descrivere un server in ingresso sempre disponibile.
- Centralino non legge schermo/chat/file: console limitata ai metadati autorizzati.
- Rimozione chiave cliente chiude sessione secondo comportamento dichiarato. Testare con hardware reale; redesign non è verifica tecnica.
- Mouse, tastiera e file sono permessi separati, non implicitamente concessi con visione.
- Massimo dieci tecnici per macchina secondo requisito dichiarato, un solo proprietario del controllo in un momento; supportare scale e casi distinti realmente previsti.
- Evitare conferme che ostacolino revoca, logout, rifiuto o disconnessione urgente. Non indebolire controlli lato endpoint o server.
- Immagini concept non sono prova di sicurezza; badge riflettono stato già verificato.

## 9. UX trasversale, accessibilità, localizzazione e responsiveness

### 9.1 Tastiera e focus
- Tab order coerente, focus riconoscibile e mai intrappolato ingiustificatamente.
- Controlli semantici, nome accessibile, stato e ruolo esposti da toolkit/HTML.
- Enter/Space attivano controlli focalizzati secondo convenzione; Escape chiude overlay/annulla dove appropriato. Verificare conflitto tra azioni locali e inoltro tastiera all'endpoint.
- Non richiedere mouse per navigare, confermare o rifiutare.
- Evitare focus iniziale su azione distruttiva o su Accept se causa accettazione involontaria.

### 9.2 DPI, adattabilità, display e touch
- Unità logiche, scaling nativo, misure calcolate; non coordinate assolute di concept.
- Desktop largo: due/tre colonne solo quando utili. Finestra stretta: sidebar collassa, dettaglio apre in pane/modal, toolbar prioritizza azioni essenziali senza nascondere End session o stati permessi.
- Scroll solo aree necessarie, stato sessione critico persistente/sticky.
- Su HMI industriale testare leggibilità, target ampi, focus/contrasto su display e DPI reali. Non presumere touchscreen.
- Telefono: viewport dinamico, safe areas, orientamento, pulsanti raggiungibili, preview video non deformato.
- Web console: media query ragionevoli, tabelle contenute o scorrimento orizzontale evidente; evitare overflow intera pagina.

### 9.3 Localizzazione
- Tutte label/copy dal sistema i18n del progetto, inclusi tooltip, errori, stati permessi, unità, pluralizzazione e contatori.
- Progetto dichiara traduzione chat locale in 15 lingue: verificare quali lingue UI presenti e non trasformare questa dichiarazione in numero inventato di localizzazioni UI.
- Testare testi lunghi (tedesco o equivalenti fra lingue implementate), CJK se supportato, alfabeti cirillici, spaziature, wrapping e fallback. Non concatenare frasi tradotte da frammenti.
- TERS non si traduce. Descrizione e nomi menu localizzati in base a lingua prodotto.
- Date, ore, separatori, numeri e durate seguono locale; ID e fingerprint non cambiano formato tecnico.
- Frecce di navigazione adattabili a RTL; icone tecniche Key/Lock/Camera non si specchiano senza motivo.

### 9.4 Movimento e feedback
- Transizioni funzionali brevi 120–180 ms, hover 100–140 ms; niente animazioni flamboyant, pulsazioni permanenti del lime, glass effects o zoom pannelli.
- Preferire reduced motion e nessuna animazione che ostacoli controllo o saturi CPU/GPU.
- Video/frame capture non devono soffrire per redesign; evitare ombre pesanti, redraw e texture inutili, soprattutto su PC industriali.
- Cambiamento permesso/disconnessione riflesso subito dallo stato, non ritardato da animazioni.
- Feedback audio, se non già presente, fuori scope; nessuna notifica sonora nuova o musica.

### 9.5 Dati e privacy nell'interfaccia
- Solo dati autorizzati; identità, nome macchina e contesto necessari.
- Non includere token o codice QR reale in log/screenshot di test.
- Non creare telemetria, registrazioni o servizi esterni per il redesign.
- Clipboard e file esclusivamente con permessi reali; non duplicare copy di segreti.
- Error string utente non rivela dettagli segreti; diagnostiche attraverso canali di progetto.
- Non interpretare la nuova identità come conformità normativa o attestazione della sicurezza industriale.

## 10. Riferimenti visivi ed eccezioni ai mockup

Rendering precedentemente realizzati:
- [TERS: supporto remoto industriale.png](https://chatgpt.com/library?file_id=libfile_46bcbb131bec8191a0fd4e77262c22bf&account_id=personal) — dashboard tecnico e workspace remoto.
- [TERS _ Operatore, console e mobile.png](https://chatgpt.com/library?file_id=libfile_4f637d41b8e48191b95f2a401d1a8384&account_id=personal) — finestra operatore, console e telefono.
- La tavola delle icone in formato PNG e SVG è inclusa nel pacchetto.

I due rendering UI sono riferimenti concettuali disponibili nella Library del proprietario, non file inclusi materialmente nel pacchetto; allegarli separatamente all'AI se necessario. Nomi, macchine e dati in essi mostrati sono fittizi. Il QR raffigurato non è una credenziale reale.

**Correzioni obbligatorie rispetto ai concept:**
1. Nella dashboard non mostrare Consent granted prima della specifica richiesta accettata.
2. In modalità read-only il tecnico non deve apparire Controller; mostrare Viewer e lo stato reale del controllo.
3. Non usare l'HMI di esempio come shell di funzioni industriali interne TERS.
4. Non riprodurre chat o video nella console. Il centralino mostra solo metadati.
5. Nomi, ruoli e numeri dei concept sono dati di esempio: leggere dati reali.
6. Usare master SVG originali e icone fornite; i rendering non sono sorgenti di asset tecnicamente esatti.

## 11. Piano di implementazione nel repository

### 11.1 Inventario noto (da verificare sul checkout attuale)

| Percorso fornito | Stato noto | Intervento |
|---|---|---|
| /agent/repos/TERS/crates/ui-common/src/art.rs | Icon rendering con enum Icon 29 voci e 6 simboli illustrativi/progress | Centralizzare grafica TERS, mantenere API e nomi esistenti ove compatibili |
| /agent/repos/TERS/crates/phone/web/telefono.html | 4 SVG inline, logo riquadro TERS | Sostituire asset con TERS, token CSS e layout mobile, preservare JS/flussi camera |
| /agent/repos/TERS/crates/server/src/console.rs | Menu con caratteri Unicode | SVG TERS + label, tema condiviso, mantenere rendering/escape/permessi |
| Altri crate/finestre/routing | Non inventariati in questa specifica | Scoprire mediante ricerca, ispezionare componenti e rendere coerente interfaccia reale |

Non presumere che questi siano gli unici file interessati. Cercare TERS, colori hard-coded, icone, font, popup, title, about, package resources, assembly/executable metadata, collegamenti e documentazione. Distinguere stringhe pubbliche da identificatori compatibili. Il rebranding di protocollo/installazione richiede analisi a parte.

### 11.2 Implementazione token

Usare un'unica sorgente dei ruoli semantici: token allegati come specifica concreta. Adattare al sistema di tema già presente; se non esiste, proporre modulo condiviso nel crate appropriato. Evitare duplicazione di costanti per ogni finestra. Separare tavolozza dai colori semantici; API o struct Theme con accesso chiaro per componenti e stati. Modalità scura proposta come default se compatibile; mantenere preferenze persistite esistenti. Se tema chiaro non ancora esiste, analizzare ambito e implementarlo senza compromettere funzionalità; non creare toggle finto.

Per console e pagina web, esportare o replicare in modo verificato i token come CSS custom properties locali (es. --ters-bg-canvas, --ters-text-primary, --ters-accent-fg). Non introdurre framework CSS o librerie di icone non necessari; nessun HTTP fetch verso CDN.

### 11.3 Integrazione SVG nel desktop Rust

Prima leggere toolkit effettivo e attuali firme di art.rs. Scelte implementative possibili, in ordine da valutare:

- Conservare disegno nativo e trasporre geometrie SVG nei path/painter del toolkit; mantenere mapping e dinamiche.
- Se toolkit supporta SVG in modo affidabile, caricare/incorporare un set locale con caching per dimensione, DPI, tema e stato; non decodificare SVG ad ogni frame.
- Se serve rasterizzare SVG, usare renderer compatibile già presente o valutare dipendenza minimamente invasiva, documentandola e chiedendo approvazione se cambia packaging, licenze o build.
- Preservare person/vault/machine/check_badge/signal/ring, soprattutto signal/ring dinamici.
- Non sostituire le 29 funzioni con 29 stringhe emoji o glifi dipendenti dal font.
- Per mono usare tint dinamico dopo avere verificato currentColor: renderer desktop potrebbe non interpretare CSS inherited. In quel caso risolvere i colori in modo deterministico a build time o nel painter.

Asset: cartelle dark/light/mono e manifest. Nuove risorse incluse con meccanismo già usato per packaging (include_str!/include_bytes! o equivalente soltanto dove appropriato). Curare memoria, cache e rilascio risorse; niente creazione continua di texture. Non produrre regressioni prestazionali sui PC industriali.

### 11.4 Telefono e console
- telefono.html: sostituire quattro SVG e marca. Non alterare signaling, permessi media, pairing/link, cifratura, scadenze o handling video. Usare semantic button/html, aria-label e focus-visible.
- console.rs: sostituire caratteri menu con SVG noti/statici incorporati, attraverso helper coerenti con template. Non interpolare input non affidabile nei markup, SVG, classi o stili. Conservare escaping e access control reali.
- CSS: token semantici locali, layout responsive, nessuna risorsa remota inutile. Mantenere CSP e policy; non indebolirle per gli asset.
- Non dare alla console accesso ai contenuti perché mockup mostra viewport: operatore/tecnico e console sono superfici separate.

### 11.5 Fasi operative
1. Audit repository e test baseline: screenshot/layout attuali, mappa UI, test esistenti e versioni framework.
2. Brand assets e sostituzione stringhe visibili: lockup, product labels, app/about, metadata, senza modifiche incompatibili.
3. Token e primitive: palette, font, scale, spacing, button, field, badges, cards, tables, focus, dialog.
4. Icone e simboli: mapping 47, varianti, cache, artefatti Windows se previsti.
5. Dashboard e workspace tecnico, inclusa verifica read-only/Controller e input.
6. Finestra operatore, consent e stati chiave; accessibilità HMI.
7. Console HTTPS e telefono; isolare funzioni e permessi.
8. Schermate residue: onboarding, richieste, file, chat, video, storico, errori, report, impostazioni reali.
9. Verifica tema chiaro/scuro, ridimensionamento, localizzazione, precisione dei token e UI tests.
10. Build/test, revisione diff, screenshots, istruzioni rollback e report.

Preferire commit piccoli, revisionabili e coerenti. Nessuna operazione distruttiva. Applicare formattazione/lint progetto (cargo fmt, cargo check, cargo clippy e cargo test secondo workspace/toolchain effettivi), senza ignorare errori e senza alterare lockfile o dipendenze in modo ingiustificato. Non dichiarare successo se build non eseguito o fallisce.

### 11.6 Confini di scope
- Non ricreare una UI concorrente.
- Non cambiare architettura Rust, protocollo, crittografia, server, autorizzazioni o PLC.
- Non assumere nome commerciale definitivamente registrato o domain configurato.
- Non creare codice fittizio per funzioni mancanti; proporre lavoro separato.
- Non eliminare icone definite ma inutilizzate solo per redesign, salvo analisi/approvazione.
- Non pubblicare né modificare licenza, titolarità, copyright o condizioni commerciali.

## 12. Matrice di verifiche e Definition of Done

### Controllo visivo
- [ ] Master TERS usato senza deformazioni; no logo TERS visibile dove cambio autorizzato.
- [ ] Palette uniforme grafite/lime, contrasto corretto e colori semantici distinti.
- [ ] Token centralizzati; rimosse duplicazioni ingiustificate di palette e spacing.
- [ ] Tutti 29 nomi Icon associati; 6 simboli conformi; 4 SVG phone; 8 SVG console.
- [ ] Varianti dark/light/mono testate; nessun SVG mancante o glifo illeggibile.
- [ ] Layout con allineamento, gerarchia, griglia, typography, focus e spacing coerenti.
- [ ] Nessun testo sovrapposto, overflow, badge fuori card o pulsante tagliato.
- [ ] Viewport remoto conserva rapporto, mapping input e performance.
- [ ] Empty/loading/error/disabled riconoscibili e onesti.
- [ ] 100%, 125%, 150%, 175%, 200% DPI verificati secondo ambiente disponibile.

### Controllo flussi e sicurezza
- [ ] Nessuna sessione mostrata attiva/controllabile senza requisiti reali.
- [ ] Richiesta senza Accept → pending. Rifiuto → nessun input o permesso indebito.
- [ ] View-only → Viewer, non Controller. Mouse/tastiera/file bloccati se permesso assente.
- [ ] Passaggio controllo → un solo Controller; eventi concorrenti derivano dal modello reale.
- [ ] Rimozione chiave, revoca e disconnessione → stato termina correttamente e input disabilitato secondo logica.
- [ ] Console non ottiene contenuti schermo/chat/file/video.
- [ ] QR soltanto quando autorizzato; nessun QR/codice mockup usato in produzione.
- [ ] Phone: permessi media negati, cambio camera, torcia non supportata, audio off, fine sessione.
- [ ] Nessuna nuova capacità diretta PLC, assi, ripari o arresti d'emergenza.
- [ ] Non modificati protocolli/prefissi o dati persistiti senza approvazione.

### Controllo implementativo
- [ ] Build/test/lint eseguiti e log essenziale disponibile; limiti esplicitati.
- [ ] Test GUI su Windows e hardware reali previsti; se ambiente non disponibile dichiarare "non testato".
- [ ] Test risoluzioni/finestre strette e scenario sessione multipla, inclusi fino a 10 tecnici sulla macchina e fino a 100 macchine se supportato dal modello.
- [ ] Test localizzazioni effettive e testo lungo; navigazione tastiera, screen reader/semantic access dove disponibile, reduced motion.
- [ ] Caricamento asset locale funzionante offline; nessuna dipendenza da CDN o font remoti.
- [ ] Prestazioni: confrontare baseline realistiche (render, frame, CPU/GPU/RAM) e correggere regressioni significative.
- [ ] Compatibilità build/package esistente, preferenze, autenticazione, protocolli e log.
- [ ] Nessuna evidenza di segreti nei test e screenshot.

### Consegna attesa dall'AI implementatrice

- Elenco modifiche e files/percorsi.
- Motivazione scelte e divergenze dal rendering.
- Screenshot reali (non generati) per dashboard, operatore pending/active, sessione viewer/controller, console e telefono, nei temi disponibili.
- Test effettivamente eseguiti, ambienti non disponibili e problemi aperti.
- Riferimenti ai token e master asset preservati.
- Lista funzionalità mancanti/non implementate che richiedono decisione, senza presentarle come funzionanti.
- Istruzioni per riprodurre build/test e rollback se necessario.

## 13. Prompt operativo finale (da consegnare insieme al documento)

Agisci come senior product designer, frontend engineer e Rust developer incaricato del rebranding di TERS in TERS. Usa questa specifica, il design_tokens.json, il logo e la famiglia completa delle icone come fonte di verità visiva. Ispeziona prima il repository reale e le sue istruzioni, identificando tutti i componenti condivisi, le finestre, il sistema dei permessi, la pagina telefono e la console. Applica la nuova identità coerentemente su tutto il prodotto esistente, progettando ogni schermata in base ai dati e alle funzioni che il codice supporta. Non creare mockup funzionali falsi e non alterare sicurezza, cifratura, autenticazione, protocolli, hardware key, consenso operatore, privilegi, formati o log. Rendi i permessi sempre comprensibili e vincolati allo stato effettivo. Mantieni la performance sulle macchine industriali, usa risorse locali, componenti riutilizzabili e token semantici. Implementa per fasi, esegui le verifiche tecniche e visive, correggi problemi e consegna le modifiche con screenshot reali e report. Se un aspetto richiede un cambiamento funzionale, una nuova dipendenza o una migrazione rischiosa, fermati e richiedi decisione; non fare assunzioni nascoste.

**Esito atteso:** un prodotto TERS visivamente uniforme, moderno, riconoscibile, professionale e utilizzabile realmente, non soltanto riproduzione estetica di un rendering.

---
Fine della specifica.
