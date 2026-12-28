# Console HTTPS

La console del centralino è solo HTTPS. Si entra con il certificato dell’amministratore e la firma della sfida (`ters-industry-server firma-console`), non con una password.

Pagine: salute, macchine, tecnici, sessioni, richieste, revoche, registro. Azioni: chiudere una sessione, bloccare o sbloccare, caricare certificati e revoche già firmati.

La console governa il servizio. Non legge schermo, chat, file né i registri di sessione cifrati. Nella pagina del registro elenca le assistenze con tecnico, cliente, macchina, inizio e fine in data e ora UTC, e i registri già conservati solo per impronta. Le assistenze chiuse si scorrono a pagine. Ogni azione va nel registro eventi. La pagina sessioni si aggiorna da sola ogni 5 secondi.

In laboratorio: `https://127.0.0.1:8443/console` con un certificato PEM di prova. Il dominio pubblico resta a Dima. La pagina si adatta alla larghezza: menu a capo, tabelle con scorrimento, campi a tutta larghezza.

## Schermate

![Accesso](01-accesso.png)

![Salute](02-salute.png)

![Macchine](03-macchine.png)

![Tecnici](04-tecnici.png)

![Sessioni](05-sessioni.png)

![Richieste](06-richieste.png)

![Revoche](07-revoche.png)

![Registro](08-registro.png)

<!-- inizio-auto -->
## Aggiornamento automatico

Questa sezione la scrive `python scripts/documentazione.py --aggiorna`.
Il testo sopra e le schermate si rivedono a mano quando cambia il comportamento.

- Impronta dei sorgenti: `8482acbcbd95374a3e34678c30b642b649988f950bc5455e8a4ff5f19bf3bccb`
- Sorgenti: `crates/server/src/console.rs`, `crates/server`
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
