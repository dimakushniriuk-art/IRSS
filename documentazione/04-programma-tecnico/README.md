# Programma del tecnico

`irss-ui-tech` senza argomenti apre la finestra completa. Il tecnico inserisce la chiave, scrive il codice breve del cliente, vede nome e macchina, preme Collegati e attende il permesso. Senza chiave valida non appare nessuna finestra. Non c’è PIN.

Impostazioni in `irss-tecnico.cfg` (`lingua-ui` = `it` o `en`). Il comando `assisti` resta per le prove fino alla fase di pulizia. Il comando `collega` prova lo stesso collegamento da terminale.

La finestra si può mettere in italiano o in inglese dal selettore in alto. Sotto i 640 px la colonna di sinistra sparisce; sotto i 1100 px sparisce la colonna di destra. Ogni pagina si scorre. In sessione lo schermo del cliente riempie la finestra; la barra sta sopra, in primo piano. Chat e telefono sono finestre a comparsa. Nel menu Session della chat stanno i partecipanti, l’invito, lo stato del mouse e «Ask for control».

La barra è in gruppi: pausa video, occhio, lucchetto (blocco mouse locale) e cartella; poi il pulsante **REC** (fotocamera e scritta insieme); poi schermo e 1:1; poi chat, telefono e invio file; infine **End**. Ogni icona ha bordo anche da spenta. Se i file non sono concessi, la cartella resta visibile in grigio. REC registra ciò che il tecnico vede, anche a schermo fermo o in pausa, e salva da sola un file WebM (VP8) nella cartella dei file ricevuti; un secondo clic ferma e salva. La durata del file segue il tempo vero. Non ci sono ricerca né testi di sicurezza. Chat e telefono aperti insieme restano uno accanto all’altro.

Con un clic sullo schermo la tastiera va alla macchina, compresi Tab, Spazio, Invio, Esc e Ctrl. Se la finestra perde il fuoco, i tasti premuti si rilasciano.

«Ask for control» compare solo se il cliente ha concesso il controllo per questa sessione.

Se la rete cade, il programma si ricollega da solo. Mouse e tastiera usati nel frattempo non partono.

I modelli di traduzione si caricano solo se il pacchetto è integro: un modello in cartella ma non elencato in `PACCHETTO.sha256` fa rifiutare tutto il pacchetto.

Un codice sbagliato, scaduto, già usato o di un cliente non autorizzato mostra sempre lo stesso testo: «Codice non valido». Dopo 5 errori in 15 minuti: «Troppi tentativi».

## Passi

1. Chiave trovata da sola. Senza chiave valida il programma esce e non apre la finestra.
2. Codice del cliente e Continua.
3. Cliente trovato: nome, macchina, Collegati o Annulla.
4. Attesa del permesso del cliente (2 minuti, Annulla).
5. Sessione: schermo del cliente, chat, file, Termina. Nel menu Session della chat compare il codice di invito per un collega. Il collega scrive quel codice, non il codice già usato dal cliente.
6. Fine: riepilogo e modulo del rapporto PDF.

Non c’è una rubrica di macchine da aprire con un clic: ogni sessione parte dal codice del cliente.

## Schermate

![Codice del cliente](01-codice.png)

![Cliente trovato](02-cliente-trovato.png)

![Attesa del permesso](03-attesa-cliente.png)

![Sessione](04-sessione.png)

Codice di invito nel menu Session, dopo il primo collegamento:

![Codice di invito](05-codice-invito.png)

Chat a comparsa, con il menu Session (partecipanti e stato del mouse):

![Chat a comparsa](09-chat-sessione.png)

La ricerca Ctrl+K non c’è più. Chat e telefono restano finestre a comparsa, una accanto all’altra.

![Chat e telefono](07-ctrlk.png)

![Fine sessione](08-fine.png)

<!-- inizio-auto -->
## Aggiornamento automatico

Questa sezione la scrive `python scripts/documentazione.py --aggiorna`.
Il testo sopra e le schermate si rivedono a mano quando cambia il comportamento.

- Impronta dei sorgenti: `0ac7101dc3d2c2ada9d8a587b94b9f4630698c17363fd009ea8d935588594fb2`
- Sorgenti: `crates/ui-tech`
- Programmi: `irss-ui-tech`

### Comandi di `irss-ui-tech`

```
irss-ui-tech: technician program (phase 0)

Commands:
  (none) | finestra [--config FILE]
      full window: insert the key, enter the customer's short code, connect
      after the customer allows access. Without a valid key no window appears.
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
      the encrypted channel.
```

<!-- fine-auto -->
