# Installatore e aggiornamenti firmati

`irss-installer` copia i programmi del pilota, gli script e i modelli di traduzione se presenti. Non chiede privilegi di amministratore se la destinazione è scrivibile. Per ora l’installatore del pilota può stare senza firma Authenticode: Dima ha detto di aspettare il certificato.

Gli aggiornamenti passano da un manifesto firmato offline. `irss-updater` verifica firma, scadenza, versione (niente downgrade) e SHA-256 di ogni file. `scarica` prende manifesto e file dal centralino. I file vanno in `versioni/` e la nuova versione diventa attiva.

La chiave degli aggiornamenti in sviluppo è un file. In produzione deve stare offline, su hardware.

## Schermate

Comandi di `irss-installer` e `irss-updater`:

![Comandi installatore e aggiornamenti](comandi.png)

L’installazione sul PC Windows di Dima resta da collaudare. L’obiettivo client sotto 15 MB non è ancora raggiunto (finestra di laboratorio circa 26 MB cliente e 36 MB tecnico, dopo strip).
