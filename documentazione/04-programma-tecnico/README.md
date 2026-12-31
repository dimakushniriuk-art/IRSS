# Programma del tecnico

`ters-industry-technician` senza argomenti apre la finestra completa. Il programma del tecnico usa il nero. Il tecnico inserisce la chiave, scrive il codice breve del cliente, vede nome e macchina, preme Collegati e attende il permesso. Senza chiave valida non appare nessuna finestra, e non si vedono cronologia né dati dei clienti. Non c’è PIN. In produzione TERS Industry rifiuta la radice e la chiave di laboratorio. All’avvio legge `attiva.txt` e, se un aggiornamento ha cambiato la versione attiva, riparte da quella cartella.

Impostazioni in `ters-industry-tecnico.cfg` (`lingua-ui` = `it` o `en`). Il comando `assisti` rifiuta il vecchio codice. Il comando `collega` prova il collegamento da terminale.

**Blocca console** nasconde codice, cronologia e schermo. Le sessioni restano aperte. **Sblocca** torna alla finestra solo se la chiave è ancora inserita. L’inattività non chiude la sessione.

La finestra non ha i bordi di Windows (si possono rimettere da Impostazioni) e si usa in italiano o in inglese, con tema scuro o chiaro. Gli effetti in rilievo e i movimenti si spengono da Impostazioni se il PC è lento. In sessione lo schermo del cliente occupa quasi tutta la finestra. Chat e telefono sono finestre libere: si trascinano, si allargano, si riducono, si portano su un altro monitor e si nascondono in una linguetta sul bordo. Da **Altro** si dispongono negli angoli, tutte a destra, oppure con la chat di fianco al PC, senza nulla sopra lo schermo.

La barra in alto mostra macchina e cliente, il pulsante per aprire un’altra assistenza, **Comandi tu / Solo visione**, poi **Indica**, **Movimento**, **File**, **Registra**, **Chat**, **Telefono**, **Altro** e **Termina**. Nelle finestre strette restano le icone. La freccia nasconde le barre: restano macchina, tempo e Termina. **Altro** raccoglie Ctrl+Alt+Canc, blocco del mouse e della tastiera locali, oscuramento, pausa del video, scambio di file, riavvio, scelta dello schermo e scala, lingua, tema, codice per un collega e disposizione delle finestre. REC registra ciò che il tecnico vede e salva da sola un file WebM (VP8) nella cartella dei file ricevuti: parte solo dopo che il PC del cliente conferma di mostrare REC e si ferma se quella conferma si perde. In basso una riga racconta l’assistenza: tempo, fatti con l’ora al passaggio del mouse, stato e velocità della linea. Passi, conferma dei movimenti e segni sono in [21-passi-movimento-e-segni](../21-passi-movimento-e-segni/README.md).

Ogni scheda mostra cliente, macchina, REC e il tempo. Se una scheda nascosta si chiude, un solo avviso lo dice e la sessione visibile non cambia. Se la registrazione era accesa, il file si salva e l’avviso lo dice. **Blocca console** nasconde anche questi dati.

La cornice attorno allo schermo dice chi comanda: blu quando mouse e tastiera vanno al cliente, gialla quando i comandi sono fermi o si aspetta una conferma, grigia in sola visione. In basso lo stesso stato è scritto a parole. **Rilascia mouse e tastiera** e Ctrl+Maiusc+F9 riportano i comandi a questo PC. La scorciatoia si cambia con `rilascia` in `ters-industry-tecnico.cfg`. Con un clic sullo schermo la tastiera va alla macchina, compresi Tab, Spazio, Invio, Esc, Ctrl e il tasto Windows. La combinazione Ctrl+Maiusc+F12 non parte verso la macchina. Dopo il consenso completo **Ctrl + Alt + Canc** chiede al servizio di inviare la sequenza; se la politica di Windows lo vieta, compare un avviso. **Riavvia il PC** chiede conferma e vale solo dopo il consenso completo. La ripresa è una sola, entro 10 minuti, con la stessa chiave macchina e solo per quel tecnico. Se la finestra perde il fuoco, i tasti premuti si rilasciano.

Dopo il consenso, mouse e tastiera concessi partono accesi. «Chiedi di riabilitarli» serve solo se il cliente li ha bloccati dopo. Oscuramento e blocco del mouse locale restano spenti se il consenso non è completo. Se il tecnico annulla l’attesa, la richiesta si chiude e non resta aperta per un consenso tardivo. Se Annulla e Consenti arrivano insieme, vince Annulla.

