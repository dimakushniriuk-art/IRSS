# Più tecnici sulla stessa macchina

Sul nuovo collegamento, dopo il primo tecnico il cliente registra subito un codice nuovo. Quel codice arriva ai tecnici già collegati solo sul canale cifrato e compare come «Invite code» nella colonna della chat. Il collega lo scrive nella stessa casella del codice cliente e usa la propria chiave. Il cliente non preme nulla e vede l’avviso con il nome. Il secondo tecnico riceve al massimo i permessi già dati. Tutti vedono l’elenco. Mouse e tastiera di tutti restano attivi insieme, ciascuno solo se quel dispositivo è stato concesso. Limite: 3 tecnici. Se il codice scade, se ne crea uno nuovo. Se il primo tecnico esce o toglie la chiave, il suo collegamento si chiude e gli altri restano. Quando esce l’ultimo tecnico, l’intervento finisce.

Il vecchio invito `IRSSJ-…` resta fino alla fase di pulizia: nuovo «Accetta», sola visione, un gettone di comando, fino a 10 tecnici.

## Schermate

I partecipanti del tecnico stanno nella colonna della chat (`Participants`, Release, Invite colleague).

![Partecipanti nella chat](barra-partecipanti.png)

Finestra del cliente durante la stessa sessione:

![Cliente in sessione](cliente-in-sessione.png)

L’invito al collega parte dalla colonna della chat (`Invite colleague`).

![Invito dalla chat](invito-da-ctrlk.png)

Due tecnici insieme, con codice di invito e schermo del cliente. La schermata sotto è della sessione precedente: la colonna della chat nuova è nelle schermate sopra. La prova con due tecnici insieme sul PC Windows resta da fare.

![Due tecnici insieme](due-tecnici-insieme.png)

<!-- inizio-auto -->
## Aggiornamento automatico

Questa sezione la scrive `python scripts/documentazione.py --aggiorna`.
Il testo sopra e le schermate si rivedono a mano quando cambia il comportamento.

- Impronta dei sorgenti: `9eccdff2416a3851d35094006046fe28237757ef731dfe4180e2b9fdb7069411`
- Sorgenti: `crates/server`, `crates/ui-common`, `crates/ui-tech`, `crates/ui-client`
- Programmi: `ters-industry-technician`, `ters-industry-client`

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

<!-- fine-auto -->
