> Nota 0C: documento storico. Dove compare **IRSS** è il nome in uso al momento dei fatti. Il prodotto si chiama TERS Industry.

# TERS Industry: fasi di sviluppo

16 passi in 5 blocchi, dalla prima decisione al prodotto certificato. Durate indicative prese dal documento di progetto iniziale, non verificate. **(critico)** = passo critico per la sicurezza.

Versione grafica: https://claude.ai/artifact/JKneAq8Vf6fsTfyB42rueS

## A. Preparazione

_1–2 mesi · nessun codice di produzione_

### 1. Decisioni e quadro legale

Durata indicativa: 2–4 settimane

- Legale: il software resta interno o viene fornito ai clienti? Questo decide se e come si applica il CRA.
- Classe CRA: default o Classe I (Reg. di esecuzione 2025/2392).
- Procedura clean room scritta e approvata: chi studia RustDesk e altri progetti, chi scrive il codice, come si registra.
- Valutazione privacy (GDPR) per registri, chat e futura registrazione video.
- Scegliere il team (interno, esterno, misto), la sede del server (DMZ aziendale o VPS europeo) e chi fornisce le chiavi YubiKey.

**Finito quando:** Un verbale firmato con tutte le risposte alle domande aperte del documento.

### 2. Analisi dei rischi e requisiti di sicurezza (critico)

Durata indicativa: 3–6 settimane

- Analisi dei rischi secondo IEC 62443-3-2: zone, condotti, livello di sicurezza obiettivo (SL-T).
- Modello delle minacce completo (partendo dalla tabella del documento) per cliente, tecnico, server, relay, CA.
- Elenco dei requisiti IEC 62443-4-2 applicabili a ciascun componente, ognuno con un ID tracciabile.
- Requisiti di sicurezza della macchina: il controllo remoto non aggira le funzioni di sicurezza locali (Reg. Macchine 2023/1230).

**Finito quando:** Documento di requisiti approvato: ogni requisito ha un ID che i test potranno citare.

## B. Fondamenta

_2–3 mesi, in parte in parallelo_

### 3. Processo di sviluppo sicuro e repository (critico)

Durata indicativa: 3–4 settimane

- Procedure IEC 62443-4-1: revisione del codice a due persone, gestione dei difetti, gestione delle vulnerabilità e segnalazioni CRA.
- Repository privato, workspace Cargo con i moduli della specifica, regola #![forbid(unsafe_code)].
- Integrazione continua: per ora check Windows e pacchetto di prova. Licenze solo permissive.
- Build riproducibili e firma dei binari (Authenticode) con chiave fuori dalla CI.
- Registro clean room attivo dal primo commit.

**Finito quando:** Una modifica di prova passa tutta la catena: revisione, controlli automatici, SBOM e binario firmato.

### 4. CA IRSS offline e nucleo crittografico (critico)

Durata indicativa: 3–4 settimane

- ca-tool: programma offline per creare la radice IRSS (su YubiKey o HSM, cerimonia a due persone) e firmare i certificati.
- Formato dei certificati di macchina (ID, seriale chiave, chiave pubblica P-256, cliente) e di tecnico (nome, ruolo, chiave FIDO2, clienti, scadenza).
- Elenco di revoca firmato con scadenza breve.
- core-crypto e proto: messaggi in CBOR, firme e verifiche P-256, test con vettori noti e fuzzing dei parser.

**Finito quando:** Si emette un certificato, lo si revoca, e la verifica lo rifiuta. Il fuzzing gira per ore senza errori.

### 5. Chiave del cliente e QR (critico)

Durata indicativa: 3–4 settimane

- hwkey-client su Windows via PC/SC: lettura del seriale, PIN, firma ECDSA nella YubiKey PIV.
- Registrazione della macchina: coppia di chiavi generata nella chiave, certificato emesso dalla CA.
- Token del QR {v,m,n,iat,exp} firmato, codificato in QR (base45) e in testo equivalente.
- Controllo di presenza: sfida firmata ogni 500 ms ed evento di rimozione PC/SC.

**Finito quando:** Il QR si genera solo con chiave e PIN giusti; togliendo la chiave il programma se ne accorge entro 1 secondo.

## C. Prodotto prima versione

_6–9 mesi_

### 6. Server centralino (critico)

Durata indicativa: 6–8 settimane

- Server in Rust (axum, tokio, PostgreSQL) solo con TLS, in DMZ o VPS europeo.
- Registro di macchine e tecnici, autorizzazioni tecnico → cliente, revoche.
- Verifica del QR: firma, certificati, scadenza calcolata dal momento di ricezione, numero casuale mai usato.
- Login dei tecnici con FIDO2 (webauthn-rs), seconda chiave di riserva.
- Registro delle sessioni a catena di hash firmata, monitoraggio e backup.

**Finito quando:** Un QR valido crea una richiesta; un QR riusato, scaduto o di una chiave revocata viene rifiutato e registrato.

### 7. Autorizzazione del tecnico e conferma del cliente (critico)

Durata indicativa: 4–6 settimane

- hwkey-tech: chiave FIDO2 tramite webauthn.dll di Windows (funziona senza diritti di amministratore).
- App del tecnico: lettura del QR (incolla codice o immagine), invio, stato della richiesta.
- Finestra «Accetta / Rifiuta» sul cliente: nome del tecnico verificato con la CA, azienda, profilo, lingua, rifiuto automatico dopo 2 minuti.
- Il cliente può ridurre il profilo; il predefinito è solo visualizzazione.

**Finito quando:** Senza chiave del tecnico o senza «Accetta» la sessione non parte (test automatici e manuali).

