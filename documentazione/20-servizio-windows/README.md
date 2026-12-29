# Servizio Windows (passi 1–8)

`ters-industry-servizio` è un servizio SYSTEM in sessione 0, senza rete e senza cattura. `ters-industry-rete` è un servizio dedicato con account `NT SERVICE\ters-industry-rete`. Si collega al centralino, verifica il tecnico e apre il canale cifrato da PC a PC. La chat passa dal tubo separato. Dopo il Consenti completo il servizio avvia `ters-industry-aiuto` a integrità alta: cattura lo schermo e applica mouse e tastiera. Sul desktop Winlogon (accesso, blocco, UAC) accende `ters-industry-aiuto-winlogon` come SYSTEM: cattura e solo mouse. Nessun tasto del tecnico passa: la password la scrive chi è alla macchina. I clic sulla tastiera a schermo si scartano; se la tastiera si vede ma non si misura, il mouse del tecnico resta fermo. Gli aiuti accettano comandi solo dalla rete, in formato chiuso. Senza consenso completo gli aiuti restano spenti. Il programma del cliente non apre i tubi degli aiuti.

I tubi accettano i comandi solo da SYSTEM e da `NT SERVICE\ters-industry-rete`. Il SID della rete è quello vero (`S-1-5-80-…`). Più istanze, lettura con scadenza di un secondo, connessioni remote rifiutate. Dopo la risposta (OK, SI o NO) il servizio aspetta che il client chiuda, al massimo un secondo, poi scollega: DisconnectNamedPipe da solo scarterebbe i byte non letti. Un client muto non tiene il tubo oltre quel secondo. L’identità di chi si collega si legge dal token impersonato sul tubo. Il programma del cliente può chiedere «avvia» e «ferma». La rete parte solo con chiave presente e su quella richiesta. A fine sessione, rifiuto o stop la rete si chiude, il codice si cancella e la fase torna Inerte. La chat verso il cliente va su un tubo separato, solo testo, senza comandi. Ogni messaggio ha lunghezza e tipo davanti: il tubo è a byte e può unirli o spezzarli. Il codice è un tipo di messaggio, non un testo che la chat può imitare. Con servizio verificato il codice e il nome del tecnico arrivano alla finestra del cliente; la sessione mostra la chat nei due sensi e End. `unsafe` sta solo in `ters-industry-sessione-nt`.

`install` rifiuta se l’eseguibile non è in Program Files, o se il file o la cartella sono scrivibili da qualcuno diverso da SYSTEM, Administrators e TrustedInstaller. Vale per il servizio e per la rete.

Dopo la verifica, `ters-industry-rete` chiede Consenti al servizio. Il servizio apre la finestra nella sessione dell’utente, con il token dell’utente portato a integrità alta, senza privilegi di amministratore. Senza quel token il processo resta medio e il consenso è negato. L’origine del clic o del tasto si legge con `GetCurrentInputMessageSource`. Un’origine non hardware si rifiuta. La richiesta scade dopo 2 minuti; `consenti-secs` in `ters-industry-servizio.cfg` la cambia, tra 30 e 600. Uno stop durante l’attesa vince.

Il servizio guida le fasi Inerte, VerificaTecnico e ConsensoCompleto. Consenti vale solo in VerificaTecnico. Chiave tolta e «Ferma» del cliente chiudono rete e finestra e riportano a Inerte. Dopo uno stop si può ricominciare con una nuova richiesta «avvia» e un codice nuovo.

