# Centralino e canale cifrato

`irss-server avvia` tiene centralino e relay sulla stessa porta. Il centralino fa incontrare tecnico e macchina. Il relay inoltra i pacchetti e non legge schermo, chat, file né registri di sessione.

Dopo «Accetta» i due capi aprono un canale TLS 1.3 da capo a capo, legato alle chiavi hardware (firma dell’exporter TLS). Il relay resta cieco.

Il certificato del centralino resta lo stesso ai riavvii. I codici usati e l’archivio stanno in SQLite (`dati/centralino.sqlite`). Il registro eventi è a catena di hash.

## Schermate

Avvio del centralino di laboratorio:

![Avvio centralino](avvio-centralino.png)

Comandi di `irss-server`:

![Comandi server](comandi-server.png)

Attesa del tecnico dopo l’invio del codice:

![Attesa](attesa-dopo-codice.png)

Sessioni viste dalla console (il centralino vede i nomi, non i contenuti):

![Sessioni aperte](sessioni-aperte.png)
