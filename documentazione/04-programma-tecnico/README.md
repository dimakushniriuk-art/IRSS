# Programma del tecnico

`irss-ui-tech` senza argomenti apre la finestra completa. Il tecnico inserisce la chiave, scrive il PIN, incolla il codice del cliente, sceglie i permessi e attende «Accetta».

Impostazioni in `irss-tecnico.cfg`. Il comando `assisti` resta per le prove. Il comando `collega` prova il nuovo collegamento da terminale: chiave simulata senza PIN, codice del cliente, richiesta firmata, attesa del consenso, canale cifrato. Le finestre restano quelle di oggi.

La finestra è in inglese. Sotto i 640 px la colonna di sinistra sparisce; sotto i 1100 px sparisce la colonna di destra. Ogni pagina si scorre. In sessione lo schermo del cliente riempie la finestra; la barra sta sopra, in primo piano. Chat e telefono sono finestre a comparsa. Nel menu Session della chat stanno i partecipanti, l’invito, lo stato del mouse e «Ask for control».

La barra è in gruppi: pausa video, occhio, lucchetto (blocco mouse locale) e cartella; poi il pulsante **REC** (fotocamera e scritta insieme); poi schermo e 1:1; poi chat, telefono e invio file; infine **End**. Ogni icona ha bordo anche da spenta. Se i file non sono concessi, la cartella resta visibile in grigio. REC registra ciò che il tecnico vede, anche a schermo fermo o in pausa, e salva da sola un file WebM (VP8) nella cartella dei file ricevuti; un secondo clic ferma e salva. La durata del file segue il tempo vero. Non ci sono ricerca né testi di sicurezza. Chat e telefono aperti insieme restano uno accanto all’altro.

Con un clic sullo schermo la tastiera va alla macchina, compresi Tab, Spazio, Invio, Esc e Ctrl. Se la finestra perde il fuoco, i tasti premuti si rilasciano.

«Ask for control» compare solo se il cliente ha concesso il controllo per questa sessione.

Se la rete cade, il programma si ricollega da solo. Mouse e tastiera usati nel frattempo non partono.

I modelli di traduzione si caricano solo se il pacchetto è integro: un modello in cartella ma non elencato in `PACCHETTO.sha256` fa rifiutare tutto il pacchetto.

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

Chat a comparsa, con il menu Session (partecipanti e stato del mouse):

![Chat a comparsa](09-chat-sessione.png)

La ricerca Ctrl+K non c’è più. Chat e telefono restano finestre a comparsa, una accanto all’altra.

![Chat e telefono](07-ctrlk.png)

![Fine sessione](08-fine.png)

<!-- inizio-auto -->
## Aggiornamento automatico

Questa sezione la scrive `python scripts/documentazione.py --aggiorna`.
Il testo sopra e le schermate si rivedono a mano quando cambia il comportamento.

- Impronta dei sorgenti: `bdb1e5d43a5209ad9f069b15968cefdeb21b4ae4fbaa3feb964a066aba5eefe0`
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
  collega --server IP:PORT --cert-server FILE --usb DIR --radice FILE --revoche FILE --codice CODE
      new connection with the customer's one-time code and simulated keys, no PIN.
      Looks up the code, sends the signed request, waits for consent and opens
      the encrypted channel. Windows stay as they are until the interface phase.
```

<!-- fine-auto -->
