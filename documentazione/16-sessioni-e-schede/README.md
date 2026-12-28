# Fino a 100 sessioni e schede

Il centralino tiene fino a 100 sessioni aperte. Il relay ha una prova di carico con 100 coppie. Ogni sessione ha un tetto di banda di 50 MB/s per senso.

Il tecnico può seguire più macchine in schede. Ogni scheda mostra cliente, macchina, permessi, comando o sola visione, file, telefono.

Quando si passa a un'altra scheda il microfono del telefono si spegne. Chiudere la finestra con altre sessioni aperte chiede conferma («Other sessions are still open») e le termina.

La cronologia sul PC del tecnico (`Recent sessions`) è solo memoria locale: per ricollegarsi serve sempre un codice nuovo del cliente.

Revoca o blocco chiudono subito le sessioni di quel soggetto. Durata e inattività non chiudono la sessione. Togliere la chiave del tecnico chiude le sue schede; le sessioni degli altri tecnici restano.

## Schermate

Salute del centralino, con il conteggio delle sessioni aperte:

![Salute sessioni](salute-sessioni.png)

Elenco sessioni in console:

![Elenco sessioni](elenco-sessioni.png)

Chiusura della finestra con un’altra sessione aperta:

![Altre sessioni aperte](altre-sessioni-aperte.png)

Cronologia nel programma del tecnico:

![Cronologia tecnico](cronologia-tecnico.png)

Indicatori della sessione (vedere, comando, file, schermo, chat a destra, Termina):

![Indicatori sessione](indicatori-sessione.png)

<!-- inizio-auto -->
## Aggiornamento automatico

Questa sezione la scrive `python scripts/documentazione.py --aggiorna`.
Il testo sopra e le schermate si rivedono a mano quando cambia il comportamento.

- Impronta dei sorgenti: `13ebc82e4402cf627ac7dfc67e5eba6e4eb913c09918e1f8e23d73456d0ff83e`
- Sorgenti: `crates/server`, `crates/transport`, `crates/ui-tech`
- Programmi: `ters-industry-server`, `ters-industry-technician`

### Comandi di `ters-industry-server`

```
(aiuto non letto: [WinError 193] %1 non è un'applicazione di Win32 valida)
```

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
