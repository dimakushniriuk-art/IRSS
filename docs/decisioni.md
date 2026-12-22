# IRSS: registro delle decisioni (passo 1)

Decisioni prese il 21 dicembre 2026. Dalla domanda 5 in poi Dima ha accettato le proposte consigliate «per adesso»: si possono rivedere. Le domande sono in [passo-01-decisioni.md](passo-01-decisioni.md).

| # | Tema | Decisione | Stato |
|---|---|---|---|
| 1 | Titolare | Dima Kushniriuk, persona fisica | Deciso |
| 2 | Uso | Prima per assistere i propri clienti, poi vendita; sviluppo conforme CRA da subito | Deciso |
| 3 | Rapporto con MEI | Progetto personale. Dopo la presentazione MEI potrà ricevere una licenza d'uso e modifica; l'originale resta di Dima. Sviluppo fuori orario e strumenti MEI | Deciso; rileggere il contratto di lavoro |
| 4 | Classe CRA | Si progetta come Classe I | Deciso; conferma legale prima della vendita |
| 5 | Livello IEC 62443 | SL 3 per autenticazione, canale e controllo remoto; SL 2 per il resto | Provvisorio, da confermare al passo 2 |
| 6 | Ente di certificazione | Chiedere due preventivi già ora | Da fare |
| 7 | Clean room | Chi scrive IRSS non legge codice AGPL; si studiano solo documenti, RFC e API | Provvisorio |
| 8 | Registro clean room | `docs/clean-room.md` nel repository | Attivo |
| 9 | Chi sviluppa | Dima con l'aiuto di Claude | Provvisorio |
| 10 | Revisione del codice | Revisione automatica + revisione indipendente esterna prima della certificazione | Aperto: serve un secondo revisore umano |
| 11 | Custodia CA offline | Cerimonia a due persone, chiave radice in cassaforte | Aperto: seconda persona da scegliere |
| 12 | Server e relay | VPS in UE (es. Hetzner o OVH) per la fase 0, dati solo in UE | Provvisorio |
| 13 | Dominio | Da registrare | Aperto |
| 14 | Chiavi hardware | YubiKey 5 (PIV) per le macchine; YubiKey 5 o Security Key per i tecnici, 2 per tecnico | Provvisorio |
| 15 | Registrazione video (v2) | Opzionale con consenso nella finestra «Accetta» | Provvisorio |
| 16 | GDPR | Valutazione d'impatto a carico di chi usa IRSS come titolare del trattamento; IRSS fornisce il modello | Provvisorio |
| 17 | DeepL | No nella prima versione | Deciso |
| 18 | Chiavi per le prove | Fase 0: due chiavette USB normali che simulano le chiavi hardware (backend `sim-usb`, solo sviluppo, mai nei rilasci). Le YubiKey vere servono prima di chiudere il passo 6 (chiave del cliente) | Deciso per la fase 0 |
| 19 | PC di prova | Windows 10 e Windows 11 (cliente e tecnico), Mac disponibile per sviluppo | Deciso |
| 20 | Programma QR in Python | Da caricare nel progetto solo come riferimento | Aperto |

## Nota sulla simulazione con chiavette USB

Una chiavetta USB normale si copia: la chiave privata è un file. Serve solo a sviluppare il protocollo, le finestre e il flusso di sessione senza comprare hardware. Regole:

- tutto il codice delle chiavi passa da un'interfaccia comune (`HwKey`) con due implementazioni: `piv` (YubiKey reale) e `sim-usb` (simulazione);
- `sim-usb` è attivabile solo con una feature di compilazione di sviluppo; la CI verifica che i binari di rilascio non la contengano;
- i certificati emessi per chiavi simulate sono firmati da una CA di sviluppo separata, che i software di produzione rifiutano;
- presenza della chiave simulata = chiavetta montata e file presente; la firma della sfida ogni 500 ms si prova comunque.

## Decisioni tecniche della fase 0

