# Chat e istruzioni critiche

Durante la sessione cliente e tecnici hanno una chat, uguale nei due programmi (`ChatWindow` in `ui-common`). È una finestra libera: si trascina, si allarga, si riduce e si nasconde in una linguetta con i messaggi nuovi. In cima resta il passo da fare. Ognuno sceglie la sua lingua. Alt + Invio manda il messaggio; Invio va a capo.

Si scrive a tutti oppure a una persona sola. I messaggi riservati li vedono solo mittente e destinatario, non si traducono e restano nel registro dell’assistenza. **Frasi** contiene i testi di sicurezza approvati, che il cliente deve confermare, e alcune frasi di servizio. Dal «+» si può chiedere conferma di un messaggio: il cliente deve premere «Ho capito». I testi di sicurezza erano stati tolti il 27/12; sono tornati con l’interfaccia approvata il 31/12.

La chat mostra anche gli eventi di sessione (mouse abilitato, file, telefono). Ogni messaggio entra nel registro di sessione. La scelta di file, cartella o destinazione non blocca la finestra: il dialogo sta su un altro filo.

## Schermate

Chat del cliente:

![Chat del cliente](chat-cliente.png)

Chat del cliente nascosta: resta la linguetta:

![Chat del cliente nascosta: resta la linguetta](chat-cliente-pannello.png)

Chat del tecnico:

![Chat del tecnico](chat-tecnico.png)

Barre e chat nascoste:

![Barre e chat nascoste](chat-tecnico-rail.png)

Frasi pronte:

![Frasi pronte](ctrlk-sicurezza.png)

<!-- inizio-auto -->
## Aggiornamento automatico

Questa sezione la scrive `python scripts/documentazione.py --aggiorna`.
Il testo sopra e le schermate si rivedono a mano quando cambia il comportamento.

- Impronta dei sorgenti: `d63b6a0d0bcd14b97b8dacb293e852dca8324f40c2bb8d6b0841ff9bba0f2f31`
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
  collega --server IP:PORT --cert-server FILE --usb DIR --radice FILE --revoche FILE [--consenti completo|parziale] [--mouse] [--tastiera] [--file] [--si]
      connection with a one-time code and simulated keys, no PIN. Prints the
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
  collega --server IP:PORT --cert-server FILE --usb DIR --radice FILE --revoche FILE --codice CODE
      new connection with the customer's one-time code and simulated keys, no PIN.
      Looks up the code, sends the signed request, waits for consent and opens
      the encrypted channel.
```

<!-- fine-auto -->
