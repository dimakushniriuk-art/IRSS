# IRSS: collaudo su PC Windows e cellulare (versione di sviluppo)

Procedura passo per passo, da eseguire in ordine, con le caselle da spuntare. Ogni prova ha un codice (es. **P7.4**): nel resoconto basta scrivere il codice e l'esito.

- Segni da usare: `[x]` riuscito, `[!]` non riuscito (scrivere cosa si vede), `[-]` saltato.
- Tutto è **solo sviluppo**: chiavi simulate (una cartella o una chiavetta USB comune al posto della YubiKey), CA di sviluppo. Le prove P5-P8 usano il centralino sullo stesso PC (`127.0.0.1`); la prova P9 usa due PC sulla stessa Wi-Fi. Niente di questo va usato con clienti veri.
- I programmi sono in **inglese** (scelta di Dima): qui sotto i pulsanti sono scritti come appaiono sullo schermo.
- Dettagli in più: [prova-windows.md](prova-windows.md), [interfaccia-tecnico.md](interfaccia-tecnico.md), [interfaccia-cliente.md](interfaccia-cliente.md), [video-telefono.md](video-telefono.md).

---

## 0. Cosa serve

| | Cosa | Obbligatorio |
|---|---|---|
| ☐ | PC con Windows 10 o 11, utente con diritti di amministratore | sì |
| ☐ | Account GitHub con accesso al repository `dimakushniriuk-art/IRSS` (per scaricare il pacchetto) | sì |
| ☐ | Connessione a Internet (solo per scaricare il pacchetto, `cloudflared` e i modelli di traduzione) | sì |
| ☐ | Cellulare (iPhone o Android) sulla **stessa rete Wi-Fi** del PC, non la rete «ospiti» | per P8 |
| ☐ | Cuffia con microfono collegata al PC | consigliata per P8 |
| ☐ | Due chiavette USB **che si possono cancellare** (vengono formattate) | facoltativo (P2, P3, prova «togli la chiave») |
| ☐ | Python 3 per Windows | facoltativo (P4, traduzione della chat) |

---

## 1. Scaricare il pacchetto

Il pacchetto `irss-prova-windows` viene creato da GitHub Actions sulle pull request e su `main`, e resta scaricabile **14 giorni**. Finché il collaudo non è su `main`, scaricare il pacchetto dall'esecuzione della pull request che lo porta lì, non dall'esecuzione di `main` dopo il merge della sola PR 19.

1. ☐ Aprire (da collegati a GitHub) l'elenco delle esecuzioni della CI:
   https://github.com/dimakushniriuk-art/IRSS/actions/workflows/ci.yml
2. ☐ Cliccare sull'esecuzione più recente con il **segno verde** della pull request da provare (in corso = cerchio giallo: aspettare). Dopo il merge si può usare l'esecuzione di `main`.
3. ☐ In fondo alla pagina, sezione **Artifacts**, cliccare **irss-prova-windows**: si scarica `irss-prova-windows.zip`.
4. ☐ In Esplora file: tasto destro sullo zip → **Estrai tutto…** → per esempio `Desktop\irss-prova` → Estrai.
5. ☐ Nella cartella estratta devono esserci: `irss-server.exe`, `irss-ui-client.exe`, `irss-ui-tech.exe`, `irss-ca-tool.exe`, `prova-windows.ps1`, `programma-chiavetta.ps1`, `due-pc.ps1`, `prepara-modelli-traduzione.py`, i file `.bat` numerati da 1 a 9, i `.bat` della prova su due PC (`PREPARA-DUE-PC.bat`, `AVVIA-SERVER.bat`, …) e questi documenti (`LEGGIMI-collaudo.md`, `LEGGIMI-due-pc.md`).

Annotare: data e numero dell'esecuzione scaricata (si legge in cima alla pagina, es. «ci #123») → ______________

Link usati dagli script (non serve aprirli a mano):

