# Trasferimento file

Se il cliente concede i file, tecnico e cliente possono scambiarsi file e cartelle nei due sensi. Ogni file viaggia a blocchi da 1 MiB, con SHA-256 calcolato durante il passaggio e ripresa se il trasferimento si interrompe.

I nomi restano dentro la cartella di arrivo. I collegamenti simbolici si saltano. Una cartella arriva file per file, con la stessa struttura.

Nella finestra: scelta del file o della cartella, coda, avanzamento, annulla, gestore a due colonne (questo PC e cartella di arrivo dell’altro capo). Si può anche trascinare un file nella finestra.

Il permesso file si chiede all’inizio e il cliente lo conferma nella finestra «Accetta». Senza quel permesso i file non passano.

## Schermate

Il tecnico chiede anche i file:

![Permesso file](permesso-file.png)

Il cliente vede il permesso file nella richiesta:

![Cliente consente i file](cliente-consente-file.png)

Barra file nella sessione del tecnico (percorso, Invia file, Scegli file, cartella, File):

![Barra file del tecnico](barra-file-tecnico.png)

Chat del cliente con i comandi file in basso (Invia file, Scegli file, cartella):

![Chat e file del cliente](cliente-chat-e-file.png)

In laboratorio il trascinamento e i dialoghi di Windows restano da provare sul PC di Dima.
