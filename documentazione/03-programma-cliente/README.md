# Programma del cliente

`ters-industry-client` senza argomenti apre la finestra completa. Serve all’operatore davanti alla macchina: chiave valida, codice breve da dare all’assistenza, consenso completo o parziale, Termina. Senza chiave valida non parte nessuna assistenza. Se manca la configurazione, se ci sono più chiavi o se la chiave è lenta, la finestra lo dice e resta usabile. Non c’è PIN. In produzione TERS Industry rifiuta la radice e la chiave di laboratorio. All’avvio legge `attiva.txt` e, se un aggiornamento ha cambiato la versione attiva, riparte da quella cartella.

Il programma usa il servizio solo se è installato e il tubo risponde. Senza servizio resta il blocco 1. Se il servizio c’è ma non risponde, l’accesso completo si nega. Con servizio verificato il cliente chiede «Avvia» al servizio, che accende la rete se la chiave è presente. Il codice arriva sul tubo chat; dopo il consenso la finestra di sessione mostra il nome del tecnico, la chat nei due sensi e End. I messaggi sul tubo hanno lunghezza davanti. Su questo percorso Annulla, End, la combinazione e la chiusura della finestra mandano «Ferma» al servizio; se il tubo non risponde, l’errore si vede. A fine assistenza, rifiuto o stop la rete si chiude, il codice si cancella e si può chiedere un codice nuovo.

Impostazioni in `ters-industry-cliente.cfg` (centralino, certificato, radice, revoche, cartella file, `lingua-ui` = `it` o `en`). I comandi `qr` e `attendi` rifiutano il vecchio codice. Il comando `collega` prova il collegamento da terminale.

La finestra si può mettere in italiano o in inglese dal selettore in alto. Ogni pagina resta nel riquadro: si scorre se la finestra è bassa o stretta. A macchina pronta il codice resta nascosto finché si preme «Mostra codice». Poi si vede grande, a gruppi di 4, con il tempo, la macchina, copia, codice nuovo, nascondi, revoca e bozza email. Nascondere non revoca. Revoca emette un codice nuovo e il precedente non vale. La bozza email non dice che il messaggio è partito. Se il centralino non risponde prima del collegamento, la finestra lo dice e riprova da sola. Il programma del cliente usa il blu `#1F78F0`. Il QR del telefono resta, un invito per ogni collegamento, e non autorizza il tecnico. La sessione resta nella lingua scelta nella finestra.

## Passi

