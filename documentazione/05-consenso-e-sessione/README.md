# Consenso e sessione

Una sessione si apre solo con tre prove: chiave del cliente nella macchina, chiave del tecnico, consenso del cliente. Il centralino non può aprire una sessione da solo.

La richiesta mostra nome, ruolo, macchina e azienda. Il cliente risponde con **Consenti tutto**, **Solo vedere** o **Rifiuta**, tre pulsanti con lo stesso peso, oppure sceglie da sé mouse, tastiera e file. Non può concedere più di quanto il tecnico ha chiesto. Dopo l’invio le scelte restano ferme e **Rifiuta** può interrompere l’apertura. Se il tecnico annulla, il cliente vede «Richiesta non più disponibile». Senza risposta entro 2 minuti vede «Tempo scaduto», non un rifiuto attribuito all’operatore.

Dopo «Consenti» mouse e tastiera partono accesi solo se il consenso li comprende e il dispositivo si apre. Se il dispositivo non parte, la finestra distingue il permesso concesso dal dispositivo non disponibile, mostra l’ultimo errore e resta in sola visione. Il tecnico vede lo stesso avviso. Schermo e Termina restano. Non c’è una seconda abilitazione. Il cliente può ancora bloccarli. Il tecnico può fermare il video e fermare i file, senza chiudere il collegamento. Oscuramento e blocco di mouse e touch locali partono solo con consenso completo. Sul cliente resta solo una barra in primo piano, che si sposta e non si riduce a icona, con nome del tecnico, REC, **Blocca comandi** e **Termina**; chat e avvisi si aprono quando servono. Il tecnico può chiedere al cliente di confermare un movimento: finché il cliente non risponde, il PC del cliente scarta ogni comando. Il blocco lascia il video. Il rettangolo di End visto dagli hook è quello della barra. REC si conferma solo se quella barra è davvero mostrata. **End** resta anche sullo schermo nero. Togliere la chiave del cliente, premere End o tenere Ctrl+Maiusc+F12 per 2 secondi chiude tutto sul PC della macchina. Se un tecnico toglie la sua chiave si chiude solo il suo collegamento: gli altri restano. Un evento inviato dal tecnico non preme End, non usa la combinazione e non attiva Consenti o Rifiuta, né con il puntatore né con la tastiera. Se gli hook del blocco locale non partono, oscuramento e blocco non si accettano: cliente e tecnico vengono avvisati e la sessione dopo riprova. Dopo lo stop, una nuova richiesta di oscuramento o blocco non vale fino a fine sessione. Un tasto o un pulsante premuto prima del blocco si può ancora rilasciare. Gli hook non vedono touch e penna come eventi propri: Windows può promuoverli a mouse e marcarli iniettati. La prova su un PC con schermo touch è nel collaudo manuale. La sessione non si chiude per durata. Una sessione collegata ma ferma resta aperta. Si chiude se qualcuno la chiude, una chiave viene tolta, un certificato scade, un soggetto viene bloccato, oppure se mancano i battiti di entrambi i capi oltre `abbandono-secs` (predefinito 900, minimo 601). Una caduta di rete riprende da sola, con gli stessi permessi, entro `resume-secs` (predefinito 120). Oltre quel tempo la sessione si chiude. I comandi passano solo dopo la prima immagine aggiornata, anche dopo la ripresa. Togliere la chiave del cliente chiude anche gli invitati entro 1 secondo. Il cliente può staccare il telefono anche mentre il mouse locale è bloccato. Se il tecnico registra, il cliente vede REC anche a schermo oscurato; senza quella conferma la registrazione non parte.

Chiudere la finestra del cliente termina la sessione e lascia il riepilogo: tecnico, durata, mouse e tastiera, file ricevuti e inviati. Un file rimasto in conferma, un trasferimento non finito, un file ancora in coda o un’istruzione non confermata restano scritti nel riepilogo.

Con la finestra in italiano la sessione mostra i comandi in italiano: chat, blocco, cartella dei ricevuti, gestore file e avvisi di rete. In inglese gli stessi comandi restano in inglese. Anche con la barra ridotta restano nome, REC e **Termina**. Tab arriva al campo chat, alle icone e ai pulsanti; il fuoco ha un contorno. Spazio può bloccare mouse e tastiera; la chat scrive il blocco una sola volta. Pausa file, pausa video, rete assente e ripresa lasciano ciascuna una riga di stato.

Il consenso firmato è completo oppure parziale. Nel parziale mouse, tastiera e file sono tre permessi separati: la macchina lascia passare solo il dispositivo concesso. La risposta è legata alla richiesta; una risposta tardiva non apre la richiesta successiva. Il rifiuto arriva anche con la coda piena. Se Annulla del tecnico e Consenti arrivano insieme, vince Annulla: TERS Industry chiude la richiesta. Un tecnico non può approvare al posto di chi è davanti alla macchina. Consenti, Rifiuta e End valgono solo con clic o tasto fisico. Se TERS Industry non può leggere l’origine, si nega. I tecnici successivi dello stesso intervento usano lo stesso consenso: il cliente non preme di nuovo. I comandi `attendi` e `assisti` rifiutano il vecchio codice. Le finestre di amministratore e il riavvio passano dal servizio Windows.

## Schermate

Le tre risposte:

![Le tre risposte](01-accetta-rifiuta.png)

Comandi bloccati dal cliente:

![Comandi bloccati dal cliente](02-secondo-consenso.png)

Mouse e tastiera concessi:

![Mouse e tastiera concessi](03-mouse-abilitato.png)

Tecnico in sessione:

![Tecnico in sessione](04-tecnico-in-sessione.png)

Fine sul cliente:

![Fine sul cliente](06-fine-cliente.png)

Fine sul tecnico, con il rapporto:

![Fine sul tecnico, con il rapporto](07-fine-tecnico.png)

<!-- inizio-auto -->
## Aggiornamento automatico

Questa sezione la scrive `python scripts/documentazione.py --aggiorna`.
Il testo sopra e le schermate si rivedono a mano quando cambia il comportamento.

- Impronta dei sorgenti: `2f82b4f80f57db92e2ba051fec799c51e8d2e45d3f877430c9c0e942b89ce680`
- Sorgenti: `crates/ui-client/src/window.rs`, `crates/ui-tech/src/viewer.rs`, `crates/server`, `crates/input`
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