| Cosa | Link | Chi lo usa |
|---|---|---|
| `cloudflared` (tunnel HTTPS temporaneo di Cloudflare) | https://github.com/cloudflare/cloudflared/releases/latest | `prova-windows.ps1 -Telefono` lo scarica da solo la prima volta in `%USERPROFILE%\IRSS-prova` |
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
| `4-modelli-traduzione.bat` | Installa le librerie Python e prepara i modelli di traduzione in `%USERPROFILE%\IRSS-prova\modelli-traduzione`. | Facoltativo, prima di P7 |
| `5-prova-base.bat` | Centralino + cliente (risposta nel terminale) + tecnico con lo schermo. | P5 |
| `6-prova-finestra-tecnico.bat` | Come P5 ma con la finestra completa del tecnico. | P6 |
| `7-prova-completa.bat` | Finestre complete di cliente e tecnico: QR, Accetta, consenso, chat, file, rapporto PDF. | P7 |
| `8-prova-cellulare.bat` | Come P7 più video e audio dal cellulare (tunnel `cloudflared`). | P8 |
| `9-chiudi-tutto.bat` | Chiude centralino, cliente, tecnico e `cloudflared`. | Fra una prova e l'altra e alla fine |
| `PREPARA-DUE-PC.bat` | Copia i programmi sulle due chiavette già programmate (non le formatta). | Prima della prova su due PC |
| `AVVIA-SERVER.bat` | Avvia il centralino in rete sul PC del tecnico e aggiorna le chiavette inserite. | Prova su due PC |
| `AGGIORNA-CHIAVI.bat` | Ricopia indirizzo e certificato sulle chiavette. | Se una chiavetta non era inserita |
| `AVVIA-CLIENTE.bat` | Sulla chiavetta del cliente: apre la finestra del cliente. | PC del cliente |
| `AVVIA-TECNICO.bat` | Sulla chiavetta del tecnico: apre la finestra del tecnico. | PC del tecnico |
| `CHIUDI-DUE-PC.bat` | Chiude centralino, cliente e tecnico della prova su due PC. | Fine prova su due PC |

Gli script da 5 a 8 chiedono all'inizio la **lettera della chiavetta del cliente e del tecnico**: con **Invio** senza scrivere nulla si usano le chiavi simulate in cartelle (`%USERPROFILE%\IRSS-prova\chiave-cliente` e `chiave-tecnico`). Ogni script lancia comunque prima la chiusura dei programmi IRSS ancora aperti.

PIN di prova: **cliente `123456`**, **tecnico `222222`**. Cliente di prova «Cliente Prova», macchina `MAC-0001`, tecnico «Mario Rossi».

Avvisi di Windows che possono comparire (i programmi di sviluppo non sono firmati):
- **SmartScreen** «Windows ha protetto il PC»: **Ulteriori informazioni** → **Esegui comunque**.
- **Firewall** per `irss-server`: per P5-P7 basta «Annulla» (lavora solo su `127.0.0.1`); per **P8** spuntare **Reti private** e **Consenti accesso**.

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

Registro delle operazioni: `%USERPROFILE%\IRSS-prova\registro-chiavette.log`.

## P4. Modelli di traduzione (facoltativo)

Senza modelli la chat funziona ma **non traduce**.

- [ ] **P4.1** Se manca Python: installarlo da https://www.python.org/downloads/windows/ spuntando **Add python.exe to PATH**.
- [ ] **P4.2** Doppio clic su `4-modelli-traduzione.bat`; Invio = italiano, inglese e tedesco (consigliato; `TUTTE` = 15 lingue, molti GB).
- [ ] **P4.3** Atteso: per ogni coppia una riga di preparazione, alla fine «Modelli pronti». Da quel momento gli script 6-8 li passano da soli al tecnico (voce `modelli` in `irss-tecnico.cfg`).

Nota: la traduzione è stata provata in CI su Linux, mai su Windows.

## P5. Schermo e controllo, prova base

- [ ] **P5.1** Aprire il **Blocco note**. Doppio clic su `5-prova-base.bat`, Invio due volte (o le lettere delle chiavette).
- [ ] **P5.2** Atteso: si aprono il centralino, il cliente e il tecnico. Nella finestra del **cliente** (terminale) rispondere `v` e Invio.
- [ ] **P5.3** Atteso: finestra «IRSS - Cliente Prova · MAC-0001» con lo schermo (effetto specchio: normale su un solo PC). I clic nella finestra non fanno nulla (solo visualizzazione).
- [ ] **P5.4** Fluidità quando si muove una finestra: fluido / a scatti / lento → ______
- [ ] **P5.5** `9-chiudi-tutto.bat`, poi di nuovo `5-prova-base.bat` e nel cliente rispondere `a`. Atteso: mouse e tastiera del tecnico **bloccati** (clic senza effetto).
- [ ] **P5.6** Nella finestra della sessione del cliente premere **ENABLE MOUSE AND KEYBOARD**. Clic nella finestra del tecnico sul Blocco note → il mouse vero va lì; scrivere `ciao` → compare nel Blocco note.
- [ ] **P5.7** Il clic arriva **nel punto giusto**? (importante con scala diversa da 100%) sì / no, spostato di circa ____
- [ ] **P5.8** **BLOCK MOUSE AND KEYBOARD** → di nuovo nulla passa.
- [ ] **P5.9** Con le chiavette: togliere la chiavetta del cliente. Senza chiavette: chiudere la finestra del cliente. Atteso: la sessione si chiude **entro un secondo** e la barra del tecnico diventa rossa.
- [ ] **P5.10** `9-chiudi-tutto.bat`.

