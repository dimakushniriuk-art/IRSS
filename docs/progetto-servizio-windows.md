# Progetto 1E: uso completo del PC

28 dicembre 2026. Architettura approvata da Dima. Blocco 2: passi 1–7. Le prove sul PC di Dima restano alla fine dello sviluppo, non prima del codice.

Oggi il programma del cliente gira nella sessione dell’utente. Vede e comanda il desktop normale. Non vede le finestre di amministratore, non vede blocco e accesso, non può mandare Ctrl+Alt+Canc, e un riavvio chiude l’assistenza. La 1E copre tutto il PC, con lo stesso stop (chiave, combinazione, barra).

## Decisioni di Dima (28/12)

- Servizio SYSTEM: sì. Sostituisce la decisione del 21 dicembre («niente servizio SYSTEM in V1»).
- `unsafe`: solo in un crate Windows separato (`ters-industry-sessione-nt`), corto e rivisto. Il resto resta `forbid`.
- Installazione in `Program Files`. La chiavetta resta solo per la chiave.
- Politica SAS: sì in installazione, con ripristino in rimozione.
- Ripresa dopo riavvio: 10 minuti, una volta, senza codice nuovo, solo quel tecnico, chiave inserita.
- Consenso parziale: mai UAC, mai schermata di accesso, mai riavvio assistito.
- Password di Windows: le scrive solo chi è alla macchina, mai il tecnico.
- Più utenti e cambio utente veloce: fuori dalla 1E.
- Authenticode: obbligatorio prima del primo cliente. In laboratorio gli eseguibili possono restare non firmati.
- «Consenti» completo: un solo clic o tocco, come D30.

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

Con consenso **completo**, schermo, comandi (mouse, tastiera, SAS, riavvio) e **chat** passano **sempre** da `ters-industry-rete`, anche senza riavvio. Non passano da `ters-industry-client`. Il TLS verso il centralino **da solo non basta**: schermo, comandi e chat restano cifrati da un PC all’altro, come oggi (canale TERS Industry, firma hardware sull’exporter). Il centralino inoltra, non legge. Vale anche per la ripresa dopo riavvio.

| Pezzo | Dove gira | Rete | Ruolo |
|---|---|---|---|
| Servizio `ters-industry-servizio` | LocalSystem, sessione 0 | **mai** | Accende e spegne gli altri pezzi, USB (presenza e firme della macchina), biglietto, consenso conservato, `SendSAS`. Non apre socket. |
| Programma del cliente `ters-industry-client` | sessione utente, come oggi | no, per schermo/comandi/chat | Solo interfaccia e **richiesta di stop**. Mostra la chat già decifrata da `ters-industry-rete`. Non invia mouse, tastiera, SAS o riavvio agli aiuti né al servizio. |
| Processo di rete `ters-industry-rete` | account virtuale **`NT SERVICE\ters-industry-rete`**, sessione 0, servizio dedicato (non NETWORK SERVICE) | sì | Parte **prima** del consenso, solo per verificare il tecnico. Schermo, comandi e aiuti restano spenti finché il «Consenti» completo non vale. Poi cifra schermo, comandi e chat da PC a PC. Pochi permessi, niente cattura, niente tasti. |
| Aiuto di sessione | sessione console, desktop **Default**, integrità **alta**, lanciato dal servizio | no | Cattura e tasti sulle finestre elevate. Barra, hook, stop. Accetta comandi **solo** da `ters-industry-rete`. |
| Aiuto Winlogon | sessione console, desktop **Winlogon**, SYSTEM, solo mentre quel desktop è attivo | no | Cattura e mouse su UAC, blocco e accesso. Barra e stop. **Nessun tasto del tecnico.** Accetta comandi **solo** da `ters-industry-rete`. |

`ters-industry-rete` non è l’utente della sessione, non è SYSTEM e non è NETWORK SERVICE (identità condivisa con altri servizi Windows). I programmi dell’utente non possono aprire o scrivere nel suo processo (altro SID, sessione 0; serve `SeDebugPrivilege`). ACL dei tubi e del processo: solo **`NT SERVICE\ters-industry-rete`** e **SYSTEM**.

Come si parlano:

