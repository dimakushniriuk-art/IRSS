# Programma del cliente

`ters-industry-client` senza argomenti apre la finestra completa. Serve all’operatore davanti alla macchina: chiave valida, codice breve da dare all’assistenza, consenso completo o parziale, Termina. Senza chiave valida non parte nessuna assistenza. Se manca la configurazione, se ci sono più chiavi o se la chiave è lenta, la finestra lo dice e resta usabile. Non c’è PIN. In produzione TERS Industry rifiuta la radice e la chiave di laboratorio. All’avvio legge `attiva.txt` e, se un aggiornamento ha cambiato la versione attiva, riparte da quella cartella.

Il programma usa il servizio solo se è installato e il tubo risponde. Senza servizio resta il blocco 1. Se il servizio c’è ma non risponde, l’accesso completo si nega. Con servizio verificato il cliente chiede «Avvia» al servizio, che accende la rete se la chiave è presente. Il codice arriva sul tubo chat; dopo il consenso la finestra di sessione mostra il nome del tecnico, la chat nei due sensi e End. I messaggi sul tubo hanno lunghezza davanti. Su questo percorso Annulla, End, la combinazione e la chiusura della finestra mandano «Ferma» al servizio; se il tubo non risponde, l’errore si vede. A fine assistenza, rifiuto o stop la rete si chiude, il codice si cancella e si può chiedere un codice nuovo.

Impostazioni in `ters-industry-cliente.cfg` (centralino, certificato, radice, revoche, cartella file, `lingua-ui` = `it` o `en`). I comandi `qr` e `attendi` rifiutano il vecchio codice. Il comando `collega` prova il collegamento da terminale.

La finestra del codice è piccola, senza i bordi di Windows, e si sposta dalla testata. Dalla testata si cambiano lingua (italiano o inglese) e tema (chiaro o scuro). A macchina pronta il codice resta nascosto finché si preme «Mostra codice». Poi si vede grande, a gruppi di 4, tra gli archi del marchio, con copia, codice nuovo, nascondi, revoca, bozza email e tempo rimasto. Nascondere non revoca. Revoca emette un codice nuovo e il precedente non vale. La bozza email non dice che il messaggio è partito. Se il server non risponde prima del collegamento, la finestra lo dice e riprova da sola. Se il PC non sa disegnare finestre trasparenti, il programma riparte con lo sfondo pieno: funziona tutto, tranne i segni del tecnico sopra lo schermo.

## Passi

1. Chiave trovata da sola: chiave della macchina, oppure master dello stesso cliente dopo che il PC ha già visto la chiave macchina. Senza chiave valida la finestra chiede di inserirla e non parte l’assistenza. Più chiavi: messaggio e nessuna apertura.
2. Codice breve da dare al tecnico. All’inizio la macchina è pronta e il codice è nascosto. «Mostra codice» lo fa vedere. Copia non è automatica: c’è il pulsante. «Nascondi codice» lo toglie dallo schermo senza revocarlo. «Revoca codice» ne emette uno nuovo: il precedente non vale. «Apri bozza email» prepara il messaggio; l’invio resta a chi lo manda. Dopo un’ora, o dopo un rifiuto, nasce un codice nuovo finché la chiave resta inserita.
3. Richiesta del tecnico: la finestra avvisa e non passa davanti a chi sta scrivendo. «Apri richiesta» mostra nome, ruolo e azienda e dice che la condivisione parte solo dopo il consenso e il controllo del canale. Ci sono tre risposte con lo stesso peso: **Consenti tutto**, **Solo vedere** e **Rifiuta**. «Scelgo io che cosa può fare» apre la scelta fine: mouse, tastiera e file, ciascuno con la sua casella. Il cliente non può concedere più di quanto chiesto. Dopo l’invio le scelte non si cambiano: la finestra mostra il riepilogo, poi invio, verifica del canale e canale pronto. **Rifiuta** può ancora interrompere l’apertura. Senza risposta per 2 minuti la richiesta si rifiuta da sola. Il clic o il tasto vale solo se arriva da chi è davanti alla macchina.
4. Sessione: la finestra diventa una barra in alto, sempre in primo piano, con «… ti sta aiutando», **REC** quando si registra, **Blocca comandi** o **Riabilita comandi**, **Telefono**, **Chat**, **Dettagli** e **Termina**. La freccia la riduce a nome, REC e Termina. Sotto la barra compaiono, uno alla volta, gli avvisi e le domande: conferma di un movimento, collega che chiede di entrare, file da confermare, errori. Una cornice sottile attorno allo schermo dice sempre che qualcuno è collegato: blu se comanda, gialla se è fermo o aspetta, grigia se guarda. La chat è una finestra propria: si sposta, si riduce al solo passo da fare e si nasconde in una linguetta sul bordo. «Dettagli» mostra chi assiste, i permessi, **Revoca i file**, il tema e gli effetti. Termina chiude subito, senza domande. Se un tecnico registra, REC resta per tutta la durata, anche sullo schermo oscurato; la conferma vale solo se la barra è davvero mostrata. Mouse e tastiera partono accesi solo se il consenso li ha concessi.
5. Riepilogo a fine sessione.

Togliere la chiave del cliente chiude tutto, telefono e invitati compresi, entro 1 secondo. Il PC del cliente verifica da solo chiave e certificato, senza fidarsi del centralino. Il cliente può staccare il telefono sempre, anche con il mouse locale bloccato: vale solo un clic o un tasto di chi è davanti alla macchina. **Blocca comandi** e **Termina** stanno sulla barra, con testo intero e alti 48 punti. Termina resta visibile anche sullo schermo nero, insieme al nome del tecnico e alla combinazione di stop, e chiude subito, senza domande. Il blocco di mouse e tastiera del tecnico vale anche con la coda piena. Lo stop spegne insieme oscuramento, blocco, tasti, video e file. Con mouse locale bloccato conta il rettangolo di End sulla barra di sessione. `resume-secs` in `ters-industry-cliente.cfg` regola la ripresa dopo una caduta di rete (predefinito 120, da 30 a 600). La combinazione Ctrl+Maiusc+F12 tenuta per 2 secondi (`stop-hold-ms` in `ters-industry-cliente.cfg`) chiude allo stesso modo, anche con tastiera bloccata. Un clic o una combinazione inviati dal tecnico non chiudono. Con mouse locale bloccato, il mouse fisico può ancora raggiungere End.

## Schermate

Codice breve:

![Codice breve](01-codice.png)

Le tre risposte:

![Le tre risposte](02-richiesta.png)

Scelta fine dei permessi:

![Scelta fine dei permessi](05-parziale.png)

Sessione: barra, cornice e chat:

![Sessione: barra, cornice e chat](03-sessione.png)

Fine dell’assistenza:

![Fine dell’assistenza](04-riepilogo.png)

<!-- inizio-auto -->
## Aggiornamento automatico

Questa sezione la scrive `python scripts/documentazione.py --aggiorna`.
Il testo sopra e le schermate si rivedono a mano quando cambia il comportamento.

- Impronta dei sorgenti: `5d33f5125c363e0ac4d0a5cdd23bedd7b0ccd90352ac75c9b531fa602222b0c4`
- Sorgenti: `crates/ui-client`
- Programmi: `ters-industry-client`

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

<!-- fine-auto -->