## P6. Finestra completa del tecnico

- [ ] **P6.1** `6-prova-finestra-tecnico.bat`. Atteso: si apre «IRSS - Technician».
- [ ] **P6.2** PIN `222222` e Invio (o **Unlock**). Atteso: chiave sbloccata, colonna a sinistra con tecnico e giorni del certificato.
- [ ] **P6.3** PIN sbagliato (rilanciando la prova): atteso un messaggio chiaro, nessun blocco del programma.
- [ ] **P6.4** Ctrl+V nel campo del codice (lo script lo ha messo negli appunti). Atteso: bordo verde, «Code verified», macchina `MAC-0001`, tempo di scadenza.
- [ ] **P6.5** Scegliere i permessi (View, Control, File) e **Connect to the machine**. Atteso: attesa con conto alla rovescia di 2 minuti.
- [ ] **P6.6** Nel terminale del cliente rispondere `a`. Atteso: sessione aperta; nel cliente **ENABLE MOUSE AND KEYBOARD** dà il comando.
- [ ] **P6.7** Con la chiavetta del tecnico vera: toglierla prima di **Connect to the machine**. Atteso: torna alla schermata della chiave.
- [ ] **P6.8** `9-chiudi-tutto.bat`.

## P7. Prova completa: cliente e tecnico con le finestre

- [ ] **P7.1** `7-prova-completa.bat`. Atteso: si aprono «IRSS remote support» (cliente) e «IRSS - Technician».

