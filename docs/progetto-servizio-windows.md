# Progetto 1E: uso completo del PC (solo progetto)

28 dicembre 2026. Nessun codice. Impostazione approvata da Dima. Correzioni 1–5 approvate; questa pagina corregge il danno di un `irss-ui-client` infetto.

Oggi il programma del cliente gira nella sessione dell’utente. Vede e comanda il desktop normale. Non vede le finestre di amministratore, non vede blocco e accesso, non può mandare Ctrl+Alt+Canc, e un riavvio chiude l’assistenza. La 1E copre tutto il PC, con lo stesso stop (chiave, combinazione, barra).

## Decisioni di Dima (28/12)

- Servizio SYSTEM: sì. Sostituisce la decisione del 21 dicembre («niente servizio SYSTEM in V1»).
- `unsafe`: solo in un crate Windows separato (`irss-sessione-nt`), corto e rivisto. Il resto resta `forbid`.
- Installazione in `Program Files`. La chiavetta resta solo per la chiave.
- Politica SAS: sì in installazione, con ripristino in rimozione.
- Ripresa dopo riavvio: 10 minuti, una volta, senza codice nuovo, solo quel tecnico, chiave inserita.
- Consenso parziale: mai UAC, mai schermata di accesso, mai riavvio assistito.
- Password di Windows: le scrive solo chi è alla macchina, mai il tecnico.
- Più utenti e cambio utente veloce: fuori dalla 1E.
- Authenticode: obbligatorio prima del primo cliente. In laboratorio gli eseguibili possono restare non firmati.

## 1. Che cosa deve fare

Con consenso **completo** e chiave del cliente inserita, il tecnico deve:

- vedere e usare le finestre elevate sul desktop dell’utente (programmi «Esegui come amministratore»);
- vedere UAC, blocco e accesso (desktop Winlogon);
- mandare Ctrl+Alt+Canc;
- riavviare e riprendere una sola volta, come al punto 5.

Non deve mai scrivere password di Windows (UAC con credenziali, schermata di accesso). Quelle le batte chi è al PC.

Con consenso parziale, o senza chiave: niente di tutto questo. Il desktop normale resta come oggi (schermo e tasti nel programma del cliente, senza aiuti).

Il cliente resta padrone: può chiudere in ogni momento, anche su UAC, blocco e accesso.

## 2. Architettura

Windows tiene i servizi in **sessione 0**, senza schermo. Il desktop dell’utente (`Winsta0\Default`), il desktop sicuro (`Winsta0\Winlogon`) e la sessione 0 sono tre posti diversi.

Con consenso **completo**, schermo e comandi (mouse, tastiera, SAS, riavvio) passano **sempre** dal processo di rete, anche senza riavvio. Non passano da `irss-ui-client`.

| Pezzo | Dove gira | Rete | Ruolo |
|---|---|---|---|
| Servizio `irss-servizio` | LocalSystem, sessione 0 | **mai** | Accende e spegne gli altri pezzi, USB (presenza e firme), biglietto, consenso conservato, `SendSAS`. Non apre socket. |
| Programma del cliente `irss-ui-client` | sessione utente, come oggi | chat e codice | Solo interfaccia, chat e **richiesta di stop**. Non invia mouse, tastiera, SAS o riavvio agli aiuti né al servizio. |
| Processo di rete `irss-rete` | **NETWORK SERVICE**, sessione 0, lanciato dal servizio | sì | TLS col centralino. Riceve lo schermo dagli aiuti e manda loro i comandi. Verifica tecnico, sessione e consenso col servizio, senza fidarsi del cliente. Pochi permessi, niente cattura, niente tasti. |
| Aiuto di sessione | sessione console, desktop **Default**, integrità **alta**, lanciato dal servizio | no | Cattura e tasti sulle finestre elevate. Barra, hook, stop. Accetta comandi **solo** da `irss-rete`. |
| Aiuto Winlogon | sessione console, desktop **Winlogon**, SYSTEM, solo mentre quel desktop è attivo | no | Cattura e mouse su UAC, blocco e accesso. Barra e stop. **Nessun tasto del tecnico.** Accetta comandi **solo** da `irss-rete`. |

