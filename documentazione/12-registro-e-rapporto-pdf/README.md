# Registro di sessione e rapporto PDF

Ogni capo scrive un registro di sessione firmato e cifrato. Il centralino lo conserva senza leggerlo: in console si vedono solo nome, dimensione e SHA-256. `irss-ca-tool leggi-registro` apre un registro con la chiave dei registri.

Il registro contiene gli eventi e il testo dei messaggi, i file con dimensione, durata e SHA-256, la durata della sessione.

A fine sessione «Termina» sul tecnico apre il modulo del rapporto: problema, causa, soluzione, esito. «Salva rapporto» crea il PDF in `Documenti\Assistenza` sul PC del tecnico e invia i testi al cliente, che crea il suo PDF nella sua lingua, con le immagini della chat. Se la sessione è già chiusa, il modulo resta nel riepilogo, solo sul PC del tecnico.

Il registro eventi del centralino (chi ha fatto login, Accetta, console) è distinto: catena di hash, firme periodiche, consultabile dalla console.

## Schermate

Modulo del rapporto a fine sessione:

![Modulo rapporto](modulo-rapporto.png)

Modulo con alcuni campi compilati in laboratorio:

![Modulo parziale](modulo-parziale.png)

Riepilogo sul cliente:

![Riepilogo cliente](riepilogo-cliente.png)

Registro del centralino in console:

![Registro centralino](registro-centralino.png)

La prova a vista del PDF su Windows resta a Dima.