1. Chiave trovata da sola: chiave della macchina, oppure master dello stesso cliente dopo che il PC ha già visto la chiave macchina. Senza chiave valida la finestra chiede di inserirla e non parte l’assistenza. Più chiavi: messaggio e nessuna apertura.
2. Codice breve da dare al tecnico. All’inizio la macchina è pronta e il codice è nascosto. «Mostra codice» lo fa vedere. Copia non è automatica: c’è il pulsante. «Nascondi codice» lo toglie dallo schermo senza revocarlo. «Revoca codice» ne emette uno nuovo: il precedente non vale. «Apri bozza email» prepara il messaggio; l’invio resta a chi lo manda. Dopo un’ora, o dopo un rifiuto, nasce un codice nuovo finché la chiave resta inserita.
3. Richiesta del tecnico: la finestra avvisa e non passa davanti a chi sta scrivendo. «Apri richiesta» mostra nome, ruolo e azienda verificati, «Richiesta da … per …», e dice che la condivisione parte solo dopo il consenso e il controllo del canale. Se il tecnico non si riconosce, si preme Rifiuta. **Consenti accesso completo** abilita schermo, mouse, tastiera e file. **Parziale** mostra le icone: il video resta sempre acceso; mouse, tastiera e file si accendono con un clic, ciascuno a parte. Con mouse, tastiera e file spenti il pulsante dice **Condividi solo lo schermo**. Se si accendono solo i file, dice **Condividi schermo e file**. **Rifiuta** resta visibile. Dopo l’invio le scelte non si cambiano: la finestra mostra il riepilogo, poi invio, verifica del canale e canale pronto. **Rifiuta** può ancora interrompere l’apertura: il desktop non si apre e il tecnico non entra. Se il tecnico annulla, compare una sola volta «Richiesta non più disponibile». Se passano 2 minuti senza risposta, compare «Tempo scaduto». **Rifiuta** chiude la richiesta. Il clic o il tasto vale solo se arriva da chi è davanti alla macchina: un puntatore o un tasto inviato dal tecnico non consente e non rifiuta. Ogni risposta è legata a quella richiesta. Il codice è grande, a gruppi di 4, con il pulsante per copiarlo.
4. Sessione: una piccola barra resta in primo piano, spostabile e non riducibile a icona, con il nome del tecnico, **REC** quando registra, **Blocca comandi** e **Termina assistenza**. Le stesse azioni stanno in alto nella finestra. Il blocco lascia lo schermo. Termina chiude subito la sessione. End, combinazione e stop mandano anche «Ferma» al servizio, se il tubo risponde. Se un tecnico registra, **REC** resta per tutta la durata, anche sullo schermo oscurato. La conferma vale solo se la barra è davvero mostrata. REC compare prima del primo fotogramma registrato e sparisce solo a registrazione finita. Mouse e tastiera partono accesi solo se il consenso li ha concessi. Non c’è una seconda abilitazione. Il cliente può bloccarli dopo. Appena il tecnico entra, la chat comune (`ChatWindow`) sta in una colonna a destra, aperta. **Hide** la riduce a una striscia con il pulsante della chat. Subito dopo nasce un codice di invito nuovo, mandato solo sul canale cifrato. Un secondo tecnico entra senza un nuovo clic del cliente: compare l’avviso con il suo nome e riceve al massimo i permessi già dati. L’elenco mostra i collegati. Oscuramento e blocco del mouse locale richiedono il consenso completo.
5. Riepilogo a fine sessione.

Togliere la chiave del cliente chiude tutto, telefono e invitati compresi, entro 1 secondo. Il PC del cliente verifica da solo chiave e certificato, senza fidarsi del centralino. Il cliente può staccare il telefono sempre, anche con il mouse locale bloccato: vale solo un clic o un tasto di chi è davanti alla macchina. **Blocca comandi** e **Termina assistenza** stanno in alto, con testo intero e alti almeno 48 punti. Resta visibile anche sullo schermo nero, insieme al nome del tecnico e alla combinazione di stop, e chiude subito, senza domande. Il blocco di mouse e tastiera del tecnico vale anche con la coda piena. Lo stop spegne insieme oscuramento, blocco, tasti, video e file. Con mouse locale bloccato conta il rettangolo di End sulla barra di sessione. `resume-secs` in `ters-industry-cliente.cfg` regola la ripresa dopo una caduta di rete (predefinito 120, da 30 a 600). La combinazione Ctrl+Maiusc+F12 tenuta per 2 secondi (`stop-hold-ms` in `ters-industry-cliente.cfg`) chiude allo stesso modo, anche con tastiera bloccata. Un clic o una combinazione inviati dal tecnico non chiudono. Con mouse locale bloccato, il mouse fisico può ancora raggiungere End.

## Schermate

![Codice breve](01-codice.png)

![Richiesta: accesso completo o parziale](02-richiesta.png)

![Consenso parziale](05-parziale.png)

![Sessione con mouse abilitato](03-sessione.png)

![Riepilogo](04-riepilogo.png)

<!-- inizio-auto -->
## Aggiornamento automatico

Questa sezione la scrive `python scripts/documentazione.py --aggiorna`.
Il testo sopra e le schermate si rivedono a mano quando cambia il comportamento.

- Impronta dei sorgenti: `4b6bdefc3fd394ad6e12aa5ab07118533b6510f6fc5495585b43de722487a0ac`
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