`irss-rete` non è l’utente della sessione e non è SYSTEM. I programmi di quell’utente non possono aprire o scrivere nel suo processo (altro SID, sessione 0; serve `SeDebugPrivilege`, che l’utente di fabbrica non ha). Il tubo verso gli aiuti e verso il servizio ha ACL solo SYSTEM e NETWORK SERVICE.

Come si parlano:

- `irss-rete` ↔ servizio: stato del consenso, presenza USB, firma di una sfida, SAS, biglietto di ripresa, accendi/spegni aiuto.
- `irss-rete` ↔ aiuti: fotogrammi in un senso, comandi a **formato fisso** nell’altro (tipo, coordinate o tasto, timestamp). Limiti: coordinate nello schermo, frequenza massima, niente percorso, niente «esegui». SAS e riavvio non li mandano gli aiuti: li chiede `irss-rete` al servizio.
- `irss-ui-client` ↔ servizio: solo «ferma» (e lo stato da mostrare). Un «ferma» infetto chiude, non alza privilegi.
- `irss-ui-client` ↔ `irss-rete`: solo testi di chat. Niente mouse, niente tastiera, niente SAS.

Il servizio segue il cambio di desktop. Sul Default accende l’aiuto elevato; su Winlogon accende l’aiuto SYSTEM e spegne l’altro. Più utenti Windows: fuori.

### Chi verifica, senza fidarsi di `irss-ui-client`

1. **Chiave USB.** La usa il **servizio**: vede se è inserita e firma le sfide della macchina. `irss-rete` non tocca la chiavetta; chiede al servizio «firma questo nonce». `irss-ui-client` non firma il canale di schermo e comandi.
2. **Tecnico e sessione.** `irss-rete` si collega al centralino con TLS e con la firma della macchina. Il centralino dice chi è il tecnico e quale sessione è aperta per quella macchina. Quel nome non arriva da `irss-ui-client`.
3. **Consenso.** Il servizio tiene la decisione dopo il «Consenti» vero (sotto). `irss-rete` chiede al servizio se il consenso completo vale ancora. Se il programma del cliente mente, il servizio dice no e gli aiuti restano spenti.

### Dove si mostra «Consenti»

Il consenso **completo** non sta in `irss-ui-client`. Lo mostra una finestra a **integrità alta** avviata dal servizio (stesso tipo di processo dell’aiuto Default). Il nome del tecnico in quella finestra è quello ottenuto da `irss-rete` / servizio dal centralino.

Un programma dell’utente (integrità media) non può premere «Consenti» al posto suo: UIPI scarta il suo `SendInput` verso la finestra alta. Il servizio accetta il sì solo da quel processo, sul tubo SYSTEM.

In più, il sì vale solo se in quello stesso momento la chiavetta è inserita (lo verifica il servizio) e se chi è al PC tiene un tasto fisico (stessa regola dello stop: gli hook vedono il tasto non iniettato). Un click da solo, anche alto, non basta.

Il consenso parziale resta nella finestra del cliente, come oggi: non accende aiuti né `irss-rete` per schermo e comandi.

### Finestre elevate (UIPI)

Un aiuto col **token medio dell’utente** non comanda le finestre alte: UIPI scarta `SendInput`, e gli hook a basso livello **non vedono** i tasti destinati a quelle finestre. Stop, blocco locale e barra di quell’aiuto non coprono l’amministratore.

Due strade:

| | `uiAccess` firmato, `asInvoker` | Processo **elevato** (integrità alta) avviato dal servizio |
|---|---|---|
| Cosa chiede Windows | Authenticode, `Program Files`, manifesto `uiAccess`, bit sul token (`SeTcbPrivilege`) | Il servizio lancia l’aiuto nella sessione con integrità alta |
| Utente al PC non amministratore | Microsoft: parte a «medium+» e **non** arriva alle finestre High | Arriva alle finestre High sul Default, perché è allo stesso livello |
| Desktop Winlogon (UAC, accesso) | No. L’integrità System sta su un altro desktop | No. Serve l’aiuto SYSTEM su Winlogon |
| Se l’aiuto è infetto | Meno privilegi sul disco | Integrità alta: più danni sul desktop utente |

**Scelta: processo elevato avviato dal servizio** sul desktop Default. In fabbrica chi è alla macchina spesso non è amministratore locale; `uiAccess` da solo non basta. Authenticode e `Program Files` restano, perché Dima li ha chiesti e perché l’aiuto Winlogon e il servizio comunque ci stanno.

Cosa cambia rispetto a un aiuto «utente»:

- **Stop.** Combinazione e **End** dell’aiuto elevato vedono anche i tasti fisici delle finestre amministratore. Un tasto del tecnico resta iniettato e non ferma. Su Winlogon vale l’altro aiuto (punto 4).
- **Blocco locale.** Gli hook dell’aiuto elevato coprono anche i tasti di quelle finestre. Il rilascio di una pressione precedente resta come nel blocco 1.
- **Barra.** Sta sopra le finestre High del Default. Non sta sul desktop sicuro: lì c’è la barra dell’aiuto Winlogon.

`uiAccess` non si usa. Non dà Winlogon e, senza utente amministratore, non dà le finestre High.

I comandi che muovono mouse e tasti sull’aiuto elevato arrivano solo da `irss-rete`. Un `irss-ui-client` infetto non è su quel tubo e non può cliccare «Sì» su UAC tramite l’aiuto.

## 3. Quando il servizio è attivo

Parte con Windows. Senza chiave e senza consenso completo è **inerte**.

Può fare: esistere; ascoltare i tubi (ACL strette); vedere la USB; conservare il consenso; avviare `irss-rete` e gli aiuti quando il consenso completo c’è; dopo un riavvio leggere il biglietto e, se vale, avviare aiuto Winlogon e `irss-rete`.

Non può mai: catturare o scrivere tasti da solo; aprire rete; eseguire un file scelto da altri; tenere un aiuto dopo stop, chiave tolta, consenso revocato o fine sessione.

Il consenso parziale non accende né gli aiuti né `irss-rete` per schermo e comandi.

## 4. Stop sul desktop sicuro e in accesso

Chiave, **End**, Ctrl+Maiusc+F12 tenuto `stop-hold-ms`. Anche su UAC, blocco e accesso.

- **Chiave.** Il servizio in sessione 0 vede la USB anche a schermo bloccato. Non aspetta il programma utente.
- **Combinazione.** Ogni aiuto installa gli hook sul **proprio** desktop. Solo tasti fisici.
- **Barra.** Ciascun aiuto ha la barra su quel desktop. Su accesso: solo nome, REC, **End**.
- **Finestra del cliente.** Può solo *chiedere* lo stop al servizio. Il servizio esegue; non crede ad altri comandi da lì.

Dopo lo stop: aiuti spenti, `irss-rete` spento, niente SAS, niente nuovo aiuto fino a una sessione nuova.

## 5. Riavvio e ripresa

Una sola ripresa, 10 minuti, chiave inserita, solo il tecnico che ha riavviato, senza codice nuovo.

Il **biglietto** lo chiede `irss-rete` al servizio (non il programma del cliente): cartella di sistema, cifrato e firmato; sessione, seriale del tecnico, permessi, scadenza 10 minuti, numero usa-e-getta.

Al riavvio il servizio **non** si collega in rete. Se il biglietto è valido e la chiave c’è: avvia l’aiuto Winlogon (cattura e mouse, niente tasti del tecnico) e `irss-rete` (stessa identità NETWORK SERVICE di sempre). Al primo collegamento riuscito, o alla scadenza, il biglietto si cancella.

