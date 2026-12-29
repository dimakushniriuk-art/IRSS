# Schermo, mouse e tastiera

Il cliente invia lo schermo al tecnico. In movimento usa VP8; a schermo fermo l’immagine torna nitida. Il tecnico vede lo schermo nella sua finestra. Su QUIC la qualità segue la banda davvero consegnata: parte bassa e sale in pochi secondi se la rete lo consente.

Se cambia la risoluzione del video, o se manca un pezzo, il decoder riparte da un’immagine chiave. I delta arrivati prima di quella chiave si ignorano: non si chiede un fotogramma intero a ogni delta, altrimenti sulla rete scarsa il mouse resta indietro. I datagrammi fuori ordine si rimettono in sequenza; uno arrivato in ritardo, dopo che il messaggio è già stato consegnato, non si applica: altrimenti il cursore può sparire dallo schermo del tecnico.

Mouse e tastiera del tecnico arrivano alla macchina solo se il consenso li ha concessi, ciascuno per conto suo, e solo dopo la prima immagine aggiornata. Finché l’immagine manca, i comandi restano fermi e il tecnico vede l’avviso. Dopo una caduta di rete i comandi aspettano di nuovo quella immagine. Non c’è una seconda abilitazione. Il cliente può bloccarli dopo. Tutti i tecnici comandano insieme, senza gettone.

Sulla macchina il filtro `InputGate` parte acceso solo per i dispositivi concessi. Il tecnico non può concedersi mouse o tastiera da solo. Dopo il consenso completo passano tutti i tasti, compreso il tasto Windows. La combinazione di stop Ctrl+Maiusc+F12 del tecnico non arriva alla macchina e non ferma la sessione: lo stop resta solo sui tasti fisici. A ogni perdita di controllo i tasti premuti si rilasciano. Su accesso, blocco e UAC il tecnico muove solo il mouse: nessun tasto, e nessun clic sulla tastiera a schermo.

Dalla barra il tecnico può, senza chiudere il collegamento: fermare il video, coprire il monitor del cliente con «Supporto remoto collegato e sta lavorando», bloccare mouse e touch locali, e fermare i file nei due sensi. Il blocco locale non usa più `BlockInput`: il mouse fisico può raggiungere **End** sulla barra di sessione del cliente, e Ctrl+Maiusc+F12 tenuto ferma la sessione. Gli eventi iniettati dal tecnico non attivano quello stop. Un tasto o un pulsante premuto prima del blocco si può ancora rilasciare. Se gli hook non partono, oscuramento e blocco non si accettano. Touch e penna non arrivano agli hook come eventi propri: Windows può promuoverli a mouse e marcarli iniettati; la prova chiede un PC con schermo touch. Il pulsante REC registra lo schermo visto, anche a video in pausa, e salva da sola un file WebM con la durata vera. La registrazione parte solo dopo che il PC del cliente mostra REC e lo conferma, e si ferma se la conferma si perde. A fine sessione il ciclo che conferma REC si ferma. Dopo una ripresa lo stato di REC si riallinea. Adatta mostra tutti i bordi dello schermo, centrato, con bande se le proporzioni non coincidono. I clic nelle bande non partono. Riempi resta un’opzione esplicita: taglia i bordi e la barra lo dice. 1:1 resta la misura reale. Lo zoom va a passi 100, 125, 150 e 200%, con la scala scritta sulla barra e **Reset view** che torna ad Adatta. Il selettore mostra nome e risoluzione di ogni schermo. Al cambio di schermo la vista aspetta il primo fotogramma della nuova misura; se lo schermo in uso sparisce, passa al primo rimasto. Immagine e puntatore usano la stessa trasformazione.

Su Windows la cattura usa DXGI / Windows.Graphics.Capture. Se il driver resta fermo per 30 fotogrammi, la cattura riparte da sola. Fuori da Windows, in laboratorio, lo schermo è sintetico (gradiente e un quadrato bianco). Sul cliente, durante la sessione, la chat comune sta nella colonna a destra. Il tecnico può segnare lo schermo nella sua finestra (penna, freccia, forme, testo, passi). I segni restano sul PC del tecnico e non cambiano lo schermo del cliente. Mentre la penna è accesa, mouse e tastiera non partono verso la macchina. Se il dispositivo di mouse e tastiera non si apre, la sessione resta in sola visione e i due lati vedono l’errore.

## Schermate

Schermo sintetico visto dal tecnico con Adatta: tutti i bordi restano visibili.

![Schermo sintetico](schermo-sintetico.png)

Barra a 1280 px: zoom, scala, Reset view e schermo con nome e risoluzione.

![Zoom e schermi](zoom-e-schermi.png)

Screen 2 con Adatta dopo Reset view: i bordi restano visibili.

![Screen 2 adattato](schermo-2-adatta.png)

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

- Impronta dei sorgenti: `3bb489539335d0741018a586f0e4fc9f603c33f7213db22863f47f6371a6bd49`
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
