# Prova di schermo e controllo su Windows (passo 9)

Prova su un solo PC Windows 10/11, con chiavi simulate (solo sviluppo).

**Procedura completa con caselle da spuntare e script `.bat` numerati: [collaudo-windows.md](collaudo-windows.md).** Qui sotto i dettagli degli script PowerShell.

Avvio semplice, un file per programma (solo sviluppo): estrarre lo zip in una cartella e fare doppio clic su `TERS-server.bat`, poi `TERS-cliente.bat` (PIN `123456`) e `TERS-tecnico.bat` (PIN `222222`). Si apre la finestra «TERS - Server»: lasciarla aperta. Si può anche fare doppio clic su `ters-server.exe` se `ters-ca-tool.exe` è nella stessa cartella. Per cliente e tecnico usare i `.bat`: senza `ters-cliente.cfg` il cliente mostra «Program not configured». I file `ters-cliente.cfg` e `ters-tecnico.cfg` devono stare nella stessa cartella degli `.exe`. Dopo una modifica, `TERS-aggiorna.bat` sostituisce i programmi e lascia CA, chiavi e dati.

1. Scaricare il pacchetto `ters-prova-windows` dall'ultima esecuzione verde di GitHub Actions (sezione «Artifacts») ed estrarlo, per esempio in `Desktop\ters-prova`.
2. Aprire PowerShell in quella cartella ed eseguire:
   `powershell -ExecutionPolicy Bypass -File .\prova-windows.ps1`
   Con due chiavette USB: aggiungere `-ChiaveCliente E:\ -ChiaveTecnico F:\` (lettere delle chiavette).
3. Se Windows avvisa (SmartScreen o firewall), consentire: i programmi non sono firmati e il centralino ascolta solo su 127.0.0.1.
4. Si aprono il centralino, il cliente e il tecnico. Nella finestra del cliente rispondere `v` e Invio.
   Atteso: finestra «TERS - MAC-0001» con lo schermo (effetto specchio, normale su un solo PC); i clic nella finestra non fanno nulla.
5. Chiudere la finestra del tecnico, aprire il Blocco note, rilanciare lo script e rispondere `a`.
   Atteso: mouse e tastiera del tecnico **bloccati** (clic senza effetto). Nella finestra della sessione del cliente premere «ABILITA MOUSE E TASTIERA»: clic nella finestra del tecnico sul Blocco note → il mouse vero va lì; scrivere `ciao` → compare nel Blocco note. «BLOCCA MOUSE E TASTIERA» → di nuovo nulla passa.
6. Togliere la chiavetta del cliente (oppure chiudere la finestra del cliente).
   Atteso: la sessione si chiude entro un secondo e la barra del tecnico diventa rossa.

7. Facoltativo, chat e file: premere «Chat» in alto in una delle due finestre. La chat si può spostare, allargare, ridurre e chiudere; con la chat chiusa il pulsante mostra «Chat (N nuovi)». Scrivere più messaggi, incollare un'immagine con Ctrl+V o trascinare un file nella finestra (arriva in `%USERPROFILE%\TERS-ricevuti`). Nel tecnico spuntare «Istruzione critica» e inviare: nel cliente premere «Ho capito, confermo».

8. Facoltativo, finestra completa del tecnico: rilanciare lo script con `-FinestraTecnico` (anche insieme a `-ChiaveCliente`/`-ChiaveTecnico`). Si apre «TERS - Tecnico»: scrivere il PIN `222222` e Invio, premere Ctrl+V nel campo del codice (lo script lo mette negli appunti), scegliere i permessi e premere «Invia richiesta»; nel cliente rispondere `a`. Con la chiavetta del tecnico vera la chiave viene trovata da sola; toglierla prima della richiesta riporta alla schermata della chiave. Descrizione: [interfaccia-tecnico.md](interfaccia-tecnico.md).

9. Facoltativo, **finestra completa del cliente**: rilanciare lo script con `-FinestraCliente`. Si aprono «TERS - Assistenza remota» (cliente) e «TERS - Tecnico». Nel cliente: PIN `123456` e Invio → compaiono il **QR** e il codice; premere «Copia codice». Nel tecnico: PIN `222222`, Ctrl+V nel campo del codice, «COLLEGATI». Nel cliente compare la richiesta con il nome del tecnico: «ACCETTA», poi la domanda «chiede di usare mouse e tastiera»: «ABILITA» o «Non ora». Provare anche «Invia per e-mail» (si apre il programma di posta) e, se c'è un telefono a portata, inquadrare il QR. Descrizione: [interfaccia-cliente.md](interfaccia-cliente.md).

10. **Video dal cellulare vero, senza dominio**: rilanciare lo script con `-Telefono` (anche insieme a `-ChiaveCliente`/`-ChiaveTecnico`).
    - Serve: il PC e il telefono sulla **stessa rete Wi-Fi** (non quella «ospiti», che spesso isola i dispositivi) e, se possibile, una cuffia con microfono sul PC.
    - Lo script scarica `cloudflared` dal GitHub ufficiale di Cloudflare (una volta sola, in `%USERPROFILE%\TERS-prova`) e apre un **tunnel HTTPS temporaneo**: la pagina del telefono ha un indirizzo `https://….trycloudflare.com` con certificato valido, quindi il telefono apre fotocamera e microfono senza avvisi. L'indirizzo cambia a ogni avvio.
    - Video e audio **non** passano dal tunnel: vanno dal telefono al PC sulla rete Wi-Fi (porta UDP 3478), cifrati da capo a capo. Se Windows chiede il permesso per `ters-server`, spuntare **«Reti private»** e consentire.
    - Si aprono cliente e tecnico come al punto 9 (PIN, codice, «ACCETTA»). Poi nel cliente «**Collega il cellulare**» (oppure nel tecnico il pulsante con il telefono nella barra): compare il QR.
    - Sul telefono: inquadrare il QR con la fotocamera, aprire il link, scegliere la lingua se serve, «Avvia fotocamera», consentire fotocamera e microfono.
    - Atteso: nel tecnico si apre «Cellulare del cliente» con il video; si parla nei due sensi; «Gira» cambia fotocamera; «Stacca» (cliente o tecnico) e «Chiudi» (telefono) chiude tutto; chiudere la sessione chiude anche il telefono.
    - Da provare: iPhone con Safari; Android con Chrome, e se possibile Samsung Internet e Firefox.
    - Limite: con il telefono in **4G/5G** (fuori dal Wi-Fi) il video non arriva, perché il PC non è raggiungibile da Internet. Si potrà provare con il centralino su un server o con il dominio.

