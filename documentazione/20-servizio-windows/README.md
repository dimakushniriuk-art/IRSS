# Servizio Windows (passi 1–7)

`ters-industry-servizio` è un servizio SYSTEM in sessione 0, senza rete e senza cattura. `ters-industry-rete` è un servizio dedicato con account `NT SERVICE\ters-industry-rete`. Si collega al centralino, verifica il tecnico e apre il canale cifrato da PC a PC. La chat passa dal tubo separato. Schermo, comandi e aiuti restano spenti fino al blocco 3.

I tubi accettano i comandi solo da SYSTEM e da `NT SERVICE\ters-industry-rete`. Il SID della rete è quello vero (`S-1-5-80-…`). Prima istanza esclusiva, connessioni remote rifiutate. L’identità di chi si collega si legge dal token Windows. Il client limita l’impersonazione. Il programma del cliente può chiedere solo «ferma». La chat verso il cliente va su un tubo separato, solo testo, senza comandi. `unsafe` sta solo in `ters-industry-sessione-nt`.

`install` rifiuta se l’eseguibile non è in Program Files, o se il file o la cartella sono scrivibili da utenti normali. Vale per il servizio e per la rete.

Dopo la verifica, `ters-industry-rete` chiede Consenti al servizio. Il servizio apre una finestra vera nella sessione dell’utente, con token alto se Windows lo dà. Chiave, integrità e origine del clic le legge il sistema: USB sul disco, token del processo, hook mouse e extra del messaggio. Il tocco si riconosce dalla firma `0xFF515700`. Un clic iniettato si rifiuta, salvo tocco.

Chiave tolta, combinazione, End e «Ferma» del cliente chiudono rete e finestra Consenti. Il servizio torna inerte. Se un tubo non si crea più, o se la rete cade dopo essere partita, si torna inerti.

Senza servizio installato il programma del cliente resta quello del blocco 1. Se il servizio è installato ma non risponde, niente accesso completo. Il pacchetto di prova non installa i servizi. I passi elevate, Winlogon, Ctrl+Alt+Canc, riavvio e installatore restano fuori da questo blocco.

Prove automatiche: identità rifiutata, token del client, prima istanza esclusiva, inerte, nome del tecnico sostituito dal server, firma di altra sessione/codice/ruolo e firma ripetuta rifiutate, collegamento con chiavi simulate (verifica, canale, chat sul tubo, stop), Consenti senza USB o con clic iniettato, `install` fuori da Program Files. Prove sul PC di Dima: collaudo C1E.1–C1E.8.

## Schermate

La finestra Consenti (Allow / Deny, nome dal certificato) si apre dal servizio. In CI il desktop può non permettere il clic vero: resta il collaudo C1E.6. L’installazione reale dei servizi resta da collaudare.

![Nessuna finestra nuova](nessuna-finestra.png)

<!-- inizio-auto -->
## Aggiornamento automatico

Questa sezione la scrive `python scripts/documentazione.py --aggiorna`.
Il testo sopra e le schermate si rivedono a mano quando cambia il comportamento.

- Impronta dei sorgenti: `1c3f60b3117c24eba209d49aeae6b5f626d1ab2e9c6434454ba281ddd7a7b1fb`
- Sorgenti: `crates/servizio`, `crates/rete`, `crates/sessione-nt`
- Programmi: `ters-industry-servizio`, `ters-industry-rete`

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

<!-- fine-auto -->
