# TERS Industry: collaudo su PC Windows e cellulare (versione di sviluppo)

Procedura passo per passo, da eseguire in ordine, con le caselle da spuntare. Ogni prova ha un codice (es. **P7.4**): nel resoconto basta scrivere il codice e l'esito.

- Segni da usare: `[x]` riuscito, `[!]` non riuscito (scrivere cosa si vede), `[-]` saltato.
- Tutto è **solo sviluppo**: chiavi simulate (una cartella o una chiavetta USB comune al posto della YubiKey), CA di sviluppo, centralino sullo stesso PC (`127.0.0.1`). Niente di questo va usato con clienti veri.
- I programmi sono in **inglese** (scelta di Dima): qui sotto i pulsanti sono scritti come appaiono sullo schermo.
- Dettagli in più: [prova-windows.md](prova-windows.md), [interfaccia-tecnico.md](interfaccia-tecnico.md), [interfaccia-cliente.md](interfaccia-cliente.md), [video-telefono.md](video-telefono.md).

---

## 0. Cosa serve

| | Cosa | Obbligatorio |
|---|---|---|
| ☐ | PC con Windows 10 o 11, utente con diritti di amministratore | sì |
| ☐ | Account GitHub con accesso al repository privato `dimakushniriuk-art/ters-industry` (per scaricare il pacchetto) | sì |
| ☐ | Connessione a Internet (solo per scaricare il pacchetto, `cloudflared` e i modelli di traduzione) | sì |
| ☐ | Cellulare (iPhone o Android) sulla **stessa rete Wi-Fi** del PC, non la rete «ospiti» | per P8 |
| ☐ | Cuffia con microfono collegata al PC | consigliata per P8 |
| ☐ | Due chiavette USB **che si possono cancellare** (vengono formattate) | facoltativo (P2, P3, prova «togli la chiave») |
| ☐ | Python 3 per Windows | facoltativo (P4, traduzione della chat) |

---

## 1. Scaricare il pacchetto

Il pacchetto `ters-industry-prova-windows` viene creato da GitHub Actions quando cambia il codice su `main`, o con «Run workflow», e resta scaricabile **14 giorni**.

1. ☐ Aprire (da collegati a GitHub) l'elenco delle esecuzioni della CI su `main`:
   https://github.com/dimakushniriuk-art/ters-industry/actions/workflows/ci.yml?query=branch%3Amain
2. ☐ Cliccare sull'esecuzione più recente con il **segno verde** (in corso = cerchio giallo: aspettare o prendere la precedente verde).
3. ☐ In fondo alla pagina, sezione **Artifacts**, cliccare **ters-industry-prova-windows**: si scarica `ters-industry-prova-windows.zip`. Gli altri artifact (`impronte-…`, `misure-…`, `sbom-…`) non servono per l'uso.
4. ☐ In Esplora file: tasto destro sullo zip → **Estrai tutto…** → per esempio `Desktop\TERS Industry` → Estrai.
5. ☐ Nella cartella estratta devono esserci: `ters-industry-server.exe`, `ters-industry-client.exe`, `ters-industry-technician.exe`, `ters-industry-ca-tool.exe`, `configura-chiavetta.ps1`, `aggiorna.ps1`, `pin-prova.ps1`, `AVVIA-SERVER.bat`, `PREPARA-CHIAVETTE.bat`, `AGGIORNA.bat` e `LEGGIMI.txt`.

Annotare: data e numero dell'esecuzione scaricata (si legge in cima alla pagina, es. «ci #123») → ______________

Link usati dagli script (non serve aprirli a mano):

| Cosa | Link | Chi lo usa |
|---|---|---|
| `cloudflared` (tunnel HTTPS temporaneo di Cloudflare) | https://github.com/cloudflare/cloudflared/releases/latest | `prova-windows.ps1 -Telefono` lo scarica da solo la prima volta in `%USERPROFILE%\TERS-Industry-prova` |
| Python 3 per Windows | https://www.python.org/downloads/windows/ | installare a mano solo per P4 |
| Modelli di traduzione OPUS-MT (Helsinki-NLP) | https://huggingface.co/Helsinki-NLP | `prepara-modelli-traduzione.py` li scarica da solo |

---

## 2. Gli script, in ordine d'uso

Tutti si avviano con **doppio clic** nella cartella estratta. Ognuno richiama gli script PowerShell del pacchetto (`prova-windows.ps1`, `programma-chiavetta.ps1`) o lo script Python dei modelli: non fanno nulla di diverso da quanto descritto in [prova-windows.md](prova-windows.md).

