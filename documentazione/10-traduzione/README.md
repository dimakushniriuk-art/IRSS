# Traduzione della chat

La traduzione gira solo sul PC del tecnico, in locale, con modelli OPUS-MT (`candle`). Il centralino non vede i testi. L’originale resta sempre visibile.

Ciascuno sceglie la lingua della chat, anche a sessione aperta. Lingue: inglese, italiano, tedesco, francese, spagnolo, portoghese, polacco, rumeno, olandese, russo, ucraino, turco, cinese, hindi, swahili. Se manca un modello diretto si passa dall’inglese.

Le finestre dei programmi restano in inglese. La lingua scelta vale per i messaggi.

I termini protetti e il glossario evitano di tradurre codici macchina e nomi tecnici. I numeri si proteggono insieme a segno, confronto e unità («-5 °C», «≥ 6 bar»). Il glossario vale solo per la lingua del testo. I modelli stanno in un pacchetto con manifesto SHA-256; `ca-tool firma-modelli` lo firma. Un modello presente in cartella ma non elencato in `PACCHETTO.sha256` fa rifiutare tutto il pacchetto.

Il pacchetto Windows di prova si crea anche senza `modelli-traduzione`. Se la cartella c’è, `PREPARA-CHIAVETTE.bat` la copia sulla chiavetta del tecnico e `ters-industry-tecnico.cfg` punta lì. Senza modelli il programma del tecnico si avvia, mostra il messaggio originale e dice che la traduzione non è installata.

Il motore legge `model.shared.weight`. Se un modello OPUS-MT ha solo gli embedding (`embed_tokens`), li usa al posto di `shared`.

Arabo è fuori finché il testo misto non si legge dritto.

## Schermate

Menu lingua nella chat del tecnico (qui: italiano; il cliente è in inglese):

![Lingua chat tecnico](lingua-chat-tecnico.png)

Menu lingua nella chat del cliente:

![Lingua chat cliente](lingua-chat-cliente.png)

I testi di sicurezza e la ricerca Ctrl+K non ci sono più. La chat a destra tiene l’originale e la traduzione.

![Chat del tecnico](testi-sicurezza.png)

In questa prova di laboratorio i modelli di traduzione non erano installati: la chat mostra l’avviso e tiene l’originale. La CI prova i modelli veri.

<!-- inizio-auto -->
## Aggiornamento automatico

Questa sezione la scrive `python scripts/documentazione.py --aggiorna`.
Il testo sopra e le schermate si rivedono a mano quando cambia il comportamento.

- Impronta dei sorgenti: `5d24f478479be3e0bd14cdb51a7051bdf8f213da5ca834603aa5d98bdee0cd6f`
- Sorgenti: `crates/translate`, `scripts/prepara-modelli-traduzione.py`
- Programmi: `ters-industry-technician`

### Comandi di `ters-industry-technician`

```
ters-industry-technician: technician program (phase 0)

Commands:
  (none) | finestra [--config FILE]
      full window: insert the key, enter the customer's short code, connect
      after the customer allows access. Without a valid key no window appears.
      Settings in ters-industry-tecnico.cfg next to the program (see docs/interfaccia-tecnico.md).
  assisti --server IP:PORT --cert-server FILE --usb DIR --pin P --radice FILE --revoche FILE --codice CODE [--profilo vista|controllo|completo] [--senza-finestra] [--cartella-file DIR] [--lingua CODE] [--modelli DIR] [--chiave-registri FILE]
      like the window, but all from the command line (automatic tests).
      --senza-finestra: chat and files only in the terminal. Received files and file
      log in --cartella-file (default: TERS-Industry-ricevuti in the user's folder).
      --lingua: technician's chat language (default it). --modelli: folder of the OPUS-MT
      translation models (default: modelli-traduzione next to the program).
      --chiave-registri: public log key; at the end of the session the log is signed,
      encrypted and delivered to the broker (without it: readable copy only on this PC)
  collega --server IP:PORT --cert-server FILE --usb DIR --radice FILE --revoche FILE --codice CODE
      new connection with the customer's one-time code and simulated keys, no PIN.
      Looks up the code, sends the signed request, waits for consent and opens
      the encrypted channel.
```

<!-- fine-auto -->