| Data | Decisione | Perché |
|---|---|---|
| 2026-12-21 | Firme ECDSA P-256 su SHA-256 di `dominio || 0 || messaggio`, firmate come hash (prehash) | Compatibile con le YubiKey PIV, che firmano hash; il dominio impedisce di riusare una firma in un altro contesto |
| 2026-12-21 | Si accettano solo firme low-S | Evita la malleabilità delle firme ECDSA |
| 2026-12-21 | Formati CBOR `[corpo, firma]` con i byte esatti firmati | La verifica non dipende da una nuova serializzazione |
| 2026-12-21 | Ambiente Dev/Prod scritto nei certificati e nella radice | Una CA di sviluppo non può autorizzare nulla in produzione |
| 2026-12-21 | Elenco di revoca valido 7 giorni | Senza elenco fresco le sessioni non partono; 7 giorni per lo sviluppo, da accorciare in produzione |
| 2026-12-21 | QR: validità massima 10 minuti, tolleranza orologio 2 minuti, numero casuale registrato solo se tutto il resto è valido | Un QR rifiutato non consuma il numero; orologi delle macchine spesso imprecisi |
| 2026-12-21 | Codice testo `IRSS1-` in base32, QR in base45 | Il prefisso rende riconoscibile il codice; base45 è il modo più compatto per i QR |
| 2026-12-21 | `compile_error!` se `sim-usb` è attiva in rilascio, più controllo in CI | Doppia barriera contro chiavi simulate nel prodotto |
| 2026-12-21 | La CA di produzione non si può creare con `ca-tool` | Richiede hardware e cerimonia a due persone (passo 4) |
| 2026-12-21 | Login del tecnico = firma di una sfida casuale monouso valida 60 s | Stesso schema di FIDO2; impedisce il riuso di un login intercettato |
| 2026-12-21 | Clienti abilitati scritti nel certificato del tecnico (firmato dalla CA) | Il centralino non può abilitare da solo un tecnico per un nuovo cliente |
| 2026-12-21 | Revoca del tecnico ricontrollata a ogni azione, non solo al login | Una revoca deve valere subito |
| 2026-12-21 | «Accetta» firmata dalla chiave del cliente; profilo concesso ⊆ profilo richiesto | Il centralino non può inventare un consenso né allargare i permessi |
| 2026-12-21 | Richiesta valida 5 minuti sul server, risposta entro 2 minuti | Dal documento di progetto |
| 2026-12-21 | Certificato tecnico valido 90 giorni per default, macchina 365 | Tecnici ruotano più spesso; valori da rivedere nell'analisi dei rischi |
| 2026-12-21 | Relay QUIC con ALPN `irss-relay/1` e certificato del relay fissato nei client | Nessuna dipendenza da CA pubbliche; il client parla solo con il relay atteso |
| 2026-12-21 | TLS 1.3 interno con certificati temporanei; identità provata dalla firma hardware sull'exporter TLS (etichetta `EXPORTER-IRSS-channel-binding`, contesto = ID sessione) | Le chiavi hardware sanno solo firmare: il legame all'exporter rende inutile un intermediario, perché avrebbe due exporter diversi |
| 2026-12-21 | La firma di legame include il ruolo; si rifiuta un altro capo con lo stesso ruolo | Impedisce di rimandare indietro la firma dell'altro (riflessione) |
| 2026-12-21 | Il capo atteso è fissato dalla richiesta accettata (nome tecnico / ID macchina) | Un altro tecnico valido non può prendere il posto di quello accettato |
| 2026-12-21 | Battito 1 s, chiusura dopo 3 s di silenzio, controllo chiave ogni 500 ms | Rilevare in fretta guasti e rimozione della chiave (obiettivo < 1 s) |
| 2026-12-21 | Provider TLS `ring` invece di `aws-lc-rs` | Licenze Apache-2.0/ISC e compilazione Windows senza strumenti esterni. Limite: niente scambio di chiavi post-quantistico; da rivalutare prima di chiudere il passo 8 |
| 2026-12-21 | Il relay chiude in modo ordinato e aspetta 200 ms prima di chiudere le connessioni | Senza, l'ultimo messaggio («chiave rimossa») poteva andare perso |
| 2026-12-21 | API del centralino sullo stesso collegamento QUIC del relay (prefisso `IRSS` + versione + tipo) invece di un server HTTP separato | Un solo protocollo, una sola porta, meno codice e meno superficie d'attacco |
| 2026-12-21 | Fase 0 senza database: codici usati in un file scritto con fsync prima di accettare | Leggero e sufficiente per un centralino; un errore di scrittura rifiuta il codice invece di rischiare un riuso |
| 2026-12-21 | Registro eventi a catena di hash; il centralino non parte se è alterato e non apre sessioni se non può scriverlo | Ogni sessione deve lasciare traccia verificabile (IEC 62443, CRA) |
| 2026-12-21 | Anche la macchina fa login con sfida firmata e resta collegata in uscita | Il centralino sa che la chiave è presente; nessuna porta in ascolto sul PC del cliente |
| 2026-12-21 | Ingresso nel relay solo con il login dei due capi, entro 2 minuti dall'«Accetta», una volta per ruolo | Una sessione accettata non può essere riaperta o usata da altri |
| 2026-12-21 | Elenco di revoca ricaricato quando il file cambia | Una revoca vale senza riavviare il centralino |
| 2026-12-21 | Schermo in fase 0: riquadri 64×64 cambiati, compressi LZ4 senza perdita (`lz4_flex`, Rust puro) invece di VP8 subito | libvpx è codice C da compilare su Windows: prima si ottiene il controllo remoto funzionante e verificabile, poi si aggiunge VP8 per la banda |
| 2026-12-21 | Cattura con `xcap` (Apache-2.0) e input con `enigo` (MIT, usa SendInput) | API sicure: nessun `unsafe` nel codice IRSS; solo su Windows (dipendenze per `cfg(windows)`) |
| 2026-12-21 | Il canale impone le direzioni: schermo solo dalla macchina, input solo dal tecnico; un messaggio nella direzione sbagliata chiude la sessione | Un tecnico non può inviare immagini false alla macchina né la macchina comandare il tecnico |
| 2026-12-21 | Filtro dell'input sulla macchina (`InputGate`), non sul tecnico | Vale anche con un programma del tecnico modificato: senza «controllo» firmato dal cliente nessun evento passa |
| 2026-12-21 | Elenco chiuso di tasti, niente tasto Windows, testo senza caratteri di controllo, max 400 eventi/s, rilascio di tutti i tasti a fine sessione | Riduce i danni di un tecnico malevolo o di un errore e impedisce tasti «bloccati» |
| 2026-12-21 | Copia/Incolla dal tecnico inviati come tasti, mai il contenuto degli appunti | Gli appunti del tecnico non arrivano alla macchina: il trasferimento di dati passa solo dal profilo «file» (passo 10) |
| 2026-12-21 | Finestra del tecnico con egui/eframe (glow), senza i caratteri inclusi: si usa un carattere di sistema | I caratteri inclusi in egui hanno licenze OFL/UFL, fuori dall'elenco permesso |
| 2026-12-21 | File: blocchi da 256 KiB in ordine, SHA-256 del file intero verificato rileggendo il disco; nessun hash per blocco | Il canale TLS protegge già ogni blocco; la verifica finale dal disco copre anche ripresa ed errori di scrittura |
| 2026-12-21 | Ripresa con file parziale chiamato come lo SHA-256 del file; si tengono solo i blocchi interi | Lo stesso file riprende anche in una sessione successiva; un file diverso non può mescolarsi |
| 2026-12-21 | Nomi ricevuti ripuliti, mai sovrascrivere, avviso sugli eseguibili (senza bloccarli) | Evita scritture fuori cartella e trappole; nell'assistenza industriale servono anche aggiornamenti e programmi |
| 2026-12-21 | Il permesso «file» vale per entrambe le direzioni ed è controllato su entrambi i capi | Una sola regola chiara per il cliente; un capo modificato non basta ad aggirarla |
| 2026-12-21 | Solo il tecnico invia istruzioni critiche e testi di sicurezza; una alla volta, finché il cliente non conferma | Dal documento di progetto: il cliente deve confermare di aver capito prima di procedere |
| 2026-12-21 | Testi di sicurezza da catalogo con traduzioni fisse, mai tradotti in automatico | Una traduzione automatica sbagliata di un'istruzione di sicurezza può ferire qualcuno |
| 2026-12-21 | Chat libera (richiesta di Dima, stile TeamViewer): finestra interna all'applicazione (`egui::Window`) spostabile, ridimensionabile, riducibile e riapribile, uguale per tecnico e cliente (crate `ui-common`) | Una sola implementazione da verificare; resta sopra lo schermo remoto senza aprire finestre di sistema in più |
| 2026-12-21 | Nessun limite al numero di messaggi; testo massimo 10 000 caratteri per messaggio | Libertà d'uso; il limite per messaggio protegge memoria e canale da abusi |
| 2026-12-21 | Immagini incollate o trascinate viaggiano come file (stesso controllo SHA-256 e stesso permesso «file») e sono mostrate decodificate con il crate `image` (MIT/Apache-2.0) solo PNG/JPEG/GIF/BMP con limiti di dimensione | Nessun secondo canale per i dati: un solo punto di controllo; formati limitati riducono la superficie d'attacco del decodificatore |
| 2026-12-21 | La conferma del cliente resta obbligatoria solo per istruzioni critiche e testi di sicurezza | Requisito di sicurezza: la chat libera non deve indebolire la prova che il cliente ha capito un'istruzione pericolosa |
| 2026-12-21 | Finestra grafica anche sul PC del cliente; il terminale resta con `--senza-finestra` | Il cliente vede sempre che la sessione è attiva, chi è collegato, i permessi, e può terminare con un clic |
| 2026-12-21 | Ammessa la licenza BSL-1.0 (Boost) in `deny.toml` | Serve per `arboard` (appunti: Ctrl+C/Ctrl+V nella chat). È permissiva come MIT (approvata OSI, niente obblighi copyleft); restano vietate GPL/AGPL/LGPL/OFL |
| 2026-12-21 | Immagine a grandezza piena in una finestra interna, ridotta a 4096 px di lato al massimo | Le texture grafiche hanno limiti di dimensione; 4096 basta per leggere schermate e foto di targhe e quadri |
| 2026-12-21 | Traduzione con `candle` (Rust puro, MIT/Apache-2.0) invece di CTranslate2 (C++) | Niente codice C++ da compilare su Windows, niente `unsafe` nel nostro codice, una sola catena di compilazione |
| 2026-12-21 | Pesi dei modelli in float16 su disco, calcolo in float32; int8 rimandato | `candle` non ha int8 per Marian; float16 dimezza lo spazio; la velocità su CPU è da misurare (job CI) |
| 2026-12-21 | Vocabolario SentencePiece scritto da noi (Viterbi) e file `vocab.irss.json` preparato una volta dallo script | Il crate `tokenizers` 1.0 porta una dipendenza MPL-2.0 (non ammessa) e codice C++ opzionale |
| 2026-12-21 | Modelli con manifesto SHA-256 ricontrollato a ogni caricamento; revisione Hugging Face registrata nell'attribuzione | Un modello alterato può cambiare il senso delle istruzioni: va rifiutato. Il manifesto andrà firmato con la chiave IRSS (passo 12) |
| 2026-12-21 | Termini protetti sostituiti da segnaposto `ZQn` e controllati dopo la traduzione; se uno manca si traduce solo il testo libero e il risultato è «incerto» | Codici, valori e sigle sbagliati in un'istruzione possono causare danni: non devono mai passare dal modello |
| 2026-12-21 | Traduzione solo sul PC del tecnico; il cliente riceve originale + traduzione allegata | Il PC del cliente resta leggero (nessun modello); il cliente vede sempre anche l'originale |
| 2026-12-21 | Ogni capo invia la propria lingua all'inizio (`Hello`); il cliente accetta una traduzione solo se è nella sua lingua e solo dal tecnico | Regole semplici e verificabili; un capo modificato non può far mostrare traduzioni nella lingua sbagliata |
| 2026-12-21 | Se manca la coppia diretta si passa dall'inglese, segnalandolo | Meno modelli da installare (de↔fr ecc.); il passaggio è visibile a chi legge |
| 2026-12-21 | Lo script dei modelli usa solo pesi `safetensors` (revisione principale o conversione automatica di Hugging Face), mai file pickle di PyTorch; niente PyTorch | Un file pickle può eseguire codice quando viene aperto; safetensors contiene solo numeri |
| 2026-12-21 | Registro di sessione scritto da **entrambi** i capi, firmato con la loro chiave e cifrato per una chiave dei registri offline | Il centralino non è fidato per i contenuti: conserva e testimonia (SHA-256 nel suo registro a catena) ma non può leggere né falsificare |
| 2026-12-21 | Nel registro di sessione niente testo della chat, solo il numero di messaggi; sì istruzioni critiche, testi di sicurezza e conferme | Privacy dell'operatore; le istruzioni critiche servono come prova in caso di incidente |
| 2026-12-21 | Cifratura dei registri: ECDH P-256 con chiave usa-e-getta, HKDF-SHA256, AES-256-GCM (crate RustCrypto, MIT/Apache) | Stessa curva delle chiavi hardware; algoritmi standard; nessun codice crittografico scritto da noi |
| 2026-12-21 | Chiave degli aggiornamenti separata dalla CA, manifesto con scadenza (max 90 giorni) e versione più alta ricordata | Il furto di una chiave non dà l'altra; niente downgrade verso versioni vulnerabili; niente blocco degli aggiornamenti con manifesti vecchi |
| 2026-12-21 | Installazione in `versioni/<versione>/` con puntatore `attiva.txt` cambiato per ultimo, in modo atomico | Un aggiornamento interrotto non lascia il programma rotto; si può tornare indietro a mano se serve |
| 2026-12-21 | Provvisoria: nessun servizio Windows a riposo; il programma del cliente gira solo quando l'operatore lo avvia; niente servizio SYSTEM in V1 | Meno superficie d'attacco e niente privilegi alti; limite accettato: il tecnico non vede le finestre UAC né la schermata di accesso (le gestisce l'operatore) |
| 2026-12-21 | Firma del codice Windows: **«Aspettare»** (scelta di Dima). Prove e pilota con programmi non firmati; certificato Certum o SSL.com prima della vendita, Azure Artifact Signing se nasce una società | Per le prove la firma non serve; si rimanda la spesa (139–209 €/anno). Dal 2024 un certificato EV non evita più SmartScreen, quindi non conviene pagarlo di più |
| 2026-12-21 | Prove di robustezza con `proptest` (MIT/Apache) in un crate di sole prove, nella CI normale; fuzzing guidato dalla copertura (cargo-fuzz) rimandato a una macchina dedicata | proptest gira in Rust stabile su Linux e Windows senza strumenti in più; cargo-fuzz richiede il compilatore nightly |
| 2026-12-21 | Massimo 10 000 sfide di login aperte sul centralino; oltre risponde «occupato» | Le sfide si chiedono senza autenticazione: senza limite una raffica consumava memoria per 60 secondi |
| 2026-12-21 | Video VP8 con i crate `vp8-encoder`/`vp8-decoder` 0.1.3 (Rust puro, MIT/Apache-2.0 + BSD-3 della RFC 6386), versione fissata con `=` | Niente libvpx in C da compilare su Windows; provenienza dichiarata (RFC 6386, nessun codice GPL); l'encoder vieta `unsafe`. Il decoder usa `unsafe` solo per le istruzioni SSE2/NEON del filtro: accettato (fuori dal nostro codice), si può spegnere con `--cfg vp8_portable`. Crate giovane (novembre 2026): versione fissata e aggiornamenti solo dopo revisione |
| 2026-12-21 | Video «ibrido»: VP8 durante il movimento, poi riquadri senza perdita dove l'immagine del tecnico differisce da quella vera; la macchina decodifica la propria uscita per sapere cosa vede il tecnico | Su pannelli operatore e programmi PLC conta leggere numeri e testi: in movimento serve poca banda, da fermo l'immagine deve essere esatta |
| 2026-12-21 | Video predefinito; `--senza-perdita` sul cliente per i soli riquadri LZ4; sopra 4096×2304 pixel si usano sempre i riquadri | Meno banda di default; scelta semplice per reti locali veloci; limite del decodificatore |
| 2026-12-21 | Pacchetti `vp8-*` e `irss-screen` ottimizzati anche nelle build di sviluppo | Senza ottimizzazione un'immagine richiedeva secondi; le build di sviluppo servono per le prove con le chiavette simulate |
| 2026-12-21 | Requisito di Dima: IRSS più veloce e reattivo di ogni altro sistema, anche con Internet scarso. Si misura sempre su tre reti simulate: buona (50 Mbit/s, 10 ms), scarsa (1 Mbit/s, 150 ms, 1% perdite), pessima (256 kbit/s, 300 ms, 3%) | «Migliore» deve essere dimostrato con numeri ripetibili; le tre reti coprono fibra, 4G debole e collegamenti remoti |
| 2026-12-21 | Controllo del flusso nel canale cifrato: schermo e file a pezzi da 16 KiB confermati dall'altro capo, finestra in byte che si riduce appena cresce il ritardo; mouse, tastiera, chat e battito mai in coda | Prima i dati si accumulavano nei buffer: su rete lenta il battito arrivava in ritardo e la sessione cadeva. Ora l'immagine inviata è sempre la più recente |
| 2026-12-21 | Schermo catturato solo quando la rete ha spazio; banda del video da finestra e ritardo misurati; risoluzione ridotta (fino a 1/4 per lato) quando la banda è poca, con isteresi; partenza a 300 kbit/s | Su rete lenta meglio meno immagini ma attuali; la prima immagine deve arrivare subito; il ritocco senza perdita rende comunque nitido lo schermo fermo |
| 2026-12-21 | QUIC con controllo di congestione BBR invece di Cubic | Cubic scambia le perdite casuali (radio, 4G) per congestione: con 1% di perdite usava circa un terzo della banda. Misurato con il simulatore |
| 2026-12-21 | Nessuna immagine chiave periodica nel video | Il canale è affidabile; un'immagine chiave a 1080p pesa 100-200 KB e su rete lenta bloccherebbe tutto per secondi |
| 2026-12-21 | Simulatore di rete scritto da noi (inoltro UDP con banda, ritardo, coda e perdite) invece di strumenti di sistema (tc/netem) | Funziona uguale su Linux, Windows e in CI, senza permessi di amministratore |
| 2026-12-21 | Ritocco senza perdita con deflate (`miniz_oxide`, MIT/Zlib/Apache, Rust puro) e filtro «differenza col pixel a sinistra», scegliendo per ogni riquadro il più piccolo; LZ4 resta per `--senza-perdita` | Misurato su 4 schermate vere: 3-5 volte meno byte di LZ4; costa 12-30 ms per schermo intero, accettabile perché il ritocco avviene solo da fermo. Decompressione limitata ai byte del riquadro contro le «bombe» |
| 2026-12-21 | Chiavette di prova programmate da Windows con due `.bat` e uno script PowerShell: solo dischi USB non di sistema né di avvio e fino a 256 GB, conferma riscrivendo la lettera, exFAT rapido, PIN fissi di sviluppo, registro senza chiavi né PIN | Richiesta di Dima: preparare le chiavette con un doppio clic. Le difese evitano di cancellare il disco sbagliato. In CI si prova tutto tranne la formattazione |
| 2026-12-21 | Finestra completa del tecnico al posto della riga di comando; `assisti` resta per prove e script | Il tecnico non deve scrivere percorsi né parametri: chiave, PIN e codice bastano. Meno errori sotto pressione |
| 2026-12-21 | Impostazioni in `irss-tecnico.cfg` (formato `chiave = valore` letto da noi, nessuna libreria nuova); voci sconosciute o ripetute = errore | Le prepara chi installa; un errore di battitura deve fermare il programma con il numero di riga, non essere ignorato |
| 2026-12-21 | Certificato del tecnico verificato sul suo PC dopo il PIN (firma CA, scadenza, revoca, chiave corrispondente), oltre che dal centralino | Il tecnico scopre subito un certificato scaduto o revocato, prima di chiedere il codice al cliente |
| 2026-12-21 | Primo controllo del codice sul PC del tecnico (macchina e scadenza **non verificate**); la verifica vera resta al centralino | Aiuta a capire subito un codice incompleto o scaduto; non decide nulla sulla sicurezza. Un codice «scaduto» secondo l'orologio del PC si può comunque inviare |
| 2026-12-21 | Permessi chiesti predefiniti: vedere + mouse e tastiera; file solo se spuntati | Minimo privilegio (IEC 62443): i file sono il canale per far entrare o uscire dati e vanno chiesti apposta |
| 2026-12-21 | Cliente e macchina nella barra presi dal certificato verificato nel canale cifrato | Il tecnico deve sapere con certezza su quale impianto sta agendo; un nome scritto a mano può sbagliare |
| 2026-12-21 | «Termina» e chiusura della finestra chiedono conferma | Il codice vale una volta: una chiusura per errore costringe il cliente a crearne un altro |
| 2026-12-21 | Mouse e tastiera vanno alla macchina solo dopo un clic sullo schermo; un clic fuori o una finestra di conferma li riprendono e rilasciano i tasti premuti; la barra dice sempre dove vanno | Evita di scrivere o cliccare sulla macchina per sbaglio e tasti «bloccati» |
| 2026-12-21 | Nessuna rubrica di macchine da aprire con un clic | Ogni sessione parte dal codice firmato dal cliente con la sua chiave: è il cuore della sicurezza di IRSS |
| 2026-12-21 | Stile dell'interfaccia del tecnico: tema scuro grafite con **un solo accento ambra**, verde = verificato, rosso = sicurezza/Termina, azzurro = file | Richiesta di Dima: più deciso di TeamViewer/AnyDesk ma più semplice. Pochi colori con un solo significato ciascuno si leggono in fretta, anche sotto pressione e in reparto |
| 2026-12-21 | Caratteri solo di sistema anche per grassetto e monospazio (Segoe UI Bold/Consolas, Arial Bold, DejaVu) con ripiego | I caratteri inclusi in egui sono OFL/UFL, vietati dalla nostra regola sulle licenze |
| 2026-12-21 | **Ctrl+K**: casella che cerca tutte le funzioni; il tasto non arriva mai alla macchina | Meno pulsanti a vista senza nascondere nulla; i testi di sicurezza si trovano scrivendo «sic» |
| 2026-12-21 | Cronologia delle sessioni solo sul PC del tecnico, senza chat né codici, e **senza** pulsante «ricollega» | Aiuta il tecnico a ricordare il lavoro fatto; ricollegarsi richiede sempre un codice nuovo firmato dal cliente |
| 2026-12-21 | Ritardo verso il centralino misurato ogni 30 s fuori sessione (una sfida di login cronometrata) e mostrato nella schermata iniziale | Il tecnico vede subito se il centralino non risponde, prima di chiedere il codice al cliente; nessuna API nuova sul centralino |
| 2026-12-21 | Chat in una colonna fissa di 400 pixel durante la sessione, spazio diviso a mano | Un pannello ridimensionabile si allargava da solo con testi lunghi e copriva lo schermo del cliente |
| 2026-12-21 | Programma del cliente con finestra completa (chiave, PIN, codice QR, «Accetta», sessione, riepilogo); `qr` e `attendi` restano per prove e script | Richiesta di Dima: il programma del cliente deve essere impeccabile e usabile da un operatore senza riga di comando |
| 2026-12-21 | **Mouse e tastiera del tecnico partono sempre bloccati**; il cliente li abilita con un secondo consenso a sessione aperta e li blocca quando vuole. Il profilo firmato all'«Accetta» resta il massimo possibile | Richiesta di Dima. Minimo privilegio nel tempo (IEC 62443): il tecnico spesso deve solo guardare; il controllo si dà quando serve e si toglie subito |
| 2026-12-21 | Il consenso cambia prima il filtro sulla macchina (`InputGate::set_enabled`), poi avvisa il tecnico con un messaggio `Control` nel canale; il tecnico può solo chiedere (`ControlRequest`) | La decisione vale dove gli eventi entrano nel sistema, non nel programma del tecnico; un tecnico modificato non può abilitarsi da solo perché finché è bloccato nessun suo evento arriva al PC |
| 2026-12-21 | Conferme delle istruzioni critiche sospese per 1 s dopo ogni evento del tecnico inviato al sistema | Con mouse e tastiera abilitati il tecnico potrebbe cliccare «Ho capito, confermo» al posto del cliente; il suo clic arriva sempre dentro quel secondo |
| 2026-12-21 | QR generato con `qrcodegen` (MIT, Rust puro) dal contenuto base45, correzione d'errore media | Libreria piccola senza dipendenze né codice C; base45 usa il modo alfanumerico del QR (immagine più semplice da leggere); il 15% di correzione regge una foto dello schermo |
| 2026-12-21 | File: nella finestra «Accetta» la casella è **non spuntata** anche se il tecnico li chiede | Minimo privilegio: i file sono il canale per far entrare o uscire dati e vanno concessi apposta |
| 2026-12-21 | «Termina» del cliente chiude subito, senza conferma (al contrario del tecnico) | Il cliente deve poter togliere l'accesso in un attimo; per il tecnico la conferma evita di sprecare il codice |
| 2026-12-21 | Il cliente riceve un codice nuovo dopo ogni richiesta (accettata, rifiutata o scaduta) e prima che il vecchio scada | Il codice vale una volta sola: dopo l'uso non deve restare a schermo |
| 2026-12-21 | Testi del cliente in una tabella Rust unica (`ui-common/src/testi.rs`), una voce per lingua, scelta da `lingua` della configurazione | Nessuna libreria di traduzione da aggiungere (licenze, dimensione); il compilatore obbliga ad avere ogni testo in ogni lingua e una prova controlla segnaposto e testi vuoti. Traduzioni scritte da noi: bozza da far approvare come i testi di sicurezza |
| 2026-12-21 | Le prove automatiche del cliente usano il centralino vero (`irss_server::Broker`) nello stesso processo, con orologio spostabile | Provano davvero codice scaduto e codice riusato come in campo, senza aspettare 10 minuti né aprire porte fisse |
| 2026-12-21 | Relay: indirizzo verificato con QUIC retry prima di contare, poi limiti per IP (32 aperte, 60 nuove ogni 10 s), 10 000 in tutto, 20 richieste API/s | Con il retry un indirizzo falso non occupa posti; i limiti per IP fermano un singolo attaccante senza toccare gli altri clienti; i numeri lasciano largo margine all'uso normale (1 richiesta al secondo durante l'attesa) |
| 2026-12-21 | Il posto nel relay resta occupato finché la connessione è aperta, anche mentre aspetta l'altro capo | Le connessioni in attesa (fino a 2 minuti) sono proprio quelle che un attaccante userebbe per riempire il relay |
| 2026-12-21 | Analisi dei rischi a punteggio semplice (probabilità × impatto, 1-3) con soglia residua ≤ 3 | Abbastanza per decidere le priorità ora; il metodo formale della norma si applica con la persona competente |
| 2026-12-21 | SBOM con `cargo-cyclonedx` (formato CycloneDX) solo in CI, non nei programmi | Strumento a licenza Apache-2.0, non entra nel prodotto; CycloneDX è accettato per il CRA |
| 2026-12-21 | Build riproducibili con `--remap-path-prefix` e profilo di rilascio già deterministico (LTO, 1 unità, strip) | Provato in locale e in CI: due cartelle diverse danno programmi identici byte per byte; Windows da fare (il linker MSVC scrive data e ora) |
| 2026-12-21 | Versione grafica: tema **chiaro** (fondo #EEF1F7, schede bianche, blu notte, accento corallo) al posto del tema scuro, approvato da Dima sulla bozza | Richiesta di Dima: «più grafica e meno stile IT». Il tema scuro con testi tecnici sembrava uno strumento da informatici; disegni e colori chiari si leggono meglio anche in reparto |
| 2026-12-21 | Icone e disegni tracciati con le primitive di egui (`ui-common/art.rs`), nessun carattere di icone né immagine inclusa | Nessuna nuova dipendenza né licenza da controllare; le icone scalano a ogni dimensione dello schermo |
| 2026-12-21 | Un solo tema per tecnico e cliente (`ui-common/theme.rs`) | Stesso prodotto, stesso aspetto; i colori hanno lo stesso significato sui due lati della sessione |
| 2026-12-21 | Testo verde e corallo più scuri dei colori pieni (#0B7A5A, #D94A1E) | Sul fondo chiaro i colori pieni non raggiungono il contrasto 4,5:1 per il testo piccolo |
| 2026-12-22 | **Video e audio dal cellulare** con una pagina web WebRTC, senza app; video solo telefono → tecnico, audio nei due sensi; QR nel programma del PC della macchina, apribile dal cliente o dal tecnico da remoto ([video-telefono.md](video-telefono.md)) | Richiesta di Dima: deve funzionare su ogni telefono e browser comune. Solo WebRTC è presente in tutti i browser mobili con eco, adattamento alla rete e camera già pronti |
| 2026-12-22 | WebRTC lato tecnico con `str0m` (sans-IO, ICE lite) e un fornitore di crittografia nostro (`dimpl` + RustCrypto, certificato `rcgen`/`ring`) | `str0m` è Rust senza `unsafe` e licenza permissiva; il fornitore pronto porta `aws-lc` (codice C) solo per il certificato |
| 2026-12-22 | Invito nel frammento `#` dell'indirizzo con id, segreto e impronta del tecnico; il telefono firma la propria impronta DTLS con il segreto | Il frammento non arriva mai al server: il centralino non può fingersi né il telefono né il tecnico |
| 2026-12-22 | Audio G.711 µ-law scritto da noi; Opus rimandato | G.711 è obbligatorio in WebRTC (c'è in ogni browser) e sono poche righe sicure; `opus-rs` ha molto `unsafe` e va prima provato a lungo con dati casuali |
| 2026-12-22 | Il telefono non ha chiave hardware | Riceve solo audio e invia solo video/audio: non può comandare la macchina; il collegamento vive solo dentro una sessione già aperta con le tre prove fisiche |
| 2026-12-22 | Ognuno sceglie la propria lingua della chat, anche a sessione aperta; il tecnico non può cambiare quella del cliente e il menu del cliente è sospeso mentre il tecnico usa mouse e tastiera | Se il tecnico potesse cambiarla, istruzioni e testi di sicurezza potrebbero arrivare in una lingua che l'operatore non legge |
| 2026-12-22 | 15 lingue della chat (en, it, de, fr, es, pt, pl, ro, nl, ru, uk, tr, zh, hi, sw), separate dalla lingua del programma | Richiesta di Dima: piattaforma sempre in inglese, nella chat le lingue più parlate in Europa, Asia, America e qualcosa per l'Africa |
| 2026-12-22 | Ogni lingua con un modello verso l'inglese e uno dall'inglese; i modelli con più lingue di arrivo ricevono il simbolo `>>xxx<<` dal vocabolario preparato | Un modello per lingua invece di uno per coppia (30 invece di 210); OPUS-MT non ha modelli singoli per polacco, cinese e portoghese |
| 2026-12-22 | Testi di sicurezza in inglese per le lingue senza testo approvato, con avviso al tecnico | Un testo di sicurezza non si traduce mai in automatico; l'inglese è la lingua comune più probabile |
| 2026-12-22 | Arabo rimandato | La finestra (egui 0.38) unisce bene le lettere ma mostra i codici nel testo misto al contrario («M2» → «2M»): in un'istruzione tecnica è un pericolo |