- `ters-industry-rete` ↔ servizio: stato del consenso, presenza USB, firma di una sfida della macchina, SAS, biglietto di ripresa, accendi/spegni aiuto.
- `ters-industry-rete` ↔ aiuti: fotogrammi in un senso, comandi a **formato fisso** nell’altro (tipo, coordinate o tasto, timestamp). Limiti: coordinate nello schermo, frequenza massima, niente percorso, niente «esegui». SAS e riavvio non li mandano gli aiuti: li chiede `ters-industry-rete` al servizio.
- `ters-industry-client` ↔ servizio: solo «ferma» (e lo stato da mostrare). Un «ferma» infetto chiude, non alza privilegi.
- `ters-industry-client` ↔ `ters-industry-rete`: **tubo chat separato**, solo testo, con limiti (lunghezza, frequenza). Da quel tubo **non** passa nessun comando (né mouse, né tastiera, né SAS, né stop, né riavvio).

Il servizio segue il cambio di desktop. Sul Default accende l’aiuto elevato; su Winlogon accende l’aiuto SYSTEM e spegne l’altro. Più utenti Windows: fuori.

### Chi verifica, senza fidarsi di `ters-industry-client` né del centralino

Il server **non è fidato**. Trasporta byte. Non dice chi è il tecnico.

1. **Chiave USB della macchina.** La usa il **servizio**: presenza e firme delle sfide. `ters-industry-rete` non tocca la chiavetta; chiede al servizio «firma questo nonce». `ters-industry-client` non firma il canale di schermo, comandi e chat.
2. **Tecnico, sessione e codice.** `ters-industry-rete` parte **prima** del consenso, solo per questa verifica. Controlla **da sé**: certificato del tecnico (firma della CA, scadenza, revoca, chiave che corrisponde) e firma della **chiave del tecnico**, legate a identità di sessione e codice monouso, più il legame all’exporter TLS come oggi. Il nome in «Consenti» è quello di quel certificato, non una stringa del centralino. Se la verifica fallisce, niente finestra di consenso, niente schermo, niente comandi, niente aiuti. Schermo, comandi e aiuti restano spenti finché il «Consenti» completo non vale.
3. **Consenso.** Il servizio tiene la decisione dopo il «Consenti» vero (sotto). `ters-industry-rete` chiede al servizio se il consenso completo vale ancora. Se il programma del cliente mente, il servizio dice no.
4. **Ripresa.** Stessa verifica: certificato e firma del **stesso** tecnico del biglietto, canale di nuovo cifrato da PC a PC. Il TLS col centralino non sostituisce né identità né cifratura.

### Dove si mostra «Consenti»

Il consenso **completo** non sta in `ters-industry-client`. Lo mostra una finestra a **integrità alta** avviata dal servizio (stesso tipo di processo dell’aiuto Default). Il nome del tecnico è quello del certificato verificato da `ters-industry-rete`.

Un solo clic o tocco, come D30. Niente tasto da tenere premuto.

Restano: finestra alta; chiavetta inserita (il servizio la vede in quel momento); rifiuto dei **clic iniettati** (`LLMHF_INJECTED` / `LLKHF_INJECTED`). Un programma dell’utente (integrità media) non può premere «Consenti»: UIPI scarta il suo `SendInput`. Il servizio accetta il sì solo da quel processo, sul tubo SYSTEM.

Il tocco del dito o della penna, su alcuni PC, Windows lo marca come iniettato. Il collaudo (sotto) lo prova: se risulta iniettato, il rifiuto dei clic iniettati **non** deve bloccare quel tocco.

Il consenso parziale resta nella finestra del cliente, come oggi: non accende aiuti né `ters-industry-rete` per schermo, comandi e chat.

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

I comandi che muovono mouse e tasti sull’aiuto elevato arrivano solo da `ters-industry-rete`. Un `ters-industry-client` infetto non è su quel tubo e non può cliccare «Sì» su UAC tramite l’aiuto.

## 3. Quando il servizio è attivo

Parte con Windows. Senza chiave e senza consenso completo è **inerte**.

