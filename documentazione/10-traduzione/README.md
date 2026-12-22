# Traduzione della chat

La traduzione gira solo sul PC del tecnico, in locale, con modelli OPUS-MT (`candle`). Il centralino non vede i testi. L’originale resta sempre visibile.

Ciascuno sceglie la lingua della chat, anche a sessione aperta. Lingue: inglese, italiano, tedesco, francese, spagnolo, portoghese, polacco, rumeno, olandese, russo, ucraino, turco, cinese, hindi, swahili. Se manca un modello diretto si passa dall’inglese.

Le finestre dei programmi restano in inglese. La lingua scelta vale per i messaggi.

I termini protetti e il glossario evitano di tradurre codici macchina e nomi tecnici. I modelli stanno in un pacchetto con manifesto SHA-256; `ca-tool firma-modelli` lo firma.

Arabo è fuori finché il testo misto non si legge dritto.

## Schermate

Menu lingua nella chat del tecnico (qui: italiano; il cliente è in inglese):

![Lingua chat tecnico](lingua-chat-tecnico.png)

Menu lingua nella chat del cliente:

![Lingua chat cliente](lingua-chat-cliente.png)

Testi di sicurezza in Ctrl+K, con avviso se manca il testo nella lingua del cliente:

![Testi di sicurezza](testi-sicurezza.png)

In questa prova di laboratorio i modelli di traduzione non erano installati: la chat mostra l’avviso e tiene l’originale. La CI prova i modelli veri.

<!-- inizio-auto -->
## Aggiornamento automatico

Questa sezione la scrive `python scripts/documentazione.py --aggiorna`.
Il testo sopra e le schermate si rivedono a mano quando cambia il comportamento.

- Impronta dei sorgenti: `58d77afd9c8957086cad1251599265adeb90ce084e889a4b73450691b56974ef`
- Sorgenti: `crates/translate`, `scripts/prepara-modelli-traduzione.py`
- Programmi: `irss-ui-tech`

### Comandi di `irss-ui-tech`

```
irss-ui-tech: technician program (phase 0)

Commands:
  (none) | finestra [--config FILE]
      full window: insert the key and the PIN, paste the customer's code,
      choose the permissions, wait for «Accept» and work on the customer's screen.
      Settings in irss-tecnico.cfg next to the program (see docs/interfaccia-tecnico.md).
  assisti --server IP:PORT --cert-server FILE --usb DIR --pin P --radice FILE --revoche FILE --codice CODE [--profilo vista|controllo|completo] [--senza-finestra] [--cartella-file DIR] [--lingua CODE] [--modelli DIR] [--chiave-registri FILE]
      like the window, but all from the command line (automatic tests).
      --senza-finestra: chat and files only in the terminal. Received files and file
      log in --cartella-file (default: IRSS-ricevuti in the user's folder).
      --lingua: technician's chat language (default it). --modelli: folder of the OPUS-MT
      translation models (default: modelli-traduzione next to the program).
      --chiave-registri: public log key; at the end of the session the log is signed,
      encrypted and delivered to the broker (without it: readable copy only on this PC)
```

<!-- fine-auto -->
