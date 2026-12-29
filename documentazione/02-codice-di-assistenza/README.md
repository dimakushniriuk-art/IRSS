# Codice di assistenza

Il cliente dà al tecnico un codice monouso. Il tecnico lo incolla o legge il QR da un’immagine. Senza codice valido e senza «Accetta» del cliente nessuno entra.

Il codice è firmato dalla chiave della macchina, vale pochi minuti e una sola volta. Dopo l’uso, o dopo un rifiuto, serve un codice nuovo.

## Cosa fa

- Il cliente mostra il QR al centro, il tempo, la macchina e tre icone: copia, e-mail, nuovo codice. Il testo del codice resta sotto, in piccolo. Le frasi lunghe stanno al passaggio del mouse.
- Il tecnico incolla il testo (anche da un’e-mail o su più righe) o legge il QR da file immagine, dallo stesso riquadro.
- Il centralino verifica firma, scadenza, revoca e riuso. La finestra del tecnico mostra la scadenza con l’ora del server e distingue la richiesta del cliente dall’invito di un collega.

La lettura del QR dalla fotocamera non è ancora fatta.

Nel crate `proto` c’è la logica del codice monouso del nuovo collegamento (6 o 8 caratteri, stati in memoria). Il centralino lo verifica, lo prenota e lo consuma. La prima parte è quella mostrata al cliente; la seconda la genera il tecnico e il cliente la ritrova solo sul canale cifrato. Una seconda parte diversa, o la firma di un’altra installazione, non collega. Le finestre di cliente e tecnico usano quel codice breve. I comandi `qr`, `attendi` e `assisti` rifiutano il vecchio codice. Il QR del telefono resta, e non autorizza il tecnico.

## Schermate

Codice sul PC del cliente:

![QR e testo del codice](cliente-qr.png)

Campo del codice nel programma del tecnico:

![Campo codice](tecnico-campo-codice.png)

Codice letto, macchina riconosciuta:

![Codice incollato](tecnico-codice-letto.png)

Stesso codice con anche il permesso file:

![Codice e permesso file](tecnico-codice-e-file.png)

<!-- inizio-auto -->
## Aggiornamento automatico

Questa sezione la scrive `python scripts/documentazione.py --aggiorna`.
Il testo sopra e le schermate si rivedono a mano quando cambia il comportamento.

- Impronta dei sorgenti: `7d5961617bcf9bdfa6f8ae74df38ba72c592f66eac63905e8493c7180950e0b9`
- Sorgenti: `crates/proto`, `crates/ui-client/src/qr.rs`, `crates/ui-tech/src/codice.rs`
- Programmi: `ters-industry-client`, `ters-industry-server`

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
