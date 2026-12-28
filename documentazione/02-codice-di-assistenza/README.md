# Codice di assistenza

Il cliente dà al tecnico un codice monouso. Il tecnico lo incolla o legge il QR da un’immagine. Senza codice valido e senza «Accetta» del cliente nessuno entra.

Il codice è firmato dalla chiave della macchina, vale pochi minuti e una sola volta. Dopo l’uso, o dopo un rifiuto, serve un codice nuovo.

## Cosa fa

- Il cliente mostra il QR al centro, il tempo, la macchina e tre icone: copia, e-mail, nuovo codice. Il testo del codice resta sotto, in piccolo. Le frasi lunghe stanno al passaggio del mouse.
- Il tecnico incolla il testo (anche da un’e-mail) o legge il QR da file immagine.
- Il centralino verifica firma, scadenza, revoca e riuso.

La lettura del QR dalla fotocamera non è ancora fatta.

Nel crate `proto` c’è la logica del codice monouso del nuovo collegamento (6 o 8 caratteri, stati in memoria). Il centralino lo verifica, lo prenota e lo consuma. La prima parte è quella mostrata al cliente; la seconda la genera il tecnico e il cliente la ritrova solo sul canale cifrato. Una seconda parte diversa, o la firma di un’altra installazione, non collega. Le finestre di cliente e tecnico usano quel codice breve. I comandi `qr`, `attendi` e `assisti` restano per le prove fino alla fase di pulizia. Il QR del telefono resta, e non autorizza il tecnico.

## Schermate

Codice sul PC del cliente:

![QR e testo del codice](cliente-qr.png)

Campo del codice nel programma del tecnico:

![Campo codice](tecnico-campo-codice.png)

Codice letto, macchina riconosciuta:

![Codice incollato](tecnico-codice-letto.png)

Stesso codice con anche il permesso file:

![Codice e permesso file](tecnico-codice-e-file.png)

<!-- inizio-auto -->
## Aggiornamento automatico

Questa sezione la scrive `python scripts/documentazione.py --aggiorna`.
Il testo sopra e le schermate si rivedono a mano quando cambia il comportamento.

- Impronta dei sorgenti: `02b446f4160fb400a9f7a510c794dd30d8cbd37ebd738cc85f899100dd3fc194`
- Sorgenti: `crates/proto`, `crates/ui-client/src/qr.rs`, `crates/ui-tech/src/codice.rs`
- Programmi: `ters-industry-client`, `ters-industry-server`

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

### Comandi di `ters-industry-server`

```
(aiuto non letto: [WinError 193] %1 non è un'applicazione di Win32 valida)
```

<!-- fine-auto -->