Se la rete cade, il programma si ricollega da solo entro `resume-secs` in `ters-industry-tecnico.cfg` (predefinito 120). Mouse e tastiera usati nel frattempo non partono. I comandi ripartono solo dopo la prima immagine aggiornata, con avviso finché l’immagine manca. Un comando di sessione resta «inviato» finché la macchina non conferma di averlo applicato. Dopo la ripresa il tecnico rimanda se REC deve restare acceso o spento, così una conferma persa non lascia REC acceso. Togliere la chiave chiude solo i collegamenti di quel tecnico, in ogni scheda.

I modelli di traduzione si caricano solo se il pacchetto è integro: un modello in cartella ma non elencato in `PACCHETTO.sha256` fa rifiutare tutto il pacchetto. Senza cartella dei modelli il programma si avvia, mostra il messaggio originale e dice che la traduzione non è installata.

Un codice sbagliato, scaduto, già usato o di un cliente non autorizzato mostra sempre lo stesso testo: «Codice non valido». Dopo 5 errori in 15 minuti: «Troppi tentativi».

## Passi

1. Chiave trovata da sola se ce n’è una. Con più chiavi la finestra chiede quale usare e non ne apre una in silenzio. Senza chiave valida il programma esce e non apre la finestra.
2. Incolla il codice, anche su più righe, oppure apri un’immagine con il QR. Un vecchio invito e un’immagine senza codice hanno ciascuno un messaggio. Continua.
3. Cliente trovato: la finestra dice se è una richiesta del cliente o l’invito di un collega, e mostra quanto manca alla scadenza secondo l’ora del server. Il nome e la macchina letti dal codice sono indicativi. Si parte dalla sola visione. Mouse e tastiera, o i file, si chiedono solo per questo cliente. Collegati o Annulla. Se il codice è scaduto, si chiede un codice nuovo.
4. Attesa del permesso del cliente (2 minuti, Annulla). Il nome resta indicativo finché il certificato non è controllato. La richiesta mostra macchina, identificativo e tempo rimasto secondo il server. Durante l’attesa si può tornare a una sessione già aperta. Se il consenso arriva mentre si lavora altrove, la nuova sessione resta nella scheda Ready e si apre solo con un clic. Se il collegamento fallisce dopo Collegati, la finestra distingue rifiuto, mancata risposta, rete, configurazione e stato incerto, e offre una copia tecnica senza codice, token o PIN.
5. Sessione: cliente e macchina confermati dal certificato, schermo del cliente, chat, file, Termina. Se il certificato non coincide con il nome del codice, la sessione non si apre e si chiede un codice nuovo. Il codice per un collega sta in **Altro**: il collega scrive quello, non il codice già usato dal cliente.
6. Fine: Termina apre il rapporto (problema, causa, soluzione, esito). Si salva e si termina, oppure si termina senza rapporto. Poi il riepilogo.

Non c’è una rubrica di macchine da aprire con un clic: ogni sessione parte dal codice del cliente.

## Schermate

Codice del cliente:

![Codice del cliente](01-codice.png)

Cliente trovato:

![Cliente trovato](02-cliente-trovato.png)

Attesa del permesso:

![Attesa del permesso](03-attesa-cliente.png)

Sessione:

![Sessione](04-sessione.png)

Finestra stretta:

![Finestra stretta](barra-compatta.png)

Comandi bloccati dal cliente:

![Comandi bloccati dal cliente](stato-controllo.png)

Menu Altro:

![Menu Altro](05-codice-invito.png)

Lista dei passi nella chat:

![Lista dei passi nella chat](09-chat-sessione.png)

Segni sullo schermo:

![Segni sullo schermo](10-annotazioni.png)

Fine e rapporto:

![Fine e rapporto](08-fine.png)

<!-- inizio-auto -->
## Aggiornamento automatico

Questa sezione la scrive `python scripts/documentazione.py --aggiorna`.
Il testo sopra e le schermate si rivedono a mano quando cambia il comportamento.

- Impronta dei sorgenti: `055a4478f599b5492837b6beae46e9c1de75dbba82e1699c2986e40d808862fe`
- Sorgenti: `crates/ui-tech`
- Programmi: `ters-industry-technician`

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
