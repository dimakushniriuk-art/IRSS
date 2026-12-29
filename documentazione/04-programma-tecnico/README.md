# Programma del tecnico

`ters-industry-technician` senza argomenti apre la finestra completa. Il programma del tecnico usa il nero. Il tecnico inserisce la chiave, scrive il codice breve del cliente, vede nome e macchina, preme Collegati e attende il permesso. Senza chiave valida non appare nessuna finestra, e non si vedono cronologia né dati dei clienti. Non c’è PIN. In produzione TERS Industry rifiuta la radice e la chiave di laboratorio. All’avvio legge `attiva.txt` e, se un aggiornamento ha cambiato la versione attiva, riparte da quella cartella.

Impostazioni in `ters-industry-tecnico.cfg` (`lingua-ui` = `it` o `en`). Il comando `assisti` rifiuta il vecchio codice. Il comando `collega` prova il collegamento da terminale.

**Blocca console** nasconde codice, cronologia e schermo. Le sessioni restano aperte. **Sblocca** torna alla finestra solo se la chiave è ancora inserita. L’inattività non chiude la sessione.

La finestra si può mettere in italiano o in inglese dal selettore in alto. Sotto i 640 px la colonna di sinistra sparisce; sotto i 1100 px sparisce la colonna di destra. Ogni pagina si scorre. In sessione Adatta mostra tutto lo schermo del cliente nello spazio a sinistra; la barra sta sopra, a tutta larghezza. La chat sta in una colonna a destra, aperta all’avvio. Nella colonna stanno i partecipanti, l’invito, lo stato del mouse e «Ask for control». **Hide** riduce la chat a una striscia; il pulsante la riapre e mostra i messaggi non letti. Il telefono resta una finestra spostabile, a sinistra della chat.

La barra sta sopra lo schermo e non lo copre: il riquadro del video parte sotto. Restano sempre destinazione, stato, **Release** ed **End**. Sotto i 900 px, o con Ctrl+Maiusc+B, la barra è compatta: le altre azioni stanno in **More**. Nella barra intera i gruppi sono: pausa video, occhio, lucchetto (blocco mouse locale) e cartella; poi il pulsante **REC** (fotocamera e scritta insieme); poi schermo con nome e risoluzione, zoom a passi, scala, **Reset view**, Adatta, Riempi e 1:1; poi la penna per i segni sullo schermo; poi chat, telefono e invio file; infine **End**. Ogni icona ha bordo anche da spenta. Se i file non sono concessi, la cartella resta visibile in grigio. REC registra ciò che il tecnico vede, anche a schermo fermo o in pausa, e salva da sola un file WebM (VP8) nella cartella dei file ricevuti; un secondo clic ferma e salva. Il tecnico non chiede il permesso: la registrazione parte solo dopo che il PC del cliente conferma di mostrare REC, e si ferma se quella conferma si perde. La durata del file segue il tempo vero. Non ci sono ricerca né testi di sicurezza. I segni (freccia, rettangolo, ellisse, tratto, testo, passo numerato, quattro colori, annulla, cancella) restano solo sulla finestra del tecnico: non viaggiano sul canale e non arrivano al cliente. Mentre si disegna, il mouse resta su questo PC.

Ogni scheda mostra cliente, macchina, REC e il tempo. Se una scheda nascosta si chiude, un solo avviso lo dice e la sessione visibile non cambia. Se la registrazione era accesa, il file si salva e l’avviso lo dice. **Blocca console** nasconde anche questi dati.

La barra dice sempre dove vanno i tasti: **You can control** e **Keys: this PC** se il cliente ha concesso mouse e tastiera ma si scrive ancora in locale; **You are controlling** e **Keys: customer** dopo un clic sullo schermo; **Colleague controlling** se il comando è di un collega; **View only** senza permesso. **Release** e Ctrl+Maiusc+F9 riportano mouse e tastiera a questo PC. La scorciatoia si cambia con `rilascia` in `ters-industry-tecnico.cfg`. Con un clic sullo schermo la tastiera va alla macchina, compresi Tab, Spazio, Invio, Esc, Ctrl e il tasto Windows. La combinazione Ctrl+Maiusc+F12 non parte verso la macchina. Dopo il consenso completo il pulsante **Ctrl+Alt+Canc** chiede al servizio di inviare la sequenza. Se la politica di Windows lo vieta, compare un avviso e nient'altro. Il pulsante **Riavvio / Restart** vale solo dopo il consenso completo. La ripresa è una sola, entro 10 minuti, con la stessa chiave macchina e solo per quel tecnico. Se la finestra perde il fuoco, i tasti premuti si rilasciano.

