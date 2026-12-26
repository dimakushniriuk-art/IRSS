# Consenso e sessione

Una sessione si apre solo con tre prove: chiave del cliente nella macchina, chiave del tecnico, clic «Accetta» del cliente. Il centralino non può aprire una sessione da solo.

Il consenso è in due tempi:

1. **Accetta / Rifiuta**: il tecnico può vedere lo schermo. Mouse e tastiera, se chiesti, restano comunque bloccati.
2. **Abilita mouse e tastiera**: secondo consenso, a sessione già aperta. Il cliente può bloccarli di nuovo in ogni momento.

Senza risposta entro 2 minuti la richiesta è rifiutata. Il cliente può accettare in sola visione o senza file. La richiesta mostra nome, ruolo verificato, macchina e tre riquadri: View, Control, Files. I dialoghi restano nella finestra: se è bassa, il contenuto si scorre. Sotto i 420 px Accetta e Rifiuta si impilano.

Durante la sessione il tecnico può fermare il video, coprire il monitor del cliente, bloccare mouse e touch locali e fermare i file, senza chiudere il collegamento. Lo schermo del tecnico riempie la finestra; partecipanti e stato del mouse stanno nel menu Session della chat. Sul cliente la chat comune compare da sola all’avvio della sessione.

Sul nuovo collegamento il consenso firmato è completo oppure parziale. Il video è sempre concesso. Mouse, tastiera e file si scelgono a parte; la sessione attuale accende il controllo se c’è mouse o tastiera. Le finestre mostreranno questa scelta nella fase interfaccia.

## Schermate

Richiesta con Accetta / Rifiuta:

![Accetta o Rifiuta](01-accetta-rifiuta.png)

Secondo consenso per mouse e tastiera:

![Secondo consenso](02-secondo-consenso.png)

Mouse e tastiera abilitati dal cliente:

![Mouse abilitato](03-mouse-abilitato.png)

Finestra del tecnico durante la sessione:

![Tecnico in sessione](04-tecnico-in-sessione.png)

Le due finestre insieme:

![Due finestre](05-due-finestre.png)

Fine sul cliente:

![Fine cliente](06-fine-cliente.png)

Fine sul tecnico, con il modulo del rapporto:

![Fine tecnico](07-fine-tecnico.png)

<!-- inizio-auto -->
## Aggiornamento automatico

Questa sezione la scrive `python scripts/documentazione.py --aggiorna`.
Il testo sopra e le schermate si rivedono a mano quando cambia il comportamento.

- Impronta dei sorgenti: `75966053c8968c5221888915fa487d6a3a1d05def6ae101288492fb822a45e92`
- Sorgenti: `crates/ui-client/src/window.rs`, `crates/ui-tech/src/viewer.rs`, `crates/server`, `crates/input`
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