Se manca il biglietto, è scaduto, è già usato, manca la chiave, entra un altro utente o un altro tecnico: niente ripresa. I comandi restano fermi finché non c’è la prima immagine.

## 6. Minacce

| Minaccia | Difesa |
|---|---|
| `irss-ui-client` infetto (stesso utente) | Non sta sul tubo degli aiuti. Non manda mouse, tastiera, SAS, riavvio. Può chiedere stop e falsificare chat/interfaccia. Non ottiene il PC |
| Programma locale che si finge `irss-rete` | Tubo ACL: solo NETWORK SERVICE e SYSTEM. L’utente non è quella identità |
| Alterare `irss-rete` da un programma utente | Altro SID, sessione 0. Senza `SeDebugPrivilege` non si apre il processo |
| Aumento di privilegi verso SYSTEM | Il servizio non lancia file scelti da altri. L’aiuto Default è alto, non SYSTEM. L’aiuto Winlogon è SYSTEM solo su quel desktop, senza rete. `irss-rete` è NETWORK SERVICE, non SYSTEM |
| File sostituiti | `Program Files`; manifesto firmato; Authenticode prima dei clienti. Rimozione: niente servizio residuo |
| Comandi pazzi verso gli aiuti | Formato fisso, limiti, un tubo solo da `irss-rete`. Niente percorsi, niente «esegui» |

### Che cosa ottiene un `irss-ui-client` infetto

Percorso e SHA-256 del file su disco non dicono chi parla dopo che un altro programma dello stesso utente ha scritto nella memoria del processo. Per questo schermo e comandi **non** passano da lì.

Al massimo: cambiare ciò che l’operatore vede nella finestra TERS (chat, nome, pulsanti); digitare un altro codice prima del consenso (il «Consenti» alto mostra il tecnico vero del centralino: l’operatore può rifiutare); chiedere lo stop.

Non ottiene: tasti e mouse sugli aiuti; «Sì» su UAC tramite TERS; SAS; riavvio assistito; una sessione completa senza il «Consenti» alto e la chiavetta.

Non si può impedire, senza PPL Microsoft, che un infetto buchi `irss-ui-client`. Quel buco non è più il canale verso UAC e le finestre elevate.

## 7. Campi password (UAC e accesso)

Dima: la password di Windows la scrive solo chi è alla macchina.

Su Winlogon l’aiuto SYSTEM **non inietta tastiera**. Solo il mouse (Sì/No, sblocca), e solo se il comando arriva da `irss-rete` a formato fisso. I tasti del tecnico non partono. I tasti **fisici** passano, perché non sono `SendInput`.

Come si distinguono: `SendInput` arriva agli hook dello stesso desktop con `LLKHF_INJECTED` / `LLMHF_INJECTED` (documentazione Microsoft). L’aiuto Winlogon, se un tasto iniettato arrivasse comunque, lo sopprime. Il flag non si può spegnere da un programma normale.

Se il flag mancasse (caso che non risulta dalla documentazione): resterebbe il divieto di iniettare tastiera, quindi il tecnico non potrebbe battere la password; chi è al PC sì.

Rischio residuo: tastiera a schermo cliccata col mouse del tecnico. In collaudo si verifica; se c’è, si lascia la tastiera a schermo all’operatore.

Sulle finestre elevate del Default (non password di Windows) i tasti del tecnico restano, come sul resto del desktop, sempre via `irss-rete`.

## 8. Senza `unsafe` nei crate TERS

`unsafe` solo in `irss-sessione-nt`. Librerie (crates.io, 28/12/2026):

| Pezzo | Libreria | Licenza | Versione |
|---|---|---|---|
| Ciclo del servizio | `windows-service` | MIT OR Apache-2.0 | 0.8.1, 8 maggio 2026 |
| Tubo | `tokio` named pipe (già in TERS) | MIT | lock 1.55.0; 1.55.1 il 27 dicembre 2026 |
| Lancio in sessione, desktop, SAS | `windows` nel crate `unsafe` | MIT OR Apache-2.0 | 0.101.0, 30 novembre 2026 |