### 8. Canale cifrato e relay (critico)

Durata indicativa: 6–8 settimane

- Relay QUIC in uscita su UDP/443, ripiego TLS su TCP/443; il relay unisce solo i due flussi.
- TLS 1.3 da un capo all'altro con chiavi temporanee.
- Legame alle chiavi hardware: il cliente firma l'exporter TLS con la PIV, il tecnico con un'asserzione FIDO2.
- Battito continuo verso il server: revoca, durata massima, inattività e «Termina» chiudono la sessione entro 1 secondo.
- Alla chiusura si cancellano le chiavi di sessione e si torna inerti.

**Finito quando:** La scansione delle porte non trova nulla in ascolto, né a riposo né in sessione; un relay manomesso non riesce a leggere o sostituirsi.

### 9. Schermo e controllo

Durata indicativa: 6–8 settimane

- Cattura con Windows.Graphics.Capture o DXGI Desktop Duplication.
- Compressione VP8 (libvpx) con bitrate adattivo; poi VP9.
- Visualizzatore sul PC del tecnico (egui).
- Mouse e tastiera con SendInput, filtrati dal profilo scelto dal cliente.
- Indicatore sempre visibile «Sessione attiva con … – Termina».

**Finito quando:** Latenza sotto 150 ms su relay europeo, 1080p a 15–30 fps, client sotto 15 MB e 150 MB di RAM (obiettivi da misurare).

### 10. Trasferimento file e chat

Durata indicativa: 3–4 settimane

- File a blocchi con hash SHA-256, ripresa dopo interruzione, solo se il profilo lo permette.
- Registro di ogni file: nome, dimensione, hash, direzione.
- Chat cifrata nel canale; istruzione critica che il cliente deve confermare di aver capito.
- Testi di sicurezza pre-approvati inseribili dal tecnico.

**Finito quando:** Un file alterato viene rifiutato; un'istruzione critica non confermata blocca il passo successivo.

### 11. Traduzione automatica

Durata indicativa: 4–6 settimane

- OPUS-MT in locale sul PC del tecnico (candle, modelli int8) per italiano, inglese, tedesco, francese, spagnolo.
- Termini protetti: codici errore, ricambi, parametri sostituiti con segnaposto e rimessi identici.
- Glossario IRSS dei termini tecnici per lingua.
- Originale sempre visibile sotto la traduzione; attribuzione CC-BY dei modelli.

**Finito quando:** Su un set di frasi tecniche di prova nessun termine protetto viene alterato e la qualità è accettata da un madrelingua.

### 12. Registri, installazione e aggiornamenti (critico)

Durata indicativa: 3–4 settimane

- Registro di sessione creato dagli endpoint (chat in due versioni, file, motivo di chiusura), cifrato e caricato sul server.
- Installatore Windows firmato; nessun servizio attivo a riposo.
- Updater: pacchetti firmati con chiave IRSS offline, verifica prima dell'installazione, niente ritorno a versioni vulnerabili.
- Decisione su un servizio SYSTEM per UAC e schermata di login (oppure limite documentato).

**Finito quando:** Un aggiornamento con firma sbagliata viene rifiutato; ogni sessione chiusa ha il suo registro completo.

## D. Verifica

_2–3 mesi_

### 13. Rinforzo e test interni (critico)

Durata indicativa: 4–6 settimane

- Test di ogni requisito del passo 2, con l'ID del requisito nel test.
- Fuzzing prolungato di QR, protocollo e file; analisi statica.
- Prove d'attacco interne: QR rubato, relay ostile, chiave revocata a metà sessione, orologio sbagliato.
- Misure di prestazioni e dimensioni rispetto agli obiettivi.

**Finito quando:** Tutti i requisiti hanno un test che passa; nessuna vulnerabilità alta aperta.

### 14. Penetration test indipendente e pilota (critico)

Durata indicativa: 6–8 settimane

- Penetration test da una società esterna su cliente, tecnico, server e relay.
- Correzione dei problemi e nuovo test di verifica.
- Pilota con 1–2 clienti reali e tecnici formati, raccolta dei problemi d'uso.

**Finito quando:** Rapporto del penetration test chiuso senza problemi critici o alti aperti; feedback del pilota gestiti.

## E. Certificazione e vita del prodotto

_3–6 mesi, poi continuo_

### 15. Certificazione (critico)

Durata indicativa: 3–6 mesi

- Audit del processo IEC 62443-4-1.
- Valutazione IEC 62443-4-2 dei tre componenti.
- Fascicolo tecnico CRA, manuale utente con istruzioni di sicurezza e periodo di supporto, dichiarazione di conformità UE.
- IEC 62443-2-4 per l'azienda che fornisce il servizio di assistenza.

**Finito quando:** Certificati ottenuti e dichiarazione UE firmata.

### 16. Rilascio e manutenzione (critico)

Durata indicativa: continuo

- Distribuzione ai clienti con consegna e registrazione delle chiavi.
- Gestione delle vulnerabilità e segnalazioni CRA entro i termini di legge.
- SBOM e controlli delle dipendenze a ogni rilascio; revisione periodica del modello delle minacce.

**Finito quando:** Procedura di segnalazione provata con un'esercitazione.

### 17. Seconda versione

Durata indicativa: da pianificare

- Registrazione video delle sessioni (cifrata, con consenso), più monitor, audio.
- Altre lingue di traduzione ed eventuale DeepL come riserva con consenso.
- Altri sistemi operativi del cliente; app mobile del tecnico.

**Finito quando:** Nuova analisi dei rischi per ogni funzione aggiunta.
