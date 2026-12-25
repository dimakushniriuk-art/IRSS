# Programma del cliente

`ters-ui-client` senza argomenti apre la finestra completa. Serve all’operatore davanti alla macchina: chiave, PIN, codice al tecnico, Accetta o Rifiuta, consenso a mouse e tastiera, Termina.

Impostazioni in `ters-cliente.cfg` (centralino, certificato, radice, revoche, cartella file). I comandi `qr` e `attendi` restano per le prove.

La finestra è in inglese. Ogni pagina resta nel riquadro: si scorre se la finestra è bassa o stretta. La pagina del PIN mostra il lockup TERS, Operator, l’icona della chiave, lo stato della chiave e il PIN. La pagina del codice mostra lo stato di attesa, l’istruzione visibile, il QR bianco, il tempo, la macchina con etichetta, la chiave collegata, le icone per copiare, e-mail e nuovo codice, e il testo del codice. I testi lunghi restano al passaggio del mouse.

## Passi

1. Chiave trovata e PIN.
2. Codice QR da dare al tecnico.
3. Richiesta del tecnico: Accetta o Rifiuta. I permessi sono tre riquadri con icona: View sempre acceso, Control e Files da accendere con un clic.
4. Sessione: mouse e tastiera del tecnico restano bloccati finché il cliente non li abilita. Appena il tecnico entra, compare la chat comune a comparsa (`ChatWindow`). Il tecnico può mettere il monitor nero, bloccare mouse e touch locali, e fermare video e file.
5. Riepilogo a fine sessione.

Togliere la chiave chiude tutto. Termina chiude subito, senza domande.

## Schermate

![PIN](01-pin.png)

![PIN inserito](02-pin-inserito.png)

![Codice QR](03-codice-qr.png)

![Richiesta del tecnico](04-richiesta.png)

![Sessione con mouse abilitato](05-sessione.png)

![Riepilogo](06-riepilogo.png)

<!-- inizio-auto -->
## Aggiornamento automatico

Questa sezione la scrive `python scripts/documentazione.py --aggiorna`.
Il testo sopra e le schermate si rivedono a mano quando cambia il comportamento.

- Impronta dei sorgenti: `4733b0fd1cc16f550398376d8b73c0fc2d426590efb9d92091db23216805d5ab`
- Sorgenti: `crates/ui-client`
- Programmi: `ters-ui-client`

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