Può fare: esistere; ascoltare i tubi (ACL: solo SYSTEM e `NT SERVICE\ters-industry-rete`); vedere la USB; avviare `ters-industry-rete` **prima** del consenso (solo verifica del tecnico, niente schermo né comandi); conservare il consenso; accendere gli aiuti solo quando il «Consenti» completo vale; dopo un riavvio leggere il biglietto e, se vale, avviare aiuto Winlogon e `ters-industry-rete`.

Non può mai: catturare o scrivere tasti da solo; aprire rete; eseguire un file scelto da altri; tenere un aiuto dopo stop, chiave tolta, consenso revocato o fine sessione.

Il consenso parziale non accende gli aiuti né lo schermo/comandi su `ters-industry-rete`. La verifica del tecnico può già essere in corso.

## 4. Stop sul desktop sicuro e in accesso

Chiave, **End**, Ctrl+Maiusc+F12 tenuto `stop-hold-ms`. Anche su UAC, blocco e accesso.

- **Chiave.** Il servizio in sessione 0 vede la USB anche a schermo bloccato. Non aspetta il programma utente.
- **Combinazione.** Ogni aiuto installa gli hook sul **proprio** desktop. Solo tasti fisici.
- **Barra.** Ciascun aiuto ha la barra su quel desktop. Su accesso: solo nome, REC, **End**.
- **Finestra del cliente.** Può solo *chiedere* lo stop al servizio. Il servizio esegue; non crede ad altri comandi da lì.

Dopo lo stop: aiuti spenti, `ters-industry-rete` spento, niente SAS, niente nuovo aiuto fino a una sessione nuova.

## 5. Riavvio e ripresa

Una sola ripresa, 10 minuti, chiave inserita, solo il tecnico che ha riavviato, senza codice nuovo.

Il **biglietto** lo chiede `ters-industry-rete` al servizio (non il programma del cliente): cartella di sistema, cifrato e firmato; sessione, seriale del tecnico, permessi, scadenza 10 minuti, numero usa-e-getta.

Al riavvio il servizio **non** si collega in rete. Se il biglietto è valido e la chiave c’è: avvia l’aiuto Winlogon (cattura e mouse, niente tasti del tecnico) e `ters-industry-rete` (stessa identità `NT SERVICE\ters-industry-rete`). `ters-industry-rete` verifica di nuovo certificato e firma di **quel** tecnico e rifà il canale cifrato da PC a PC. Il centralino non è la fonte dell’identità. Al primo collegamento riuscito, o alla scadenza, il biglietto si cancella.

Se manca il biglietto, è scaduto, è già usato, manca la chiave, entra un altro utente o un altro tecnico: niente ripresa. I comandi restano fermi finché non c’è la prima immagine.

## 6. Minacce

| Minaccia | Difesa |
|---|---|
| `ters-industry-client` infetto (stesso utente) | Non sta sul tubo degli aiuti. Non manda mouse, tastiera, SAS, riavvio. Può chiedere stop e falsificare l’interfaccia. Non ottiene il PC |
| Centralino infetto o bugiardo | Non è fidato. `ters-industry-rete` verifica certificato e firma del tecnico. Schermo, comandi e chat restano cifrati da PC a PC; il TLS del centralino non li legge |
| Programma locale che si finge `ters-industry-rete` | Tubo e processo: ACL solo `NT SERVICE\ters-industry-rete` e SYSTEM. Non NETWORK SERVICE |
| Alterare `ters-industry-rete` da un programma utente | Altro SID, sessione 0. Senza `SeDebugPrivilege` non si apre il processo |
| Aumento di privilegi verso SYSTEM | Il servizio non lancia file scelti da altri. L’aiuto Default è alto, non SYSTEM. L’aiuto Winlogon è SYSTEM solo su quel desktop, senza rete. `ters-industry-rete` è `NT SERVICE\ters-industry-rete`, non SYSTEM |
| File sostituiti | `Program Files`; manifesto firmato; Authenticode prima dei clienti. Rimozione: niente servizio residuo |
| Comandi pazzi verso gli aiuti | Formato fisso, limiti, un tubo solo da `ters-industry-rete`. Niente percorsi, niente «esegui» |
| Clic iniettato su «Consenti» | Finestra alta (UIPI) e rifiuto dei clic iniettati. Un solo clic o tocco vero, chiavetta inserita |