Alternative già scartate: `win_run` 0.2.1 (ferma); `winsafe` 0.0.29 (niente WTS/SAS); `interprocess` 2.4.11 solo come ripiego del tubo.

Fonti: Microsoft Learn `SendSAS`, UIPI/`uiAccess`, `KBDLLHOOKSTRUCT`, identità NETWORK SERVICE e isolamento sessione 0; schede crates.io. [clean-room.md](clean-room.md).

## 9. Installazione, aggiornamento e rimozione

In `Program Files\TERS Industry\` (o `IRSS` finché il codice non cambia nome). Amministratore una volta. Chiavetta solo per la chiave.

- **Installazione.** Copia servizio, cliente, `irss-rete`, aiuti; servizio automatico; cartella del biglietto; SAS a «servizi» se mancava, col valore vecchio da parte. Niente cattura.
- **Aggiornamento.** Manifesto firmato, come oggi. Si ferma il servizio, si sostituisce, si riparte. `AGGIORNA.bat` copre anche questo.
- **Rimozione.** Servizio via, `irss-rete` via, biglietto via, SAS com’era, niente ascolto SYSTEM.

Prima dei clienti: firma Authenticode. In laboratorio si può provare senza.

Se un criterio di dominio vieta SAS, Ctrl+Alt+Canc remoto non parte e si avvisa.

## 10. Passi di sviluppo

Niente codice finché questo testo resta il riferimento. Un passo alla volta, con prova.

1. **Servizio vuoto.** Installa, parte, si ferma. Nessuna rete, nessuna cattura. Prova: `sc query`, sessione 0, nessun socket.
2. **Tubi e identità.** Il tubo comandi/schermo accetta solo NETWORK SERVICE. Un processo dell’utente (anche `irss-ui-client`, anche da `Program Files`) è rifiutato per mouse, tastiera, SAS, riavvio. «Ferma» dal cliente è l’unico comando che il servizio gli prende. Prove automatiche su Windows.
3. **Inerte.** Senza consenso: niente `irss-rete` per schermo, niente aiuti, niente SAS. Prova automatica «comando rifiutato».
4. **`irss-rete`.** Parte come NETWORK SERVICE in sessione 0; un programma utente non apre quel processo. Prova: identità, nessun handle dal token dell’utente.
5. **Consenti.** Finestra alta avviata dal servizio; nome tecnico dal centralino; chiavetta + tasto fisico. Un click da un programma medio non conferma. Prova manuale.
6. **Stop sul Default.** Chiave, combinazione, **End** sulla barra, **prima** di Winlogon e di Ctrl+Alt+Canc. Prova manuale.
7. **Aiuto elevato.** Finestre «Esegui come amministratore»: tasti e mouse del tecnico passano **solo** se arrivano da `irss-rete`. Hook e barra coprono quelle finestre. Prova: `irss-ui-client` che prova a iniettare è ignorato.
8. **Aiuto Winlogon.** Si vede blocco e UAC. Mouse del tecnico sui pulsanti, solo da `irss-rete`; **nessun tasto iniettato**. Chi è al PC batte la password. Prova manuale.
9. **Ctrl+Alt+Canc.** Politica aperta: funziona, chiesto da `irss-rete` al servizio. Politica chiusa: avviso, non si insite.
10. **Riavvio.** Biglietto chiesto da `irss-rete`, un tecnico, 10 minuti, chiave tolta = niente, seconda volta = niente. Stesso `irss-rete` NETWORK SERVICE. Prove sul biglietto; riavvio a mano.
11. **Installazione e rimozione.** Compreso SAS ripristinato. Prova sul PC di Dima.

Le prove 1–4 e il biglietto del 10 si automatizzano. Consenso, elevate, Winlogon e SAS restano nel collaudo.

## 11. Domande aperte

nessuna
