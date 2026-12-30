# Trasferimento file

Se il cliente concede i file, tecnico e cliente possono scambiarsi file e cartelle nei due sensi. Ogni file viaggia a blocchi da 1 MiB, con SHA-256 calcolato durante il passaggio e ripresa se il trasferimento si interrompe. Il mittente legge un blocco alla volta: un disco lento non tiene tutto il file in memoria. La scelta del file o della cartella avviene fuori dal filo della finestra, così la finestra continua a disegnare.

Dopo una caduta di rete il file riparte da dove era arrivato. In ricezione resta libero almeno il 5% del disco.

Solo il PC del cliente mostra e dà i file della sua cartella di arrivo: quella del tecnico contiene file di clienti diversi. I registri di sessione non si possono elencare né prelevare.

I nomi restano dentro la cartella di arrivo. I collegamenti simbolici si saltano. Una cartella arriva file per file, con la stessa struttura.

Nella finestra: scelta del file o della cartella, coda, avanzamento, annulla, gestore a due colonne (questo PC e cartella di arrivo dell’altro capo). Sotto i 560 px le due colonne si impilano e il gestore si scorre. Si può anche trascinare un file nella finestra.

Il permesso file si chiede all’inizio e il cliente lo conferma nella finestra «Accetta». Senza quel permesso i file non passano. Durante la sessione il tecnico può fermare i file nei due sensi dalla barra; il cliente vede «File in pausa dal tecnico» oppure «Files paused by the technician», secondo la lingua della finestra. Il gestore a due colonne usa la stessa lingua: «Questo PC» / «This PC», «Invia il selezionato» / «Send selected».

Sulla tessera File il cliente legge se i file erano concessi all’inizio e se lo scambio è attivo, in pausa o revocato su questo PC. «Revoca i file» ferma i trasferimenti e il tecnico non può riaccenderli. Un file trascinato o un’immagine incollata parte solo dopo «Invia»; «Annulla» non manda nulla. Se la coda è piena, il testo resta e si può riprovare. La cartella di arrivo ha «Apri cartella». Un nome già presente arriva come «nome (1)».

## Schermate

Il tecnico chiede anche i file:

![Permesso file](permesso-file.png)

Il cliente vede il permesso file nella richiesta:

![Cliente consente i file](cliente-consente-file.png)

Colonna della chat del tecnico, con i comandi file in basso (percorso, Invia file, cartella):

![Barra file del tecnico](barra-file-tecnico.png)

Chat del cliente a destra, con i comandi file in basso (Invia file, cartella):

![Chat e file del cliente](cliente-chat-e-file.png)

In laboratorio il trascinamento e i dialoghi di Windows restano da provare sul PC di Dima.

<!-- inizio-auto -->
## Aggiornamento automatico

Questa sezione la scrive `python scripts/documentazione.py --aggiorna`.
Il testo sopra e le schermate si rivedono a mano quando cambia il comportamento.

- Impronta dei sorgenti: `424f8b0872c9c6cdacf0422945dd11dab8eb26c30468a624e7359b82af67763d`
- Sorgenti: `crates/files`, `crates/ui-common`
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