### Che cosa ottiene un `ters-industry-client` infetto

Percorso e SHA-256 del file su disco non dicono chi parla dopo che un altro programma dello stesso utente ha scritto nella memoria del processo. Per questo schermo, comandi e chat **non** passano da lì.

Al massimo: cambiare ciò che l’operatore vede nella finestra TERS; digitare un altro codice prima del consenso (il «Consenti» alto mostra il nome del certificato verificato: l’operatore può rifiutare); chiedere lo stop.

Non ottiene: tasti e mouse sugli aiuti; «Sì» su UAC tramite TERS; SAS; riavvio assistito; una sessione completa senza il «Consenti» alto e la chiavetta; leggere il canale se non è già in quella finestra.

Non si può impedire, senza PPL Microsoft, che un infetto buchi `ters-industry-client`. Quel buco non è più il canale verso UAC e le finestre elevate.

## 7. Campi password (UAC e accesso)

Dima: la password di Windows la scrive solo chi è alla macchina.

Su Winlogon l’aiuto SYSTEM **non inietta tastiera**. Solo il mouse (Sì/No, sblocca), e solo se il comando arriva da `ters-industry-rete` a formato fisso. I tasti del tecnico non partono. I tasti **fisici** passano, perché non sono `SendInput`.

Come si distinguono: `SendInput` arriva agli hook dello stesso desktop con `LLKHF_INJECTED` / `LLMHF_INJECTED` (documentazione Microsoft). L’aiuto Winlogon, se un tasto iniettato arrivasse comunque, lo sopprime. Il flag non si può spegnere da un programma normale.

Se il flag mancasse (caso che non risulta dalla documentazione): resterebbe il divieto di iniettare tastiera, quindi il tecnico non potrebbe battere la password; chi è al PC sì.

Rischio residuo: tastiera a schermo cliccata col mouse del tecnico. In collaudo si verifica; se c’è, si lascia la tastiera a schermo all’operatore.

Sulle finestre elevate del Default (non password di Windows) i tasti del tecnico restano, come sul resto del desktop, sempre via `ters-industry-rete`.

## 8. Senza `unsafe` nei crate TERS

`unsafe` solo in `ters-industry-sessione-nt`. Librerie (crates.io, 28/12/2026):

| Pezzo | Libreria | Licenza | Versione |
|---|---|---|---|
| Ciclo del servizio | `windows-service` | MIT OR Apache-2.0 | 0.8.1, 8 maggio 2026 |
| Tubo | `tokio` named pipe (già in TERS) | MIT | lock 1.55.0; 1.55.1 il 27 dicembre 2026 |
| Lancio in sessione, desktop, SAS | `windows` nel crate `unsafe` | MIT OR Apache-2.0 | 0.101.0, 30 novembre 2026 |

Alternative già scartate: `win_run` 0.2.1 (ferma); `winsafe` 0.0.29 (niente WTS/SAS); `interprocess` 2.4.11 solo come ripiego del tubo.

