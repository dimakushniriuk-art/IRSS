# Schermo, mouse e tastiera

Il cliente invia lo schermo al tecnico. In movimento usa VP8; a schermo fermo l’immagine torna nitida. Il tecnico vede lo schermo nella sua finestra. Su QUIC la qualità segue la banda davvero consegnata: parte bassa e sale in pochi secondi se la rete lo consente.

Se cambia la risoluzione del video, o se manca un pezzo, il decoder riparte da un’immagine chiave. I delta arrivati prima di quella chiave si ignorano: non si chiede un fotogramma intero a ogni delta, altrimenti sulla rete scarsa il mouse resta indietro. I datagrammi fuori ordine si rimettono in sequenza; uno arrivato in ritardo, dopo che il messaggio è già stato consegnato, non si applica: altrimenti il cursore può sparire dallo schermo del tecnico.

Mouse e tastiera del tecnico arrivano alla macchina solo se il consenso li ha concessi, ciascuno per conto suo, e solo dopo la prima immagine aggiornata. Finché l’immagine manca, i comandi restano fermi e il tecnico vede l’avviso. Dopo una caduta di rete i comandi aspettano di nuovo quella immagine. Non c’è una seconda abilitazione. Il cliente può bloccarli dopo. Nel vecchio invito `IRSSJ-` resta il gettone di comando, fino alla fase di pulizia.

Sulla macchina il filtro `InputGate` parte acceso solo per i dispositivi concessi. Il tecnico non può concedersi mouse o tastiera da solo. Dopo il consenso completo passano tutti i tasti, compreso il tasto Windows. La combinazione di stop Ctrl+Maiusc+F12 del tecnico non arriva alla macchina e non ferma la sessione: lo stop resta solo sui tasti fisici. A ogni perdita di controllo i tasti premuti si rilasciano. Su accesso, blocco e UAC il tecnico muove solo il mouse: nessun tasto, e nessun clic sulla tastiera a schermo.

Dalla barra il tecnico può, senza chiudere il collegamento: fermare il video, coprire il monitor del cliente con «Supporto remoto collegato e sta lavorando», bloccare mouse e touch locali, e fermare i file nei due sensi. Il blocco locale non usa più `BlockInput`: il mouse fisico può raggiungere **End** sulla barra di sessione del cliente, e Ctrl+Maiusc+F12 tenuto ferma la sessione. Gli eventi iniettati dal tecnico non attivano quello stop. Un tasto o un pulsante premuto prima del blocco si può ancora rilasciare. Se gli hook non partono, oscuramento e blocco non si accettano. Touch e penna non arrivano agli hook come eventi propri: Windows può promuoverli a mouse e marcarli iniettati; la prova chiede un PC con schermo touch. Il pulsante REC registra lo schermo visto, anche a video in pausa, e salva da sola un file WebM con la durata vera. La registrazione parte solo dopo che il PC del cliente mostra REC e lo conferma, e si ferma se la conferma si perde. A fine sessione il ciclo che conferma REC si ferma. Dopo una ripresa lo stato di REC si riallinea. Lo schermo riempie la finestra: se le proporzioni non coincidono, i bordi si tagliano e il mouse resta allineato all’immagine.

Su Windows la cattura usa DXGI / Windows.Graphics.Capture. Fuori da Windows, in laboratorio, lo schermo è sintetico (gradiente e un quadrato bianco). Sul cliente, durante la sessione, la chat comune sta nella colonna a destra. Il tecnico può segnare lo schermo nella sua finestra (penna, freccia, forme, testo, passi). I segni restano sul PC del tecnico e non cambiano lo schermo del cliente. Mentre la penna è accesa, mouse e tastiera non partono verso la macchina.

## Schermate

Schermo sintetico visto dal tecnico, a tutta finestra:

![Schermo sintetico](schermo-sintetico.png)

Mouse e tastiera ancora bloccati, con la richiesta di consenso:

![Mouse bloccato](mouse-bloccato.png)

Cliente: mouse e tastiera abilitati:

![Mouse abilitato](mouse-abilitato.png)

Tecnico dopo il consenso del cliente:

![Tecnico dopo il consenso](tecnico-dopo-consenso.png)

Le due finestre durante la sessione:

![Due finestre](due-finestre.png)

Segni locali sulla finestra del tecnico:

![Annotazioni locali](annotazioni-locali.png)

La cattura e l’input veri su Windows restano da collaudare con Dima.

<!-- inizio-auto -->
## Aggiornamento automatico

Questa sezione la scrive `python scripts/documentazione.py --aggiorna`.
Il testo sopra e le schermate si rivedono a mano quando cambia il comportamento.

- Impronta dei sorgenti: `b886241de830a86e9f5bc30adc775bb7b2d3dbbb6b7af7b786e0ede7d2ea77c3`
- Sorgenti: `crates/screen`, `crates/input`, `crates/ui-tech/src/viewer.rs`, `crates/ui-client/src/window.rs`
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
