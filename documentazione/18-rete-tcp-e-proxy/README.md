# Rete: QUIC, TCP e proxy

Il centralino ascolta la stessa porta in UDP (QUIC) e TCP (TLS). Se Windows rifiuta la porta effimera (errore 10013), il bind riprova fino a 8 volte, anche quando il rifiuto arriva solo sul TCP della stessa porta. Il client prova QUIC per circa 2 secondi; se UDP è bloccato passa a TLS/TCP. Con `proxy` usa solo TCP e HTTP CONNECT.

Molte reti industriali lasciano passare solo TCP/443 o un proxy in uscita. Sul ripiego TCP lo schermo passa sul flusso ordinato. Il telefono resta su QUIC/UDP per il media. Se lo stesso capo rientra prima che arrivi l’altro, il relay chiude l’attesa TCP precedente.

Se il centralino non risponde, il cliente riprova con attesa 1-2-4-8 secondi e lo mostra in finestra. Il certificato del centralino è fissato: se cambia, i programmi lo rifiutano.

Il cliente esce solo in connessione uscente: sulla macchina non c’è una porta in ascolto.

Su Unix la chiave privata del centralino resta leggibile solo dal proprietario (`0600`).

## Schermate

Centralino di laboratorio in ascolto su UDP e TCP, con console, pagina telefono e media:

![Porte UDP e TCP](porte-udp-tcp.png)

Comandi di rete di `ters-industry-server`:

![Comandi rete](comandi-rete.png)

Il programma del tecnico mostra se il centralino è raggiungibile e il ritardo:

![Centralino raggiungibile](centralino-raggiungibile.png)

<!-- inizio-auto -->
## Aggiornamento automatico

Questa sezione la scrive `python scripts/documentazione.py --aggiorna`.
Il testo sopra e le schermate si rivedono a mano quando cambia il comportamento.

- Impronta dei sorgenti: `ffca54141b9a0ff3046d5f7356b0134bb166b0e14d7c9ff4e89508d8d7d0a0d5`
- Sorgenti: `crates/transport`, `crates/server`
- Programmi: `ters-industry-server`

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

<!-- fine-auto -->
