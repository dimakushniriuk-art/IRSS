# Servizio Windows (passi 1–7)

`ters-industry-servizio` è un servizio SYSTEM in sessione 0, senza rete e senza cattura. `ters-industry-rete` è un servizio dedicato con account `NT SERVICE\ters-industry-rete`. Parte prima del Consenti solo per verificare il tecnico. Schermo, comandi e aiuti restano spenti finché il Consenti completo non vale.

I tubi accettano i comandi solo da SYSTEM e da `NT SERVICE\ters-industry-rete`. Il programma del cliente può chiedere solo «ferma». La chat verso il cliente va su un tubo separato, solo testo, senza comandi. `unsafe` sta solo in `ters-industry-sessione-nt`.

`install` rifiuta se l’eseguibile non è in Program Files, o se il file o la cartella sono scrivibili da utenti normali. Vale per il servizio e per la rete.

Senza servizio installato il programma del cliente resta quello del blocco 1. Il pacchetto di prova non installa i servizi. Passi 8–12 (finestre elevate, Winlogon, Ctrl+Alt+Canc, riavvio, installatore) restano fuori.

Prove automatiche: identità rifiutata, inerte, nome del tecnico sostituito dal server, Consenti senza USB o con clic iniettato, `install` fuori da Program Files. Prove sul PC di Dima: collaudo C1E.1–C1E.8.

## Schermate

Nessuna finestra nuova in questo passo. L’installazione reale dei servizi resta da collaudare.

![Nessuna finestra nuova](nessuna-finestra.png)

<!-- inizio-auto -->
## Aggiornamento automatico

Questa sezione la scrive `python scripts/documentazione.py --aggiorna`.
Il testo sopra e le schermate si rivedono a mano quando cambia il comportamento.

- Impronta dei sorgenti: `6478b2a87bc918ca5e1c675db591a943d7c8f83ca8dc55d1819949f85b129f4a`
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
```

<!-- fine-auto -->
