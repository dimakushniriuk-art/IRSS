# Programma del cliente

`irss-ui-client` senza argomenti apre la finestra completa. Serve all’operatore davanti alla macchina: chiave, PIN, codice al tecnico, Accetta o Rifiuta, consenso a mouse e tastiera, Termina.

Impostazioni in `irss-cliente.cfg` (centralino, certificato, radice, revoche, cartella file). I comandi `qr` e `attendi` restano per le prove.

La finestra è in inglese.

## Passi

1. Chiave trovata e PIN.
2. Codice QR da dare al tecnico.
3. Richiesta del tecnico: Accetta o Rifiuta, con i permessi.
4. Sessione: mouse e tastiera del tecnico restano bloccati finché il cliente non li abilita.
5. Riepilogo a fine sessione.

Togliere la chiave chiude tutto. Termina chiude subito, senza domande.

## Schermate

![PIN](01-pin.png)

![PIN inserito](02-pin-inserito.png)

![Codice QR](03-codice-qr.png)

![Richiesta del tecnico](04-richiesta.png)

![Sessione con mouse abilitato](05-sessione.png)

![Riepilogo](06-riepilogo.png)
