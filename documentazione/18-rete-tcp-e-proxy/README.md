# Rete: QUIC, TCP e proxy

Il centralino ascolta la stessa porta in UDP (QUIC) e TCP (TLS). Il client prova QUIC per circa 2 secondi; se UDP è bloccato passa a TLS/TCP. Con `proxy` usa solo TCP e HTTP CONNECT.

Molte reti industriali lasciano passare solo TCP/443 o un proxy in uscita. Sul ripiego TCP lo schermo passa sul flusso ordinato. Il telefono resta su QUIC/UDP per il media.

Se il centralino non risponde, il cliente riprova con attesa 1-2-4-8 secondi e lo mostra in finestra. Il certificato del centralino è fissato: se cambia, i programmi lo rifiutano.

Il cliente esce solo in connessione uscente: sulla macchina non c’è una porta in ascolto.

## Schermate

Centralino di laboratorio in ascolto su UDP e TCP, con console, pagina telefono e media:

![Porte UDP e TCP](porte-udp-tcp.png)

Comandi di rete di `irss-server`:

![Comandi rete](comandi-rete.png)

Il programma del tecnico mostra se il centralino è raggiungibile e il ritardo:

![Centralino raggiungibile](centralino-raggiungibile.png)

<!-- inizio-auto -->
## Aggiornamento automatico

Questa sezione la scrive `python scripts/documentazione.py --aggiorna`.
Il testo sopra e le schermate si rivedono a mano quando cambia il comportamento.

- Impronta dei sorgenti: `314596e94cf6897f7ac8a7ed0a804e1a392b68809070a4f3c9e87f2fcdb04b15`
- Sorgenti: `crates/transport`, `crates/server`
- Programmi: `irss-server`

### Comandi di `irss-server`

```
irss-server: centralino (fase 0)

Comandi:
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
