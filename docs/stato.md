# IRSS: stato del progetto (memoria)

Leggere questo file per ripartire senza rileggere chat o codice. Aggiornarlo a ogni sessione di lavoro.

## Dove siamo (24 dicembre 2026)

- **Controllo di bug e logiche (24/12, richiesta di Dima):** REC a schermo fermo o in pausa durava pochi centesimi di secondo (un solo fotogramma). Ora prende un’immagine al ritmo del video e usa l’ora vera: 6 secondi di pausa danno circa 6 secondi di file. Un cambio di misura non butta più i fotogrammi già presi. Se la sessione chiude in una scheda nascosta, o si esce, il WebM si salva. Chat e telefono non si coprono; il minimo del telefono sta anche in una finestra bassa. La chat corta scorre da sola fino all’ultimo messaggio. Un avvio del telefono fallito non scrive più «Customer's phone disconnected». La finestra del server e `IRSS-server.bat` non accendono `--web` / `--media`: il telefono resta spento finché il centralino non li ha. Pull request da mergiare quando Dima lo dice.
- **Sessione del tecnico, secondo giro (24/12, richiesta di Dima):** il video riempie la finestra senza fascia chiara; il mouse resta allineato anche se i bordi sono tagliati. Il pulsante **REC** (fotocamera e scritta insieme) è sempre in barra; un secondo clic salva da solo un file WebM, apribile su Windows. La barra è in gruppi: controlli (pausa, occhio, lucchetto, cartella), REC, vista, chat/telefono/file, End. Chat, telefono e 1:1 hanno lo stesso riquadro delle altre icone. Anche senza permesso file la cartella resta visibile. La chat a comparsa resta sotto la barra e dentro la finestra. I riepiloghi non mostrano più «istruzioni confermate». Su `main` dopo il merge di quel lavoro.
- **CI Windows (24/12):** la PR #38 ha tolto `prelude::*` inutilizzato in `crates/ui-client/src/privacy.rs`. Il job `check (windows-latest)` torna a passare clippy `-D warnings`.
- **Interfaccia del server (24/12, richiesta di Dima):** sul PC `irss-server.exe` da solo si chiudeva subito, perché era solo a riga di comando. Ora senza argomenti apre la finestra «IRSS - Server», crea la CA di sviluppo se manca `irss-ca-tool` nella stessa cartella, e resta acceso finché la finestra è aperta. Ascolto di laboratorio: `127.0.0.1:4433`. `avvia` resta per il terminale. `IRSS-server.bat` apre la stessa finestra. Provato con finestra vera su Linux (Xvfb). Da provare sul PC Windows di Dima.
- **Avvio semplice su Windows (24/12, richiesta di Dima):** nel pacchetto di prova ci sono `IRSS-server.bat`, `IRSS-cliente.bat`, `IRSS-tecnico.bat` e `IRSS-aggiorna.bat`: un file per programma, CA e chiavi simulate create da sole, PIN `123456` e `222222`. `IRSS-aggiorna.bat` sostituisce i programmi dopo una modifica e lascia CA, chiavi e dati. I file `irss-cliente.cfg` e `irss-tecnico.cfg` stanno nel pacchetto e vengono riscritti dai `.bat`: senza `irss-cliente.cfg` il cliente mostra «Program not configured». Pull request #35 mergiata: `main` è a `01fda74`.
- **Sessione del tecnico (24/12, richiesta di Dima):** dalla barra si ferma il video senza chiudere il collegamento, si copre il monitor del cliente («Supporto remoto collegato e sta lavorando»), si bloccano mouse e touch locali e si fermano i file nei due sensi. La fotocamera registra ciò che il tecnico vede e salvava un file IVF (poi sostituito da WebM). Ricerca e testi di sicurezza non ci sono più. La chat è una finestra a comparsa, come il telefono; partecipanti e stato del mouse stanno nel menu Session della chat; il video riempie la finestra. Pull request #36 mergiata: `main` è a `7cd73e3`.
- **Prima pagina e chat del cliente (24/12, richiesta di Dima):** la pagina del codice mostra QR, tempo, macchina e icone; i testi lunghi stanno al passaggio del mouse. La richiesta Accetta usa tre riquadri View / Control / Files. Appena il tecnico entra, sul cliente si apre la chat comune `ChatWindow` a comparsa, senza un secondo modello. Provato con finestre vere su Linux (Xvfb): QR letto, Accetta, chat nei due sensi. Da provare su Windows. Pull request #39 mergiata: `main` è a `122399c`.
- **Chiavette complete (24/12, richiesta di Dima):** `configura-chiavetta-cliente.bat` e `configura-chiavetta-tecnico.bat` (script `scripts/configura-chiavetta.ps1`) formattano, scrivono la licenza, copiano i programmi e lo script di avvio. Cliente: `IRSS\AVVIA-CLIENTE.bat`. Tecnico: `IRSS\AVVIA-TECNICO.bat` avvia il centralino e poi il programma del tecnico. Stesse difese delle chiavette (solo USB, conferma della lettera, niente dischi interni). Da provare sul PC di Dima: questa sessione cloud non vede l’unità E:.
- **Prossimo lavoro senza Dima:** qualità dello schermo su QUIC, che oggi non sale con la banda; poi i difetti medi dell'esame. Fuori dai blocchi restano collaudo Windows, chiavette vere, dominio, telefoni veri.

## Dove siamo (23 dicembre 2026)