Codice e consenso
- [ ] **P7.2** Cliente: PIN `123456` e Invio. Atteso: **QR** grande, codice in testo, «Valid for … · single use», **Copy code**, **Send by e-mail**, **New code**.
- [ ] **P7.3** **Send by e-mail**: si apre il programma di posta con oggetto e testo pronti (se non c'è un programma di posta, annotarlo).
- [ ] **P7.4** Se c'è un telefono: inquadrare il QR con la fotocamera e annotare cosa legge → ______
- [ ] **P7.5** Cliente: **Copy code**. Tecnico: PIN `222222`, Ctrl+V nel campo del codice, clic sul riquadro **File**, **Connect to the machine**.
- [ ] **P7.6** Cliente: compare **Remote support request** con «Mario Rossi», ruolo e cosa chiede; la casella dei file **non** è spuntata. Premere **ACCEPT**.
- [ ] **P7.7** Cliente: domanda per mouse e tastiera → prima **Not now**. Atteso nel tecnico: «Mouse and keyboard: not enabled», i clic non passano.
- [ ] **P7.8** Tecnico: **Ask for control** (o Ctrl+K → cercare «control»). Atteso: nel cliente si riapre la domanda; **ENABLE MOUSE AND KEYBOARD** → il tecnico comanda (cornice ambra), **BLOCK MOUSE AND KEYBOARD** → si ferma.

Chat, lingue e file
- [ ] **P7.9** Aprire la **Chat** da tutti e due i lati; scrivere più messaggi nei due sensi. La finestra della chat si sposta, si allarga, si riduce.
- [ ] **P7.10** File ancora spenti dopo l'Accetta. Tecnico: **Ask for files**. Cliente: **ALLOW FILES**. Atteso: nel tecnico «Files: allowed by the customer».
- [ ] **P7.11** Incollare un'immagine con Ctrl+V (es. fatta con Win+Shift+S) e trascinare un file nella finestra (cliente→tecnico e tecnico→cliente). Atteso: anteprima nella chat; clic sull'anteprima = immagine a grandezza piena; il file arriva in `%USERPROFILE%\IRSS-ricevuti`. Annotare se il trascinamento funziona: sì / no. Cliente: **BLOCK FILES** → un nuovo invio deve fallire.
- [ ] **P7.12** File grande (es. 500 MB-1 GB): tempo impiegato ______
- [ ] **P7.13** Cliente: menu **Language** della chat → Deutsch. Atteso: il tecnico lo vede subito. Con i modelli di P4: i messaggi tradotti, con l'originale sempre visibile. Senza modelli: messaggi non tradotti (annotare cosa mostra).
- [ ] **P7.14** Tecnico: **Safety** → mandare un'**istruzione critica** e un **testo di sicurezza**. Atteso: nel cliente scheda rossa con **I understand, I confirm**; dopo il clic diventa verde anche nel tecnico.

Fine sessione e rapporto PDF
- [ ] **P7.15** Tecnico: **End** → **End the session?** con il modulo del rapporto: il **problema** è già proposto dal primo messaggio del cliente. Scrivere causa e soluzione, scegliere l'esito, **Save report and end**.
- [ ] **P7.16** Atteso tecnico: PDF in `Documenti\Assistenza\Cliente Prova\` (nome con data, ora e macchina), con data, problema, causa, soluzione e immagini della chat. Con OneDrive la cartella Documenti può essere dentro OneDrive: annotare dove finisce → ______
- [ ] **P7.17** Atteso cliente: PDF in `Documenti\Assistenza\` nella lingua del cliente.
- [ ] **P7.18** Atteso: schermata di riepilogo da tutti e due i lati (durata, istruzioni confermate, file, registro). Il tecnico ha **New session**, **Review the chat**, **Exit**; il cliente **NEW SUPPORT SESSION** e **Close IRSS**.
- [ ] **P7.19** Cronologia: nella schermata iniziale del tecnico «Recent sessions» mostra la sessione appena fatta.
- [ ] **P7.20** Rifiuto: nuova assistenza, il cliente preme **Refuse**. Atteso nel tecnico un messaggio chiaro e il campo del codice vuoto (il codice non vale più).
- [ ] **P7.21** Scadenza: tecnico invia la richiesta e il cliente non risponde per 2 minuti. Atteso: rifiuto automatico.
- [ ] **P7.22** Con le chiavette: togliere la chiavetta del cliente a sessione aperta. Atteso: chiusura su entrambi i lati entro un secondo.
- [ ] **P7.23** `9-chiudi-tutto.bat`.

## P8. Video e audio dal cellulare

Il PC e il telefono devono essere sulla **stessa rete Wi-Fi**. Con il telefono in 4G/5G il video non arriva (limite noto: il PC non è raggiungibile da Internet).

- [ ] **P8.1** `8-prova-cellulare.bat`. Atteso: riga «Indirizzo di questo PC in rete», poi «Pagina del telefono: https://….trycloudflare.com/t» (la prima volta scarica `cloudflared`).
- [ ] **P8.2** Se Windows chiede il permesso per `irss-server`: spuntare **Reti private** → **Consenti accesso**.
- [ ] **P8.3** Fare P7.2, P7.5 e P7.6 (PIN, codice, **ACCEPT**).
- [ ] **P8.4** Cliente: **Connect phone** (scheda «Show the machine with your phone»), oppure tecnico: pulsante con il telefono nella barra → **Show the QR to the customer**. Atteso: compare il QR.
- [ ] **P8.5** Telefono: inquadrare il QR con la fotocamera, aprire il link. Atteso: pagina IRSS con certificato valido (nessun avviso del browser).
- [ ] **P8.6** **Avvia fotocamera** / **Start camera**, consentire fotocamera e microfono.
- [ ] **P8.7** Atteso nel tecnico: finestra «Customer's phone» con «Live video and audio» e il video. Video: fluido / a scatti / fermo → ______
- [ ] **P8.8** Voce telefono → PC: sì / no. Voce PC → telefono: sì / no. Ritardo stimato: ______
- [ ] **P8.9** **Gira** / **Flip** cambia fotocamera; microfono spento e riacceso dal tecnico.
- [ ] **P8.10** **Disconnect** (tecnico), **Disconnect phone** (cliente) e **Chiudi**/**Close** (telefono): ognuno chiude il collegamento del telefono.
- [ ] **P8.11** Chiudere la sessione con il telefono collegato: atteso che si chiuda anche il telefono.
- [ ] **P8.12** Ripetere con altri telefoni o browser: iPhone + Safari ☐, Android + Chrome ☐, Samsung Internet ☐, Firefox ☐.
- [ ] **P8.13** `9-chiudi-tutto.bat`.

## P9. Due PC, stessa rete Wi-Fi

Procedura completa: [due-pc.md](due-pc.md) (nel pacchetto: `LEGGIMI-due-pc.md`). Serve un secondo PC Windows sulla stessa rete. Il centralino gira sul PC del tecnico.

- [ ] **P9.1** Due PC sullo stesso Wi-Fi, profilo **Privato**. Chiavette già programmate.
- [ ] **P9.2** PC del tecnico, due chiavette inserite: `PREPARA-DUE-PC.bat`. Atteso: cartelle `IRSS-CLIENTE` e `IRSS-TECNICO` sulle chiavette.
- [ ] **P9.3** `AVVIA-SERVER.bat`, accettare l'amministratore. Atteso: indirizzo di questo PC e porta 4433; riga «Pagina del telefono: https://….trycloudflare.com/t»; chiavette aggiornate.
- [ ] **P9.4** Chiavetta cliente nel PC cliente: `IRSS-CLIENTE\AVVIA-CLIENTE.bat`. Atteso: finestra «IRSS - Remote support». PIN `123456`, QR visibile.
- [ ] **P9.5** PC tecnico, chiavetta tecnico: `IRSS-TECNICO\AVVIA-TECNICO.bat`. PIN `222222`, codice, **Connect to the machine**. Cliente: **ACCEPT**.
- [ ] **P9.6** Atteso: il tecnico vede lo schermo **vero** del PC cliente (non l'effetto specchio), nitido e senza ritardo evidente. Chat nei due sensi. **F11**: lo schermo riempie il monitor; di nuovo **F11** (o **Esc** se non si sta comandando la macchina) torna alla finestra.
- [ ] **P9.7** Cliente: **ENABLE MOUSE AND KEYBOARD**. Il tecnico muove il mouse sul PC cliente.
- [ ] **P9.8** Cellulare sullo stesso Wi-Fi: cliente **Connect phone**, oppure tecnico **Show the QR to the customer**. Atteso: il QR compare sul PC del cliente. Il telefono apre la pagina e il tecnico vede il video.
- [ ] **P9.9** Togliere la chiavetta del cliente. Atteso: sessione chiusa entro un secondo su entrambi i PC.
- [ ] **P9.10** `CHIUDI-DUE-PC.bat` sul PC del tecnico. Riavviare `AVVIA-SERVER.bat`: le chiavette già aggiornate devono collegarsi ancora (certificato stabile).

---

## Resoconto da mandare

Per ogni prova: il codice (es. P7.11) e `[x]`, `[!]` o `[-]`; per ogni `[!]` cosa si vedeva e, se possibile, una foto dello schermo. In più:

- Versione di Windows e scala dello schermo (P1).
- Esecuzione CI del pacchetto scaricato (punto 1).
- Fluidità (P5.4), precisione del clic (P5.7), tempo del file grande (P7.12).
- Telefono: modello, sistema, browser, esito di P8.7 e P8.8, messaggi della pagina del telefono.
- In caso di errore: il messaggio rosso nella finestra dello script e, se c'è, `%USERPROFILE%\IRSS-prova\cloudflared.log` (P8).

## Dove stanno i file della prova

| Cosa | Dove |
|---|---|
| CA di sviluppo, chiavi simulate, configurazioni, dati del centralino | `%USERPROFILE%\IRSS-prova` |
| Centralino della prova su due PC (certificato, chiave, dati) | `%USERPROFILE%\IRSS-due-pc` |
| File ricevuti, registri di sessione, cronologia del tecnico | `%USERPROFILE%\IRSS-ricevuti` |
| Rapporti PDF | `Documenti\Assistenza` (tecnico: sottocartella per cliente) |
| Registro delle chiavette | `%USERPROFILE%\IRSS-prova\registro-chiavette.log` |

Per ricominciare da zero: `9-chiudi-tutto.bat` e cancellare la cartella `%USERPROFILE%\IRSS-prova` (le chiavette vanno poi riprogrammate, perché la CA di sviluppo cambia).

## Cosa questa versione non può ancora provare

- YubiKey e chiave FIDO2 vere (si usano chiavette o cartelle simulate).
- Cellulare fuori dal Wi-Fi e centralino su Internet: la prova su due PC (P9) usa il Wi-Fi di casa e il centralino sul PC del tecnico.
- Installatore firmato: i programmi non sono firmati, quindi SmartScreen avvisa.
