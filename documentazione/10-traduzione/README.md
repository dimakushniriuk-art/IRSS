# Traduzione della chat

La traduzione gira solo sul PC del tecnico, in locale, con modelli OPUS-MT (`candle`). Il centralino non vede i testi. L’originale resta sempre visibile.

Ciascuno sceglie la lingua della chat, anche a sessione aperta. Lingue: inglese, italiano, tedesco, francese, spagnolo, portoghese, polacco, rumeno, olandese, russo, ucraino, turco, cinese, hindi, swahili. Se manca un modello diretto si passa dall’inglese.

Le finestre dei programmi restano in inglese. La lingua scelta vale per i messaggi.

I termini protetti e il glossario evitano di tradurre codici macchina e nomi tecnici. I numeri si proteggono insieme a segno, confronto e unità («-5 °C», «≥ 6 bar»). Il glossario vale solo per la lingua del testo. I modelli stanno in un pacchetto con manifesto SHA-256; `ca-tool firma-modelli` lo firma. Un modello presente in cartella ma non elencato in `PACCHETTO.sha256` fa rifiutare tutto il pacchetto.

Il motore legge `model.shared.weight`. Se un modello OPUS-MT ha solo gli embedding (`embed_tokens`), li usa al posto di `shared`.

Arabo è fuori finché il testo misto non si legge dritto.

## Schermate

Menu lingua nella chat del tecnico (qui: italiano; il cliente è in inglese):

![Lingua chat tecnico](lingua-chat-tecnico.png)

Menu lingua nella chat del cliente:

![Lingua chat cliente](lingua-chat-cliente.png)

I testi di sicurezza e la ricerca Ctrl+K non ci sono più. La schermata sotto è della versione precedente.

![Testi di sicurezza, versione precedente](testi-sicurezza.png)

In questa prova di laboratorio i modelli di traduzione non erano installati: la chat mostra l’avviso e tiene l’originale. La CI prova i modelli veri.

<!-- inizio-auto -->
## Aggiornamento automatico

Questa sezione la scrive `python scripts/documentazione.py --aggiorna`.
Il testo sopra e le schermate si rivedono a mano quando cambia il comportamento.

- Impronta dei sorgenti: `ecb53fe96b421f41df4c29bde5e7989908b69005cdd832b8e5ca0c7066597a3b`
- Sorgenti: `crates/translate`, `scripts/prepara-modelli-traduzione.py`
- Programmi: `ters-ui-tech`

### Comandi di `ters-ui-tech`

```
ters-ui-tech: technician program (phase 0)

Commands:
  (none) | finestra [--config FILE]
      full window: insert the key and the PIN, paste the customer's code,
      choose the permissions, wait for «Accept» and work on the customer's screen.
      Settings in ters-tecnico.cfg next to the program (see docs/interfaccia-tecnico.md).
  assisti --server IP:PORT --cert-server FILE --usb DIR --pin P --radice FILE --revoche FILE --codice CODE [--profilo vista|controllo|completo] [--senza-finestra] [--cartella-file DIR] [--lingua CODE] [--modelli DIR] [--chiave-registri FILE]
      like the window, but all from the command line (automatic tests).
      --senza-finestra: chat and files only in the terminal. Received files and file
      log in --cartella-file (default: TERS-ricevuti in the user's folder).
      --lingua: technician's chat language (default it). --modelli: folder of the OPUS-MT
      translation models (default: modelli-traduzione next to the program).
      --chiave-registri: public log key; at the end of the session the log is signed,
      encrypted and delivered to the broker (without it: readable copy only on this PC)
```

<!-- fine-auto -->
