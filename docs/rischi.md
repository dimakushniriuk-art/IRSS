> Nota 0C: documento storico. Dove compare **IRSS** è il nome in uso al momento dei fatti. Il prodotto si chiama TERS Industry.

# TERS Industry: analisi dei rischi (passo 2)

Versione 0.1, 21 dicembre 2026. Bozza di lavoro nello stile IEC 62443-3-2 (zone, condotti, rischio)
e CRA (Allegato I). Va rivista da una persona competente prima della certificazione.
I riferimenti ai numeri delle norme sono a memoria e **vanno verificati sul testo ufficiale**,
che non abbiamo ancora.

## 1. Sistema in esame
IRSS collega un **tecnico** a una **macchina** (PC Windows del cliente) attraverso un **centralino**
(API + relay QUIC/443). Le chiavi sono firmate da una **CA offline**. Nessun capo ascolta porte in ingresso.

## 2. Zone e condotti

| Zona | Contiene | Chi la controlla | SL-T proposto |
|---|---|---|---|
| Z1 Macchina | PC del cliente, programma cliente, chiave del cliente | Cliente | **SL 3** (accesso e comando) |
| Z2 Postazione tecnico | PC del tecnico, programma tecnico, chiave FIDO2, modelli di traduzione | Tecnico | **SL 3** (autenticazione), SL 2 resto |
| Z3 Centralino | API, relay, codici usati, registri cifrati | Dima (fornitore) | SL 2 — non è fidato per i contenuti |
| Z4 CA offline | Radice, chiave aggiornamenti, chiave registri | Dima + secondo custode | SL 3 (fisicamente isolata) |
| Z5 Rete del cliente / OT | Macchina e impianto collegati al PC | Cliente | fuori dal perimetro IRSS |

| Condotto | Da → a | Protezione |
|---|---|---|
| C1 | Z1 ↔ Z3 | QUIC/TLS 1.3 con certificato del relay fissato; solo connessioni in uscita |
| C2 | Z2 ↔ Z3 | Come C1; login con firma su sfida |
| C3 | Z1 ↔ Z2 (dentro C1+C2) | TLS 1.3 da capo a capo, exporter firmato dalle chiavi hardware |
| C4 | Z4 → tutti | Solo file firmati portati a mano (certificati, revoche, aggiornamenti) |
| C5 | Utente → Z1 | Finestra «Accetta», pulsante Termina, rimozione della chiave |

**Scelta (provvisoria):** SL 3 per tutto ciò che decide chi entra e cosa comanda, SL 2 per il resto.
Il centralino resta SL 2 perché, anche se compromesso, non può leggere né comandare (vedi minacce S3, S4).

## 3. Metodo
Rischio = **probabilità** (1 bassa – 3 alta) × **impatto** (1 lieve – 3 grave: danno a persone o macchina).
Rischio iniziale senza difese, residuo con le difese di oggi. Soglia accettabile: residuo ≤ 3.
Le minacce di dettaglio sono in [minacce.md](minacce.md); qui si valutano gli scenari.

## 4. Scenari

| # | Scenario | P | I | Iniziale | Difese (REQ) | Residuo | Note |
|---|---|---|---|---|---|---|---|
| R1 | Estraneo prende il comando della macchina | 3 | 3 | 9 | Tre prove fisiche, nessuna porta aperta (REQ-001…006) | 1×3 = 3 | Accettabile dopo chiavi hardware vere |
| R2 | Tecnico legittimo esegue un comando sbagliato che ferisce qualcuno | 2 | 3 | 6 | Il cliente vede tutto, Termina, istruzioni critiche confermate, comando bloccato finché il cliente lo abilita (REQ-020…024) | 1×3 = 3 | Resta in capo alla valutazione dei rischi della **macchina** del cliente |
| R3 | Centralino compromesso legge o altera la sessione | 2 | 3 | 6 | Cifratura da capo a capo legata alle chiavi; «Accetta» firmata (REQ-010…012) | 1×2 = 2 | |
| R4 | QR rubato dalla e-mail | 3 | 2 | 6 | Scadenza 10 min, monouso, serve comunque l'«Accetta» (REQ-003, 004) | 1×2 = 2 | |
| R5 | Chiave del tecnico rubata | 2 | 3 | 6 | PIN/FIDO2, revoca immediata anche dopo il login (REQ-007, 008) | 1×3 = 3 | Serve la chiave FIDO2 vera |
| R6 | Aggiornamento falso distribuito | 2 | 3 | 6 | Firma offline, niente downgrade, scadenza (REQ-040…042) | 1×3 = 3 | Firma Authenticode rimandata (scelta «Aspettare») |
| R7 | File dannoso inviato al cliente | 2 | 2 | 4 | File solo se concessi, avviso sugli eseguibili, nessuna esecuzione automatica (REQ-030…033) | 1×2 = 2 | |
| R8 | Raffica di connessioni ferma il servizio | 3 | 1 | 3 | Limiti per indirizzo, sfide limitate, retry QUIC (REQ-050…052) | 2×1 = 2 | Assistenza ferma, macchina sicura |
| R9 | Traduzione sbagliata di un'istruzione | 2 | 3 | 6 | Termini protetti, originale sempre visibile, testi di sicurezza pre-tradotti (REQ-025…027) | 1×3 = 3 | Testi da far approvare |
| R10 | Registri falsificati dopo un incidente | 2 | 2 | 4 | Registri firmati, cifrati, a catena di hash (REQ-060…062) | 1×2 = 2 | |
| R11 | CA rubata | 1 | 3 | 3 | Postazione offline, due custodi (REQ-070) | 1×3 = 3 | Secondo custode da nominare; oggi CA di sviluppo su file |
| R12 | Libreria esterna vulnerabile | 2 | 3 | 6 | Solo Rust senza `unsafe` nostro; `cargo-deny` tolto il 26/12 (REQ-080…082) | 1×3 = 3 | |
| R13 | Video del telefono deviato da un centralino compromesso (pagina web modificata) | 2 | 2 | 4 | Verifica reciproca con segreto e impronta nel frammento del QR; pagina statica con CSP e impronta dello script; video solo dentro una sessione aperta ([video-telefono.md](video-telefono.md)) | 1×2 = 2 | Una pagina servita dal server non si può rendere fidata del tutto: rischio accettato, il telefono non comanda la macchina |

## 5. Regolamento Macchine (UE) 2023/1230
Si applica dal 20 gennaio 2027 alle macchine immesse sul mercato. IRSS non è una macchina, ma un
software che **comanda a distanza** il PC di una macchina può rientrare nei requisiti di protezione
contro la corruzione e di sicurezza dei sistemi di comando (Allegato III, punti 1.1.9 e 1.2.1, da verificare).
Scelte di progetto conseguenti:
- IRSS non scavalca mai le sicurezze della macchina: lavora solo sul PC (mouse, tastiera, file), non su PLC o circuiti di sicurezza.
- La persona presente vede sempre cosa succede e può fermare tutto (Termina, rimozione della chiave).
- Le istruzioni che riguardano la sicurezza delle persone devono essere confermate.
- Il costruttore della macchina che integra IRSS deve includerlo nella **sua** valutazione dei rischi: va scritto nel manuale.

## 6. Aperti
- Confermare gli SL-T con una persona competente (passo 2 chiuso solo dopo).
- Verificare i numeri di norma sul testo ufficiale IEC 62443-3-2/4-2 e Regolamento 2023/1230.
- Rivalutare R1, R5, R11 quando ci sono le chiavi hardware vere e la CA offline vera.
