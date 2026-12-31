# Schermo, mouse e tastiera

Il tecnico vede lo schermo del cliente identico, punto per punto. Il cliente manda solo ciò che cambia:

- **Differenze esatte.** Lo schermo è diviso in riquadri. Quelli cambiati partono compressi senza perdita.
- **Puntatore a parte.** Il mouse viaggia come posizione e lo disegna il tecnico: muoverlo non tocca l’immagine.
- **Scorrimento come copia.** Una pagina che scorre riusa ciò che il tecnico ha già.
- **Video solo dove serve.** Se la linea non porta tutto in tempo, come con un filmato, solo quella zona passa in video VP8 e torna esatta appena si ferma. Il resto non si tocca.

La quantità mandata segue la linea vera, fino a 25 Mbit/s e 30 immagini al secondo. A schermo fermo la stima non scende. I trasferimenti di file usano solo ciò che avanza.

Misure in laboratorio, schermo 1920×1080, rete simulata, 31/12/2026:

| Linea | Prima immagine | Mouse → schermo (mediana) | Punti diversi muovendo il mouse | Pagina nuova identica in |
|---|---|---|---|---|
| 50 Mbit/s, 10 ms | 0,2 s | 52 ms | 0 | 0,1 s |
| Wi-Fi disturbato: 20 Mbit/s, 1% perso | 0,2 s | 52 ms | 0 | 0,2 s |
| 1 Mbit/s, 150 ms, 1% perso | 1,1 s | 0,35 s | 0 | 1,3 s |
| 256 kbit/s, 300 ms, 3% perso | 3,8 s | 2,6 s | non misurato | non misurato |

Si ripetono con `cargo run --release -p ters-industry-robustezza --example rete-scarsa`. Su Windows vero restano da provare.

Un pacchetto perso si richiede da solo. Se manca ancora dopo più richieste, il tecnico chiede l’immagine intera. I pezzi fuori ordine si rimettono in sequenza; quelli in ritardo si scartano. Ogni messaggio si controlla per intero prima di toccare l’immagine.

Sul tecnico, **Dimensione reale (1:1)** vuol dire un punto del cliente su un punto dello schermo. **Adatta alla finestra** rimpicciolisce per far entrare tutto. La registrazione si comprime in disparte e non rallenta la finestra.

Mouse e tastiera del tecnico arrivano alla macchina solo se il consenso li ha concessi, ciascuno per conto suo, e solo dopo la prima immagine aggiornata. Finché l’immagine manca, i comandi restano fermi e il tecnico vede l’avviso. Dopo una caduta di rete i comandi aspettano di nuovo quella immagine. Non c’è una seconda abilitazione. Il cliente può bloccarli dopo. Tutti i tecnici comandano insieme, senza gettone.

Sulla macchina il filtro `InputGate` parte acceso solo per i dispositivi concessi. Il tecnico non può concedersi mouse o tastiera da solo. Dopo il consenso completo passano tutti i tasti, compreso il tasto Windows. La combinazione di stop Ctrl+Maiusc+F12 del tecnico non arriva alla macchina e non ferma la sessione: lo stop resta solo sui tasti fisici. A ogni perdita di controllo i tasti premuti si rilasciano. Su accesso, blocco e UAC il tecnico muove solo il mouse: nessun tasto, e nessun clic sulla tastiera a schermo.

Dalla barra il tecnico può, senza chiudere il collegamento: fermare il video, coprire il monitor del cliente con uno schermo nero che mostra il nome del tecnico e Termina, bloccare mouse e touch locali, e fermare i file nei due sensi. Il blocco locale non usa più `BlockInput`: il mouse fisico può raggiungere **End** sulla barra di sessione del cliente, e Ctrl+Maiusc+F12 tenuto ferma la sessione. Gli eventi iniettati dal tecnico non attivano quello stop. Un tasto o un pulsante premuto prima del blocco si può ancora rilasciare. Se gli hook non partono, oscuramento e blocco non si accettano. Touch e penna non arrivano agli hook come eventi propri: Windows può promuoverli a mouse e marcarli iniettati; la prova chiede un PC con schermo touch. Il pulsante REC registra lo schermo visto, anche a video in pausa, e salva da sola un file WebM con la durata vera. La registrazione parte solo dopo che il PC del cliente mostra REC e lo conferma, e si ferma se la conferma si perde. A fine sessione il ciclo che conferma REC si ferma. Dopo una ripresa lo stato di REC si riallinea. Adatta mostra tutti i bordi dello schermo, centrato, con bande se le proporzioni non coincidono. I clic nelle bande non partono. Riempi resta un’opzione esplicita: taglia i bordi e la barra lo dice. 1:1 resta la misura reale. Schermo e scala si scelgono da **Altro**, con nome e risoluzione di ogni schermo. Al cambio di schermo la vista aspetta il primo fotogramma della nuova misura; se lo schermo in uso sparisce, passa al primo rimasto. Immagine e puntatore usano la stessa trasformazione.

Su Windows la cattura usa DXGI / Windows.Graphics.Capture. Se il driver resta fermo per 30 fotogrammi, la cattura riparte da sola. Fuori da Windows, in laboratorio, lo schermo è sintetico (gradiente e un quadrato bianco). Il tecnico può segnare lo schermo: i segni si vedono anche sul PC del cliente, sopra il suo lavoro, e i clic passano sotto. Mentre si disegna, mouse e tastiera non partono verso la macchina. Se il dispositivo di mouse e tastiera non si apre, la sessione resta in sola visione e i due lati vedono l’errore.

## Schermate

Schermo del cliente visto dal tecnico:

![Schermo del cliente visto dal tecnico](tecnico-dopo-consenso.png)

Schermi e scala nel menu Altro:

![Schermi e scala nel menu Altro](zoom-e-schermi.png)

Comandi bloccati:

![Comandi bloccati](mouse-bloccato.png)

Cliente con comandi concessi:

![Cliente con comandi concessi](mouse-abilitato.png)

Segni sullo schermo:

![Segni sullo schermo](annotazioni-locali.png)

Lo schermo delle immagini è finto. La cattura e l’input veri su Windows restano da collaudare con Dima.

<!-- inizio-auto -->
## Aggiornamento automatico

Questa sezione la scrive `python scripts/documentazione.py --aggiorna`.
Il testo sopra e le schermate si rivedono a mano quando cambia il comportamento.

- Impronta dei sorgenti: `0696bd4fc68f5f88c30c1291dc16b1fc2ba6b24c255178ad82f296a8351f634a`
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
