> Nota 0C: documento storico. Dove compare **IRSS** è il nome in uso al momento dei fatti. Il prodotto si chiama TERS Industry.

# TERS Industry: piano di lavoro

Lista unica dei lavori, da aggiornare a ogni passo chiuso. Le scelte e il loro perché sono in [decisioni.md](decisioni.md); lo stato attuale e da dove ripartire in [stato.md](stato.md). Versione grafica delle fasi: [fasi-di-sviluppo.md](fasi-di-sviluppo.md).

Legenda: `[x]` fatto · `[~]` in corso · `[ ]` da fare · **(c)** critico per la sicurezza

## Cosa resta da fare (riepilogo, 29 dicembre 2026)

- [~] Qualità dello schermo uguale a quella del cliente: motore nuovo scritto e misurato in laboratorio. Restano prove 1.10–1.16 su Windows e confronto con TeamViewer e AnyDesk.
- [~] Interfaccia nuova di tecnico e cliente sul ramo `claude/interfaccia-2026`: scritta e provata in laboratorio. Resta il collaudo di Dima ([collaudo-windows.md](collaudo-windows.md)).
- [~] Lavoro completo blocchi 0–8 sul ramo `cursor/blocco-2`, richiesta #63 in bozza, da non unire. Dettaglio in [avanzamento.md](avanzamento.md). Blocco 2 chiuso salvo prove Windows `servizi`. Blocco 3: vecchio flusso QR rimosso; eccezioni del vecchio nome solo nei documenti storici. 4.1: chiave macchina e master dello stesso cliente. 4.2 parziale: servizio, rete e biglietto aprono la chiave da un solo punto; senza chiave vera il rilascio rifiuta. 6.2 chiuso in laboratorio: C48, C51 e C53 compresi. 6.3 in corso: T05, T06, T07, T08, T09, T11, T12, T17, T18, T19, T20, T21 e T22 chiusi. Gruppi `servizi` e `check` verdi su `079c7c4`. Restano C1E.6 (serve Dima) e il pacchetto da lanciare.
- [x] Blocco 2D sul ramo `cursor/blocco-2`: correzione del 2C. Gruppi `servizi` e `check` verdi su `079c7c4`. Resta il clic vero (C1E.6).

## Cosa resta da fare (riepilogo, 28 dicembre 2026)

- [~] Blocco 2D sul ramo `cursor/blocco-2`: correzione del 2C (tubi, ripresa, chat, stop, nuova assistenza, script CI, Linux). Richiesta #63 in bozza. Restano clic vero (C1E.6), chiave di produzione, schermo/comandi al blocco 3. Non toccare `main`, #61, #62.
- [~] Blocco 1 sul ramo `cursor/blocco-1`: fasi 1A–1D e revisione A–E. Richiesta #62 verso `main`. La #61 resta aperta e non si unisce. Non toccate da questo blocco.
- [x] Fase 0B: togliere i PIN fissi, generare il PIN di prova al momento, escludere chiavi e certificati di prova da Git, controllo automatico se torna un PIN fisso. Etichetta Git e cambio del nome IRSS restano fuori. Pull request da non unire finché Dima non lo dice.
- [x] `AGGIORNA.bat` nel pacchetto Windows: aggiorna i programmi sul PC e sulle chiavette già preparate, senza formattare e senza toccare le chiavi (richiesta di Dima, 28/12). Pull request da mergiare quando Dima lo dice.

## Cosa resta da fare (riepilogo, 27 dicembre 2026)

- [x] Sessione di cliente e tecnico allineata al modello TERS-Chat: barra a tutta larghezza, chat in colonna a destra, segni locali sullo schermo del tecnico. Restano le funzioni già presenti (richiesta di Dima, 27/12). Su `main` dopo la PR #58.

## Cosa resta da fare (riepilogo, 26 dicembre 2026)

- [x] CI per ora solo prova Windows: check Windows e pacchetto con i quattro programmi (richiesta di Dima, 26/12). Telefono e traduzione tornano perché servono a quella prova. Riproducibile, misure, fuzz e check Linux restano fuori.
- [x] Tolti `deny.toml` e il job CI `deny` (richiesta di Dima, 26/12).
- [x] Prova Windows: tecnico, cliente, server, pagina telefono, traduttore; qualità schermo su QUIC; consensi mouse invariati (richiesta di Dima, 26/12).
- [x] Preparazione chiavette: attesa più lunga e log se manca `server.der` (26/12).
- [x] Collegamento con chiave hardware e codice monouso, fasi 1–5 (richiesta di Dima, 26/12). Su `main` dopo le PR #52–#56. Fase 1: tipi, stati, firme, chiavi simulate. Fase 2: verifica sul server, prenotazione, associazioni, blocchi, limiti. Fase 3: canale cifrato, consenso, chiusura, ripresa. Fase 4: finestre con codice breve, senza PIN, consenso completo o parziale, italiano e inglese. Fase 5: codici successivi, elenco, input contemporaneo, due tecnici sulla stessa macchina. Il QR del telefono resta.
- [ ] Fase 6: PIV e FIDO2 veri. Ferma: manca la YubiKey.
- [x] Fase 7: pulizia del vecchio QR e del vecchio invito. Fatta nel blocco 3.

## Cosa resta da fare (riepilogo, 24 dicembre 2026)

- [x] Design OS Cursor: regole, skill, MCP verificati, cataloghi e script, senza cambiare lo stack (richiesta di Dima, 24/12). Su `main` dopo la PR #42.
- [ ] Figma MCP: autenticazione di Dima. Contrasto logo telefono e testo bianco sull'accento: da decidere.
- [x] Controlli di sessione del tecnico: pausa video, schermo privacy, blocco mouse locale, pausa file; REC automatico; niente ricerca né safety; chat a comparsa e video a tutta finestra (richiesta di Dima, 24/12). Su `main`.
- [x] Sessione del tecnico, secondo giro: video senza fascia, pulsante REC che salva WebM, barra a gruppi con icone cliccabili anche da spente, chat nel riquadro, riepilogo senza «istruzioni confermate» (richiesta di Dima, 24/12).
- [x] Controllo di bug: REC a tempo vero anche in pausa, WebM salvato da scheda nascosta, chat e telefono senza sovrapposizione, telefono che resta dove l’ha messo il tecnico, chat che scorre da sola, niente «phone disconnected» se il telefono non è partito (richiesta di Dima, 24/12). Su `main` dopo la PR #41.
- [x] CONFIG-Sicurezza/coerenza su tutto il progetto: chiavi private `0600` su Unix, ricontrollo USB prima di formattare, modelli fuori pacchetto rifiutati, impronta SDP anomala rifiutata, tetto 32 connessioni per IP sulla pagina del telefono, `ters-industry-server.cfg` come gli altri `.cfg`, CI senza `sim-usb` e rifiuto di `sim-usb` in rilascio anche per ca-tool, cliente, tecnico e centralino. Esito in [audit-sicurezza-coerenza-2026-12-24.md](audit-sicurezza-coerenza-2026-12-24.md). Pull request da mergiare quando Dima lo dice.
- [x] Design TERS 1.0 su tutto il prodotto: token, finestre, console, telefono. Il tema corallo è sostituito. Su `main` dopo la PR #44.
- [x] Galleria delle schermate TERS 1.0 in [`documentazione/ters-pagine/`](../documentazione/ters-pagine/README.md) (richiesta di Dima, 25/12). Su `main` dopo la PR #45.
- [x] CI Windows: la prova di riconnessione TCP non resta più appesa 135 s; il relay chiude l’attesa TCP sostituita (25/12). Pull request da mergiare quando Dima lo dice.
- [x] CI Windows: `rete_scarsa_sessione_reattiva` non cade più per i delta senza chiave; tetto mediana 1500 ms invariato (25/12).

