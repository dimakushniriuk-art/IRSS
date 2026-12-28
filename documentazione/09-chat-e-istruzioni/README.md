# Chat e istruzioni critiche

Durante la sessione cliente e tecnico hanno una chat. I messaggi sono lo stesso modello `ChatWindow` in `ui-common`. La chat sta in una colonna a destra, aperta all’avvio. **Hide** la chiude in una striscia stretta; il pulsante la riapre. I messaggi sono liberi.

Dima ha chiesto di togliere ricerca e testi di sicurezza dal programma. Non si inviano più istruzioni critiche né testi pre-approvati. Se un messaggio vecchio di quel tipo arriva ancora, resta visibile nella cronologia.

La chat mostra anche gli eventi di sessione (mouse abilitato, file, telefono). Ogni messaggio entra nel registro di sessione. Sul tecnico la colonna tiene partecipanti, invito e stato del mouse.

## Schermate

Chat del cliente a destra, aperta da sola all’avvio della sessione, con i messaggi scambiati:

![Chat del cliente](chat-cliente.png)

Chat del cliente chiusa: resta la striscia con il pulsante per riaprirla:

![Pannello chat](chat-cliente-pannello.png)

Chat del tecnico a destra, con partecipanti, invito e stato del mouse:

![Chat del tecnico](chat-tecnico.png)

Chat del tecnico chiusa, con la striscia a destra:

![Chat del tecnico chiusa](chat-tecnico-rail.png)

Chat del tecnico con invito e stato; i testi di sicurezza non si inviano più:

![Chat senza testi di sicurezza](ctrlk-sicurezza.png)

<!-- inizio-auto -->
## Aggiornamento automatico

Questa sezione la scrive `python scripts/documentazione.py --aggiorna`.
Il testo sopra e le schermate si rivedono a mano quando cambia il comportamento.

- Impronta dei sorgenti: `821dfebc61fdf58d5c5dd5c0c7deaa23857a4597d8f87f5faa93af6df42714d8`
- Sorgenti: `crates/chat`, `crates/ui-common`
- Programmi: `ters-industry-client`, `ters-industry-technician`

### Comandi di `ters-industry-client`

```
ters-industry-client: customer program

Commands:
  (none) | finestra [--config FILE]
      full window: insert the key, give support the short code, allow full or
      partial access. Without a valid key no window appears.
      Settings in ters-industry-cliente.cfg next to the program (or --config FILE).
  qr --usb DIR --pin P [--server IP:PORT --cert-server FILE]
      creates the support code signed by the key (with --server it uses the broker clock)
  attendi --server IP:PORT --cert-server FILE --usb DIR --pin P --radice FILE --revoche FILE [--schermo-finto] [--senza-perdita] [--cartella-file DIR] [--senza-finestra] [--lingua CODE] [--chiave-registri FILE]
      waits for requests, shows the «Accept» window and opens the encrypted session;
      sends the screen and receives mouse and keyboard (only if the customer grants control);
      removing the key closes everything at once. --schermo-finto: test image and input
      only printed (automatic outside Windows). Screen: VP8 video while moving, sharp
      as soon as it stops; --senza-perdita: always sharp (more bandwidth). Received files and file
      log in --cartella-file (default: TERS-Industry-ricevuti in the user's folder).
      During the session a window opens with chat and «End»
      (--senza-finestra: everything in the terminal). --lingua: customer's chat language
      (default en): the technician translates their messages into it; safety texts arrive
      in it when approved, otherwise in English.
      --chiave-registri: public log key; the session log is signed, encrypted and
      delivered to the broker (without it: readable copy only on this PC)
  collega --server IP:PORT --cert-server FILE --usb DIR --radice FILE --revoche FILE [--consenti completo|parziale] [--mouse] [--tastiera] [--file] [--si]
      new connection with a one-time code and simulated keys, no PIN. Prints the
      first part, waits for the technician, verifies the certificate alone, then
      opens the encrypted channel.
```

### Comandi di `ters-industry-technician`

```
ters-industry-technician: technician program (phase 0)

Commands:
  (none) | finestra [--config FILE]
      full window: insert the key, enter the customer's short code, connect
      after the customer allows access. Without a valid key no window appears.
      Settings in ters-industry-tecnico.cfg next to the program (see docs/interfaccia-tecnico.md).
  assisti --server IP:PORT --cert-server FILE --usb DIR --pin P --radice FILE --revoche FILE --codice CODE [--profilo vista|controllo|completo] [--senza-finestra] [--cartella-file DIR] [--lingua CODE] [--modelli DIR] [--chiave-registri FILE]
      like the window, but all from the command line (automatic tests).
      --senza-finestra: chat and files only in the terminal. Received files and file
      log in --cartella-file (default: TERS-Industry-ricevuti in the user's folder).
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
