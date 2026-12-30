# Servizio Windows

Serve quando il tecnico deve usare anche le finestre di amministratore, la schermata di accesso o rientrare dopo un riavvio. Senza servizio il programma del cliente funziona come prima, con questi limiti.

| Programma | Chi è | Che cosa fa |
|---|---|---|
| `ters-industry-servizio` | SYSTEM, sessione 0, senza rete | tiene il consenso, avvia gli altri, ferma tutto |
| `ters-industry-rete` | account `NT SERVICE\ters-industry-rete` | chiave, centralino, verifica del tecnico, canale cifrato, rientro dopo una caduta, colleghi, filtro di mouse e tastiera |
| `ters-industry-aiuto` | utente, integrità alta | schermo, mouse e tastiera sul desktop normale |
| `ters-industry-aiuto-winlogon` | SYSTEM | schermo e solo mouse su accesso, blocco e UAC |
| `ters-industry-client` | utente | codice, chat, file, REC, rapporto, elenco dei tecnici |

## Come passa un’assistenza

1. Il programma del cliente chiede «avvia». La rete parte, registra il codice e lo manda alla finestra. Se il server non risponde o il PC aspetta l’approvazione dell’IT, la finestra lo dice e la rete riprova da sola.
2. Il tecnico si collega. Il servizio mostra **Consenti tutto**, **Solo vedere** e **Rifiuta** in una finestra a integrità alta. Se il tecnico ha chiesto solo di vedere, il primo pulsante non c’è.
3. La rete apre il canale. Chat e file vanno al programma del cliente sul tubo della sessione (`transport/src/tubo.rs`); lo schermo arriva dall’aiuto e i comandi vanno all’aiuto, senza passare dal programma del cliente.
4. L’aiuto manda un’immagine solo quando la rete ha posto, con la banda di quel momento. Schermo scelto, immagine intera e pausa del video funzionano come senza servizio.

Sul tubo della sessione i messaggi grandi viaggiano a pezzi di 8 KiB, al massimo 96 KiB in viaggio per verso: un «Blocca» passa in mezzo a un file grande e nessuno dei due capi resta fermo o riempie la memoria.

## Che cosa può chiedere il programma del cliente

Gira con i permessi dell’utente, quindi non è fidato per aumentare i permessi. Può mandare chat, file, conferma di REC, stato della sessione, togliere un tecnico, bloccare mouse e tastiera. Riammetterli vale solo entro il consenso firmato: decide il filtro della rete. Non può mandare schermo né comandi. Del tecnico vede i movimenti del mouse, **mai quali tasti preme**: potrebbero essere una password. Se si chiude, l’assistenza finisce entro 15 secondi.

Con **Solo vedere** l’aiuto parte con `--solo-vista` e rifiuta da sé ogni comando; Ctrl+Alt+Canc e riavvio sono negati; niente file.

Gli aiuti accettano comandi solo dalla rete, in formato chiuso. Sul desktop Winlogon nessun tasto del tecnico passa: la password la scrive chi è alla macchina. I clic sulla tastiera a schermo si scartano; se la tastiera si vede ma non si misura, il mouse del tecnico resta fermo.

## Installare, aggiornare, togliere

`INSTALLA-SERVIZIO.bat` sulla chiavetta del cliente chiede i permessi di amministratore e avvia `installa-servizio-cliente.ps1`: copia i programmi in `C:\Program Files\TERS Industry`, dove scrivono solo Windows e gli amministratori, installa i due servizi, crea il collegamento sul desktop e nel menu Start. Lo stesso file aggiorna. Con un’assistenza in corso si ferma senza toccare nulla. Se una prima installazione non riesce toglie ciò che aveva messo. `TOGLI-SERVIZIO.bat` toglie servizi, programmi e dati del servizio; rapporti e file ricevuti restano. La chiave non si copia mai sul PC.

All’accesso a Windows il programma si apre solo se c’è un’assistenza da riprendere dopo un riavvio. La chiavetta si cerca da sola (`usb = auto`), qualunque lettera abbia. Il servizio di rete è un account a parte: anche se il PC era già approvato, l’IT lo approva di nuovo una volta.

## Tubi e identità

I tubi accettano i comandi solo da SYSTEM e da `NT SERVICE\ters-industry-rete`. Il SID della rete è quello vero (`S-1-5-80-…`). Più istanze, lettura con scadenza di un secondo, connessioni remote rifiutate. Dopo la risposta (OK, SI o NO) il servizio aspetta che il client chiuda, al massimo un secondo, poi scollega: DisconnectNamedPipe da solo scarterebbe i byte non letti. Un client muto non tiene il tubo oltre quel secondo. L’identità di chi si collega si legge dal token impersonato sul tubo. Il programma del cliente può chiedere «avvia» e «ferma». La rete parte solo con chiave presente e su quella richiesta. A fine sessione o stop la rete si chiude, il codice si cancella e la fase torna Inerte. Dopo un rifiuto la rete resta accesa e mostra un codice nuovo. Ogni messaggio ha lunghezza e tipo davanti: il tubo è a byte e può unirli o spezzarli. Il codice è un tipo di messaggio, non un testo che la chat può imitare. `unsafe` sta solo in `ters-industry-sessione-nt`.