## Cosa resta da fare (riepilogo, 23 dicembre 2026)

Elenco breve di tutto ciò che è aperto, diviso per chi lo deve fare. Il dettaglio è nei passi qui sotto.

### Serve Dima
- [ ] **Rapporto PDF**: provarlo su Windows e dire se il modulo in «Termina» va bene così (passo 10.2)
- [ ] **Prova su Windows 10/11** con il pacchetto di GitHub: `PREPARA-CHIAVETTE.bat`, `AVVIA-SERVER.bat`, poi i `.bat` sulle due chiavette. Il collaudo lungo resta in [collaudo-windows.md](collaudo-windows.md)
- [ ] **Programmare le due chiavette USB** con `PREPARA-CHIAVETTE.bat` e provarle (passo 5)
- [ ] **Confronto con TeamViewer/AnyDesk** sullo stesso PC e la stessa rete limitata (passo 9; la procedura la prepara Claude)
- [ ] **Dominio con certificato HTTPS** per centralino, aggiornamenti e pagina del telefono (passi 1, 9.2)
- [ ] **Chiavi hardware vere**: 2-3 YubiKey (cliente PIV, tecnico FIDO2, CA) prima di chiudere i passi 5-7
- [ ] **Telefoni veri** per la prova del video: iPhone e Android (passo 9.2)
- [ ] Approvare: testi inglesi dei programmi (consenso e conferme), glossario tecnico (passi 10, 11). I testi di sicurezza sono usciti dai programmi il 24/12 (decisione di Dima); il catalogo nel crate `chat` resta per i messaggi già inviati.
- [ ] Decidere se togliere la chiave del tecnico deve chiudere la sessione aperta ([esame](esame-codice-2026-12-23.md#aperto))
- [ ] Nominare il secondo revisore del codice e il secondo custode della CA; rileggere il contratto di lavoro (passo 1)

### Può farlo Claude senza Dima
- [x] Procedura di collaudo su Windows e cellulare con caselle e script `.bat` numerati ([collaudo-windows.md](collaudo-windows.md))
- [x] Procedura scritta per il confronto con TeamViewer/AnyDesk ([confronto-teamviewer-anydesk.md](confronto-teamviewer-anydesk.md))
- [x] Video dal telefono: Opus nel collegamento, G.711 come ripiego (passo 9.2; telefoni veri restano a Dima)
- [x] «Annulla» del tecnico comunicato al centralino (passo 7)
- [x] Centralino: certificato stabile, revoca e durata comunicate durante la sessione (passi 6-8)
- [x] Console HTTPS del centralino, log automatico firmato, postazione CA senza hardware vero (blocchi 5-7)
- [x] Ripiego su TCP/443 per le reti che bloccano UDP, proxy in uscita (passo 8)
- [x] Schermo: datagrammi QUIC, cattura più veloce (DXGI/WGC), più schermi, puntatore (passo 9; da provare su Windows vero)
- [x] File: scelta del file e di intere cartelle con finestra di dialogo; coda, avanzamento e annulla; gestore locale/remoto (passo 10; da provare su Windows)
- [x] Traduzione: prova di tutte le 15 lingue della chat con frasi tecniche; modelli nel pacchetto con manifesto firmato; arabo ancora fuori (passo 11)
- [x] Installatore Windows senza firma per il pilota, aggiornamenti scaricati dal centralino (passo 12)
- [x] Build riproducibili su Windows; procedura scritta per difetti e vulnerabilità (CRA) (passo 3). Dopo la PR #28 il job `riproducibile-windows` di `main` è verde con `/Brepro`
- [~] Misure automatiche di dimensione e memoria in CI: RAM sotto 150 MB; obiettivo client < 15 MB raggiunto sulla finestra Windows GNU di prova dopo LTO e strip (14,69 MB); il tecnico resta a 22,06 MB. Su `main` `--help` esce con 0; una prova automatica e il job `misure` lo ricontrollano
- [x] Fuzzing breve con cargo-fuzz in CI (passo 13; il giro di ore resta su macchina dedicata)
- [x] Lettura del QR da file immagine (passo 7)
- [x] Esame di tutto il codice con correzione dei difetti trovati → [esame-codice-2026-12-23.md](esame-codice-2026-12-23.md)
- [x] CONFIG-Sicurezza/coerenza: audit di tutto il progetto e correzioni sicure → [audit-sicurezza-coerenza-2026-12-24.md](audit-sicurezza-coerenza-2026-12-24.md)
- [x] Schermo su QUIC: adattare la qualità alla banda vera (i datagrammi ora tornano nella misura)
- [ ] Gli altri difetti aperti dell'esame, medi e bassi ([elenco](esame-codice-2026-12-23.md#aperto))
- [ ] Lettura del QR dalla fotocamera (passo 7; serve il PC)
- [x] Documentazione di ogni funzione completa, con schermate, in [`documentazione/`](../documentazione/README.md)
- [x] Aggiornamento automatico della documentazione quando cambia una funzione (`scripts/documentazione.py`, controllo in CI)
- [x] Layout adattabile di tutte le pagine: contenuto nel riquadro, scorrimento, icone e testi corti (richiesta di Dima, 23/12)
- [x] Avvio semplice su Windows: un `.bat` per server, cliente, tecnico e aggiornamento (richiesta di Dima, 24/12)
- [x] Finestra del server: `ters-industry-server` senza argomenti apre l’interfaccia e accende il centralino (richiesta di Dima, 24/12)
- [x] Cliente: prima pagina ridotta a QR e icone; chat comune a comparsa aperta all’avvio della sessione (richiesta di Dima, 24/12). Su `main`.
- [x] CI Windows: tolto l’import inutilizzato `prelude::*` in `privacy.rs` (24/12). Su `main`.
- [x] CI Windows: riconnessione TCP della prova di trasporto e chiusura dell’attesa sostituita sul relay (25/12).
- [x] CI Windows: rete scarsa, i delta senza immagine chiave non chiedono più un fotogramma intero a ogni messaggio (25/12).
- [x] Due `.bat` che configurano le chiavette complete (licenza, programmi, avvio); sulla chiavetta del tecnico il centralino parte insieme al programma del tecnico
- [x] Pacchetto Windows unico: `AVVIA-SERVER.bat` sul PC del tecnico e `PREPARA-CHIAVETTE.bat` per le due chiavette (richiesta di Dima, 26/12)
- [x] `AGGIORNA.bat`: aggiorna PC e chiavette già preparate senza formattare (richiesta di Dima, 28/12)

### Serve qualcuno di esterno
- [ ] Persona competente per confermare livelli di sicurezza (SL-T) e numeri delle norme (passo 2)
- [ ] Legale: classe CRA prima della vendita (passo 1)
- [ ] Penetration test esterno (passo 14)
- [ ] Ente di certificazione: preventivi presto, poi audit (passo 15)
- [ ] Certificato di firma del codice prima della vendita (scelta attuale: «Aspettare») (passo 12)
- [ ] Traduttore e responsabile sicurezza per approvare i testi tradotti (passo 10)

## A. Preparazione

### 1. Decisioni e quadro legale `[~]`
- [x] 20 domande del passo 1 con risposta (provvisorie dalla 5 alla 20) → [decisioni.md](decisioni.md)
- [x] Titolare: Dima persona fisica; uso: prima propri clienti, poi vendita; CRA Classe I
- [x] Rapporto con MEI: progetto personale, eventuale licenza d'uso, mai cessione
- [ ] Rileggere il contratto di lavoro (clausole sulle invenzioni)
- [ ] Secondo revisore umano del codice
- [ ] Seconda persona custode della CA
- [ ] Dominio per server e aggiornamenti
- [ ] Programma QR in Python come riferimento (facoltativo)
- [ ] Conferma legale della classe CRA prima della vendita

### 2. Analisi dei rischi e requisiti **(c)** `[~]`
- [~] Zone e condotti (IEC 62443-3-2) e 12 scenari di rischio → [rischi.md](rischi.md); SL-T proposto (SL 3 accesso, SL 2 resto) **da confermare con una persona competente**
- [x] Modello delle minacce per cliente, tecnico, server, relay, CA → [minacce.md](minacce.md)
- [x] Requisiti con ID tracciabili e prova collegata (43 `REQ-xxx`) → [requisiti.md](requisiti.md)
- [~] Requisiti di sicurezza macchina (Regolamento 2023/1230): scelte di progetto scritte in rischi.md §5
- [ ] Verificare i numeri di norma (IEC 62443-3-2/4-2, 2023/1230) sul testo ufficiale

## B. Fondamenta

### 3. Processo di sviluppo sicuro e repository **(c)** `[~]`
- [x] Repository privato, workspace Cargo, `forbid(unsafe_code)`, licenza proprietaria
- [x] CI Linux + Windows: fmt, clippy, test, cargo-deny (licenze e vulnerabilità)
- [x] Registro clean room → [clean-room.md](clean-room.md)
- [x] CI verifica che la simulazione non entri nei rilasci (hwkey, ca-tool, cliente, tecnico, centralino); le prove girano anche senza `sim-usb`
- [x] SBOM a ogni build (CycloneDX, job CI `sbom`, un file per programma)
- [x] Build riproducibili su Linux (job CI `riproducibile`: due cartelle diverse, stesse impronte SHA-256)
- [x] Build riproducibili anche su Windows (job CI `riproducibile-windows`): con `/Brepro` le impronte coincidono; confermato sulla CI della PR #28 e su `main` dopo il merge
- [ ] Firma dei binari (Authenticode) con chiave fuori dalla CI
- [x] Procedura scritta: revisione, difetti, vulnerabilità, segnalazioni CRA → [procedura-cra.md](procedura-cra.md)
- [x] Prove con dati casuali in CI su tutti i formati, canale e schermo compresi; cargo-fuzz breve in CI (il giro di ore resta al passo 13)

### 4. CA offline e nucleo crittografico **(c)** `[~]`
- [x] `core-crypto`: ECDSA P-256 su SHA-256 con separazione dei domini, firme low-S, nonce 128 bit
- [x] `proto`: certificati macchina/tecnico, elenco di revoca, ambiente Dev/Prod separato, CBOR
- [x] `ca-tool` di sviluppo: init, emetti-macchina, emetti-master, emetti-tecnico, emetti-amministratore, rinnova, riserva, revoca, postazione (produzione rifiutata finché manca l'hardware)
- [x] Test: firma, alterazione, CA sbagliata, ambiente sbagliato, scadenza, revoca
- [x] `ca-tool emetti-tecnico` (in fase 0 con chiave simulata; clienti abilitati nel certificato, validità 90 giorni)
- [ ] CA di produzione su YubiKey/HSM e procedura di cerimonia a due persone
- [x] Prove con dati casuali sui lettori CBOR, base45 e QR (`dati_casuali.rs`)

### 5. Chiave del cliente e QR **(c)** `[~]`
- [x] Interfaccia `HwKey` + prova di presenza con sfida firmata
- [x] Simulazione su chiavetta USB (`sim-usb`, solo sviluppo, PIN, rilevazione rimozione)
- [x] Token QR firmato `[v, m, n, iat, exp]`, forma testo `IRSS1-…` (base32) e QR (base45)
- [x] Verifica lato server: firma, certificato, revoca, macchina, durata ≤ 10 min, tolleranza orologio, anti-riuso
- [x] `ters-industry-client qr` e `ters-industry-server verifica-qr` da riga di comando
- [x] Immagine QR sullo schermo del cliente (`qrcodegen`, MIT; contenuto base45 in modo alfanumerico, correzione media), con codice in testo, icone copia / e-mail / nuovo codice e rinnovo automatico prima della scadenza. Pagina ridotta a QR e icone (24/12). Provato: QR letto da `zbarimg` e incollato nel programma del tecnico → sessione aperta
- [ ] Controllo di presenza continuo ogni 500 ms durante la sessione
- [x] Interfaccia `piv` pronta: `PivKey::open` rifiuta finché manca la YubiKey
- [ ] Backend `piv` per YubiKey reale via PC/SC su Windows (serve hardware)
- [ ] Ora del QR presa dal server invece che dall'orologio della macchina

## C. Prodotto prima versione

### 6. Server centralino **(c)** `[~]` (fase 0 fatta; restano FIDO2, monitoraggio, backup)
- [x] Logica del centralino (`ters_industry_server::Broker`), in memoria: registrazione macchine, login tecnico, richieste, risposte, registro eventi con i motivi di rifiuto
- [x] Autorizzazione tecnico → cliente dal certificato del tecnico; revoca ricontrollata a ogni azione
- [x] Login del tecnico con sfida monouso (60 s) firmata dalla sua chiave (fase 0: chiave simulata)
- [x] Centralino di rete `ters-industry-server avvia`: API sullo stesso collegamento QUIC del relay (un solo protocollo, una sola porta), TLS 1.3 con certificato fissato
- [x] **Registro anti-riuso persistente** (in `centralino.sqlite`, scritto prima di accettare; i file `codici-usati.txt` della fase 0 si migrano al primo avvio; errore di scrittura → codice rifiutato). Provato: dopo il riavvio lo stesso codice è rifiutato
- [x] Verifica QR via API (richiesta di sessione del tecnico)
- [x] Login della macchina con sfida firmata dalla sua chiave; la macchina resta collegata in uscita e riceve le richieste
- [x] Ora del centralino per il QR (`qr --server`): niente dipendenza dall'orologio del PC del cliente
- [x] Registro eventi a catena di hash (`registro.log`); `ters-industry-server verifica-registro`; il server non parte se il registro è alterato; nessuna nuova sessione se il registro non si può scrivere
- [x] Elenco di revoca ricaricato quando il file cambia, senza riavvio
- [x] Archivio SQLite sul centralino (`centralino.sqlite`): macchine, tecnici, certificati, revoche, richieste, sessioni, blocchi, registri, codici usati. PostgreSQL solo se SQLite non basta
- [ ] Login FIDO2 vero dei tecnici (webauthn-rs), chiave di riserva
- [x] Backup automatico dell'archivio (all'avvio e ogni ora, ultime 14 copie) e ripristino (`ters-industry-server ripristina`)
- [x] Monitoraggio e firma periodica del registro con chiave separata (`registro.firme`, ogni 15 minuti)
- [x] Console HTTPS (`--console`): login amministratore con chiave, pagine macchine/tecnici/sessioni/richieste/revoche/registro, salute, niente lettura dei contenuti di sessione
- [x] Certificato del centralino stabile (certificato e chiave restano ai riavvii; `--nome` per il dominio)

### 7. Autorizzazione tecnico e conferma cliente **(c)** `[~]`
- [x] Richiesta di sessione: tecnico autenticato + QR valido + tecnico abilitato per quel cliente
- [x] Risposta «Accetta / Rifiuta» firmata dalla chiave del cliente: il centralino non può falsificarla
- [x] Il cliente può solo ridurre il profilo (vista / controllo / file); rifiuto automatico dopo 2 minuti
- [x] Prova a riga di comando: `ters-industry-server prova-sessione` (finestra testuale)
- [x] Interfaccia `hwkey-tech` (`TechKey`) con stub FIDO2 e simulazione `sim-usb`
- [ ] `hwkey-tech` via webauthn.dll (chiave FIDO2 vera)
- [x] Finestra grafica «Accetta» (egui) con nome verificato, ruolo, cosa chiede, file da spuntare apposta, conto alla rovescia; lingua della configurazione nella decisione firmata ([interfaccia-cliente.md](interfaccia-cliente.md))
- [x] **Secondo consenso per mouse e tastiera (richiesta di Dima):** a sessione aperta mouse e tastiera del tecnico partono **bloccati**; il cliente li abilita con un clic e li blocca quando vuole; il tecnico può solo chiederli («Chiedi comando»). Filtro sulla macchina cambiato prima dell'avviso al tecnico, tasti rilasciati al blocco, conferme critiche sospese 1 s dopo ogni evento del tecnico, tutto nel registro di sessione
- [x] Programma del cliente, finestra completa senza riga di comando: chiave trovata da sola + PIN, certificato della macchina verificato sul PC, codice QR, richiesta, sessione, riepilogo con «Nuova assistenza»; impostazioni in `ters-industry-cliente.cfg`; riconnessione automatica al centralino; chiave tolta → torna inerte
- [x] App tecnico, finestra completa ([interfaccia-tecnico.md](interfaccia-tecnico.md)): chiave trovata da sola + PIN, certificato del tecnico verificato sul PC, codice incollato (anche da e-mail su più righe) con primo controllo di macchina e scadenza, permessi da chiedere (predefinito: vedere + controllo, file solo se spuntati), stato della richiesta in 4 passi con conto alla rovescia, «Annulla», configurazione `ters-industry-tecnico.cfg`
- [x] Nuovo stile dell'interfaccia del tecnico (richiesta di Dima: come TeamViewer/AnyDesk ma più deciso e più semplice): tema scuro con accento ambra, schermata unica per collegarsi, attesa con conto alla rovescia, barra mobile, chat a fumetti in colonna, Ctrl+K con tutte le funzioni, riepilogo, cronologia delle sessioni, ritardo del centralino
- [x] Versione grafica dell'interfaccia (richiesta di Dima: «più grafica e meno stile IT»): tema chiaro con accento corallo per tecnico e cliente, disegni e icone tracciati in egui (`ui-common/art.rs`), colonna di navigazione, anello del certificato, tacche del centralino, attesa animata, barra della sessione a icone, riepilogo illustrato
- [x] Sessione del tecnico: cliente e macchina verificati sempre visibili, durata, permessi concessi, banda, dove vanno mouse e tastiera, «Termina» e chiusura con conferma, riepilogo con esito del registro, «Nuova assistenza»
- [x] Lettura del QR da un file immagine (`rqrr`); fotocamera dopo, sul PC
- [x] «Annulla» comunicato al centralino: il cliente non vede più la richiesta
- [x] Profilo predefinito «solo visualizzazione» nella finestra «Accetta»

### 8. Canale cifrato e relay **(c)** `[~]`
- [x] Relay QUIC «cieco» (`ters-industry-server relay`): unisce i due capi per ID di sessione, certificato del relay fissato nei client
- [x] TLS 1.3 da capo a capo dentro il relay, chiavi temporanee per ogni sessione
- [x] Legame alle chiavi hardware: firma dell'exporter TLS + ID sessione + ruolo, verificata con il certificato CA e con il nome accettato
- [x] Test: relay passivo non vede testo né certificati; relay intermediario scoperto da entrambi i capi; tecnico diverso o revocato rifiutato
- [x] Battito ogni 1 s, chiusura dopo 3 s di silenzio, «Termina» (`/fine`)
- [x] Chiave tolta → sessione chiusa e tecnico avvisato (misurato ~250 ms nel caso medio, massimo ~500 ms + rete)
- [x] Prova a tre processi: `ters-industry-server avvia`, `ters-industry-client attendi`, `ters-industry-technician assisti`
- [x] Il relay accetta solo sessioni accettate dal centralino: ID + login dei due capi, entro 2 minuti dall'«Accetta» per il primo ingresso; poi lo stesso capo può rientrare sulla sessione già accettata (fino a 8 ore, finché non è chiusa)
- [x] Riconnessione automatica per 60 secondi se cade la rete, sulla sessione già accettata
- [x] Revoca, durata massima e inattività comunicate dal centralino durante la sessione (`SessionPulse`)
- [x] Ripiego TLS su TCP/443 per le reti che bloccano UDP; proxy HTTP CONNECT in uscita
- [ ] Scambio di chiavi post-quantistico (provider TLS diverso da `ring`, da valutare)
- [ ] Prova con scansione delle porte sulla macchina (il client QUIC usa una porta UDP temporanea in uscita: da documentare)

### 9. Schermo e controllo `[~]`
- [x] Cattura dello schermo principale su Windows (`xcap`, GDI); sorgente sintetica per prove su altri sistemi (`--schermo-finto`)
- [x] Trasmissione a riquadri 64×64: solo le parti cambiate, compresse LZ4 senza perdita, max ~10 immagini/s, freno naturale sull'invio
- [x] Decodifica sul tecnico con controlli (riquadri fuori schermo, lunghezze, dimensioni massime) → aggiornamenti malformati rifiutati
- [x] Direzioni imposte dal canale: schermo solo macchina → tecnico, mouse/tastiera solo tecnico → macchina
- [x] Visualizzatore egui sul tecnico: schermo, barra «Sessione attiva – Termina», chat; caratteri di sistema (nessun font incluso)
- [x] Input via SendInput (`enigo`) filtrato sulla macchina: profilo (senza «controllo» nulla passa), elenco chiuso di tasti (niente tasto Windows), max 400 eventi/s, rilascio di tutti i tasti a fine sessione
- [x] Prova a tre processi con finestra vera (Linux, Xvfb): schermo, clic, testo, Ctrl+C, chat, chiave tolta; «solo visualizzazione» non invia nulla
- [ ] Prova su Windows 10/11 vero (cattura e input reali) ← da fare con Dima
- [x] Video VP8 in Rust puro (`vp8-encoder`/`vp8-decoder`, niente libvpx in C): VP8 in movimento, ritocco senza perdita appena lo schermo è fermo (testi nitidi); `--senza-perdita` per i soli riquadri LZ4. Misura a 1920×1080 con una finestra trascinata: da 7,5 a 2,0 Mbit/s, codifica ~40 ms per immagine
- [x] **Rete scarsa (requisito di Dima: più veloce e reattivo di ogni altro sistema, anche con Internet scarso).** Controllo del flusso con conferme (schermo e file a pezzi da 16 KiB, solo quando la rete ha spazio; mouse, tastiera, chat e battito sempre subito), banda e risoluzione del video adattive, QUIC con BBR, prima immagine a bassa banda, fino a 15 immagini al secondo
- [x] Simulatore di rete (banda, ritardo, coda, perdite) e misura `examples/rete-scarsa.rs` (1920×1080, finestra trascinata, mouse→schermo); prova automatica in CI su rete scarsa. Dopo il cambio di scala il decoder riparte dall’immagine chiave; i datagrammi fuori ordine si consegnano in sequenza, quelli vecchi non si applicano
- [ ] Confronto con TeamViewer/AnyDesk sullo stesso PC e con la stessa rete limitata (procedura in [confronto-teamviewer-anydesk.md](confronto-teamviewer-anydesk.md); la prova la fa Dima)
- [x] Ritocco senza perdita più compatto: deflate con filtro sulle righe (3-5 volte meno byte di LZ4 su schermate vere: 74 kB invece di 406 kB per 1400×900), decompressione limitata alla dimensione del riquadro
- [x] Schermo su datagrammi QUIC cifrati da capo a capo (AES-GCM); se un pezzo manca si chiede un fotogramma intero. Ripiego sul flusso ordinato se i datagrammi non ci sono
- [x] Cattura più veloce (Windows.Graphics.Capture / DXGI), elenco e cambio schermo, puntatore disegnato sull'immagine; mouse sullo schermo secondario a passi relativi (enigo assoluto copre solo lo schermo principale)
- [x] Testo digitato in Unicode: il carattere arriva uguale anche con layout di tastiera diversi; le scorciatoie usano il tasto virtuale
- [x] Screenshot salvabile dal tecnico (PNG)
- [x] Indicatore grafico «Sessione attiva – Termina» anche sul PC del cliente (finestra completa)

#### 9.2 Video e audio dal cellulare del cliente `[~]` (richiesta di Dima, 22/12) → [video-telefono.md](video-telefono.md)
- [x] Scelta della tecnica: pagina web WebRTC sul telefono, `str0m` sul tecnico, relay cieco sul centralino
- [x] Librerie controllate: `str0m` 0.26 sì (MIT/Apache, senza `unsafe`); `opus-rs` usato dietro involucro IRSS senza `unsafe`
- [x] Crittografia WebRTC solo Rust (DTLS `dimpl` + SRTP RustCrypto, certificato `rcgen`/`ring`), senza `aws-lc`
- [x] Invito nel QR (id, segreto, impronta) con verifica reciproca telefono/tecnico: il centralino non può sostituirsi a nessuno dei due
- [x] Collegamento lato tecnico (crate `phone`): video VP8 decodificato, audio Opus nei due sensi (G.711 di ripiego), richiesta di immagine chiave, chiusura dopo 5 s di silenzio
- [x] Pagina web del telefono in it/en/de/fr/es: avviso privacy, camera posteriore/anteriore, luce (dove c'è), microfono, chiudi; segreto tolto dalla cronologia
- [x] Prova con Chromium vero e fotocamera finta (`prova-telefono` + `scripts/prova-telefono.mjs`): video decodificato dal tecnico, audio nei due sensi
- [x] Prova automatica in Rust (telefono simulato con `str0m`): video, audio, firme sbagliate rifiutate, chiusura per silenzio
- [x] Centralino: pagina HTTPS (`--web`, CSP con impronte, limiti per IP e sul corpo), offerta/risposta verso il tecnico in un tunnel QUIC (tipo `T`), porta media UDP (`--media`) inoltrata «cieca», invito monouso 5 min; tunnel solo per il tecnico già entrato nella sessione (`Broker::authorize_phone`)
- [x] Lato tecnico in rete (`ters_industry_phone::tecnico::avvia`): certificato, invito, tunnel e guida del collegamento
- [x] Prova a browser vero attraverso il centralino (`prova-telefono-centralino`, job CI `telefono`) e prove Rust dell'inoltro: invito monouso, pacchetti solo da/verso l'indirizzo che si è presentato con il nome ICE del tecnico, CSP
- [ ] Certificato HTTPS pubblico: con Let's Encrypt fuori da IRSS (file PEM in `--web-cert`/`--web-chiave`); rinnovo automatico da valutare
- [x] Messaggi nel canale cifrato: `PhoneAsk`/`PhoneStop` (cliente → tecnico), `PhoneInvite`/`PhoneState` (tecnico → cliente); indirizzo controllato da entrambi i lati (HTTPS, pagina `/t`, invito nel frammento; HTTP solo verso questo PC)
- [x] Programma del cliente: scheda «Mostra la macchina con il cellulare» con «Collega il cellulare», QR, pagina mostrata sotto il QR, «Stacca il cellulare»; testi in 5 lingue (bozza); l'indirizzo con il segreto non va mai nella chat né nel registro
- [x] Il tecnico fa comparire il QR da remoto (pulsante cellulare nella barra e Ctrl+K) e risponde da solo alla richiesta del cliente; il centralino dichiara l'indirizzo della pagina (`--web-indirizzo`)
- [x] Programma del tecnico: finestra video spostabile/ridimensionabile, microfono (con «spegni») e altoparlante (`cpal`, ricampionamento a 8 kHz), «Stacca»
- [x] Fine sessione, «Termina» o chiave tolta chiudono anche il telefono; eventi nel registro di sessione (senza l'indirizzo segreto)
- [x] Prova a tre processi con finestre vere (Xvfb) e Chromium: QR chiesto dal cliente e dal tecnico, video nel tecnico per 45 s, «Stacca» dai due lati
- [x] Corretto: il tunnel del centralino perdeva l'allineamento con traffico nei due sensi (lettura in un compito a parte; prova con 3000 pacchetti per senso)
- [x] Prova automatica con browser in CI (job `telefono`): Chromium, Firefox e WebKit (motore di Safari), attraverso il centralino vero
- [ ] Audio del tecnico provato con microfono e cuffia veri (nel contenitore di prova non ci sono schede audio)
- [x] Prova con telefoni veri preparata senza dominio: `prova-windows.ps1 -Telefono` (tunnel HTTPS temporaneo per la pagina, media in Wi-Fi)
- [ ] Prova su telefoni veri: iPhone (Safari), Android (Chrome, Samsung Internet, Firefox) ← tocca a Dima
- [x] Audio migliore con Opus: il collegamento usa Opus se il telefono lo offre; G.711 resta come ripiego. Il crate `opus-rs` ha `unsafe` interno; il codice IRSS resta senza `unsafe`
- [ ] Dominio e certificato HTTPS pubblico (serve da Dima)

### 10. File e chat `[~]`
- [x] File a blocchi, SHA-256 del file intero confrontato prima di renderlo visibile; contenuto alterato → scartato
- [x] Ripresa: il parziale resta (`.ters-industry-parziali`) e lo stesso file riparte dal blocco a cui era arrivato
- [x] Nomi resi sicuri (niente cartelle, caratteri vietati, nomi riservati di Windows), nessuna sovrascrittura («nome (1).ext»), avviso per i file eseguibili
- [x] **File veloci di ogni dimensione (22/12, richiesta di Dima):** si parte subito senza leggere prima tutto il file (chiave di ripresa da nome, dimensione, data, primo e ultimo blocco), SHA-256 calcolato mentre i dati passano su entrambi i capi, blocchi da 1 MiB, compressione LZ4 di ogni blocco solo se risparmia almeno il 10% (mai per zip, video, foto), limite da 4 GiB a 16 TiB, coda dei file da 4 MiB. Misura `cargo run --release -p ters-industry-robustezza --example misura-file [MB] [casuale]`: file misto 100 MB a 100 Mbit/s da 9,1 s a 4,8 s, su 4G da 28,9 s a 15,2 s; file non comprimibile invariato (88 Mbit/s su 100). Nella chat sotto ogni file: dimensione, tempo, MB/s e SHA-256
- [x] File in entrambe le direzioni solo se il cliente ha concesso «file»; controllo su entrambi i capi
- [x] Registro dei file su entrambi i capi (`registro-file.log`: ora, direzione, nome, dimensione, SHA-256, esito)
- [x] Chat cifrata nel canale, con lingua di chi scrive (per il passo 11)
- [x] Istruzioni critiche (solo tecnico) con conferma del cliente (`/ok N`); nessuna nuova istruzione critica finché la precedente non è confermata
- [x] Testi di sicurezza pre-approvati (6 testi in it/en/de/fr/es), mostrati nella lingua del cliente senza traduzione automatica, sempre da confermare. Il 24/12 Dima li ha tolti dai programmi; il protocollo resta per i messaggi già inviati.
- [x] Finestra del tecnico: chat, «Istruzione critica», menu dei testi di sicurezza, invio file; terminale: `/critico`, `/sicurezza`, `/codici`, `/invia`
- [x] Prova a tre processi: chat, critica + conferma, sicurezza + conferma, file nei due sensi (900 KB, eseguibile con avviso), file rifiutati con «solo visualizzazione»
- [ ] Traduzioni dei testi di sicurezza: i programmi non li mostrano più dal 24/12; il catalogo resta nel crate `chat`.
- [x] Nomi dei file, dimensione, durata e SHA-256 anche nel registro di sessione consegnato al centralino (22/12)
- [x] Scelta del file e della cartella con finestra di dialogo; cartella di arrivo dalla finestra, salvata; invio di cartelle con lo stesso percorso; coda, avanzamento, annulla; gestore file a due colonne dietro il permesso «file»
- [x] Finestra grafica sul PC del cliente (sessione attiva, permessi, chat, conferme, Termina); `--senza-finestra` per il terminale
- [ ] Prova su Windows vero

#### 10.1 Chat libera, in stile TeamViewer `[x]` (in sviluppo)
- [x] Una sola chat comune per tecnico e cliente (`ui-common`): finestra spostabile, ridimensionabile, riducibile, chiudibile e riapribile con il pulsante «Chat (N nuovi)»
- [x] Sul cliente la chat comune si apre da sola quando il tecnico entra (24/12); sul tecnico resta a comparsa dalla barra
- [x] Messaggi liberi senza limite di numero, uno dopo l'altro; cronologia completa per tutta la sessione; testo fino a 10 000 caratteri per messaggio
- [x] Immagini mostrate dentro la chat (PNG, JPEG, GIF, BMP; anteprima ridotta); Ctrl+V incolla un'immagine e la invia come file
- [x] Clic sull'anteprima: immagine a grandezza piena in una finestra spostabile e ridimensionabile, adattata o «Dimensione reale» con scorrimento (max 4096 px di lato); provato con due finestre vere
- [x] File trascinati nella finestra e inviati (sempre solo se il cliente ha concesso «file»)
- [ ] **Trascinamento da verificare nella prova su Windows** (sotto Xvfb non si può simulare il trascinamento di un file dal desktop)
- [x] Prova a due finestre: 40 messaggi di fila con chat chiusa → «Chat (40 nuovi)», tutti presenti alla riapertura
- [ ] Prova su Windows vero

> **Requisito di sicurezza (non togliere):** la chat è libera, **tranne** le istruzioni marcate come critiche e i testi di sicurezza. Solo per questi il cliente deve confermare («Ho capito, confermo» o `/ok N`), e il tecnico non può inviarne un altro finché il precedente non è confermato. Serve a provare che il cliente ha capito un'istruzione che può mettere a rischio persone o impianti.

#### 10.2 Rapporto PDF di fine sessione `[x]` (in sviluppo, richiesta di Dima 22/12)
- [x] Modulo dentro «Termina»: problema (proposto dal primo messaggio del cliente), causa, soluzione, esito «Risolto / Non risolto»; «Termina senza rapporto» per le prove
- [x] PDF con data, durata, cliente, macchina, tecnico, permessi, esito, testi, file e tutte le immagini della chat (ridotte a 1600 px), più pagine, caratteri di sistema
- [x] Tecnico: `Documenti\Assistenza\<Cliente>\`; cliente: `Documenti\Assistenza\` (registro di Windows, anche OneDrive); voce `cartella-rapporti`; nessuna sovrascrittura
- [x] Al cliente solo i testi (anche senza permesso «file»), tradotti nella sua lingua con l'originale sotto; il rapporto parte prima della chiusura
- [x] Sessione caduta: modulo nel riepilogo, PDF solo sul PC del tecnico
- [ ] Prova a vista con le finestre vere e su Windows (cartella Documenti, OneDrive)
- [ ] Approvare le etichette del PDF in de/fr/es; più lingue del cliente (oggi le etichette seguono le 5 lingue del programma, il resto in inglese)

### 11. Traduzione `[~]` (funziona; restano pacchetto, int8, approvazione dei testi tradotti)
- [x] Motore locale in Rust puro (`candle`, MIT/Apache-2.0) per i modelli OPUS-MT, solo sul PC del tecnico; nessuna rete durante l'uso
- [x] Vocabolario SentencePiece proprio (Viterbi), pesi letti in memoria (niente `unsafe`), massimo 400 pezzi per frase
- [x] Modelli in cartella con `MANIFEST.sha256`: ogni file ricontrollato prima del caricamento, modello alterato rifiutato
- [x] `scripts/prepara-modelli-traduzione.py`: scarica la revisione registrata, pesi float16, vocabolario JSON, attribuzione, manifesto
- [x] Il motore carica anche un modello senza `model.shared.weight` usando gli embedding `embed_tokens` (Candle legge solo `shared`)
- [x] Coppie it↔en/de/fr/es; se manca la coppia diretta si passa dall'inglese
- [x] Termini protetti con segnaposto (codici, numeri e unità, sigle, percorsi, indirizzi IP, e-mail, testo tra virgolette) e controllo che tornino tutti; se no, traduzione a pezzi segnata «incerta»
- [x] Glossario (`glossario.txt` nella cartella dei modelli) con traduzioni fisse
- [x] Chat: ogni capo comunica la sua lingua; il tecnico traduce i messaggi in arrivo e allega la traduzione a quelli in uscita; **originale sempre visibile** su entrambi i capi; testi di sicurezza mai tradotti in automatico (catalogo)
- [x] Opzioni `--lingua` (tecnico e cliente) e `--modelli` (tecnico)
- [x] Prova con i modelli veri nel job CI `traduzione` (it-en, en-it): 5 frasi corrette, tutti i termini protetti mantenuti, 0,3-0,9 s a frase su CPU
- [x] **Lingua scelta da ciascuno nella chat (22/12, richiesta di Dima):** menu «Lingua» nella chat del cliente e del tecnico, anche a sessione aperta; l'altro capo lo sa subito (`Hello` ripetuto) e la traduzione si adegua; ognuno sceglie solo la propria; il menu del cliente è sospeso mentre il tecnico usa mouse e tastiera; `/lingua CODICE` nel terminale; cambio scritto nel registro di sessione
- [x] **15 lingue della chat:** en, it, de, fr, es, pt, pl, ro, nl, ru, uk, tr, zh, hi, sw (scelta di Dima: le più parlate in Europa, Asia, America, più l'Africa). Il programma resta nella sua lingua: cambiare la lingua della chat non cambia i testi della finestra
- [x] Modelli con più lingue di arrivo: simbolo `>>pol<<`, `>>cmn_Hans<<`, `>>por<<` scritto nel vocabolario e aggiunto da IRSS; lo script rifiuta un modello che lo chiede senza averlo (`--controlla` in CI per tutte le coppie)
- [x] Testi di sicurezza in inglese per le lingue senza testo approvato (mai tradotti in automatico), con avviso al tecnico
- [x] Caratteri di riserva per cinese e hindi (Windows: Microsoft YaHei, Nirmala UI); provato a vista su Linux
- [ ] Arabo: modelli pronti, ma egui mostra male il testo misto da destra a sinistra (un codice «M2» diventa «2M»): da aggiungere quando il testo è riordinato correttamente
- [ ] Giapponese e coreano: manca un modello OPUS-MT inglese→giapponese adatto; coreano solo con modelli «tc-big» (da valutare)
- [ ] Qualità di swahili (modello del Congo, `swc-en`), rumeno e portoghese verso l'inglese (modello «ROMANCE»): da provare con frasi tecniche
- [x] Prova delle 15 lingue con frasi tecniche in CI (i modelli «tc-big» restano più grandi; misura memoria sul PC del tecnico ancora da fare)
- [x] Modelli nel pacchetto del tecnico (`PACCHETTO.sha256`); `ca-tool firma-modelli` firma con la chiave degli aggiornamenti (`Domain::ModelPackage`); un modello fuori elenco fa rifiutare il pacchetto
- [ ] Quantizzazione int8 (oggi float16 su disco, float32 in calcolo): solo se servono meno memoria o più velocità
- [x] ~~Testi del cliente in 5 lingue~~ sostituito il 22/12: **programmi del tecnico e del cliente sempre in inglese** (decisione di Dima), compresi chat comune, registro di sessione, motivi di chiusura e permessi; `lingua` nella configurazione è solo la lingua iniziale della chat
- [x] Messaggi d'errore dei livelli bassi in inglese; gli strumenti a riga di comando (`ca-tool`, `server`) restano in italiano
- [ ] Glossario tecnico iniziale da far approvare a Dima
- [ ] Attribuzione CC-BY visibile anche in «Informazioni» dell'installatore (oggi nella chat e in `ATTRIBUZIONE.txt`)

### 12. Registri, installazione, aggiornamenti **(c)** `[~]`
- [x] Registro di sessione su ciascun capo: eventi (accettazione, permessi, istruzioni critiche e conferme, file, avvisi, chiusura) con l'ora di ciascuno
- [x] **Cronologia completa per i controlli (22/12, scelta di Dima):** testo di ogni messaggio della chat con chi l'ha scritto (e note di traduzione), file con dimensione, durata e SHA-256, riepilogo finale con durata della sessione, numero di messaggi e di file. Limite 6 MiB di testo per sessione, poi «registro pieno» ma il riepilogo entra sempre
- [x] Registri più grandi di un messaggio API (64 KiB) consegnati a pezzi da 48 KiB (`UploadLogPart`); prima un registro così grande non arrivava al centralino
- [x] Informativa privacy (bozza) → [privacy.md](privacy.md)
- [x] Firmato dalla chiave di chi lo scrive e cifrato (ECDH P-256 + HKDF + AES-256-GCM) per la chiave dei registri; il centralino lo conserva senza poterlo leggere e ne scrive lo SHA-256 nel suo registro a catena
- [x] Il centralino accettava il registro solo dal tecnico o dalla macchina di quella sessione, una volta per capo, entro 7 giorni. Dalla fase 1D i registri nuovi non si conservano più sul centralino
- [x] I registri restano in `registri-sessione/` sul PC che li ha scritti; senza chiave dei registri resta una copia leggibile solo lì. Non partono più verso il centralino
- [x] `ca-tool chiave-registri` e `ca-tool leggi-registro` (apre e verifica firma e certificato); provato a tre processi
- [x] Aggiornamenti: manifesto firmato con chiave offline separata dalla CA (componente, canale, versione, scadenza max 90 giorni, SHA-256 dei file)
- [x] Niente downgrade né ripetizioni (versione più alta mai installata ricordata), manifesto scaduto rifiutato, file riverificati dopo la copia, versione attiva cambiata in modo atomico, versione precedente conservata
- [x] `ca-tool chiave-aggiornamenti`, `ca-tool firma-aggiornamento`, `ters-industry-updater installa|stato`
- [x] Scaricamento degli aggiornamenti dal centralino (`ters-industry-updater scarica`), sempre con manifesto firmato
- [ ] Chiave dei registri e chiave degli aggiornamenti su hardware offline (oggi: file di sviluppo)
- [x] Installatore del pilota senza firma (`ters-industry-installer`)
- [ ] Installatore Windows (MSI) con firma Authenticode: **decisione di Dima: «Aspettare»** (prove e pilota senza firma; certificato Certum o SSL.com prima della vendita, Azure Artifact Signing se nasce una società)
- [x] Decisione provvisoria: nessun servizio a riposo; il programma del cliente gira solo quando l'operatore lo avvia (vedi decisioni)
- [~] Servizio SYSTEM per finestre UAC e schermata di accesso: progetto in [progetto-servizio-windows.md](progetto-servizio-windows.md), attende Dima. Codice fuori finché non sceglie `unsafe` e installazione.

## D. Verifica

### 13. Rinforzo e test interni **(c)** `[~]`
- [x] Analisi delle minacce STRIDE con difese e prove collegate (`docs/minacce.md`)
- [x] Prove con dati casuali (proptest) su ogni formato: certificati, revoche, decisioni, registri, messaggi del centralino, chat, file, comandi, schermo, aggiornamenti, testi e nomi di file (crate `robustezza`, 400 casi in CI, provate a 20 000)
- [x] Prove di abuso: ogni bit cambiato in certificato/manifesto/registro e ogni carattere del QR mai accettati; centralino con richieste casuali senza chiave: mai accesso; file ostili mai fuori cartella né con impronta falsa; raffica di comandi tagliata a 400/s; solo visione = nessun comando; istruzioni critiche una alla volta
- [x] Difesa trovata con le prove: limite di 10 000 sfide di login aperte (prima crescevano senza limite)
- [x] Vulnerabilità note nelle librerie: `cargo deny check` (RustSec) in CI
- [x] Prove automatiche del programma del cliente contro un centralino vero nello stesso processo (`ui-client/src/prove.rs`, feature `sim-usb`): QR scaduto rifiutato, codice riusato rifiutato (testo e QR), rifiuto, chiave tolta in attesa (programma inerte) e in sessione (chiusura < 1 s), PIN sbagliato e certificato di un'altra CA, mouse e tastiera solo dopo il consenso
- [~] Test per ogni `REQ-xxx`: 38 su 43 hanno una prova automatica (test o CI) ([requisiti.md](requisiti.md))
- [x] Fuzzing breve guidato dalla copertura in CI (`cargo-fuzz`, 30 s per bersaglio)
- [ ] Fuzzing prolungato (ore) su macchina dedicata e analisi statica
- [x] Limite di connessioni sul relay (minaccia D3): indirizzo verificato, 32 aperte e 60 nuove ogni 10 s per IP, 10 000 in tutto, 20 richieste API/s
- [~] Misure: mouse→schermo su rete buona 103 ms (obiettivo < 150 ms raggiunto); scarsa 611 ms (andata e ritorno 300 ms); pessima 1,6 s (andata e ritorno 600 ms). RAM di `ters-industry-server --help` sotto 150 MB. Client sotto 15 MB sulla finestra Windows GNU di prova dopo LTO e strip (14,69 MB); il tecnico resta a 22,06 MB

### 14. Penetration test e pilota **(c)** `[ ]`
- [ ] Penetration test esterno e correzioni
- [ ] Pilota con 1–2 clienti

## E. Certificazione e vita del prodotto

### 15. Certificazione **(c)** `[ ]`
- [ ] Preventivi da due enti di certificazione (da chiedere presto)
- [ ] Audit IEC 62443-4-1, valutazione 4-2, 2-4
- [ ] Fascicolo CRA, manuale, dichiarazione UE
- [x] Manuale per il costruttore della macchina (bozza) → [manuale-costruttore.md](manuale-costruttore.md)
- [ ] Procedura di cerimonia della CA di produzione, scritta e provata con due persone

### 16. Rilascio e manutenzione `[ ]`
- [ ] Distribuzione e registrazione chiavi
- [x] Gestione vulnerabilità e segnalazioni CRA (bozza) → [procedura-cra.md](procedura-cra.md); obblighi di vendita da verificare con il legale
- [ ] Indirizzo pubblico per segnalare vulnerabilità e periodo di supporto dichiarato
- [ ] SBOM consegnato insieme a ogni versione rilasciata
- [ ] Seconda versione: video, più monitor, audio, lingue, altri OS
