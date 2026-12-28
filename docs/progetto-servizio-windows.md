# Progetto 1E: uso completo del PC (solo progetto)

28 dicembre 2026. Nessun codice. Impostazione approvata da Dima.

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

Con consenso parziale, o senza chiave: niente di tutto questo. Il desktop normale resta come oggi.

Il cliente resta padrone: può chiudere in ogni momento, anche su UAC, blocco e accesso.

## 2. Architettura

Windows tiene i servizi in **sessione 0**, senza schermo. Il desktop dell’utente (`Winsta0\Default`), il desktop sicuro (`Winsta0\Winlogon`) e la sessione 0 sono tre posti diversi.

| Pezzo | Dove gira | Rete | Ruolo |
|---|---|---|---|
| Servizio `irss-servizio` | LocalSystem, sessione 0 | **mai** | Accende e spegne gli altri pezzi, tubo locale, USB, biglietto, `SendSAS`. Non apre socket, non legge byte di rete. |
| Programma del cliente `irss-ui-client` | sessione utente, come oggi | sì | Chiave, codice, consenso, chat, canale col centralino. |
| Aiuto di sessione | sessione console, desktop **Default**, integrità **alta**, lanciato dal servizio | no | Cattura e tasti sulle finestre elevate. Barra, hook, stop. |
| Aiuto Winlogon | sessione console, desktop **Winlogon**, SYSTEM, solo mentre quel desktop è attivo | no | Cattura e mouse su UAC, blocco e accesso. Barra e stop. **Nessun tasto del tecnico.** |
| Rete di ripresa | dopo il riavvio, token povero (non SYSTEM) | sì | Solo allora parla col centralino. Pochi permessi, niente cattura, niente tasti. |

Come si parlano: named pipe locale, comandi pochi e fissi (accendi aiuto, spegni, SAS, prepara ripresa, spegni). Nessun «esegui questo file». Schermo e tasti non passano dal servizio.

Il servizio segue il cambio di desktop. Sul Default accende l’aiuto elevato; su Winlogon accende l’aiuto SYSTEM e spegne l’altro. Più utenti Windows: fuori.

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

## 3. Quando il servizio è attivo

Parte con Windows. Senza chiave e senza consenso completo è **inerte**.

Può fare: esistere; ascoltare il tubo; vedere la USB; dopo un riavvio leggere il biglietto e, se vale, avviare aiuto Winlogon e processo rete di ripresa.

Non può mai: catturare o scrivere tasti da solo; aprire rete; eseguire un file scelto da altri; tenere un aiuto dopo stop, chiave tolta, consenso revocato o fine sessione.

Il consenso parziale non accende nessun aiuto né la ripresa.

## 4. Stop sul desktop sicuro e in accesso

Chiave, **End**, Ctrl+Maiusc+F12 tenuto `stop-hold-ms`. Anche su UAC, blocco e accesso.

- **Chiave.** Il servizio in sessione 0 vede la USB anche a schermo bloccato. Non aspetta il programma utente.
- **Combinazione.** Ogni aiuto installa gli hook sul **proprio** desktop. Solo tasti fisici.
- **Barra.** Ciascun aiuto ha la barra su quel desktop. Su accesso: solo nome, REC, **End**.

Dopo lo stop: aiuti spenti, niente SAS, niente nuovo aiuto fino a una sessione nuova.

## 5. Riavvio e ripresa

Una sola ripresa, 10 minuti, chiave inserita, solo il tecnico che ha riavviato, senza codice nuovo.

Il cliente chiede al servizio un **biglietto** (cartella di sistema, cifrato e firmato): sessione, seriale del tecnico, permessi, scadenza 10 minuti, numero usa-e-getta.

Al riavvio il servizio **non** si collega in rete. Se il biglietto è valido e la chiave c’è: avvia l’aiuto Winlogon (cattura e mouse, niente tasti del tecnico) e un **processo rete** a parte, con token povero, che riprende col centralino. Al primo collegamento riuscito, o alla scadenza, il biglietto si cancella.

Se manca il biglietto, è scaduto, è già usato, manca la chiave, entra un altro utente o un altro tecnico: niente ripresa. I comandi restano fermi finché non c’è la prima immagine.

## 6. Minacce

| Minaccia | Difesa |
|---|---|
| Programma locale che si finge cliente | Tubo chiuso; sfida firmata dalla chiave; comandi fissi. Vedi sotto: percorso e hash non bastano |
| Aumento di privilegi verso SYSTEM | Il servizio non lancia file scelti da altri. L’aiuto Default è alto, non SYSTEM. L’aiuto Winlogon è SYSTEM solo su quel desktop, senza rete e senza file utente. La rete di ripresa non è SYSTEM |
| File sostituiti | `Program Files`; manifesto firmato; Authenticode prima dei clienti. Rimozione: niente servizio residuo |

### Percorso e SHA-256 non bastano

Un altro programma **dello stesso utente**, stessa integrità, può aprire il processo già collegato al tubo e scriverci dentro (codice o memoria). A quel punto il file su disco e l’hash letta all’avvio non dicono più chi parla.

Che cosa ottiene al massimo: i comandi corti del tubo **mentre** una sessione con consenso completo e chiave inserita è già aperta (accendere l’aiuto, SAS, biglietto di ripresa, stop). Non ottiene una shell SYSTEM, non lancia un suo exe, non apre una sessione nuova: il servizio controlla da solo USB e consenso già conservato (decisione firmata), non «quello che il processo dice adesso».