Senza servizio installato il programma del cliente resta quello del blocco 1. Se il servizio è installato ma non risponde, niente accesso completo. In sviluppo `key.cbor` vale anche senza la feature `sim-usb`. In rilascio la presenza simulata non esiste. Il pacchetto di prova non installa i servizi. Ctrl+Alt+Canc parte dal processo di rete ed è eseguito dal servizio, solo dopo il consenso completo. L'installazione salva SoftwareSASGeneration, la cambia solo se i servizi non possono mandare SAS, e la rimozione la ripristina. Se la politica vieta SAS, il tecnico vede un avviso. Il riavvio scrive un biglietto firmato, legato a macchina, sessione, tecnico e scadenza di 10 minuti, e lo consuma al primo uso. Altro tecnico, seconda volta, biglietto scaduto o alterato, chiave tolta, disco che non scrive la marca: si nega. Dopo un biglietto valido la rete manda comunque al centralino la risposta firmata, senza una nuova finestra Consenti. Gli aiuti ascoltano Ctrl+Maiusc+F12 sui tasti fisici e chiedono «ferma» al servizio. La chiave tolta la vede il servizio anche a schermo bloccato. `install` del servizio rifiuta se mancano rete o aiuti nella stessa cartella, e se la cartella non è in Program Files o è scrivibile da utenti normali. Il certificato della macchina sta in `ProgramData\TERS Industry`: Program Files resta in sola lettura per il servizio di rete. `install` della rete crea quella cartella e dà la modifica all’account del servizio. `remove` chiede lo stop, aspetta fino a 30 secondi lo stato fermo, poi toglie il servizio, ripristina SAS e cancella il biglietto. Se il servizio non si ferma, `remove` esce con errore. Lo stop chiude la finestra Consenti e non resta sui tubi. Servizio, rete e biglietto aprono la chiave macchina da un solo punto. Senza chiave vera il rilascio rifiuta.

Prove automatiche: identità dal token del tubo, più istanze, client muto, nome del tecnico e codice locale, collegamento con chiavi simulate, Consenti senza USB o con origine non hardware, `install` fuori da Program Files, comando aiuto valido e rifiutato, tubo aiuto assente senza consenso. In CI, con servizi installati e utente normale: client muto su Ferma, due assistenze di seguito, Consenti a integrità alta, clic simulato arrivato e Allow rifiutato, chiave tolta, servizio muto con `completo_ammesso` falso. Prove sul PC di Dima: collaudo C1E.1–C1E.8, uso di una finestra di amministratore.

## Schermate

La finestra Consenti (Allow / Deny, nome dal certificato) si apre dal servizio. Il clic vero resta il collaudo C1E.6.

![Nessuna finestra nuova](nessuna-finestra.png)

<!-- inizio-auto -->
## Aggiornamento automatico

Questa sezione la scrive `python scripts/documentazione.py --aggiorna`.
Il testo sopra e le schermate si rivedono a mano quando cambia il comportamento.

- Impronta dei sorgenti: `c4cedf7a494ce6078dd8c56e64b12bdb0b9cebe1bc0c02c6a0afa7e57adff641`
- Sorgenti: `crates/servizio`, `crates/rete`, `crates/sessione-nt`, `crates/aiuto`
- Programmi: `ters-industry-servizio`, `ters-industry-rete`, `ters-industry-aiuto`, `ters-industry-aiuto-winlogon`

### Comandi di `ters-industry-servizio`

```
ters-industry-servizio: Windows service (session 0, no network)

Commands:
  (none)
      run as a Windows service (Service Control Manager)
  query
      print whether the service is installed
  install
      install as LocalSystem, automatic, no network. Requires administrator.
      Refuses if the executable is not in Program Files, or if the file or
      folder is writable by normal users. Not used by the test package.
  remove
      stop and delete the service. Requires administrator.
  consenti --nome NAME
      show the high-integrity Allow window. Started by the service.
```

### Comandi di `ters-industry-rete`

```
ters-industry-rete: network process (NT SERVICE\ters-industry-rete)

Commands:
  (none)
      run as a Windows service
  query
      print whether the service is installed
  install
      install with virtual account NT SERVICE\ters-industry-rete. Administrator.
      Refuses if the executable is not in Program Files, or if the file or
      folder is writable by normal users. Not used by the test package.
  remove
      stop and delete the service.
  collega --config FILE
      connect to the broker, verify the technician, open the encrypted channel.
      Screen and commands stay off. Lab only.
```

### Comandi di `ters-industry-aiuto`

```
ters-industry-aiuto: elevated helper (screen, mouse, keyboard)

Commands:
  (none)
      run in the user session after full consent. Started by the service.
      Accepts commands only from ters-industry-rete.
```

### Comandi di `ters-industry-aiuto-winlogon`

Programma non compilato in questa macchina. Compilare e rilanciare `--aggiorna`.

<!-- fine-auto -->