| File | Cosa fa | Quando |
|---|---|---|
| `1-controlla-pc.bat` | Mostra versione di Windows e rete, controlla che ci siano tutti i file, toglie il blocco «scaricato da Internet» dai file della cartella. Non cambia altro. | Sempre, per primo |
| `2-chiavetta-cliente.bat` | Programma una chiavetta USB come chiave del **cliente** (la **formatta**). Chiede i permessi di amministratore. | Solo con le chiavette |
| `3-chiavetta-tecnico.bat` | Programma una chiavetta USB come chiave del **tecnico** (la **formatta**). | Solo con le chiavette |
| `PREPARA-CHIAVETTE.bat` | Nel pacchetto scaricabile: prepara le due chiavette (tecnico e cliente), con licenza, programma e `.bat` di avvio. | Uso normale |
| `AVVIA-SERVER.bat` | Nel pacchetto scaricabile: accende il server sul PC del tecnico. | Uso normale |
| `AGGIORNA.bat` | Nel pacchetto scaricabile: aggiorna programmi sul PC e sulle chiavette già preparate. Non formatta e non tocca le chiavi. | Versione nuova |
| `configura-chiavetta-cliente.bat` | Nel repository: configura tutta la chiavetta del **cliente** (la **formatta**). | Collaudo dal repository |
| `configura-chiavetta-tecnico.bat` | Nel repository: configura tutta la chiavetta del **tecnico** (la **formatta**). Il centralino resta sul PC. | Collaudo dal repository |
| `4-modelli-traduzione.bat` | Installa le librerie Python e prepara i modelli di traduzione in `%USERPROFILE%\TERS-Industry-prova\modelli-traduzione`. | Facoltativo, prima di P7 |
| `5-prova-base.bat` | Centralino + cliente (risposta nel terminale) + tecnico con lo schermo. | P5 |
| `6-prova-finestra-tecnico.bat` | Come P5 ma con la finestra completa del tecnico. | P6 |
| `7-prova-completa.bat` | Finestre complete di cliente e tecnico: QR, Accetta, consenso, chat, file, rapporto PDF. | P7 |
| `8-prova-cellulare.bat` | Come P7 più video e audio dal cellulare (tunnel `cloudflared`). | P8 |
| `9-chiudi-tutto.bat` | Chiude centralino, cliente, tecnico e `cloudflared`. | Fra una prova e l'altra e alla fine |

Gli script da 5 a 8 chiedono all'inizio la **lettera della chiavetta del cliente e del tecnico**: con **Invio** senza scrivere nulla si usano le chiavi simulate in cartelle (`%USERPROFILE%\TERS-Industry-prova\chiave-cliente` e `chiave-tecnico`). Ogni script lancia comunque prima la chiusura dei programmi TERS Industry ancora aperti.

Le finestre attuali non chiedono PIN. I comandi vecchi lo chiedono ancora: gli script lo generano al momento e lo tengono solo in locale, fuori da Git. Cliente di prova «Cliente Prova», macchina `MAC-0001`, tecnico «Mario Rossi».

Avvisi di Windows che possono comparire (i programmi di sviluppo non sono firmati):
- **SmartScreen** «Windows ha protetto il PC»: **Ulteriori informazioni** → **Esegui comunque**.
- **Firewall** per `ters-industry-server`: per P5-P7 basta «Annulla» (lavora solo su `127.0.0.1`); per **P8** spuntare **Reti private** e **Consenti accesso**.

---

## P1. Controllo del PC

- [ ] **P1.1** Doppio clic su `1-controlla-pc.bat`. Atteso: versione di Windows, tutti i file «OK», riga verde **TUTTO PRONTO**.
- [ ] **P1.2** Annotare la riga «Rete»: profilo **Private**/Privato? Se è **Public**, per P8 conviene cambiarlo: Impostazioni → Rete e Internet → Wi-Fi → la propria rete → **Rete privata**.

Versione di Windows: ______________  Scala dello schermo (Impostazioni → Schermo, es. 100%/125%/150%): ______

## P2-P3. Chiavette USB (facoltativo)

Se si saltano, tutte le prove funzionano con le cartelle simulate; manca solo la prova «togli la chiave».

