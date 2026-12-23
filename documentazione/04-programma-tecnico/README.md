# Programma del tecnico

`irss-ui-tech` senza argomenti apre la finestra completa. Il tecnico inserisce la chiave, scrive il PIN, incolla il codice del cliente, sceglie i permessi e attende «Accetta».

Impostazioni in `irss-tecnico.cfg`. Il comando `assisti` resta per le prove.

La finestra è in inglese. Ctrl+K apre tutte le funzioni. Sotto i 640 px la colonna di sinistra sparisce; sotto i 1100 px sparisce la colonna di destra. Ogni pagina si scorre. La barra della sessione sta sopra lo schermo del cliente; partecipanti e suggerimento stanno sotto: l’immagine resta sempre libera. In sessione stretta la chat occupa la finestra sotto la barra, e i comandi della chat si raggiungono scorrendo; mouse e tastiera tornano al tecnico.

Con un clic sullo schermo la tastiera va alla macchina, compresi Tab, Spazio, Invio ed Esc. Resta al tecnico solo Ctrl+K. Se la finestra perde il fuoco, i tasti premuti si rilasciano.

«Ask for control» compare solo se il cliente ha concesso il controllo per questa sessione.

Se la rete cade, il programma si ricollega da solo. Mouse e tastiera usati nel frattempo non partono.

## Passi

1. Chiave e PIN.
2. Nuova assistenza: codice, Vedere, Comandare, File.
3. Attesa della decisione del cliente (2 minuti, Annulla).
4. Sessione: schermo del cliente, chat, file, Termina.
5. Fine: riepilogo e modulo del rapporto PDF.

Non c’è una rubrica di macchine da aprire con un clic: ogni sessione parte dal codice firmato dal cliente.

## Schermate

![Chiave](01-chiave.png)

![PIN](02-pin.png)

![Nuova assistenza](03-nuova-assistenza.png)

![Permessi](04-permessi.png)

![Attesa di Accetta](05-attesa-accetta.png)

![Sessione](06-sessione.png)

![Ctrl+K](07-ctrlk.png)

![Fine sessione](08-fine.png)

<!-- inizio-auto -->
## Aggiornamento automatico

Questa sezione la scrive `python scripts/documentazione.py --aggiorna`.
Il testo sopra e le schermate si rivedono a mano quando cambia il comportamento.

- Impronta dei sorgenti: `1a8ecae6e762d18a15609b5c25d84881cdd1ffd4add293dea948dda810a38797`
- Sorgenti: `crates/ui-tech`
- Programmi: `irss-ui-tech`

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
```

<!-- fine-auto -->
