# TERS Industry: manuale per l’IT

Versione di sviluppo del 30/12/2026. Ogni azienda produttrice tiene in casa il proprio server e le proprie
chiavi (decisione D55). Nessun dato passa da un server di TERS Industry.

## Le parti

| Parte | Dove | Compito |
|---|---|---|
| Server | un PC o server Windows dell’azienda | riconosce chiavi e PC, collega i due capi, tiene il registro |
| Programma del tecnico | PC del tecnico | chiave del tecnico, schermo, chat, file |
| Programma del cliente | PC della macchina | chiave della macchina, codice, Consenti |
| Chiave madre | cassaforte, mai sul server | firma l’aggiunta di chiavi e PC |

Il server fa passare schermo, chat e file ma non può leggerli: sono cifrati tra i due PC.

## Rete

| Porta del server | Uso | Da aprire verso Internet |
|---|---|---|
| 4433 UDP e TCP | tecnici e macchine. La porta si cambia in `ters-industry-server.cfg` | sì, se i clienti sono fuori dall’azienda |
| 8443 TCP | pagina del telefono, HTTPS | solo se si usa il telefono fuori dalla rete |
| 3478 UDP | video e voce del telefono | come sopra |

PC del tecnico e PC del cliente: solo traffico in uscita, nessuna porta da aprire. Se l’UDP è chiuso il
programma passa da solo al TCP, con uno schermo meno fluido.

Per più tecnici o macchine dietro lo stesso indirizzo pubblico il limite è di 256 collegamenti insieme.

## Installare il server

Da PowerShell aperta come amministratore, nella cartella del pacchetto:

```powershell
powershell -ExecutionPolicy Bypass -File .\installa-server.ps1
powershell -ExecutionPolicy Bypass -File .\installa-server.ps1 -Azione aggiorna
powershell -ExecutionPolicy Bypass -File .\installa-server.ps1 -Azione togli
```

- Appena installato il server ascolta solo su sé stesso (`127.0.0.1:4433`). Per farlo raggiungere dagli
  altri PC scrivi in `ters-industry-server.cfg` la riga `ascolta = INDIRIZZO-DEL-SERVER:4433`, apri la porta
  nel firewall di Windows e riavvia il servizio.
- Si installa in `C:\Program Files\TERS Industry Server` e parte da solo con Windows.
- Se si ferma per un errore riparte dopo 5 secondi.
- `aggiorna` e `togli` non toccano archivio, registro e certificati.
- La chiave della CA e la chiave madre non vengono mai copiate sul server.

Per gestirlo: apri `ters-industry-server.exe` come amministratore. Da riga di comando:

| Comando | Che cosa fa |
|---|---|
| `ters-industry-server it stato` | dice se il server lavora |
| `ters-industry-server it assistenze` | assistenze aperte |
| `ters-industry-server it registro` | ultime operazioni |
| `ters-industry-server --help` | tutti i comandi |

## Il servizio sul PC del cliente (facoltativo)

Senza servizio il tecnico non può usare le finestre di amministratore né la schermata di accesso, e non rientra
dopo un riavvio. Se serve, dalla chiavetta del cliente:

| Lavoro | Come |
|---|---|
| Installare o aggiornare | `TERS Industry\INSTALLA-SERVIZIO.bat`, con un amministratore |
| Togliere | `TERS Industry\TOGLI-SERVIZIO.bat` |
| Approvare | il servizio ha un’identità sua: alla prima apertura il PC mostra un codice nuovo da approvare |

- Programmi in `C:\Program Files\TERS Industry`, dati del servizio in `C:\ProgramData\TERS Industry`. Gli utenti
  non possono scriverci.
- Se l’assistenza non parte, il motivo è in `C:\ProgramData\TERS Industry\rete\ultimo-errore.txt`.
- A riposo il servizio non usa la rete. La parte che si collega parte solo quando si apre il programma con la
  chiavetta inserita.
- L’installazione permette al servizio di mandare Ctrl+Alt+Canc (`SoftwareSASGeneration`); togliendolo torna il
  valore di prima.
- Il tempo della finestra Consenti è 120 secondi. Si cambia con `consenti-secs = 30…600` in
  `ters-industry-servizio.cfg`; gli aggiornamenti lo lasciano com’è.

## Lavori di tutti i giorni

| Lavoro | Come |
|---|---|
| Approvare un PC nuovo | finestra del server, «PC da approvare»: confronta il codice con quello sullo schermo del PC, poi Approva. Serve la chiave madre |
| Aggiungere o sostituire una chiave | `it aggiungi` o `it sostituisci`, con la chiave madre |
| Chiave persa o persona che lascia l’azienda | **Blocca** nella scheda: chiude subito anche le assistenze aperte. Non serve la chiave madre |
| Fermare le nuove assistenze prima di un lavoro | `ters-industry-server manutenzione --dati DIR`; per riaprire aggiungi `--fine` |

## Copie di sicurezza

- Il server copia da solo l’archivio ogni ora in `dati\backup`. Quella cartella va copiata anche su **un altro
  dispositivo**: se si rompe il disco si perde tutto.
- A mano: `ters-industry-server backup --dati DIR`. Per ripristinare, a server spento:
  `ters-industry-server ripristina --dati DIR`.
- Una chiave bloccata resta bloccata anche se si ripristina una copia più vecchia.
- Vanno copiati e tenuti in cassaforte: chiave della CA, chiave madre, `server.key`.
  Se si perde `server.key`, tutte le chiavette vanno configurate di nuovo.

## Registro

- Ogni riga è legata a quella prima e il registro è firmato. Per controllarlo:
  `ters-industry-server verifica-registro --dati DIR`.
- Contiene chi, quale macchina, inizio e fine. Mai codici, chat, file o schermo.
- Informativa per le persone: [privacy.md](privacy.md).

## Disco e guasti

- Con il disco quasi pieno il server non apre nuove assistenze e lo dice. Quelle aperte continuano.
- Se il server non parte, il motivo è in `errore-avvio.txt` accanto al programma.
- Se il server si ferma, le assistenze aperte hanno 2 minuti per riprendere, poi si chiudono.

## Limiti da conoscere

- Chiavi hardware vere non ancora provate. Chiave madre e CA sono per ora file: tienili su un supporto
  staccato dal PC.
- Nessuna certificazione e nessun controllo esterno di sicurezza. Programmi non firmati.
- Chi è amministratore del server può bloccare e fermare tutto, ma non può leggere le assistenze.
  Un tecnico falso presentato dal server viene rifiutato dal PC del cliente, che controlla il certificato
  da solo.
- Un PC già infettato non si può proteggere del tutto.
- L’elenco dei componenti è nel pacchetto, in `componenti.cdx.json`. I difetti noti delle librerie si
  controllano quando si crea il pacchetto: quelli scoperti dopo richiedono un aggiornamento.
