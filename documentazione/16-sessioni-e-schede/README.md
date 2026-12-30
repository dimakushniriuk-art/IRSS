# Fino a 100 sessioni e schede

Il centralino tiene fino a 100 sessioni aperte. Il relay ha una prova di carico con 100 coppie. Ogni sessione ha un tetto di banda di 50 MB/s per senso.

Il tecnico può seguire più macchine in schede. Ogni scheda mostra cliente e macchina. Se due schede hanno lo stesso cliente e la stessa macchina, la scheda aggiunge un suffisso. Mostra anche i messaggi non letti, il controllo, la chiamata e REC. Sotto i 900 px, o da quattro schede, l’elenco è verticale. Tab e Invio aprono una scheda. Durante l’attesa di un altro cliente le schede già aperte restano raggiungibili. Se il consenso arriva mentre si lavora su un’altra macchina, la nuova sessione compare come Ready e si apre solo con un clic.

Quando si passa a un'altra scheda il microfono del telefono si spegne. La scheda nascosta continua a mostrare REC e il tempo della sessione. Se quella sessione si chiude, compare un solo avviso e la scheda visibile non cambia. Se la registrazione era accesa, l’avviso dice che il file è salvato e il tempo della scheda chiusa si ferma. **Blocca console** nasconde i dati dei clienti; le sessioni restano aperte. Chiudere la finestra con altre sessioni aperte chiede conferma («Other sessions are still open») e le termina.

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

Due schede, ciascuna con cliente e macchina:

![Schede cliente e macchina](schede-cliente-macchina.png)

Una scheda nascosta si chiude: un solo avviso, la registrazione è salvata, l’altra sessione resta aperta:

![Scheda chiusa e avviso](scheda-chiusa-avviso.png)

Indicatori della sessione (vedere, comando, file, schermo, chat a destra, Termina):

![Indicatori sessione](indicatori-sessione.png)

<!-- inizio-auto -->
## Aggiornamento automatico

Questa sezione la scrive `python scripts/documentazione.py --aggiorna`.
Il testo sopra e le schermate si rivedono a mano quando cambia il comportamento.

- Impronta dei sorgenti: `951eb0d46dc9e0b7f47dd6740f76ff711c88fa03037a14f987c644561f7bc925`
- Sorgenti: `crates/server`, `crates/transport`, `crates/ui-tech`
- Programmi: `ters-industry-server`, `ters-industry-technician`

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