- [ ] **P2.1** Inserire la prima chiavetta, doppio clic su `2-chiavetta-cliente.bat`, accettare la richiesta di amministratore.
- [ ] **P2.2** Atteso: compaiono **solo** chiavette USB (mai il disco C: o dischi interni). Scegliere il numero.
- [ ] **P2.3** Riscrivere la lettera per conferma; Invio alla domanda cliente/tecnico (propone C). Atteso: formattazione, chiave e certificato creati, controllo riuscito con un codice di assistenza di prova.
- [ ] **P3.1** Seconda chiavetta, `3-chiavetta-tecnico.bat`, stessi passi (propone T). Atteso: controllo riuscito.
- [ ] **P3.2** Annotare le lettere: cliente ____ tecnico ____ (se Windows le cambia al reinserimento, usare quelle nuove).
- [ ] **P3.3** In alternativa a P2-P3: `PREPARA-CHIAVETTE.bat` nel pacchetto. Atteso: su ogni chiavetta licenza in `TERS-INDUSTRY-SIM\`, programma in `TERS Industry\`, avvio con `TERS Industry\AVVIA-CLIENTE.bat` oppure `TERS Industry\AVVIA-TECNICO.bat`. Il server si accende sul PC del tecnico con `AVVIA-SERVER.bat`.

Registro delle operazioni: `%USERPROFILE%\TERS-Industry-prova\registro-chiavette.log`.

## P4. Modelli di traduzione (facoltativo)

Senza modelli la chat funziona ma **non traduce**.

- [ ] **P4.1** Se manca Python: installarlo da https://www.python.org/downloads/windows/ spuntando **Add python.exe to PATH**.
- [ ] **P4.2** Doppio clic su `4-modelli-traduzione.bat`; Invio = italiano, inglese e tedesco (consigliato; `TUTTE` = 15 lingue, molti GB).
- [ ] **P4.3** Atteso: per ogni coppia una riga di preparazione, alla fine «Modelli pronti». Da quel momento gli script 6-8 li passano da soli al tecnico (voce `modelli` in `ters-industry-tecnico.cfg`).

Nota: la traduzione è stata provata in CI su Linux, mai su Windows.

## P5. Schermo e controllo, prova base

- [ ] **P5.1** Aprire il **Blocco note**. Doppio clic su `5-prova-base.bat`, Invio due volte (o le lettere delle chiavette).
- [ ] **P5.2** Atteso: si aprono il centralino, il cliente e il tecnico. Nella finestra del **cliente** (terminale) rispondere `v` e Invio.
- [ ] **P5.3** Atteso: finestra «TERS Industry · Cliente Prova · MAC-0001» con lo schermo (effetto specchio: normale su un solo PC). I clic nella finestra non fanno nulla (solo visualizzazione).
- [ ] **P5.4** Fluidità quando si muove una finestra: fluido / a scatti / lento → ______
- [ ] **P5.5** `9-chiudi-tutto.bat`, poi di nuovo `5-prova-base.bat` e nel cliente rispondere `a`. Atteso: mouse e tastiera del tecnico **bloccati** (clic senza effetto).
- [ ] **P5.6** Nella finestra della sessione del cliente premere **ENABLE MOUSE AND KEYBOARD**. Clic nella finestra del tecnico sul Blocco note → il mouse vero va lì; scrivere `ciao` → compare nel Blocco note.
- [ ] **P5.7** Il clic arriva **nel punto giusto**? (importante con scala diversa da 100%) sì / no, spostato di circa ____
- [ ] **P5.8** **BLOCK MOUSE AND KEYBOARD** → di nuovo nulla passa.
- [ ] **P5.9** Con le chiavette: togliere la chiavetta del cliente. Senza chiavette: chiudere la finestra del cliente. Atteso: la sessione si chiude **entro un secondo** e la barra del tecnico diventa rossa.
- [ ] **P5.10** `9-chiudi-tutto.bat`.

## P6. Finestra completa del tecnico

- [ ] **P6.1** `6-prova-finestra-tecnico.bat`. Atteso: si apre «TERS Industry Technician».
- [ ] **P6.2** Inserire la chiave del tecnico. Atteso: chiave trovata da sola, senza PIN; colonna a sinistra con tecnico e giorni del certificato.
- [ ] **P6.3** Togliere la chiave prima della richiesta: atteso ritorno alla schermata della chiave, nessun blocco del programma.
- [ ] **P6.4** Ctrl+V nel campo del codice (lo script lo ha messo negli appunti). Atteso: bordo verde, «Code verified», macchina `MAC-0001`, tempo di scadenza.
- [ ] **P6.5** Scegliere i permessi (View, Control, File) e **Connect to the machine**. Atteso: attesa con conto alla rovescia di 2 minuti.
- [ ] **P6.6** Nel terminale del cliente rispondere `a`. Atteso: sessione aperta; nel cliente **ENABLE MOUSE AND KEYBOARD** dà il comando.
- [ ] **P6.7** Con la chiavetta del tecnico vera: toglierla prima di **Connect to the machine**. Atteso: torna alla schermata della chiave.
- [ ] **P6.8** `9-chiudi-tutto.bat`.

## P7. Prova completa: cliente e tecnico con le finestre

- [ ] **P7.1** `7-prova-completa.bat`. Atteso: si aprono «TERS Industry Client» (cliente) e «TERS Industry Technician».

Codice e consenso
- [ ] **P7.2** Cliente: chiave inserita, senza PIN. Atteso: codice breve al centro, tempo, nome macchina, icone copia / e-mail / nuovo codice.
- [ ] **P7.3** **E-mail**: si apre il programma di posta con oggetto e testo pronti (se non c'è un programma di posta, annotarlo).
- [ ] **P7.4** Se c'è un telefono: inquadrare il QR con la fotocamera e annotare cosa legge → ______
- [ ] **P7.5** Cliente: **Copy**. Tecnico: chiave inserita, senza PIN, Ctrl+V nel campo del codice, **Connect to the machine**.
- [ ] **P7.6** Cliente: compare la richiesta con «Mario Rossi», ruolo verificato, macchina e i riquadri View / Control / Files. View è acceso; Control e Files sono spenti. Premere **ACCEPT**.
- [ ] **P7.7** Dopo **Allow full access** (o **Consenti**) mouse e tastiera del tecnico partono già accesi, senza una seconda domanda. Clic sul Blocco note dalla finestra del tecnico: il mouse vero si muove.
- [ ] **P7.8** Cliente: **BLOCK MOUSE AND KEYBOARD**. Atteso: i clic del tecnico non passano. Tecnico: **Ask for control**. Atteso: sul cliente compare l’avviso nella sessione, non una nuova domanda di consenso; il cliente riaccende il comando dalla scheda. Poi di nuovo **BLOCK MOUSE AND KEYBOARD** → si ferma.
- [ ] **P7.8a** Nuova richiesta. Sul cliente attivare **Consenti**, **Parziale** o **Rifiuta** con Tab e Invio o Spazio, senza il mouse. Atteso: la scelta vale. Un tasto inviato dal tecnico non deve attivare quei pulsanti né **End**.
- [ ] **P7.8b** A sessione aperta, tenere premuto un tasto o un pulsante del mouse, poi far accendere il blocco locale. Rilasciare. Atteso: il tasto o il pulsante non resta premuto. Un clic partito dopo il blocco, fuori da **End**, non passa.
- [ ] **P7.8d** A sessione aperta, sul cliente c’è una piccola barra in primo piano con il nome del tecnico e **End**. Spostarla. Provare a ridurla a icona: non deve restare ridotta. Coprire la finestra principale: la barra resta visibile. Oscurare lo schermo: la barra resta sopra. Se il tecnico registra, REC compare sulla barra. Coprire la barra con un’altra finestra: la registrazione non deve partire o deve fermarsi.
- [ ] **P7.8c** Solo su un PC con schermo touch o penna. Toccare Consenti, End e il desktop con il dito e con la penna. Con il blocco locale acceso, annotare se il tocco muove ancora qualcosa e se **End** risponde. Gli hook vedono il tocco solo se Windows lo promuove a mouse; spesso quel mouse risulta iniettato. Senza PC touch: `[-]` e annotare che manca l'hardware.

Chat, lingue e file
- [ ] **P7.9** Appena la sessione è aperta, cliente e tecnico hanno la chat in colonna a destra, già aperta. Scrivere più messaggi nei due sensi. **Hide** chiude la colonna; il pulsante sulla striscia la riapre e mostra i non letti. Sul tecnico, la penna apre i segni sullo schermo: restano sulla sua finestra e il mouse non va alla macchina finché la penna è accesa.
- [ ] **P7.9a** Tecnico: **REC** in barra (fotocamera e scritta). Atteso: il pulsante diventa rosso. Dopo qualche secondo di nuovo **REC**. Atteso: file `ters-industry-registrazione-….webm` in `%USERPROFILE%\TERS-Industry-ricevuti`, apribile come video, con durata vicina al tempo vero anche se il video è in pausa. Lo schermo riempie la finestra, senza fascia chiara. Chat e telefono aperti insieme non si coprono.
- [ ] **P7.10** Incollare un'immagine con Ctrl+V (es. fatta con Win+Shift+S). Atteso: anteprima nella chat; clic sull'anteprima = immagine a grandezza piena.
- [ ] **P7.11** Trascinare un file nella finestra (cliente→tecnico e tecnico→cliente). Atteso: arriva in `%USERPROFILE%\TERS-Industry-ricevuti`. Annotare se il trascinamento funziona: sì / no.
- [ ] **P7.12** File grande (es. 500 MB-1 GB): tempo impiegato ______
- [ ] **P7.13** Cliente: menu **Language** della chat → Deutsch. Atteso: il tecnico lo vede subito. Con i modelli di P4: i messaggi tradotti, con l'originale sempre visibile. Senza modelli: messaggi non tradotti (annotare cosa mostra).
- [ ] **P7.14** Tecnico: in barra e nella chat non ci sono **Safety**, istruzione critica né testo di sicurezza. Atteso: solo messaggi liberi.

Fine sessione e rapporto PDF
- [ ] **P7.15** Tecnico: **End** → **End the session?** con il modulo del rapporto: il **problema** è già proposto dal primo messaggio del cliente. Scrivere causa e soluzione, scegliere l'esito, **Save report and end**.
- [ ] **P7.16** Atteso tecnico: PDF in `Documenti\Assistenza\Cliente Prova\` (nome con data, ora e macchina), con data, problema, causa, soluzione e immagini della chat. Con OneDrive la cartella Documenti può essere dentro OneDrive: annotare dove finisce → ______
- [ ] **P7.17** Atteso cliente: PDF in `Documenti\Assistenza\` nella lingua del cliente.
- [ ] **P7.18** Atteso: schermata di riepilogo da tutti e due i lati (durata, file, registro). Il tecnico ha **New session**, **Review the chat**, **Exit**; il cliente **NEW SUPPORT SESSION** e **Close TERS Industry**.
- [ ] **P7.19** Cronologia: nella schermata iniziale del tecnico «Recent sessions» mostra la sessione appena fatta.
- [ ] **P7.20** Rifiuto: nuova assistenza, il cliente preme **Refuse**. Atteso nel tecnico un messaggio chiaro e il campo del codice vuoto (il codice non vale più).
- [ ] **P7.21** Scadenza: tecnico invia la richiesta e il cliente non risponde per 2 minuti. Atteso: rifiuto automatico.
- [ ] **P7.22** Con le chiavette: togliere la chiavetta del cliente a sessione aperta. Atteso: chiusura su entrambi i lati entro un secondo.
- [ ] **P7.23** `9-chiudi-tutto.bat`.

## P8. Video e audio dal cellulare

Il PC e il telefono devono essere sulla **stessa rete Wi-Fi**. Con il telefono in 4G/5G il video non arriva (limite noto: il PC non è raggiungibile da Internet).

- [ ] **P8.1** `8-prova-cellulare.bat`. Atteso: riga «Indirizzo di questo PC in rete», poi «Pagina del telefono: https://….trycloudflare.com/t» (la prima volta scarica `cloudflared`).
- [ ] **P8.2** Se Windows chiede il permesso per `ters-industry-server`: spuntare **Reti private** → **Consenti accesso**.
- [ ] **P8.3** Fare P7.2, P7.5 e P7.6 (codice, **ACCEPT**).
- [ ] **P8.4** Cliente: **Connect phone** (scheda «Show the machine with your phone»), oppure tecnico: pulsante con il telefono nella barra → **Show the QR to the customer**. Atteso: compare il QR.
- [ ] **P8.5** Telefono: inquadrare il QR con la fotocamera, aprire il link. Atteso: pagina TERS Industry con certificato valido (nessun avviso del browser).
- [ ] **P8.6** **Avvia fotocamera** / **Start camera**, consentire fotocamera e microfono.
- [ ] **P8.7** Atteso nel tecnico: finestra «Customer's phone» con «Live video and audio» e il video. Video: fluido / a scatti / fermo → ______
- [ ] **P8.8** Voce telefono → PC: sì / no. Voce PC → telefono: sì / no. Ritardo stimato: ______
- [ ] **P8.9** **Gira** / **Flip** cambia fotocamera; microfono spento e riacceso dal tecnico.
- [ ] **P8.10** **Disconnect** (tecnico), **Disconnect phone** (cliente) e **Chiudi**/**Close** (telefono): ognuno chiude il collegamento del telefono.
- [ ] **P8.11** Chiudere la sessione con il telefono collegato: atteso che si chiuda anche il telefono.
- [ ] **P8.12** Ripetere con altri telefoni o browser: iPhone + Safari ☐, Android + Chrome ☐, Samsung Internet ☐, Firefox ☐.
- [ ] **P8.13** `9-chiudi-tutto.bat`.

---

## Resoconto da mandare

Per ogni prova: il codice (es. P7.11) e `[x]`, `[!]` o `[-]`; per ogni `[!]` cosa si vedeva e, se possibile, una foto dello schermo. In più:

- Versione di Windows e scala dello schermo (P1).
- Esecuzione CI del pacchetto scaricato (punto 1).
- Fluidità (P5.4), precisione del clic (P5.7), tempo del file grande (P7.12).
- Telefono: modello, sistema, browser, esito di P8.7 e P8.8, messaggi della pagina del telefono.
- In caso di errore: il messaggio rosso nella finestra dello script e, se c'è, `%USERPROFILE%\TERS-Industry-prova\cloudflared.log` (P8).

## Dove stanno i file della prova

| Cosa | Dove |
|---|---|
| CA di sviluppo, chiavi simulate, configurazioni, dati del centralino | `%USERPROFILE%\TERS-Industry-prova` |
| File ricevuti, registri di sessione, cronologia del tecnico | `%USERPROFILE%\TERS-Industry-ricevuti` |
| Rapporti PDF | `Documenti\Assistenza` (tecnico: sottocartella per cliente) |
| Registro delle chiavette | `%USERPROFILE%\TERS-Industry-prova\registro-chiavette.log` |

Per ricominciare da zero: `9-chiudi-tutto.bat` e cancellare la cartella `%USERPROFILE%\TERS-Industry-prova` (le chiavette vanno poi riprogrammate, perché la CA di sviluppo cambia).

## Blocco 2 · servizio Windows (passi 1–7) — da fare sul PC di Dima, non in questa sessione

Il pacchetto di prova **non** installa i servizi. Senza servizio il cliente resta quello del blocco 1.

- [ ] **C1E.1** `ters-industry-servizio query`. Atteso: `non installato` (o, se installato a mano, stato visibile). Nessun socket, nessuna cattura.
- [ ] **C1E.2** (solo se si installa a mano, amministratore) servizio in sessione 0: `sc query ters-industry-servizio`. Un programma utente che prova a mandare mouse/SAS sul tubo comandi è rifiutato. «Ferma» dal cliente è accettato.
- [ ] **C1E.3** Senza Consenti completo: niente schermo, niente aiuti, niente SAS. Il processo di rete può essere acceso solo per verificare il tecnico.
- [ ] **C1E.4** `ters-industry-rete`: account `NT SERVICE\ters-industry-rete`, non NETWORK SERVICE. Un programma utente non apre quel processo.
- [ ] **C1E.5** Identità del tecnico: certificato o nome sostituiti dal centralino → niente Consenti, niente schermo.
- [ ] **C1E.6** Consenti: un clic (o un tocco). Chiavetta inserita. Clic iniettato rifiutato. Se il tocco del dito è marcato iniettato, annotare se il Consenti parte comunque (tocco ammesso).
- [ ] **C1E.7** Stop sul Default: chiave tolta, combinazione, End, richiesta del cliente. Atteso: servizio inerte, SAS e schermo spenti. Winlogon e Ctrl+Alt+Canc restano fuori da questo blocco.
- [ ] **C1E.8** `AGGIORNA.bat` su una chiavetta col nome vecchio (cartella `IRSS` o `IRSS-SIM`): spiega che va preparata di nuovo, non cancella nulla.

Non provato in questa sessione: installazione reale dei servizi, tubo SYSTEM su un PC di Dima, tocco, finestra Consenti ad alta integrità, SAS, Winlogon.

## Cosa questa versione non può ancora provare

- YubiKey e chiave FIDO2 vere (si usano chiavette o cartelle simulate).
- Cliente e tecnico su due PC diversi: gli script avviano tutto su un solo PC con il centralino su `127.0.0.1`; non esiste ancora uno script per un centralino raggiungibile da un altro PC.
- Cellulare fuori dal Wi-Fi (4G/5G): serve il centralino su un server o un dominio con HTTPS.
- Installatore firmato: i programmi non sono firmati, quindi SmartScreen avvisa.