Da riportare: versione di Windows, esito dei punti 4-6, fluidità (fluido / a scatti / lento), se il clic arriva nel punto giusto (con scala dello schermo diversa da 100%), eventuali errori e una foto della finestra del tecnico. Per il cellulare: modello e browser del telefono, se il video si vede (fluido o a scatti), se la voce passa nei due sensi, ritardo stimato, ed eventuali messaggi della pagina del telefono.

## Programmare le due chiavette USB

Nel pacchetto ci sono `programma-chiavetta-cliente.bat` e `programma-chiavetta-tecnico.bat` (stesso script `programma-chiavetta.ps1`, cambia solo la risposta proposta).

1. Inserire la chiavetta e fare doppio clic sul `.bat` (Windows chiede i permessi di amministratore: servono per formattare).
2. Lo script mostra **solo** le chiavette USB (mai i dischi interni né quello di Windows; salta quelle oltre 256 GB). Scegliere il numero.
3. Per conferma riscrivere la lettera dell'unità: **tutti i dati della chiavetta vengono cancellati** (formattazione rapida exFAT).
4. Rispondere `C` (cliente) o `T` (tecnico); Invio accetta la risposta proposta dal `.bat`.
5. Lo script crea la chiave e il certificato con la CA di sviluppo in `%USERPROFILE%\TERS-prova\ca` e controlla il risultato (per il cliente genera un codice di assistenza di prova). PIN: cliente `123456`, tecnico `222222`.
6. Alla domanda «Programmare un'altra chiavetta?» si può continuare con la seconda (con nuova scelta e nuova conferma) oppure lanciare l'altro `.bat`.
7. Poi la prova: `powershell -ExecutionPolicy Bypass -File .\prova-windows.ps1 -ChiaveCliente E:\ -ChiaveTecnico F:\` (con le proprie lettere).

Registro di ogni operazione: `%USERPROFILE%\TERS-prova\registro-chiavette.log` (senza chiavi né PIN).

Limiti, perché è una simulazione: sulla chiavetta la chiave privata è un file copiabile (il PIN è solo un controllo); la chiave della CA di sviluppo è un file sul PC. Le YubiKey vere eliminano entrambi i limiti.

## Configurare le chiavette complete (licenza e programmi)

`configura-chiavetta-cliente.bat` e `configura-chiavetta-tecnico.bat` fanno tutto in un doppio clic: formattano (con le stesse difese di sopra), scrivono la licenza, copiano i programmi e mettono lo script di avvio.

Sulla chiavetta del **cliente**: `TERS-SIM\` (licenza della macchina), `TERS\ters-ui-client.exe`, file di fiducia in `TERS\licenza\`, avvio con `TERS\AVVIA-CLIENTE.bat`. PIN `123456`.

Sulla chiavetta del **tecnico**: `TERS-SIM\` (licenza del tecnico), `TERS\ters-server.exe`, `TERS\ters-ui-tech.exe`, file di fiducia e chiave del centralino in `TERS\licenza\`, avvio con `TERS\AVVIA-TECNICO.bat`. Quel file avvia **prima il centralino e poi il tecnico**. PIN `222222`. Per chiudere: `TERS\CHIUDI.bat`.

Ordine di prova sullo stesso PC: prima la chiavetta del tecnico (`AVVIA-TECNICO.bat`), poi quella del cliente (`AVVIA-CLIENTE.bat`). Il centralino ascolta su `127.0.0.1:4433`.
