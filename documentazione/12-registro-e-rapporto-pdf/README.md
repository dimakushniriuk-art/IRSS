# Registro di sessione e rapporto PDF

Ogni capo scrive un registro di sessione firmato e cifrato e lo tiene sul proprio PC. Il centralino non conserva i registri nuovi: di ogni assistenza restano tecnico, macchina, inizio e fine. I registri già presenti sul centralino non si cancellano; in console se ne vedono solo nome, dimensione e SHA-256. `ters-industry-ca-tool leggi-registro` apre un registro con la chiave dei registri.

Il registro contiene gli eventi e il testo dei messaggi, i file con dimensione, durata e SHA-256, la durata della sessione. Durante la sessione se ne salva una copia firmata ogni 10 secondi: togliere la chiave o chiudere il programma non lo fa perdere.

Nel rapporto PDF il nome esteso è «Technical Equipment Remote Support». A fine sessione «Termina» sul tecnico apre il modulo del rapporto: problema, causa, soluzione, esito. «Salva rapporto» crea il PDF in `Documenti\Assistenza` sul PC del tecnico e invia i testi al cliente, che crea il suo PDF nella sua lingua, con le immagini della chat. Se la sessione è già chiusa, il modulo resta nel riepilogo, solo sul PC del tecnico.

Il registro eventi del centralino (chi ha fatto login, Accetta, console) è distinto: catena di hash, firme periodiche, consultabile dalla console. Su Unix la chiave delle firme (`firme-registro.key`) resta leggibile solo dal proprietario (`0600`).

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

<!-- inizio-auto -->
## Aggiornamento automatico

Questa sezione la scrive `python scripts/documentazione.py --aggiorna`.
Il testo sopra e le schermate si rivedono a mano quando cambia il comportamento.

- Impronta dei sorgenti: `ad4ad304f51e502ad4d2e283d3608a86ca3e5eebf83f7bf86f42f32ef5610b96`
- Sorgenti: `crates/ui-common/src/report.rs`, `crates/ca-tool`, `crates/server`
- Programmi: `ters-industry-ca-tool`, `ters-industry-server`

### Comandi di `ters-industry-ca-tool`

```
ters-industry-ca-tool: CA TERS Industry di sviluppo

Comandi:
  init --ca DIR --dev                     crea la CA di sviluppo
  prepara-chiavetta --usb DIR --seriale S
                                          crea una chiave simulata sulla chiavetta (feature sim-usb)
  emetti-macchina --ca DIR --usb DIR --macchina ID --cliente NOME [--giorni N]
                                          firma il certificato della macchina e lo scrive sulla chiavetta
  emetti-master --ca DIR --usb DIR --nome NOME --cliente NOME [--giorni N]
                                          firma il certificato master del cliente e lo scrive sulla chiavetta
  emetti-tecnico --ca DIR --usb DIR --nome NOME --ruolo RUOLO --clienti "A,B" [--azienda NOME] [--giorni N]
                                          firma il certificato del tecnico (chiave simulata al posto di FIDO2)
  inventario --ca DIR                     elenca titolare, tipo, dispositivo, certificato e stato
  inventario-servizio --ca DIR            elenca le chiavi di servizio, senza segreti
  anteprima --ca DIR --usb DIR            mostra i dati prima di firmare; serve --conferma per emettere
  catalogo-cliente --ca DIR --id ID --nome NOME
                                          aggiunge un cliente con identificativo stabile
  catalogo-rinomina --ca DIR --id ID --nome NOME
                                          cambia il nome, l'identificativo resta
  scadenza-elenco --ca DIR                mostra quando scade l'elenco di revoca
  incidente --ca DIR --id ID --seriali HEX,HEX
                                          scrive la ricevuta dell'incidente, senza segreti
  radice-prossima --ca DIR --file FILE    prepara la radice successiva, senza togliere quella attuale
  emetti-amministratore --ca DIR --usb DIR --nome NOME [--giorni N]
                                          firma il certificato dell'amministratore della console
  rinnova --ca DIR --usb DIR --conferma-diritti [--giorni N] [--clienti LISTA]
                                          riemette il certificato della stessa chiave, con i diritti confermati
  riserva --ca DIR --usb DIR --usb-riserva DIR [--giorni N]
                                          emette un secondo certificato per lo stesso soggetto, su un'altra chiave
  smarrita --ca DIR --seriale HEX --usb DIR [--giorni N]
                                          revoca la chiave persa e ne emette una nuova senza la chiave originale
  ritira --ca DIR --persona ID            revoca tutte le chiavi e i certificati di quella persona
  postazione --ca DIR --dev [--elenco]    menu della postazione CA (separata dal centralino)
  revoca --ca DIR [--seriale HEX]         aggiunge un seriale revocato (opzionale) e riemette l'elenco di revoca
  chiave-firme-registro --dir DIR --dev   crea la chiave (di sviluppo) che firma la catena del registro
  chiave-aggiornamenti --dir DIR --dev    crea la chiave (di sviluppo) che firma gli aggiornamenti;
                                          la chiave pubblica va in aggiornamenti.pub
  firma-aggiornamento --dir DIR --cartella FILE_DIR --componente tecnico|cliente|centralino
                      --versione X.Y.Z [--giorni N] [--note TESTO] --uscita FILE
                                          firma il manifesto dei file di FILE_DIR (canale dev)
  firma-modelli --dir DIR --pacchetto DIR  firma PACCHETTO.sha256 dei modelli (stessa chiave degli aggiornamenti)
  chiave-registri --dir DIR --dev         crea la chiave (di sviluppo) che apre i registri di sessione;
                                          la chiave pubblica (registri.pub) va ai programmi
  leggi-registro --dir DIR --radice FILE --file REGISTRO.terslog
                                          apre un registro di sessione e ne verifica la firma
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
