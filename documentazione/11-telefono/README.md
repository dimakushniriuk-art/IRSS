# Video e audio dal telefono

Durante la sessione il cliente può mostrare la macchina con la fotocamera del telefono e parlare con il tecnico. Non serve un’app: si apre una pagina nel browser.

Il QR compare sul PC del cliente («Connect phone»). Il tecnico chiede il telefono dalla barra. A fine sessione il telefono si chiude. Il cliente può staccarlo sempre: con mouse locale bloccato, il clic fisico sul pulsante di distacco passa. La finestra del telefono si apre a sinistra della colonna della chat. Il video va solo al tecnico collegato e non viene registrato. L’audio è nei due sensi.

«Nascondi codice» toglie il QR dalla finestra e il codice resta valido fino alla scadenza. «Revoca codice» chiude l’invito: il QR sparisce e quel codice non vale più.

Il centralino inoltra la pagina e i pacchetti media; non legge il video. L’invito nel QR contiene id, segreto e impronta: telefono e tecnico si verificano a vicenda. Una riga `a=fingerprint` scritta in modo anomalo fa rifiutare l’offerta, come sul tecnico. Il QR si crea su richiesta, vale una volta e dura 2 minuti. Un QR usato, scaduto o revocato è rifiutato. La pagina senza codice dice che il codice non è valido. Un codice usato, scaduto o revocato dice che non vale più e chiede di inquadrare il QR nuovo sul PC della macchina. Il telefono invia solo video e voce. Se il telefono nega il microfono, anche la fotocamera si spegne. La pagina accetta al massimo 32 connessioni aperte dallo stesso indirizzo, e 512 in tutto.

La finestra del server e `AVVIA-SERVER.bat` accendono la pagina HTTPS sulla porta 8443 e il media UDP 3478, con un certificato di prova. Sul telefono va accettato l’avviso del certificato. In produzione resta il dominio HTTPS di Dima. I telefoni veri restano da provare. La pagina si scorre e, sotto i 420 px, i pulsanti della sessione vanno su due colonne.

## Schermate

QR del telefono sul PC del cliente:

![QR telefono](qr-sul-pc-cliente.png)

Pagina del telefono senza un invito valido (codice mancante o già usato):

![Pagina telefono](pagina-telefono.png)

Il tecnico vede che il cliente ha aperto l’invito del telefono:

![Invito visto dal tecnico](invito-visto-dal-tecnico.png)

Porte web e media del centralino di laboratorio:

![Porte web e media](porte-web-e-media.png)

<!-- inizio-auto -->
## Aggiornamento automatico

Questa sezione la scrive `python scripts/documentazione.py --aggiorna`.
Il testo sopra e le schermate si rivedono a mano quando cambia il comportamento.

- Impronta dei sorgenti: `42f7185a783d7695a4d82006d39cc93f9098fae66666b0552f1cc0766f820145`
- Sorgenti: `crates/phone`, `crates/server/src/web.rs`
- Programmi: `ters-industry-server`, `ters-industry-client`, `ters-industry-technician`

### Comandi di `ters-industry-server`

```
ters-industry-server: centralino (fase 0)

Comandi:
  (nessuno) | finestra [--config FILE]
      apre la finestra del centralino e lo accende. Senza --config legge
      ters-industry-server.cfg accanto al programma; se manca, usa ca/, dati/ e
      server.der nella cartella del programma e ascolta su 127.0.0.1:4433.
      Il server non crea la CA: servono radice e revoche già firmate.
      La finestra accende anche la pagina HTTPS del telefono (porta 8443)
      e il relay media (UDP 3478), con un certificato di prova.
  avvia --ascolta IP:PORTA --cert-server FILE --radice FILE --revoche FILE --dati DIR [--profilo laboratorio|produzione]
      avvia centralino + relay (QUIC e TCP sulla stessa porta). Il certificato e la
      chiave restano gli stessi ai riavvii (chiave: FILE.key, oppure --chiave-server).
      --nome DOMINIO aggiunge il nome al certificato (solo alla prima creazione).
      In DIR: centralino.sqlite (archivio), registro.log (a catena di hash) e
      backup/. I file della fase 0 (codici-usati.txt, registri-sessione) si migrano
      al primo avvio. L'elenco di revoca viene ricaricato quando il file cambia.
      Cellulare del cliente (facoltativo):
        --web IP:PORTA --web-cert FILE.pem --web-chiave FILE.pem   pagina HTTPS per il telefono
        --media IP:PORTA [--media-pubblico IP:PORTA]               porta UDP per video e audio
        --web-indirizzo https://dominio   indirizzo pubblico della pagina (per il QR)
      Senza --web-cert la pagina va in HTTP solo su un indirizzo locale (prove).
      Firma periodica del registro: --chiave-firme FILE (se manca, DIR/firme-registro.key).
      Nessuna console web: il server si gestisce solo davanti al PC.
  manutenzione --dati DIR [--fine]
      ferma le nuove assistenze. --fine le riapre. Le sessioni aperte restano
  servizio
      parte come servizio Windows. La finestra resta per le dimostrazioni
  query-servizio
      dice se il servizio del server è installato
  install-servizio
      installa il servizio ad avvio automatico. I dati restano nella cartella
  remove-servizio
      toglie il servizio. Non cancella archivio, registro né certificati
  backup --dati DIR
      copia di sicurezza dell'archivio in DIR/backup
  ripristina --dati DIR [--da FILE]
      ripristina l'archivio dall'ultima copia o da FILE (centralino spento)
  blocca --dati DIR --radice FILE --revoche FILE --soggetto NOME [--motivo TESTO]
      blocca una macchina o un tecnico (centralino spento)
  sblocca --dati DIR --radice FILE --revoche FILE --soggetto NOME
      toglie il blocco (centralino spento)
  verifica-registro --dati DIR
      controlla catena di hash e firme periodiche
  verifica-log-giornaliero --dati DIR
      controlla il log giornaliero e dice la prima riga alterata
  esporta-registro --dati DIR --uscita FILE
      copia registro e firme per un controllo; il registro non si modifica
  firma-console --usb DIR --sfida HEX
      firma una sfida con la chiave dell'amministratore (feature sim-usb)
  prova-sessione
      rifiutato: il vecchio codice di assistenza non si usa più
```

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