`install` rifiuta se l’eseguibile non è in Program Files, o se il file o la cartella sono scrivibili da qualcuno diverso da SYSTEM, Administrators e TrustedInstaller. Vale per il servizio e per la rete.

Dopo la verifica, `ters-industry-rete` chiede Consenti al servizio. Il servizio apre la finestra nella sessione dell’utente, con il token dell’utente portato a integrità alta, senza privilegi di amministratore. Senza quel token il processo resta medio e il consenso è negato. L’origine del clic o del tasto si legge con `GetCurrentInputMessageSource`. Un’origine non hardware si rifiuta. La richiesta scade dopo 2 minuti; `consenti-secs` in `ters-industry-servizio.cfg` la cambia, tra 30 e 600. Uno stop durante l’attesa vince.

Il servizio guida le fasi Inerte, VerificaTecnico, SoloVista e ConsensoCompleto. Consenti vale solo in VerificaTecnico. Chiave tolta e «Ferma» del cliente chiudono rete e finestra e riportano a Inerte. Dopo uno stop si può ricominciare con una nuova richiesta «avvia» e un codice nuovo.

Senza servizio installato il programma del cliente resta quello del blocco 1. Se il servizio è installato ma non risponde, niente accesso completo. In sviluppo `key.cbor` vale anche senza la feature `sim-usb`. In rilascio la presenza simulata non esiste.  Ctrl+Alt+Canc parte dal processo di rete ed è eseguito dal servizio, solo dopo il consenso completo. L'installazione salva SoftwareSASGeneration, la cambia solo se i servizi non possono mandare SAS, e la rimozione la ripristina. Se la politica vieta SAS, il tecnico vede un avviso. Il riavvio scrive un biglietto firmato, legato a macchina, sessione, tecnico e scadenza di 10 minuti, e lo consuma al primo uso. Altro tecnico, seconda volta, biglietto scaduto o alterato, chiave tolta, disco che non scrive la marca: si nega. Dopo un biglietto valido la rete manda comunque al centralino la risposta firmata, senza una nuova finestra Consenti. Gli aiuti ascoltano Ctrl+Maiusc+F12 sui tasti fisici e chiedono «ferma» al servizio. La chiave tolta la vede il servizio anche a schermo bloccato. `install` del servizio rifiuta se mancano rete o aiuti nella stessa cartella, e se la cartella non è in Program Files o è scrivibile da utenti normali. Il certificato della macchina sta in `ProgramData\TERS Industry`: Program Files resta in sola lettura per il servizio di rete. `install` della rete crea quella cartella e dà la modifica all’account del servizio. `remove` chiede lo stop, aspetta fino a 30 secondi lo stato fermo, poi toglie il servizio, ripristina SAS e cancella il biglietto. Se il servizio non si ferma, `remove` esce con errore. Lo stop chiude la finestra Consenti e non resta sui tubi. Servizio, rete e biglietto aprono la chiave macchina da un solo punto. Senza chiave vera il rilascio rifiuta.

Prove automatiche: assistenza intera con centralino, rete e programma del cliente veri (`prove_servizio.rs`: schermo, comandi, chat, file nei due versi, blocco durante un file, REC, caduta e ripresa, collega, togli, Termina, solo vedere, programma chiuso, rifiuto, chiave tolta), in memoria su Linux e sul tubo vero in Windows; installa, aggiorna e togli dal pacchetto (`ci-installa-servizio.ps1`); identità dal token del tubo, più istanze, client muto, nome del tecnico e codice locale, collegamento con chiavi simulate, Consenti senza USB o con origine non hardware, `install` fuori da Program Files, comando aiuto valido e rifiutato, tubo aiuto assente senza consenso. In CI, con servizi installati e utente normale: client muto su Ferma, due assistenze di seguito, Consenti a integrità alta, clic simulato arrivato e Allow rifiutato, chiave tolta, servizio muto con `completo_ammesso` falso. Prove sul PC di Dima: collaudo C1E.1–C1E.8, uso di una finestra di amministratore.

## Schermate

La finestra Consenti (tre pulsanti, nome e azienda dal certificato) si apre dal servizio. Il clic vero resta il collaudo C1E.6.

![Nessuna finestra nuova](nessuna-finestra.png)

<!-- inizio-auto -->
## Aggiornamento automatico

Questa sezione la scrive `python scripts/documentazione.py --aggiorna`.
Il testo sopra e le schermate si rivedono a mano quando cambia il comportamento.

- Impronta dei sorgenti: `29b2686189ea42aa8a67ed65dff4e920c0bf5baef208820f6842330b0749c72e`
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