- **Lavoro da due strumenti (22/12):** Dima può lavorare da Claude Code e da Cursor. La memoria condivisa è solo il repository GitHub, ramo `main`. Istruzioni identiche in `CLAUDE.md` e `AGENTS.md`; procedura in [lavoro-condiviso.md](lavoro-condiviso.md). Le chat dei due strumenti non si vedono: ogni avanzamento va scritto qui e pushato.
- **Fase 0, tappa 1 completata:** CA di sviluppo, firme, certificati, elenco di revoca e codice di assistenza (QR) firmato da una chiavetta USB simulata.
- **Fase 0, tappa 2 completata:** logica del centralino in memoria: login del tecnico con la sua chiave, richiesta di sessione con controllo «tecnico abilitato per questo cliente», risposta «Accetta / Rifiuta» firmata dalla chiave del cliente, profilo riducibile, rifiuto automatico dopo 2 minuti, registro eventi. Provabile con `irss-server prova-sessione`.
- **Fase 0, tappa 3 completata:** relay QUIC «cieco», TLS 1.3 da capo a capo, legame del canale alle chiavi (firma dell'exporter TLS), chat di prova, battito, «Termina», chiusura alla rimozione della chiave (~250 ms). Provato con tre processi separati.
- **Fase 0, tappa 4 completata (passo 6):** centralino di rete `irss-server avvia` (centralino + relay sulla stessa porta QUIC), codici usati salvati su disco, registro eventi a catena di hash, relay solo per sessioni accettate. Cliente `attendi` e tecnico `assisti` lavorano in rete. Provato a tre processi, anche il riavvio del centralino (codice riusato → «QR già usato»).
- **Fase 0, tappa 5 completata (passo 9, prima parte):** il cliente invia lo schermo (riquadri cambiati, LZ4), il tecnico lo vede in una finestra egui e usa mouse e tastiera; la macchina filtra ogni evento con il profilo accettato. Provato a tre processi con finestra vera su Linux (Xvfb) e schermo sintetico.
- **Passo 10 (file e chat) fatto in sviluppo:** file a blocchi con SHA-256, ripresa, nomi sicuri, registro dei file; chat con istruzioni critiche da confermare e testi di sicurezza pre-approvati in 5 lingue. Provato a tre processi su Linux.
- **Chat libera (passo 10.1) fatta in sviluppo:** chat in stile TeamViewer uguale per tecnico e cliente (crate `ui-common`): finestra spostabile, ridimensionabile, riducibile, messaggi senza limite, immagini mostrate nella chat (clic sull'anteprima = immagine a grandezza piena), Ctrl+V e trascinamento di file (trascinamento ancora da verificare su Windows). Il cliente ora ha una finestra grafica (`--senza-finestra` per il terminale). Conferma obbligatoria solo per istruzioni critiche e testi di sicurezza (requisito di sicurezza). Provato con due finestre vere su Linux (Xvfb).
- **Passo 11 (traduzione) fatto in sviluppo:** crate `translate` con modelli OPUS-MT eseguiti in Rust puro (`candle`) solo sul PC del tecnico, termini protetti, glossario, manifesto SHA-256 dei modelli, passaggio dall'inglese. Nella chat il tecnico traduce in arrivo e in uscita, l'originale resta sempre visibile. Modelli preparati con `scripts/prepara-modelli-traduzione.py` (solo pesi safetensors). Provato in CI con i modelli veri it-en ed en-it: traduzioni corrette, termini protetti mantenuti, 0,3-0,9 s a frase. Prova a tre processi con `--lingua de` sul cliente.
- **Passo 12 in buona parte fatto:** registro di sessione firmato e cifrato su ciascun capo, consegnato al centralino che lo conserva senza leggerlo (`ca-tool leggi-registro` per aprirlo); aggiornamenti con manifesto firmato offline, niente downgrade, scadenza, file verificati (`irss-updater`). Mancano installatore firmato (scelta di Dima: «Aspettare», niente certificato per ora) e chiavi offline su hardware.
- **Chiavette USB da Windows:** `programma-chiavetta-cliente.bat` / `-tecnico.bat` (script `scripts/programma-chiavetta.ps1`): solo chiavette USB, conferma riscrivendo la lettera, formattazione exFAT, scelta cliente/tecnico, chiave e certificato dalla CA di sviluppo, controllo e registro. Provato in CI su Windows senza formattare (`-SoloElenco`, `-CartellaProva`); la formattazione vera solo sul PC di Dima.
- **Chiavette complete (23/12, richiesta di Dima):** `configura-chiavetta-cliente.bat` e `configura-chiavetta-tecnico.bat` (script `scripts/configura-chiavetta.ps1`) formattano, scrivono la licenza, copiano i programmi e lo script di avvio. Cliente: `IRSS\AVVIA-CLIENTE.bat`. Tecnico: `IRSS\AVVIA-TECNICO.bat` avvia il centralino e poi il programma del tecnico. Stesse difese delle chiavette (solo USB, conferma della lettera, niente dischi interni). Da provare sul PC di Dima: questa sessione cloud non vede l’unità E:.
- **Avvio tecnico dalla chiavetta (23/12):** Dima ha visto `E:\IRSS\irss-tecnico.cfg: line 1: missing «=»`. Causa: BOM UTF-8 scritto da PowerShell. Su `main` il tecnico già ignora il BOM. Gli script di questo ramo scrivono i `.cfg` senza BOM. Sulla chiavetta già preparata, con un `irss-ui-tech.exe` vecchio, basta riscrivere `E:\IRSS\irss-tecnico.cfg` senza BOM.
- **In attesa di Dima:** collaudo su Windows e cellulare con [collaudo-windows.md](collaudo-windows.md) (caselle da spuntare, script `1-controlla-pc.bat` … `9-chiudi-tutto.bat` nel pacchetto `irss-prova-windows` di GitHub Actions; dettagli in [prova-windows.md](prova-windows.md)).
- **Passo 13 in buona parte fatto:** analisi delle minacce ([minacce.md](minacce.md)); crate `robustezza` con prove a dati casuali e di abuso; cargo-fuzz breve in CI; misure di dimensione e memoria. Manca il fuzzing di ore su macchina dedicata.
- **Schermo video VP8 fatto in sviluppo:** VP8 in movimento (circa 4 volte meno banda), poi nitido al pixel appena lo schermo è fermo. `cargo run --release -p irss-screen --example misura-schermo` misura banda e tempi. Provato a tre processi (10 immagini al secondo). Da provare su Windows con lo schermo vero.
- **Rete scarsa fatta in sviluppo (requisito di Dima):** prima di oggi, con 1 Mbit/s, 150 ms e 1% di perdite la sessione cadeva senza mostrare nulla. Ora: controllo del flusso con conferme, priorità a mouse/tastiera/chat, banda e risoluzione del video adattive, QUIC con BBR. Misure (1920×1080, finestra trascinata, `cargo run --release -p irss-robustezza --example rete-scarsa`): rete buona prima immagine 0,1 s e mouse→schermo 103 ms; scarsa 1,2 s e 611 ms; pessima (256 kbit/s, 300 ms, 3%) 4,1 s e 1,6 s, senza cadute. Prova automatica `tests/rete_scarsa.rs` in CI.
- **Ritocco nitido più leggero:** deflate con filtro invece di LZ4 per il ritocco (3-5 volte meno byte su schermate vere). Stima: una schermata 1400×900 a 256 kbit/s torna nitida in circa 2-3 s invece di circa 13 s (calcolo dai byte, non misurato da capo a capo).
- **Interfaccia del tecnico fatta in sviluppo ([interfaccia-tecnico.md](interfaccia-tecnico.md)):** `irss-ui-tech` senza argomenti apre la finestra completa: chiave trovata da sola e PIN, codice incollato (anche da e-mail), permessi, attesa di «Accetta» passo per passo, sessione con cliente e macchina verificati sempre in vista, «Termina» con conferma, riepilogo e «Nuova assistenza». Impostazioni in `irss-tecnico.cfg`. Provato con finestre vere su Linux; su Windows con `prova-windows.ps1 -FinestraTecnico`. **Nuovo stile** (tema scuro ambra, schermata unica, barra mobile, chat a fumetti a destra, Ctrl+K per tutte le funzioni, cronologia, riepilogo) provato con finestre vere su Linux; da provare su Windows. Bozza: https://claude.ai/artifact/V2aLudvcgRH2DogsLXgFXJ **Versione grafica** (sera del 21/12, approvata da Dima sulla bozza https://claude.ai/artifact/CBF4QJFFLsMRh2aUQ1XxKs): tema chiaro con accento corallo, disegni e icone al posto dei testi tecnici; vale anche per il programma del cliente. Provata con finestre vere su Linux; da provare su Windows.
- **Programma del cliente fatto in sviluppo ([interfaccia-cliente.md](interfaccia-cliente.md)):** `irss-ui-client` senza argomenti apre la finestra completa: chiave trovata da sola e PIN, **codice con immagine QR** (più testo, copia, e-mail, nuovo codice), richiesta del tecnico con **«Accetta / Rifiuta»** grafico, sessione con **mouse e tastiera del tecnico bloccati finché il cliente non li abilita** (e bloccabili in ogni momento), riepilogo e «Nuova assistenza». Impostazioni in `irss-cliente.cfg`. Provato con finestre vere su Linux (Xvfb): QR letto da `zbarimg` e incollato nel tecnico, Accetta, abilita/blocca (eventi del tecnico passano solo da abilitati), richiesta del tecnico, istruzione critica confermata, chiave tolta. Da provare su Windows: `prova-windows.ps1 -FinestraCliente`.
- **Programma del cliente: prove automatiche e lingue (21/12):** 6 prove automatiche del cliente contro un centralino vero (QR scaduto, codice riusato, rifiuto, chiave tolta in attesa e in sessione, PIN e CA sbagliati, consenso a mouse e tastiera). Finestra del cliente, chat lato cliente ed errori in it/en/de/fr/es secondo `lingua` di `irss-cliente.cfg` (traduzioni da approvare). Provata con finestre vere in tedesco (schermate nei file del progetto, `irss/interfaccia-cliente/tedesco/`). Corretta la chat che con testi lunghi si sovrapponeva alla schermata.
- **Lavoro in autonomia (21/12 sera):** relay con limiti contro le raffiche (indirizzo verificato con QUIC retry, 32 connessioni aperte e 60 nuove ogni 10 s per IP, 10 000 in tutto, 20 richieste API al secondo); passo 2 in bozza: [rischi.md](rischi.md) (zone, condotti, 12 scenari, Regolamento Macchine) e [requisiti.md](requisiti.md) (43 requisiti, 38 con prova automatica in test o CI); passo 3: SBOM CycloneDX e controllo delle build riproducibili in CI, prove casuali anche su messaggi del canale e schermo.
- **Video e audio dal cellulare (passo 9.2, 22/12, richiesta di Dima) fatto in sviluppo ([video-telefono.md](video-telefono.md)):** crate `phone` con WebRTC lato tecnico (`str0m`, crittografia solo Rust), invito nel QR con verifica reciproca telefono/tecnico, video VP8, audio G.711 nei due sensi, pagina web del telefono in 5 lingue. Centralino: `irss-server avvia --web ... --media ... [--web-indirizzo https://dominio]`, pagina con CSP, tunnel QUIC verso il tecnico, inoltro UDP solo verso il telefono che si è presentato. Cliente: scheda «Mostra la macchina con il cellulare» con QR. Tecnico: pulsante cellulare nella barra (e Ctrl+K), risposta automatica alla richiesta del cliente, finestra del video spostabile, microfono e altoparlante (`cpal`). Provato a tre processi con finestre vere e Chromium (video per 45 s, «Stacca» dai due lati); corretto un difetto del tunnel trovato così. Prova automatica in CI con Chromium, Firefox e WebKit. Opus è nel collegamento, con G.711 di ripiego. Mancano telefoni veri e audio con cuffia vera. **Serve da Dima: dominio con HTTPS.**
- **Chat in 15 lingue con lingua scelta da ciascuno (22/12, richiesta di Dima):** menu «Lingua» nella chat del cliente e del tecnico, anche a sessione aperta; l'altro capo lo sa subito e la traduzione si adegua. Lingue: en, it, de, fr, es, pt, pl, ro, nl, ru, uk, tr, zh, hi, sw, sempre passando dall'inglese quando manca un modello diretto. Il programma resta nella sua lingua (Dima: piattaforma sempre in inglese). Testi di sicurezza in inglese per le lingue senza testo approvato, con avviso al tecnico. Arabo rimandato: egui mostra «M2» come «2M» nel testo misto. Prove automatiche del cambio di lingua; finestra provata a vista su Linux con cinese, hindi e polacco; modelli controllati in CI (`--controlla`) e provati veri per en-pl, pl-en, en-zh, en-pt.
- **Rapporto PDF di fine sessione (22/12, richiesta di Dima) fatto in sviluppo:** «Termina» apre un modulo con problema (proposto dal primo messaggio del cliente), causa, soluzione ed esito; «Salva rapporto e termina» crea il PDF sul PC del tecnico (`Documenti\Assistenza\<Cliente>\AAAA-MM-GG HHMM Macchina.pdf`) e invia i testi al cliente, che crea il suo PDF in `Documenti\Assistenza` nella sua lingua, con le immagini della chat. Se la sessione cade, il modulo è nel riepilogo (solo PC del tecnico). Prove automatiche: PDF con testi, immagini e più pagine, rapporto che arriva al cliente prima della fine. Esempi in `irss/rapporto-pdf/` nei file del progetto. Da provare a vista con le finestre vere e su Windows.
- **File veloci e cronologia della sessione (22/12, richiesta di Dima):** file nei due sensi più veloci e di ogni dimensione (fino a 16 TiB): partenza immediata senza rileggere il file, SHA-256 calcolato durante il passaggio, blocchi da 1 MiB, LZ4 solo quando conviene. Misura con `cargo run --release -p irss-robustezza --example misura-file [MB] [casuale]` (relay, canale cifrato e controllo del flusso veri): file misto 100 MB a 100 Mbit/s 4,8 s (prima 9,1 s), su 4G 20 Mbit/s 15,2 s (prima 28,9 s), sullo stesso PC 230-380 MB/s; file non comprimibile alla velocità della rete (88 Mbit/s su 100). Il registro di sessione ora contiene **il testo di ogni messaggio** (scelta di Dima), i file con dimensione, durata e SHA-256 e un riepilogo con la durata; i registri grandi arrivano al centralino a pezzi da 48 KiB (prima oltre 64 KiB non arrivavano). Manca: informativa privacy, prova su Windows.
- **Programmi solo in inglese (22/12, decisione di Dima):** finestre del tecnico e del cliente, chat comune, registro di sessione, motivi di chiusura e permessi in inglese; la lingua scelta vale solo per i messaggi della chat. Testi di sicurezza scelti dal tecnico mostrati in inglese. Provato con le prove automatiche e a vista (schermate iniziali del tecnico).
- **Blocchi di lavoro (22/12):** i blocchi **1–13** sono su `main` (PR #21–#27). Restano fuori solo le prove da fare insieme a Dima.
- **Documentazione delle funzioni (22/12):** cartella [`documentazione/`](../documentazione/README.md), una sottocartella per ogni funzione completa, con schermate del laboratorio. Separata da `docs/`, che resta la memoria di progetto. Corretto anche il blocco della finestra di sessione: un secondo `lock` sulla stessa `Mutex` fermava cliente e tecnico.
- **Documentazione che si aggiorna con lo sviluppo (22/12):** catalogo `documentazione/funzioni.toml`, script `scripts/documentazione.py --aggiorna` / `--controlla`. `--aggiorna` ricalcola l’impronta dei sorgenti, l’indice e i comandi dei programmi. La CI esegue `--controlla` e, sulle pull request, rifiuta un cambio di sorgenti senza aggiornare la cartella della funzione. Testo e schermate si rivedono quando cambia il comportamento o l’interfaccia.
- **Blocco 5:** console solo HTTPS (`--console`, `--console-cert`, `--console-chiave`). Login con certificato amministratore e firma della sfida (`Domain::AdminLogin`), non con password. Pagine: salute, macchine, tecnici, sessioni, richieste, revoche, registro. Azioni: chiudi sessione, blocca/sblocca, carica certificati e revoche già firmati. La console non legge schermo, chat, file né i registri di sessione cifrati (solo nome, dimensione, SHA-256). La pagina sessioni si aggiorna da sola ogni 5 secondi.
- **Blocco 4:** SQLite, backup, migrazione dei certificati da `certificati/` e `*.cert`; se il database c’è ma non è integro, ripristino automatico dall’ultima copia.
- **Blocco 6:** buchi del registro di sessione chiusi (riconnessione, schermo scelto, screenshot). Ogni azione della console va in `registro.log` con chi, cosa, quando, comprese le consultazioni (al più una riga al minuto per pagina). Firma periodica in `registro.firme` (ogni 15 minuti, chiave `firme-registro.key`); `verifica-registro` scopre anche la coda tagliata. Consultazione, verifica ed esportazione (`esporta-registro` e pagina registro). Il registro non si modifica.
- **Blocco 7:** postazione CA `irss-ca-tool postazione --ca DIR --dev`, separata dal centralino. Emissione macchina/tecnico/amministratore, rinnovo, revoca, chiave di riserva. Sul centralino solo file già firmati. PIV e FIDO2 dietro `HwKey`/`TechKey`; `open()` rifiuta finché manca la YubiKey. CA di sviluppo solo con `--dev`.
- **Blocco 8:** fino a 10 tecnici sulla stessa macchina. Invito `IRSSJ-…`, nuovo «Accetta» in sola visione, un gettone di comando (chiedere, passare, rilasciare, togliere). Il primo tecnico e l’invitato mandano mouse e tastiera solo se hanno il gettone. «Hand over» passa la sessione: l’ospite esce, il primo tecnico resta in sola visione perché tiene il canale con la macchina. Elenco partecipanti, l’operatore può cacciare. Chat di gruppo; lo schermo si codifica una volta e si copia. Registro con i nomi e chi aveva il comando. L’undicesimo tecnico è rifiutato.
- **Blocco 9:** centralino fino a 100 sessioni aperte. Relay: prova di 100 sessioni insieme; `carico` apre 100 coppie sul relay. Revoca CRL chiude subito le sessioni. Banda 50 MB/s per senso e per sessione. Tecnico con più macchine in schede. Blocco di un tecnico chiude le sue sessioni.
- **Blocco 10:** schede, barra partecipanti, indicatori comando / sola visione / file / cellulare. Errori dei livelli bassi in inglese. QR da immagine già nella finestra del tecnico.
- **Blocco 11:** `irss-installer` copia il pilota anche senza firma. `irss-updater scarica` prende manifesto e file dal centralino e verifica la firma. Pacchetto modelli con `PACCHETTO.sha256` obbligatorio se ci sono modelli; `ca-tool firma-modelli` produce `PACCHETTO.sig`. CI misura dimensione e RAM (tetto 150 MB). L’obiettivo client < 15 MB non è ancora raggiunto: la finestra di laboratorio, dopo strip, è circa 26 MB (cliente) e 36 MB (tecnico).
- **Blocco 12:** Opus nel collegamento del telefono, G.711 di ripiego. CI traduce le 15 lingue con frasi tecniche. Arabo fuori finché il testo misto non si legge dritto.
- **Blocco 13:** [confronto-teamviewer-anydesk.md](confronto-teamviewer-anydesk.md), [procedura-cra.md](procedura-cra.md), [privacy.md](privacy.md), [manuale-costruttore.md](manuale-costruttore.md). CI: build riproducibili Windows, prove casuali più lunghe, misure, cargo-fuzz breve.
- **Tutto ciò che resta da fare** è nel riepilogo in cima a [piano.md](piano.md) e in [blocchi.md](blocchi.md).
- **CI di `main` dopo la PR #27 (22/12 sera):** i job `check` Linux/Windows sono verdi. Rossi: `misure` (`irss-server --help` stampava l’aiuto e usciva con 1), `traduzione` (fr-en e nl-en senza `model.shared.weight`), `riproducibile-windows` (impronte diverse). I rami precedenti di correzione e di documentazione non avevano pull request. Questo ramo unisce le due correzioni: `--help` esce con 0; lo script dei modelli copia `model.shared.weight` e rifà un modello in cache incompleto; Windows usa `/Brepro`; il job Windows gira anche sulla PR; c’è la documentazione per funzione e lo sblocco della finestra di sessione.
- **Prove locali di questo ramo (22/12 notte):** `irss-server --help` esce con 0; i 28 modelli della CI hanno `model.shared.weight`; `modelli_veri` passa, comprese le 15 lingue; `documentazione.py --controlla --base origin/main` è allineato. `/Brepro` si vede solo sulla CI GitHub della PR.
- **PR #28 mergiata (23/12, 00:46 ora di Roma):** `main` era a `916deb9`. `--help` esce con 0. La CI della PR era verde, compreso `traduzione` e `misure`.
- **Log `traduzione` incollato da Dima (23/12, 00:52 ora di Roma):** è il re-run del run `51180696508` sul commit `efe7ff3` (dopo la PR #27), senza la correzione di `shared.weight`. Panic: `tensor model.shared.weight not found` in `modelli_veri`.
- **Log `misure` incollato da Dima (23/12, 00:58 ora di Roma):** re-run del run `51180696508` sul commit `efe7ff3` (dopo la PR #27), tentativo 2. `irss-server --help` stampa l’aiuto su stderr come `RIFIUTATO` ed esce con 1, perché su quel commit `--help` non era un comando. Su `main` attuale il comando esce con 0.
- **CI di `main` dopo la PR #28:** `check` Linux è caduto su `rete_scarsa_sessione_reattiva` (`movimenti visti: 4`); `traduzione` e `misure` sono stati saltati perché dipendono da `check`. `riproducibile-windows` è verde: le sei impronte coincidono.
- **Schermata `riproducibile-windows` di Dima (23/12):** è il re-run del run `51180696508` sul commit `efe7ff3`, job `158144467465`. Le sei impronte non coincidono perché quel commit non passa `/Brepro` al linker. Su `main` attuale il job è verde.
- **PR #29 mergiata (23/12, 01:45 ora di Roma):** `main` è a `d18fdeb`. Prova automatica e job `misure` richiedono che `--help` esca con 0. La CI della PR era verde.
- **CI di `main` dopo la PR #29:** `check` Linux è caduto di nuovo su `rete_scarsa_sessione_reattiva` (`movimenti visti: 4`); `check` Windows è stato annullato; `traduzione` e `misure` sono stati saltati.
- **PR #30 mergiata (23/12, 01:51 ora di Roma):** `main` è a `3f481b4`. Il motore di traduzione carica anche i modelli senza `model.shared.weight`.
- **CI di `main` dopo la PR #30:** `check` Linux è caduto di nuovo su `rete_scarsa_sessione_reattiva` (`movimenti visti: 4`); `traduzione` e `misure` sono stati saltati. Causa: dopo circa 4 s il video passa a piena risoluzione; un delta del flusso precedente, o un pezzo perso, lasciava il decoder sul flusso vecchio e il cursore spariva dallo schermo del tecnico. La sessione restava aperta (prima immagine ~430 ms).
- **Correzione (23/12):** ramo `cursor/fix-rete-scarsa-714b`. Ogni immagine chiave riapre il decoder; i datagrammi vecchi o saltati si scartano e si chiede un fotogramma intero; dopo un `reset` il video resta alla scala già in uso. La prova `rete_scarsa` onora `need-full` come il programma vero. Prove locali: `rete_scarsa` 10 giri su 10; `cargo fmt`, clippy con e senza `sim-usb`, test del workspace, build di rilascio, `sim-usb` rifiutato in rilascio, `irss-server --help` esce con 0.
- **PR #31 mergiata (23/12, 03:01 ora di Roma):** `main` è a `b675eb5`. La CI della PR era verde, compreso `check` Windows, `traduzione` e `misure`.
- **CI di `main` dopo la PR #31:** `check` Windows è caduto su `rete_scarsa_sessione_reattiva` (mediana mouse→schermo 1807 ms, tetto 1500 ms; movimenti tutti visti, prima immagine 462 ms). `check` Linux ha passato i test ed è stato annullato durante la build di rilascio; `traduzione` e `misure` sono stati saltati. Causa: un datagramma del messaggio successivo, arrivato prima, veniva trattato come pezzo perso; si scartava anche il messaggio in ritardo e si chiedeva un fotogramma intero.
- **Correzione in corso (23/12):** ramo `cursor/fix-datagrammi-ordine-714b`, commit `b473083`, già su GitHub. I datagrammi fuori ordine si tengono da parte e si consegnano in sequenza; solo un buco oltre 8 numeri chiede un fotogramma intero. Prove locali: `rete_scarsa` 6 giri su 6, mediana 446–958 ms; `cargo fmt`, clippy con e senza `sim-usb`, test del workspace, build di rilascio, `sim-usb` rifiutato in rilascio, `irss-server --help` esce con 0. La pull request da questo account è stata rifiutata: «must be a collaborator».
- **Esame di tutto il codice (23/12, richiesta di Dima):** PR #33, mergiata in `main` il 23/12 alle 07:22 ora di Roma con CI verde (`a16c8db`). Difetti trovati, corretti e ancora aperti in [esame-codice-2026-12-23.md](esame-codice-2026-12-23.md). I più gravi, corretti: accesso alla console che bloccava il centralino, revoche che tornavano indietro, tecnico non accettato dal cliente, comandi dati durante una caduta ed eseguiti dopo, file di altri clienti leggibili. Provato con finestre vere su Linux: tasti, due sessioni insieme, uscita, caduta di rete di 15 s durante un file da 1,2 GB.
- **Layout delle pagine (23/12):** ogni finestra resta nel riquadro e si scorre; colonne impilate se stretta; barre di scorrimento sempre visibili; icone e testi corti. Vale per cliente, tecnico, chat, console HTTPS e pagina del telefono. I consensi di sicurezza restano. Provato con finestre vere su Linux, anche a 480×400 e 520×420.
- **Layout delle pagine, PR #34 (23/12):** ramo `cursor/design-layout-scroll-06cc`, aperta. Riallineata a `main` dopo la PR #33: disposizione nuova, più le correzioni dell'esame del codice.
- **Chiavette complete (23/12, richiesta di Dima):** `configura-chiavetta-cliente.bat` e `configura-chiavetta-tecnico.bat` (script `scripts/configura-chiavetta.ps1`) formattano, scrivono la licenza, copiano i programmi e lo script di avvio. Cliente: `IRSS\AVVIA-CLIENTE.bat`. Tecnico: `IRSS\AVVIA-TECNICO.bat` avvia il centralino e poi il programma del tecnico. Stesse difese delle chiavette (solo USB, conferma della lettera, niente dischi interni). Da provare sul PC di Dima: questa sessione cloud non vede l’unità E:.
- **Prossimo lavoro senza Dima:** qualità dello schermo su QUIC, che oggi non sale con la banda; poi i difetti medi dell'esame. Fuori dai blocchi restano collaudo Windows, chiavette vere, dominio, telefoni veri.
- **Serve da Dima:** secondo revisore, secondo custode della CA, dominio; YubiKey vere prima di chiudere il passo 6; merge della PR #34 quando la CI è verde; decidere se togliere la chiave del tecnico deve chiudere la sessione aperta; sul PC Windows, copiare i due `.bat` nuovi nel pacchetto di prova e lanciare prima `configura-chiavetta-tecnico.bat`, poi `configura-chiavetta-cliente.bat`; prove insieme sul PC (compresa la nuova finestra del server), sulle chiavette e sui telefoni.

## Cosa è stato fatto e perché

| Data | Fatto | Perché |
|---|---|---|
| 2026-12-24 | Controllo: REC a tempo vero, chat e telefono senza sovrapposizione, WebM salvato anche da scheda nascosta | A schermo fermo il file durava 0,06 s; chat e telefono si toccavano; una sessione chiusa in secondo piano perdeva la registrazione |
| 2026-12-24 | Sessione del tecnico: video a tutta finestra, pulsante REC in WebM, barra a gruppi | Dima non vedeva la registrazione, le icone erano disordinate o sembravano spente, e restavano fascia del video, chat tagliata e «istruzioni confermate» |
| 2026-12-24 | Tolto `prelude::*` inutilizzato da `privacy.rs` | La CI Windows cadeva su clippy `-D warnings` (`unused-imports`) dopo i controlli di sessione |
| 2026-12-24 | Finestra del server: `irss-server` senza argomenti apre l’interfaccia e accende il centralino | Sul PC di Dima l’exe del server si chiudeva subito e non compariva nessuna interfaccia |
| 2026-12-24 | Avvio semplice su Windows: un `.bat` per server, cliente, tecnico e aggiornamento | Dima deve avviare i tre programmi sul PC per le prove, senza riga di comando |
| 2026-12-23 | Esame di tutto il codice e correzioni, con prove di regressione | Dima ha chiesto di cercare buchi ed errori prima del collaudo |
| 2026-12-22 | Documentazione che segue lo sviluppo: catalogo, `--aggiorna` / `--controlla`, controllo in CI | Se cambia una funzione, la sua cartella non può restare indietro |
| 2026-12-22 | Buchi dei blocchi 4, 6, 8–13 chiusi: gettone, revoca immediata, Opus, manifesto firmato, CI | Restano solo le prove da fare insieme a Dima (Windows, chiavette, dominio, telefoni, approvazioni) |
| 2026-12-22 | Blocchi 8–13/13: 10 tecnici, 100 sessioni, interfacce, pacchetto, documenti | Una macchina può essere vista da più tecnici con un solo comando; il centralino regge 100 sessioni; il pilota si installa e si aggiorna con manifesto firmato |
| 2026-12-22 | Documentazione per funzione in `documentazione/`, con schermate; finestra di sessione non più bloccata dal secondo `lock` | Ogni funzione completa si legge da sola; `docs/` resta la memoria di progetto |
| 2026-12-23 | Prova e controllo CI che `irss-server --help` esce con 0 | Il job `misure` misura la RAM con `--help`; se il comando torna a uscire con 1 il job cade di nuovo |
| 2026-12-22 | Correzione CI di `main`: `--help`, modelli di traduzione, `/Brepro` su Windows | Dopo la PR #27 i job misure, traduzione e riproducibile-windows erano rossi |
| 2026-12-22 | Un solo ramo per CI e documentazione; cache dei modelli incompleti rifatta | I due rami precedenti non avevano PR; un modello già in cache senza `shared.weight` avrebbe lasciato la traduzione rossa |
| 2026-12-23 | Il motore di traduzione accetta anche i modelli senza `model.shared.weight` | Il job `traduzione` cadeva con `tensor model.shared.weight not found`; alcuni OPUS-MT tengono gli stessi pesi in `embed_tokens` |
| 2026-12-23 | Dopo un cambio di scala o un pezzo perso lo schermo riparte da un’immagine chiave | La CI cadeva su `rete_scarsa_sessione_reattiva`: il cursore spariva e restavano meno di 5 movimenti visti |
| 2026-12-23 | I datagrammi dello schermo fuori ordine si consegnano in sequenza | Dopo la PR #31 la CI Windows cadeva su `rete_scarsa`: mediana 1807 ms, perché un riordino veniva trattato come pezzo perso |
| 2026-12-23 | Layout adattabile di tutte le pagine: scorrimento, riquadro, icone, testi corti | Il contenuto usciva dalla finestra e non tutte le pagine si scorrevano |
| 2026-12-24 | Prima pagina del cliente ridotta a QR e icone; chat comune aperta all’avvio della sessione | Dima vuole una pagina chiara senza leggere, e la chat visibile appena il tecnico entra |
| 2026-12-23 | Due `.bat` configurano le chiavette complete (licenza, programmi, avvio); il centralino parte con il tecnico | Richiesta di Dima: chiavette pronte da inserire, senza copiare i file a mano |
| 2026-12-24 | Gli script delle chiavette scrivono i `.cfg` senza BOM UTF-8 | L’avvio dalla chiavetta si fermava su «line 1: missing «=»» perché PowerShell metteva il BOM davanti al commento |
| 2026-12-22 | Blocchi 5–7/13: console HTTPS, registro firmato, postazione CA senza YubiKey | Il centralino si governa senza leggere i contenuti di sessione; la coda del registro tagliata si scopre; le chiavi vere restano dietro l’interfaccia |
| 2026-12-22 | Blocco 4/13: dati del centralino (SQLite, migrazione, backup e ripristino) | Macchine, sessioni e codici usati devono sopravvivere al riavvio senza restare solo in memoria |
| 2026-12-22 | Blocco 3/13: rete e centralino (certificato stabile, battito di sessione, TCP, proxy, riconnessione, dominio) | Le reti industriali bloccano spesso UDP; il certificato non deve cambiare a ogni avvio |
| 2026-12-22 | Blocco 2/13: file (dialoghi, cartelle, coda, gestore locale/remoto) | Si chiude il trasferimento file prima della rete; le prove su Windows vero restano a Dima |
| 2026-12-22 | Blocco 1/13: sessione 1 a 1 (puntatore, più schermi, WGC, datagrammi, Unicode, riconnessione, Annulla, QR da immagine, sola visione, screenshot) | Prima si chiude la sessione singola; le prove su Windows vero restano a Dima |
| 2026-12-22 | Lavoro condiviso Claude Code / Cursor: `AGENTS.md`, `CLAUDE.md` allineati, [lavoro-condiviso.md](lavoro-condiviso.md) | I due strumenti non condividono le chat; senza documenti nel repository il lavoro si perde o diverge |
| 2026-12-21 | Specifica tecnica v1 e schema dei 16 passi | Fissare le scelte prima del codice |
| 2026-12-21 | Nome IRSS, proprietà di Dima | Decisione di Dima |
| 2026-12-21 | Repository, workspace Cargo, CI Linux+Windows, cargo-deny | Processo sicuro fin dal primo commit (IEC 62443-4-1) |
| 2026-12-21 | Risposte alle 20 domande del passo 1 | Vedi [decisioni.md](decisioni.md) |
| 2026-12-21 | `core-crypto`: firme P-256 con dominio | Una firma non può essere riusata in un altro contesto |
| 2026-12-21 | `proto`: certificati con ambiente Dev/Prod | Una CA di sviluppo non può mai autorizzare in produzione |
| 2026-12-21 | Elenco di revoca con scadenza breve (7 giorni) | Senza elenco fresco nessuna sessione parte |
| 2026-12-21 | Simulazione `sim-usb` con blocco in rilascio | Sviluppare senza YubiKey senza rischiare che finisca nel prodotto |
| 2026-12-21 | Token QR CBOR + base32/base45 | Compatto (codice testo ~165 caratteri), QR in modo alfanumerico |
| 2026-12-21 | Centralino `Broker`: login tecnico, richiesta, risposta firmata | Il centralino non può aprire sessioni da solo: servono certificato del tecnico, QR e «Accetta» firmati |
| 2026-12-21 | Tecnico con chiave simulata al posto di FIDO2 | FIDO2 su Windows richiede webauthn.dll e hardware; il flusso si sviluppa ora, la chiave vera si collega dopo |
| 2026-12-21 | Finestra «Accetta» testuale | Prova del flusso senza grafica; la finestra egui viene al passo 7 |
| 2026-12-21 | Relay QUIC «cieco» + TLS 1.3 interno + firma hardware dell'exporter | Il relay non può leggere né mettersi in mezzo: verificato con test di relay passivo e relay intermediario |
| 2026-12-21 | Chiave controllata ogni 500 ms durante la sessione | Obiettivo del progetto: chiusura entro 1 secondo dalla rimozione |
| 2026-12-21 | Centralino di rete: API e relay sulla stessa porta QUIC | Un solo protocollo e una sola porta da aprire e da certificare |
| 2026-12-21 | Codici usati su file con fsync, registro a catena di hash | Il riuso di un QR resta impossibile dopo un riavvio; ogni modifica al registro si scopre |
| 2026-12-21 | Relay solo per sessioni accettate (entro 2 minuti, una volta per ruolo) | Il relay non è più utilizzabile da chi non ha passato centralino e «Accetta» |
| 2026-12-21 | Schermo a riquadri LZ4, finestra egui, input filtrato sulla macchina | Primo controllo remoto funzionante senza codice C né `unsafe`; VP8 dopo |
| 2026-12-21 | File con SHA-256 e ripresa; chat con istruzioni critiche e testi di sicurezza | Integrità dei file e sicurezza delle persone vicino alla macchina |

## Come provare il flusso (sviluppo)

```
F=irss-ca-tool/sim-usb,irss-ui-client/sim-usb,irss-server/sim-usb,irss-ui-tech/sim-usb
cargo build --workspace --features $F
B=target/debug
$B/irss-ca-tool init --ca ./ca --dev
$B/irss-ca-tool prepara-chiavetta --usb /percorso/chiavetta --seriale SIM-0001 --pin 123456
$B/irss-ca-tool emetti-macchina --ca ./ca --usb /percorso/chiavetta --pin 123456 --macchina MAC-0001 --cliente "Cliente Prova"
$B/irss-ui-client qr --usb /percorso/chiavetta --pin 123456
$B/irss-server verifica-qr --radice ca/radice.anchor --cert /percorso/chiavetta/IRSS-SIM/machine.cert --revoche ca/revoche.crl IRSS1-...
$B/irss-ca-tool revoca --ca ./ca --seriale <seriale del certificato>

# Tappa 2: tecnico, richiesta e «Accetta» (seconda chiavetta per il tecnico)
$B/irss-ca-tool prepara-chiavetta --usb /percorso/chiavetta-tecnico --seriale SIM-T1 --pin 222222
$B/irss-ca-tool emetti-tecnico --ca ./ca --usb /percorso/chiavetta-tecnico --pin 222222 --nome "Mario Rossi" --ruolo "Tecnico IRSS" --clienti "Cliente Prova"
$B/irss-server prova-sessione --ca ./ca --usb-cliente /percorso/chiavetta --pin-cliente 123456 --usb-tecnico /percorso/chiavetta-tecnico --pin-tecnico 222222
```

# Tappe 3-4: centralino di rete, «Accetta» e canale cifrato (tre finestre del terminale)
$B/irss-server avvia --ascolta 127.0.0.1:4433 --cert-server server.der --radice ca/radice.anchor --revoche ca/revoche.crl --dati ./dati
# La chiave resta in server.key. Ai riavvii il certificato non cambia.
# Archivio: dati/centralino.sqlite. Copie: dati/backup/. Ripristino: irss-server ripristina --dati ./dati
$B/irss-ui-client attendi --server 127.0.0.1:4433 --cert-server server.der --usb /percorso/chiavetta --pin 123456 --radice ca/radice.anchor --revoche ca/revoche.crl
$B/irss-ui-client qr --usb /percorso/chiavetta --pin 123456 --server 127.0.0.1:4433 --cert-server server.der
$B/irss-ui-tech assisti --server 127.0.0.1:4433 --cert-server server.der --usb /percorso/chiavetta-tecnico --pin 222222 --radice ca/radice.anchor --revoche ca/revoche.crl --codice IRSS1-...
# Il tecnico apre una finestra con lo schermo del cliente (--senza-finestra: solo terminale).
# Fuori da Windows il cliente invia uno schermo sintetico e stampa gli eventi invece di eseguirli.
# Il cliente risponde a/v/c/r. Nella chat: /invia PERCORSO, /ok N (cliente), /lingua, /comando. Togliere la chiavetta del cliente: la sessione si chiude su entrambi i lati.
$B/irss-server verifica-registro --dati ./dati
$B/irss-server esporta-registro --dati ./dati --uscita registro-export.txt

# Console HTTPS (serve un certificato PEM; in laboratorio va bene quello del centralino se è PEM,
# altrimenti un certificato di prova). Login con chiave amministratore, non con password.
$B/irss-ca-tool prepara-chiavetta --usb /percorso/chiavetta-admin --seriale SIM-A1 --pin 333333
$B/irss-ca-tool emetti-amministratore --ca ./ca --usb /percorso/chiavetta-admin --pin 333333 --nome "Dima"
$B/irss-server avvia --ascolta 127.0.0.1:4433 --cert-server server.der --radice ca/radice.anchor --revoche ca/revoche.crl --dati ./dati --console 127.0.0.1:8443 --console-cert console.pem --console-chiave console.key
# Aprire https://127.0.0.1:8443/console , copiare la sfida, poi:
$B/irss-server firma-console --usb /percorso/chiavetta-admin --pin 333333 --sfida HEX
# Incollare certificato e firma nella pagina.

# Postazione CA, separata dal centralino:
$B/irss-ca-tool postazione --ca ./ca --dev

# Finestra del server (senza argomenti): accende il centralino e mostra lo stato.
# Senza irss-server.cfg usa ca/, dati/ e server.der nella cartella del programma.
$B/irss-server

# Finestra completa del cliente (al posto di «attendi»): file irss-cliente.cfg con
# server, cert-server, radice, revoche (ed eventualmente chiave = /percorso/chiavetta)
$B/irss-ui-client --config irss-cliente.cfg

# Finestra completa del tecnico (al posto di «assisti»): file irss-tecnico.cfg con
# server, cert-server, radice, revoche (ed eventualmente chiave = /percorso/chiavetta-tecnico)
$B/irss-ui-tech finestra --config irss-tecnico.cfg

Su Windows le chiavette hanno una lettera di unità: per esempio `--usb E:\`.

## Limiti noti (accettati per la fase 0)

- Cattura e input reali scritti per Windows ma non ancora provati su un PC Windows vero (la CI li compila soltanto).
- Schermo: su QUIC la banda del video non sale (circa 300 kbit/s, vedi [esame](esame-codice-2026-12-23.md)); in movimento l'immagine è un po' morbida. Più schermi e puntatore sono nel codice; da provare su Windows vero.
- Programmi del tecnico e del cliente in inglese (testi da far rileggere); gli strumenti a riga di comando (`ca-tool`, `server`, console) restano in italiano.
- Traduzioni dei testi di sicurezza: bozza da far approvare. Registro dei file solo sui due PC.

- La chiave simulata è un file copiabile; il PIN non la cifra.
- La CA di sviluppo ha la chiave in un file.
- `verifica-qr` e `prova-sessione` (comandi di prova) usano ancora l'anti-riuso in memoria; il centralino `avvia` lo salva su disco.
- Il login del tecnico usa una chiave simulata al posto di FIDO2.
- Un solo centralino. L'archivio è SQLite locale; PostgreSQL solo se servirà.
- La firma periodica scopre la coda tagliata solo se restano `registro.firme` e la chiave pubblica. In sviluppo la chiave delle firme può stare in `dati/firme-registro.key`; in produzione deve stare fuori dal centralino.
- La console HTTPS in laboratorio usa un certificato PEM di prova; il dominio pubblico resta a Dima.
- PIV e FIDO2: interfaccia pronta, `open()` rifiuta senza YubiKey.
- Con `attendi` (comando di prova) la domanda «Accetta» è ancora nel terminale; la finestra completa la mostra in grafica.
- Il cliente usa una porta UDP temporanea in uscita per QUIC (non accetta connessioni nuove). Se UDP è bloccato passa a TLS/TCP sulla stessa porta; il cellulare resta su QUIC/UDP.
- TLS usa il provider `ring`, senza scambio di chiavi post-quantistico.
- Il certificato HTTPS pubblico del dominio resta da Dima: `--nome` prepara il certificato autofirmato; Let's Encrypt resta fuori da IRSS.
- Senza `--server`, l'ora del QR viene dall'orologio della macchina (tolleranza 2 minuti).

## Mappa del codice

| Crate | Stato |
|---|---|
| `core-crypto` | Fatto per la tappa 1 |
| `proto` | Certificati, revoca, QR, anti-riuso (memoria o file; il centralino lo tiene in SQLite), base45, messaggi API |
| `hwkey-client` | Interfaccia `HwKey`, simulazione USB, stub PIV (`piv.rs`) che rifiuta senza hardware |
| `hwkey-tech` | Interfaccia `TechKey`, simulazione USB, stub FIDO2 che rifiuta senza hardware |
| `ca-tool` | CA di sviluppo: macchine, tecnici, amministratore, rinnovo, riserva, revoche, postazione |
| `ui-client` | Finestra completa (`app.rs`), configurazione (`config.rs`), immagine QR (`qr.rs`), chiave/codice/attesa/«Accetta» (`rete.rs`), vista della sessione con consenso a mouse e tastiera (`window.rs`), sessione (`session.rs`); comandi `qr` e `attendi` per le prove |
| `server` | Finestra (`window.rs`, senza argomenti) + `Broker` + archivio SQLite (`store.rs`) + registro a catena e firme (`audit.rs`) + console HTTPS (`console.rs`) + comandi `avvia`, `backup`, `ripristina`, `blocca`, `sblocca`, `verifica-registro`, `esporta-registro`, `firma-console`, `verifica-qr`, `prova-sessione` |
| `screen` | Cattura (Windows), sorgente sintetica, riquadri LZ4, video VP8 con ritocco senza perdita (`video.rs`), decodifica controllata, esempio `misura-schermo` |
| `input` | Eventi mouse/tastiera, filtro `InputGate`, invio su Windows |
| `transport` | Relay QUIC + TCP + API, canale TLS 1.3 legato alle chiavi, sessione con battito e controllo della chiave |
| `ui-tech` | Finestra completa (`app.rs`), configurazione (`config.rs`), controllo del codice (`codice.rs`), chiave/richiesta/sessione (`rete.rs`), vista della sessione (`viewer.rs`); comando `assisti` per le prove |
| `files` | Trasferimento a blocchi da 1 MiB con LZ4 adattivo, SHA-256 durante il passaggio, chiave di ripresa, percorsi relativi sicuri, cartelle, elenco e prelievo nella cartella di arrivo, registro, lavoratore con coda |
| `chat` | Messaggi, istruzioni critiche, catalogo dei testi di sicurezza |
| `ui-common` | Chat comune (finestra, cronologia, immagini, dialoghi file), collegamento chat/file alla sessione, gestore file (`files_panel.rs`), caratteri di sistema, rapporto PDF (`report.rs`) |
| `translate` | Traduzione OPUS-MT locale (`candle`), vocabolario, termini protetti, glossario, cartella dei modelli con manifesto |
| `updater` | Manifesto firmato degli aggiornamenti, installazione in `versioni/`, niente downgrade; `irss-updater` |
| `phone` | Video/audio dal cellulare: invito del QR, WebRTC lato tecnico (`collegamento.rs`), DTLS/SRTP in Rust (`cripto.rs`), Opus con ripiego G.711, pagina web `web/telefono.html`; esempio `prova-telefono` |
| `robustezza` | Solo prove: dati casuali su ogni formato (`dati_casuali.rs`) e prove di abuso (`abusi.rs`); `PROPTEST_CASES` per allungarle; misure `rete-scarsa` e `misura-file`; carico con 100 coppie sul relay |
| `fuzz/` | Bersagli cargo-fuzz (`formati`, `schermo`, `canale`); fuori dal workspace di rilascio |
| Altri | Nessun crate vuoto |
