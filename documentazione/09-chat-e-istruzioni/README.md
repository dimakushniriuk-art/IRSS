# Chat e istruzioni critiche

Durante la sessione cliente e tecnico hanno una chat. I messaggi liberi non chiedono conferma. Le istruzioni critiche e i testi di sicurezza sì: il cliente deve confermare («Ho capito») prima che l’istruzione risulti eseguita. Ogni conferma vale per una sola istruzione, anche con più tecnici.

I testi di sicurezza pre-approvati (fermare la macchina, stare lontani dalle parti in movimento, e così via) si scelgono dalla chat o da Ctrl+K. Arrivano al cliente nella lingua della chat; se manca un testo approvato, resta l’inglese e il tecnico vede un avviso.

La chat mostra anche gli eventi di sessione (mouse abilitato, file, telefono). Ogni messaggio entra nel registro di sessione. Su finestra bassa la chat intera si scorre, così restano raggiungibili messaggio, file e testi di sicurezza.

## Schermate

Chat del cliente aperta, con un messaggio inviato:

![Chat del cliente](chat-cliente.png)

Pannello della chat del cliente:

![Pannello chat](chat-cliente-pannello.png)

Colonna chat del tecnico, con testi di sicurezza e istruzione critica:

![Chat del tecnico](chat-tecnico.png)

Ctrl+K: testi di sicurezza e istruzione critica:

![Ctrl+K sicurezza](ctrlk-sicurezza.png)

<!-- inizio-auto -->
## Aggiornamento automatico

Questa sezione la scrive `python scripts/documentazione.py --aggiorna`.
Il testo sopra e le schermate si rivedono a mano quando cambia il comportamento.

- Impronta dei sorgenti: `f7f2449ce239465523fc8adecd892feb1271b86333305c43cfd1e12dace568e0`
- Sorgenti: `crates/chat`, `crates/ui-common`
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
```

<!-- fine-auto -->
