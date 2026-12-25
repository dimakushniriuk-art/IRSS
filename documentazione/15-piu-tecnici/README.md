# Fino a 10 tecnici sulla stessa macchina

Più tecnici possono vedere la stessa macchina. L’undicesimo è rifiutato.

Il primo tecnico può invitare un collega con un codice `TERSJ-…`. L’invitato passa da un nuovo «Accetta» del cliente e parte in sola visione. Un solo gettone di comando: chiedere, passare, rilasciare, togliere. Mouse e tastiera partono solo da chi ha il gettone.

«Hand over» passa la sessione: l’ospite esce, il primo tecnico resta in sola visione perché tiene il canale con la macchina. L’elenco partecipanti è visibile; l’operatore può cacciare. La chat è di gruppo. I file passano solo tra il cliente e il primo tecnico. Lo schermo si codifica una volta e si copia. Il registro tiene i nomi e chi aveva il comando.

## Schermate

I partecipanti del tecnico stanno nel menu Session della chat a comparsa (`Tech Lab · command`, Release, Invite colleague).

![Partecipanti nella chat](barra-partecipanti.png)

Finestra del cliente durante la stessa sessione:

![Cliente in sessione](cliente-in-sessione.png)

La ricerca Ctrl+K non c’è più. La schermata sotto è della versione precedente.

![Ricerca, versione precedente](invito-da-ctrlk.png)

La prova con due tecnici veri insieme resta da fare sul PC.

<!-- inizio-auto -->
## Aggiornamento automatico

Questa sezione la scrive `python scripts/documentazione.py --aggiorna`.
Il testo sopra e le schermate si rivedono a mano quando cambia il comportamento.

- Impronta dei sorgenti: `84b53a3fbf9068e7ae6e95a8f72d36cfaac3713456e406e36fa648b08e1eedbd`
- Sorgenti: `crates/server`, `crates/ui-common`, `crates/ui-tech`, `crates/ui-client`
- Programmi: `ters-ui-tech`, `ters-ui-client`

### Comandi di `ters-ui-tech`

```
ters-ui-tech: technician program (phase 0)

Commands:
  (none) | finestra [--config FILE]
      full window: insert the key and the PIN, paste the customer's code,
      choose the permissions, wait for «Accept» and work on the customer's screen.
      Settings in ters-tecnico.cfg next to the program (see docs/interfaccia-tecnico.md).
  assisti --server IP:PORT --cert-server FILE --usb DIR --pin P --radice FILE --revoche FILE --codice CODE [--profilo vista|controllo|completo] [--senza-finestra] [--cartella-file DIR] [--lingua CODE] [--modelli DIR] [--chiave-registri FILE]
      like the window, but all from the command line (automatic tests).
      --senza-finestra: chat and files only in the terminal. Received files and file
      log in --cartella-file (default: TERS-ricevuti in the user's folder).
      --lingua: technician's chat language (default it). --modelli: folder of the OPUS-MT
      translation models (default: modelli-traduzione next to the program).
      --chiave-registri: public log key; at the end of the session the log is signed,
      encrypted and delivered to the broker (without it: readable copy only on this PC)
```

### Comandi di `ters-ui-client`

```
ters-ui-client: customer program

Commands:
  (none) | finestra [--config FILE]
      full window: insert the key and the PIN, give the technician the code (QR or text),
      accept or reject their request, enable mouse and keyboard only when needed.
      Settings in ters-cliente.cfg next to the program (or --config FILE).
  qr --usb DIR --pin P [--server IP:PORT --cert-server FILE]
      creates the support code signed by the key (with --server it uses the broker clock)
  attendi --server IP:PORT --cert-server FILE --usb DIR --pin P --radice FILE --revoche FILE [--schermo-finto] [--senza-perdita] [--cartella-file DIR] [--senza-finestra] [--lingua CODE] [--chiave-registri FILE]
      waits for requests, shows the «Accept» window and opens the encrypted session;
      sends the screen and receives mouse and keyboard (only if the customer grants control);
      removing the key closes everything at once. --schermo-finto: test image and input
      only printed (automatic outside Windows). Screen: VP8 video while moving, sharp
      as soon as it stops; --senza-perdita: always sharp (more bandwidth). Received files and file
      log in --cartella-file (default: TERS-ricevuti in the user's folder).
      During the session a window opens with chat and «End»
      (--senza-finestra: everything in the terminal). --lingua: customer's chat language
      (default en): the technician translates their messages into it; safety texts arrive
      in it when approved, otherwise in English.
      --chiave-registri: public log key; the session log is signed, encrypted and
      delivered to the broker (without it: readable copy only on this PC)
```

<!-- fine-auto -->