Come si limita:

- all’attacco del tubo il servizio impersona, tiene **quella** istanza, non riammette altri client;
- USB e scadenza del consenso li rilegge il servizio, non il cliente;
- dopo lo stop o la chiave tolta il tubo non accetta più accendi/SAS/biglietto;
- non esiste un comando «esegui».

Non si può impedire, senza Protezione processi Microsoft (PPL, firma speciale), che un infetto nello stesso utente buchi `irss-ui-client` già in sessione. Il danno resta quella sessione, non il PC come SYSTEM.

## 7. Campi password (UAC e accesso)

Dima: la password di Windows la scrive solo chi è alla macchina.

Su Winlogon l’aiuto SYSTEM **non inietta tastiera**. Solo il mouse (Sì/No, sblocca). I tasti del tecnico non partono. I tasti **fisici** passano, perché non sono `SendInput`.

Come si distinguono: `SendInput` arriva agli hook dello stesso desktop con `LLKHF_INJECTED` / `LLMHF_INJECTED` (documentazione Microsoft). L’aiuto Winlogon, se un tasto iniettato arrivasse comunque, lo sopprime. Il flag non si può spegnere da un programma normale.

Se il flag mancasse (caso che non risulta dalla documentazione): resterebbe il divieto di iniettare tastiera, quindi il tecnico non potrebbe battere la password; chi è al PC sì.

Rischio residuo: tastiera a schermo cliccata col mouse del tecnico. In collaudo si verifica; se c’è, si lascia la tastiera a schermo all’operatore.

Sulle finestre elevate del Default (non password di Windows) i tasti del tecnico restano, come sul resto del desktop.

## 8. Senza `unsafe` nei crate TERS

`unsafe` solo in `irss-sessione-nt`. Librerie (crates.io, 28/12/2026):

| Pezzo | Libreria | Licenza | Versione |
|---|---|---|---|
| Ciclo del servizio | `windows-service` | MIT OR Apache-2.0 | 0.8.1, 8 maggio 2026 |
| Tubo | `tokio` named pipe (già in TERS) | MIT | lock 1.55.0; 1.55.1 il 27 dicembre 2026 |
| Lancio in sessione, desktop, SAS | `windows` nel crate `unsafe` | MIT OR Apache-2.0 | 0.101.0, 30 novembre 2026 |

Alternative già scartate: `win_run` 0.2.1 (ferma); `winsafe` 0.0.29 (niente WTS/SAS); `interprocess` 2.4.11 solo come ripiego del tubo.

Fonti: Microsoft Learn `SendSAS`, UIPI/`uiAccess`, `KBDLLHOOKSTRUCT`; schede crates.io. [clean-room.md](clean-room.md).

## 9. Installazione, aggiornamento e rimozione

In `Program Files\TERS Industry\` (o `IRSS` finché il codice non cambia nome). Amministratore una volta. Chiavetta solo per la chiave.

- **Installazione.** Copia servizio, cliente, aiuti, rete di ripresa; servizio automatico; cartella del biglietto; SAS a «servizi» se mancava, col valore vecchio da parte. Niente cattura.
- **Aggiornamento.** Manifesto firmato, come oggi. Si ferma il servizio, si sostituisce, si riparte. `AGGIORNA.bat` copre anche questo.
- **Rimozione.** Servizio via, biglietto via, SAS com’era, niente ascolto SYSTEM.

Prima dei clienti: firma Authenticode. In laboratorio si può provare senza.

Se un criterio di dominio vieta SAS, Ctrl+Alt+Canc remoto non parte e si avvisa.

## 10. Passi di sviluppo

Niente codice finché questo testo resta il riferimento. Un passo alla volta, con prova.

1. **Servizio vuoto.** Installa, parte, si ferma. Nessuna rete, nessuna cattura. Prova: `sc query`, sessione 0, nessun socket.
2. **Tubo.** Solo l’istanza accettata; exe in Temp rifiutato; senza chiave rifiutato. Prove automatiche su Windows.
3. **Inerte.** Senza consenso: niente cattura, tasti, SAS. Prova automatica «comando rifiutato».
4. **Aiuto sul Default (ancora medio).** Parte col consenso, muore a fine sessione. Prova: processo visibile poi assente. Si annota che le finestre High non si comandano.
5. **Stop sul Default.** Chiave, combinazione, **End** sulla barra, **prima** di Winlogon e di Ctrl+Alt+Canc. Prova manuale. Così lo stop c’è anche se UAC non è ancora coperto.
6. **Aiuto elevato.** Finestre «Esegui come amministratore»: tasti e mouse del tecnico passano; hook e barra coprono quelle finestre. Prova manuale.
7. **Aiuto Winlogon.** Si vede blocco e UAC. Mouse del tecnico sui pulsanti; **nessun tasto iniettato**. Chi è al PC batte la password. Prova manuale.
8. **Ctrl+Alt+Canc.** Politica aperta: funziona. Politica chiusa: avviso, non si insite.
9. **Riavvio.** Biglietto, un tecnico, 10 minuti, chiave tolta = niente, seconda volta = niente. La rete è in un processo non SYSTEM. Prove sul biglietto; riavvio a mano.
10. **Installazione e rimozione.** Compreso SAS ripristinato. Prova sul PC di Dima.

Le prove 1–3 e il biglietto del 9 si automatizzano. Elevate, Winlogon e SAS restano nel collaudo.

## 11. Domande aperte

nessuna