Dopo il consenso, mouse e tastiera concessi partono accesi. «Ask for control» serve solo se il cliente li ha bloccati dopo. Oscuramento e blocco del mouse locale restano spenti se il consenso non è completo. Se il tecnico annulla l’attesa, la richiesta si chiude e non resta aperta per un consenso tardivo. Se Annulla e Consenti arrivano insieme, vince Annulla.

Se la rete cade, il programma si ricollega da solo entro `resume-secs` in `ters-industry-tecnico.cfg` (predefinito 120). Mouse e tastiera usati nel frattempo non partono. I comandi ripartono solo dopo la prima immagine aggiornata, con avviso finché l’immagine manca. Un comando di sessione resta «inviato» finché la macchina non conferma di averlo applicato. Dopo la ripresa il tecnico rimanda se REC deve restare acceso o spento, così una conferma persa non lascia REC acceso. Togliere la chiave chiude solo i collegamenti di quel tecnico, in ogni scheda.

I modelli di traduzione si caricano solo se il pacchetto è integro: un modello in cartella ma non elencato in `PACCHETTO.sha256` fa rifiutare tutto il pacchetto. Senza cartella dei modelli il programma si avvia, mostra il messaggio originale e dice che la traduzione non è installata.

Un codice sbagliato, scaduto, già usato o di un cliente non autorizzato mostra sempre lo stesso testo: «Codice non valido». Dopo 5 errori in 15 minuti: «Troppi tentativi».

## Passi

1. Chiave trovata da sola se ce n’è una. Con più chiavi la finestra chiede quale usare e non ne apre una in silenzio. Senza chiave valida il programma esce e non apre la finestra.
2. Incolla il codice, anche su più righe, oppure apri un’immagine con il QR. Un vecchio invito e un’immagine senza codice hanno ciascuno un messaggio. Continua.
3. Cliente trovato: la finestra dice se è una richiesta del cliente o l’invito di un collega, e mostra quanto manca alla scadenza secondo l’ora del server. Il nome e la macchina letti dal codice sono indicativi. Si parte dalla sola visione. Mouse e tastiera, o i file, si chiedono solo per questo cliente. Collegati o Annulla. Se il codice è scaduto, si chiede un codice nuovo.
4. Attesa del permesso del cliente (2 minuti, Annulla). Il nome resta indicativo finché il certificato non è controllato. La richiesta mostra macchina, identificativo e tempo rimasto secondo il server. Durante l’attesa si può tornare a una sessione già aperta. Se il consenso arriva mentre si lavora altrove, la nuova sessione resta nella scheda Ready e si apre solo con un clic. Se il collegamento fallisce dopo Collegati, la finestra distingue rifiuto, mancata risposta, rete, configurazione e stato incerto, e offre una copia tecnica senza codice, token o PIN.
5. Sessione: cliente e macchina confermati dal certificato, schermo del cliente, chat a destra, file, Termina. Se il certificato non coincide con il nome del codice, la sessione non si apre e si chiede un codice nuovo. Nella colonna della chat compare il codice di invito per un collega. Il collega scrive quel codice, non il codice già usato dal cliente.
6. Fine: riepilogo e modulo del rapporto PDF.

Non c’è una rubrica di macchine da aprire con un clic: ogni sessione parte dal codice del cliente.

## Schermate

![Codice del cliente](01-codice.png)

![Cliente trovato](02-cliente-trovato.png)

![Attesa del permesso](03-attesa-cliente.png)

![Sessione](04-sessione.png)

A 800 px la barra compatta lascia visibile il bordo alto dello schermo remoto:

![Barra compatta](barra-compatta.png)

Durante il controllo la barra dice che i tasti vanno al cliente:

![Stato del controllo](stato-controllo.png)

Codice di invito nella colonna della chat, dopo il primo collegamento:

![Codice di invito](05-codice-invito.png)

Chat a destra, con partecipanti e stato del mouse:

![Chat della sessione](09-chat-sessione.png)

La ricerca Ctrl+K non c’è più. Il telefono si apre a sinistra della colonna della chat.

![Chat e telefono](07-ctrlk.png)

Segni sullo schermo del tecnico (restano su questo PC):

![Annotazioni locali](10-annotazioni.png)

![Fine sessione](08-fine.png)

<!-- inizio-auto -->
## Aggiornamento automatico

Questa sezione la scrive `python scripts/documentazione.py --aggiorna`.
Il testo sopra e le schermate si rivedono a mano quando cambia il comportamento.

- Impronta dei sorgenti: `32b2121f1d65b720c2aa30644d5d433f7994aa9c63f421da0f07b5898cd9e7c6`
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
