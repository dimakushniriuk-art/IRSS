# Consenso e sessione

Una sessione si apre solo con tre prove: chiave del cliente nella macchina, chiave del tecnico, consenso del cliente. Il centralino non può aprire una sessione da solo.

Sulla finestra la richiesta mostra nome, ruolo verificato e macchina. **Consenti accesso completo** abilita schermo, mouse, tastiera e file. **Parziale** lascia il video sempre acceso; mouse, tastiera e file si accendono con un clic. **Rifiuta** chiude la richiesta. Senza risposta entro 2 minuti la richiesta è rifiutata.

Dopo «Consenti» mouse e tastiera partono accesi se il consenso li comprende. Non c’è una seconda abilitazione. Il cliente può ancora bloccarli. Il tecnico può fermare il video e fermare i file, senza chiudere il collegamento. Oscuramento e blocco di mouse e touch locali partono solo con consenso completo. Lo schermo del tecnico riempie lo spazio a sinistra; partecipanti e stato del mouse stanno nella colonna della chat. Sul cliente la chat comune sta a destra e si apre da sola all’avvio della sessione. Per tutta la sessione una piccola barra resta in primo piano, si sposta e non si riduce a icona: nome del tecnico, REC quando registra, **End**. Il rettangolo di End visto dagli hook è quello della barra. REC si conferma solo se quella barra è davvero mostrata. **End** resta anche sullo schermo nero. Togliere la chiave del cliente, premere End o tenere Ctrl+Maiusc+F12 per 2 secondi chiude tutto sul PC della macchina. Se un tecnico toglie la sua chiave si chiude solo il suo collegamento: gli altri restano. Un evento inviato dal tecnico non preme End, non usa la combinazione e non attiva Consenti o Rifiuta, né con il puntatore né con la tastiera. Se gli hook del blocco locale non partono, oscuramento e blocco non si accettano: cliente e tecnico vengono avvisati e la sessione dopo riprova. Dopo lo stop, una nuova richiesta di oscuramento o blocco non vale fino a fine sessione. Un tasto o un pulsante premuto prima del blocco si può ancora rilasciare. Gli hook non vedono touch e penna come eventi propri: Windows può promuoverli a mouse e marcarli iniettati. La prova su un PC con schermo touch è nel collaudo manuale. La sessione non si chiude per durata. Una sessione collegata ma ferma resta aperta. Si chiude se qualcuno la chiude, una chiave viene tolta, un certificato scade, un soggetto viene bloccato, oppure se mancano i battiti di entrambi i capi oltre `abbandono-secs` (predefinito 900, minimo 601). Una caduta di rete riprende da sola, con gli stessi permessi, entro `resume-secs` (predefinito 120). Oltre quel tempo la sessione si chiude. I comandi passano solo dopo la prima immagine aggiornata, anche dopo la ripresa. Togliere la chiave del cliente chiude anche gli invitati entro 1 secondo. Il cliente può staccare il telefono anche mentre il mouse locale è bloccato. Se il tecnico registra, il cliente vede REC anche a schermo oscurato; senza quella conferma la registrazione non parte.

Il consenso firmato è completo oppure parziale. Nel parziale mouse, tastiera e file sono tre permessi separati: la macchina lascia passare solo il dispositivo concesso. La risposta è legata alla richiesta; una risposta tardiva non apre la richiesta successiva. Il rifiuto arriva anche con la coda piena. Se Annulla del tecnico e Consenti arrivano insieme, vince Annulla: TERS Industry chiude la richiesta. Un tecnico non può approvare al posto di chi è davanti alla macchina. Consenti, Rifiuta e End valgono solo con clic o tasto fisico. Se TERS Industry non può leggere l’origine, si nega. I tecnici successivi dello stesso intervento usano lo stesso consenso: il cliente non preme di nuovo. I comandi `attendi` e `assisti` restano sul vecchio Accetta fino alla fase di pulizia. Finestre di amministratore e riavvio non ci sono ancora.

## Schermate

Richiesta con accesso completo, parziale o rifiuto:

![Consenso completo o parziale](01-accetta-rifiuta.png)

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

- Impronta dei sorgenti: `33275829d94804c73e2d58b31a9258623e051b96b96663d83384dbc6edd7f6da`
- Sorgenti: `crates/ui-client/src/window.rs`, `crates/ui-tech/src/viewer.rs`, `crates/server`, `crates/input`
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