Fonti: Microsoft Learn `SendSAS`, UIPI/`uiAccess`, `KBDLLHOOKSTRUCT`, account virtuali `NT SERVICE\`, isolamento sessione 0; schede crates.io. Canale capo-capo: decisioni 21/12 (exporter TLS, datagrammi). [clean-room.md](clean-room.md).

## 9. Installazione, aggiornamento e rimozione

In `Program Files\TERS Industry\`. Amministratore una volta. Chiavetta solo per la chiave.

- **Installazione.** Copia servizio, cliente, servizio `ters-industry-rete` (account `NT SERVICE\ters-industry-rete`), aiuti; servizi automatici; cartella del biglietto; SAS a «servizi» se mancava, col valore vecchio da parte. Niente cattura.
- **Aggiornamento.** Manifesto firmato, come oggi. Si fermano i servizi, si sostituisce, si riparte. `AGGIORNA.bat` copre anche questo.
- **Rimozione.** Servizi via, biglietto via, SAS com’era, niente ascolto SYSTEM né `NT SERVICE\ters-industry-rete`.

Prima dei clienti: firma Authenticode. In laboratorio si può provare senza.

Se un criterio di dominio vieta SAS, Ctrl+Alt+Canc remoto non parte e si avvisa.

## 10. Passi di sviluppo

Questo testo resta il riferimento. Un passo alla volta, con prova. Le prove sul PC di Dima si fanno tutte alla fine dello sviluppo.

1. **Servizio vuoto.** Installa, parte, si ferma. Nessuna rete, nessuna cattura. Prova: `sc query`, sessione 0, nessun socket.
2. **Tubi e identità.** Il tubo comandi/schermo/chat accetta solo `NT SERVICE\ters-industry-rete`. NETWORK SERVICE e i processi dell’utente (anche `ters-industry-client` da `Program Files`) sono rifiutati per mouse, tastiera, SAS, riavvio. «Ferma» dal cliente è l’unico comando che il servizio gli prende. Prove automatiche su Windows.
3. **Inerte.** Senza consenso: niente `ters-industry-rete` per schermo, niente aiuti, niente SAS. Prova automatica «comando rifiutato».
4. **`ters-industry-rete`.** Parte come `NT SERVICE\ters-industry-rete` in sessione 0; un programma utente non apre quel processo. Prova: identità, ACL, nessun handle dal token dell’utente.
5. **Identità del tecnico.** `ters-industry-rete` verifica certificato e firma legati a sessione e codice, senza credere al centralino. Un nome o un certificato sostituiti dal server non passano. Prova automatica.
6. **Consenti.** Finestra alta; nome dal certificato verificato; un solo clic o tocco; chiavetta inserita; clic iniettato rifiutato. Prova manuale (collaudo sotto).
7. **Stop sul Default.** Chiave, combinazione, **End** sulla barra, **prima** di Winlogon e di Ctrl+Alt+Canc. Prova manuale.
8. **Aiuto elevato.** Finestre «Esegui come amministratore»: tasti e mouse del tecnico passano **solo** se arrivano da `ters-industry-rete`. Hook e barra coprono quelle finestre. Prova: `ters-industry-client` che prova a iniettare è ignorato.
9. **Aiuto Winlogon.** Si vede blocco e UAC. Mouse del tecnico sui pulsanti, solo da `ters-industry-rete`; **nessun tasto iniettato**. Chi è al PC batte la password. Prova manuale.
10. **Ctrl+Alt+Canc.** Politica aperta: funziona, chiesto da `ters-industry-rete` al servizio. Politica chiusa: avviso, non si insite.
11. **Riavvio.** Biglietto chiesto da `ters-industry-rete`, stesso tecnico verificato di nuovo, canale di nuovo cifrato da PC a PC, 10 minuti, chiave tolta = niente, seconda volta = niente. Prove sul biglietto; riavvio a mano.
12. **Installazione e rimozione.** Compreso SAS ripristinato e account `NT SERVICE\ters-industry-rete` rimosso. Prova sul PC di Dima.

Le prove 1–5 e il biglietto del 11 si automatizzano. Consenso, elevate, Winlogon, SAS e touch restano nel collaudo.

### Collaudo 1E (da aggiungere a `collaudo-windows.md` quando si scrive il codice)

- **C1E.1** «Consenti» completo: un solo clic. Atteso: parte l’uso completo. Un secondo clic non chiede altro.
- **C1E.2** Clic iniettato (SendInput da un programma medio o da `ters-industry-client`) su «Consenti»: rifiutato. Chiavetta tolta: rifiutato.
- **C1E.3** Solo su PC touch o penna. Toccare «Consenti». Atteso: il sì vale. Se gli hook vedono il tocco come iniettato, annotarlo: il rifiuto dei clic iniettati **non** deve bloccare quel tocco. Senza hardware: `[-]`.
- **C1E.4** Nome in «Consenti»: quello del certificato del tecnico, non un nome mandato dal centralino di prova alterato.
- **C1E.5** Chat e schermo: il centralino non mostra il contenuto in chiaro.
- **C1E.6** Ripresa dopo riavvio: stesso tecnico, canale di nuovo cifrato da PC a PC; un altro tecnico no.

## 11. Domande aperte

nessuna
