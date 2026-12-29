# Centralino e canale cifrato

`ters-industry-server` senza argomenti apre la finestra e accende centralino e relay sulla stessa porta. Se Windows rifiuta quella porta (errore 10013), il bind riprova. `ters-industry-server avvia` fa lo stesso da terminale. Il centralino fa incontrare tecnico e macchina. Il relay inoltra i pacchetti e non legge schermo, chat, file né registri di sessione. Di ogni assistenza restano solo tecnico, macchina, inizio e fine. Il nome del cliente non si conserva. Dei registri nuovi il centralino non tiene il contenuto. I registri già conservati restano. In produzione TERS Industry rifiuta la radice di laboratorio.

Dopo «Accetta» i due capi aprono un canale TLS 1.3 da capo a capo, legato alle chiavi hardware (firma dell’exporter TLS). Il relay resta cieco.

Lo schermo viaggia su datagrammi cifrati. I pezzi possono arrivare fuori ordine: si ricompongono e si consegnano in sequenza. Un datagramma più vecchio dell’ultimo consegnato si ignora. Se un pezzo manca davvero, oltre la finestra di riordino, si chiede un fotogramma intero, al più ogni 250 ms. Se i datagrammi continuano a non arrivare interi, o uno dei due capi è su TCP, lo schermo passa al flusso ordinato.

I byte di schermo arrivati su datagrammi tornano al mittente sul flusso ordinato. Con quella misura la banda del video sale quando la rete porta di più, invece di restare a circa 300 kbit/s.

Dopo una caduta la stessa sessione riprende: chat e file continuano, i comandi del tecnico dati nel frattempo si scartano. Sul ripiego TCP, se un capo rientra mentre la sua attesa precedente è ancora nel relay, il relay chiude il socket vecchio: resta valida solo la connessione nuova.

Un elenco di revoca più vecchio di quello in uso si rifiuta. Una cartella dei dati può essere usata da un solo centralino alla volta.

Il certificato del centralino resta lo stesso ai riavvii. I codici usati del QR `IRSS1-` e l’archivio stanno in SQLite (`dati/centralino.sqlite`). Il registro eventi è a catena di hash.

Una sessione i cui due capi non battono più si chiude dopo `abbandono-secs` in `ters-industry-server.cfg` (predefinito 900 secondi, minimo 601, sopra il massimo di `resume-secs`). Se un capo batte ancora, la sessione resta aperta anche se è ferma. In RAM restano solo le assistenze aperte; quelle chiuse si leggono a pagine e si riscrivono solo se cambiano.

Il nuovo collegamento (chiave e codice monouso) è sul centralino e sulle finestre. I codici nuovi stanno solo in RAM: un riavvio li perde. Associazioni e autorizzazioni si leggono da `dati/associazioni.txt`. Una coppia non approvata non collega. Al tecnico il centralino risponde sempre `invalid code`; il motivo vero resta nel registro, senza il codice. Dopo 5 errori in 15 minuti quella chiave tecnico resta ferma 15 minuti. I comandi del QR `IRSS1-` restano fino alla fase di pulizia.

Dopo «Collegati» il centralino inoltra la richiesta al cliente. Il cliente verifica da solo certificato e firma del tecnico. Se consente, il codice si brucia e i due capi aprono lo stesso canale TLS 1.3 di oggi, con chiavi nuove. Se rifiuta, il codice sparisce. Senza risposta entro 2 minuti la richiesta cade e il codice torna disponibile, senza allungare l’ora. Una caduta di rete può riprendere con chiavi nuove, solo se le chiavi non sono state tolte. La finestra predefinita è 2 minuti (`resume-secs`). Il centralino non chiude una sessione per durata o per inattività: la chiude se un certificato scade, se è revocato, se il soggetto è bloccato, o se un capo la chiude.

Su Unix la chiave del centralino (`server.key`) e la chiave delle firme del registro restano leggibili solo dal proprietario (`0600`). Il file `ters-industry-server.cfg` rifiuta chiavi ripetute, valori vuoti e chiavi sconosciute.

## Schermate

Avvio del centralino di laboratorio:

![Avvio centralino](avvio-centralino.png)

Comandi di `ters-industry-server`:

![Comandi server](comandi-server.png)

Attesa del tecnico dopo l’invio del codice:

![Attesa](attesa-dopo-codice.png)

Sessioni viste dalla console (il centralino vede i nomi, non i contenuti):

![Sessioni aperte](sessioni-aperte.png)

<!-- inizio-auto -->
## Aggiornamento automatico

Questa sezione la scrive `python scripts/documentazione.py --aggiorna`.
Il testo sopra e le schermate si rivedono a mano quando cambia il comportamento.

- Impronta dei sorgenti: `068c9e5686f9cf0431b2edc2ad8a9638595baadf1e2b5217a7347d603844758a`
- Sorgenti: `crates/server`, `crates/transport`
- Programmi: `ters-industry-server`

### Comandi di `ters-industry-server`

```
ters-industry-server: centralino (fase 0)

Comandi:
  (nessuno) | finestra [--config FILE]
      apre la finestra del centralino e lo accende. Senza --config legge
      ters-industry-server.cfg accanto al programma; se manca, usa ca/, dati/ e
      server.der nella cartella del programma e ascolta su 127.0.0.1:4433.
      Se manca la CA e c'e' ters-industry-ca-tool, crea la CA di sviluppo.
      La finestra accende anche la pagina HTTPS del telefono (porta 8443)
      e il relay media (UDP 3478), con un certificato di prova.
  verifica-qr --radice FILE --cert FILE --revoche FILE CODICE
      verifica un codice di assistenza (testo IRSS1-... o base45)
  avvia --ascolta IP:PORTA --cert-server FILE --radice FILE --revoche FILE --dati DIR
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
      Console (facoltativa, solo HTTPS):
        --console IP:PORTA --console-cert FILE.pem --console-chiave FILE.pem
      Firma periodica del registro: --chiave-firme FILE (se manca, DIR/firme-registro.key).
  backup --dati DIR
      copia di sicurezza dell'archivio in DIR/backup
  ripristina --dati DIR [--da FILE]
      ripristina l'archivio dall'ultima copia o da FILE (centralino spento)
  blocca --dati DIR --radice FILE --revoche FILE --soggetto NOME [--motivo TESTO]
      blocca una macchina o un tecnico (centralino spento; se è acceso, dalla console)
  sblocca --dati DIR --radice FILE --revoche FILE --soggetto NOME
      toglie il blocco (centralino spento; se è acceso, dalla console)
  verifica-registro --dati DIR
      controlla catena di hash e firme periodiche
  esporta-registro --dati DIR --uscita FILE
      copia registro e firme per un controllo; il registro non si modifica
  firma-console --usb DIR --pin P --sfida HEX
      firma la sfida della console con la chiave dell'amministratore (feature sim-usb)
  prova-sessione --ca DIR --usb-cliente DIR --pin-cliente P --usb-tecnico DIR --pin-tecnico P [--profilo vista|controllo|completo]
      simula in un solo processo login del tecnico, richiesta e finestra «Accetta» (feature sim-usb)
```

<!-- fine-auto -->
