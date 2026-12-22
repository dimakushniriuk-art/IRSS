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
