# Trasferimento file

Se il cliente concede i file, tecnico e cliente possono scambiarsi file e cartelle nei due sensi. Ogni file viaggia a blocchi da 1 MiB, con SHA-256 calcolato durante il passaggio e ripresa se il trasferimento si interrompe.

Dopo una caduta di rete il file riparte da dove era arrivato. In ricezione resta libero almeno il 5% del disco.

Solo il PC del cliente mostra e dà i file della sua cartella di arrivo: quella del tecnico contiene file di clienti diversi. I registri di sessione non si possono elencare né prelevare.

I nomi restano dentro la cartella di arrivo. I collegamenti simbolici si saltano. Una cartella arriva file per file, con la stessa struttura.

Nella finestra: scelta del file o della cartella, coda, avanzamento, annulla, gestore a due colonne (questo PC e cartella di arrivo dell’altro capo). Sotto i 560 px le due colonne si impilano e il gestore si scorre. Si può anche trascinare un file nella finestra.

Il permesso file si chiede all’inizio e il cliente lo conferma nella finestra «Accetta». Senza quel permesso i file non passano. Durante la sessione il tecnico può fermare i file nei due sensi dalla barra; il cliente vede «Files paused by the technician».

## Schermate

Il tecnico chiede anche i file:

![Permesso file](permesso-file.png)

Il cliente vede il permesso file nella richiesta:

![Cliente consente i file](cliente-consente-file.png)

Barra file nella sessione del tecnico (percorso, Invia file, Scegli file, cartella, File):

![Barra file del tecnico](barra-file-tecnico.png)

Chat del cliente con i comandi file in basso (Invia file, Scegli file, cartella):

![Chat e file del cliente](cliente-chat-e-file.png)

In laboratorio il trascinamento e i dialoghi di Windows restano da provare sul PC di Dima.

<!-- inizio-auto -->
## Aggiornamento automatico

Questa sezione la scrive `python scripts/documentazione.py --aggiorna`.
Il testo sopra e le schermate si rivedono a mano quando cambia il comportamento.

- Impronta dei sorgenti: `d7be5836e723ab7754386591b51b10bb174f6e63446c0bc570286cbb5fc48229`
- Sorgenti: `crates/files`, `crates/ui-common`
- Programmi: `irss-ui-client`, `irss-ui-tech`

### Comandi di `irss-ui-client`

```
irss-ui-client: customer program

Commands:
  (none) | finestra [--config FILE]
      full window: insert the key and the PIN, give the technician the code (QR or text),
      accept or reject their request, enable mouse and keyboard only when needed.
      Settings in irss-cliente.cfg next to the program (or --config FILE).
  qr --usb DIR --pin P [--server IP:PORT --cert-server FILE]
      creates the support code signed by the key (with --server it uses the broker clock)
  attendi --server IP:PORT --cert-server FILE --usb DIR --pin P --radice FILE --revoche FILE [--schermo-finto] [--senza-perdita] [--cartella-file DIR] [--senza-finestra] [--lingua CODE] [--chiave-registri FILE]
      waits for requests, shows the «Accept» window and opens the encrypted session;
      sends the screen and receives mouse and keyboard (only if the customer grants control);
      removing the key closes everything at once. --schermo-finto: test image and input
      only printed (automatic outside Windows). Screen: VP8 video while moving, sharp
      as soon as it stops; --senza-perdita: always sharp (more bandwidth). Received files and file
      log in --cartella-file (default: IRSS-ricevuti in the user's folder).
      During the session a window opens with chat and «End»
      (--senza-finestra: everything in the terminal). --lingua: customer's chat language
      (default en): the technician translates their messages into it; safety texts arrive
      in it when approved, otherwise in English.
      --chiave-registri: public log key; the session log is signed, encrypted and
      delivered to the broker (without it: readable copy only on this PC)
  collega --server IP:PORT --cert-server FILE --usb DIR --radice FILE --revoche FILE [--consenti completo|parziale] [--mouse] [--tastiera] [--file] [--si]
      new connection with a one-time code and simulated keys, no PIN. Prints the
      first part, waits for the technician, verifies the certificate alone, then
      opens the encrypted channel. Windows stay as they are until the interface phase.
```

### Comandi di `irss-ui-tech`

```
irss-ui-tech: technician program (phase 0)

Commands:
  (none) | finestra [--config FILE]
      full window: insert the key and the PIN, paste the customer's code,
      choose the permissions, wait for «Accept» and work on the customer's screen.
      Settings in irss-tecnico.cfg next to the program (see docs/interfaccia-tecnico.md).
  assisti --server IP:PORT --cert-server FILE --usb DIR --pin P --radice FILE --revoche FILE --codice CODE [--profilo vista|controllo|completo] [--senza-finestra] [--cartella-file DIR] [--lingua CODE] [--modelli DIR] [--chiave-registri FILE]
      like the window, but all from the command line (automatic tests).
      --senza-finestra: chat and files only in the terminal. Received files and file
      log in --cartella-file (default: IRSS-ricevuti in the user's folder).
      --lingua: technician's chat language (default it). --modelli: folder of the OPUS-MT
      translation models (default: modelli-traduzione next to the program).
      --chiave-registri: public log key; at the end of the session the log is signed,
      encrypted and delivered to the broker (without it: readable copy only on this PC)
  collega --server IP:PORT --cert-server FILE --usb DIR --radice FILE --revoche FILE --codice CODE
      new connection with the customer's one-time code and simulated keys, no PIN.
      Looks up the code, sends the signed request, waits for consent and opens
      the encrypted channel. Windows stay as they are until the interface phase.
```

<!-- fine-auto -->
