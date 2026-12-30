# Interfaccia del server

`ters-industry-server` senza argomenti apre la finestra del centralino e lo accende. Non serve la riga di comando. La finestra dice se il centralino è acceso, su quale indirizzo ascolta e lo stato di registro, archivio ed elenco di revoca.

Lasciare aperta la finestra: se si chiude, il server si spegne. Cliente e tecnico si collegano a questo centralino. Per l’installazione stabile il server gira come servizio Windows (`install-servizio`, solo da Program Files): programma, chiave TLS e dati li leggono solo SYSTEM e amministratori. Con il servizio acceso la stessa finestra, aperta come amministratore, si collega al servizio e lo gestisce senza spegnerlo; chiuderla non lo ferma. Finestra e servizio si parlano con un tubo locale aperto ai soli amministratori, senza porte di rete. Gli stessi comandi esistono da terminale: `it stato`, `it elenco`, `it blocca` e gli altri. Se il server non riesce a partire, il servizio risulta fermo e il motivo sta in `errore-avvio.txt` accanto al programma. `remove-servizio` toglie il servizio e lascia i dati. Lo script `scripts/installa-server.ps1` copre prima installazione, aggiornamento e rimozione senza cancellare archivio e registro. Se la pagina del telefono non parte, il centralino resta acceso e la finestra lo dice.

Il profilo è `laboratorio` oppure `produzione`. In laboratorio, se manca `ters-industry-server.cfg`, si usano i valori della cartella del programma e la finestra mostra che non è l’istanza di produzione. In produzione, senza configurazione completa il server si ferma e dice che cosa manca: profilo, radice, elenco di revoca, certificato, chiave di firma del registro. Non crea certificato né chiave di firma. La finestra dice Pronto solo dopo la prima firma del registro. Il server non crea la CA né la chiave madre: servono radice e revoche già firmate. Se nella cartella dati o accanto al programma c’è la chiave madre o la chiave della CA, l’avvio si rifiuta. Il file di configurazione rifiuta chiavi ripetute, valori vuoti e chiavi sconosciute, come i file del cliente e del tecnico. Il comando `avvia` resta per chi lavora da terminale.

In alto la finestra dice «Nessun guasto» oppure elenca che cosa sistemare: disco, elenco di revoca, firma del registro, copia di sicurezza, pagina del telefono, con la data dell’ultima volta riuscita. Un accesso rifiutato non è un guasto: si conta a parte. Per ogni assistenza aperta si vede se manca un PC e se ognuno dei due risponde; un segnale di prima del riavvio non vale come presenza. I posti occupati sono i tecnici collegati, al massimo 100; le connessioni di rete sono un’altra misura. Con meno di 1 GB libero il server avvisa, sotto 100 MB non apre nuove assistenze. Le connessioni dallo stesso indirizzo pubblico sono al massimo 256 (`connessioni-per-sede` nella configurazione).

La finestra mostra le chiavi di macchine, master e tecnici. Accanto a ogni chiave ci sono validità del certificato, ultimo contatto e, se bloccata, data, autore e motivo. Conosciuta non vuol dire collegata. Se dopo lo sblocco il certificato è revocato o scaduto, la finestra dice che l’accesso resta negato. Si cerca, si aggiunge o si sostituisce solo con la chiave madre inserita, si blocca o si rimuove con il solo accesso al PC. La chiave madre non si riconosce dal nome del file: firma una sfida casuale legata a quel certificato e a quell’azione, e il server controlla la firma con la propria radice. Con le chiavi vere un file non vale mai come chiave madre. «Aggiungi» lascia valide le altre chiavi della stessa persona. «Sostituisci» toglie valore a tutte quelle precedenti, riserva compresa, e chiede conferma. Una chiave rimossa non rientra da sola: va aggiunta di nuovo con la chiave madre, anche dopo il ripristino di una copia vecchia. Con due persone omonime si usa l’identificativo, scritto accanto al nome. Bloccare chiude subito le sessioni di quella chiave. Il registro recente si legge nella stessa finestra. Il log giornaliero sta in `TERS Industry Log/ANNO/MM-mese/settimana-NN/AAAA-MM-GG.txt`. Ogni riga ha data e ora locali, lo scarto UTC e l’impronta della riga precedente. Il primo rigo di un giorno nuovo riprende l’ultima impronta del giorno precedente. `verifica-log-giornaliero` segnala la prima riga alterata. Nessun evento sparisce: si toglie solo il dato riservato, e il taglio non spezza un carattere. Ogni collegamento scrive cliente, tecnico, macchina, inizio e fine. Se il disco non è scrivibile, la finestra lo dice: niente nuove assistenze, chiusure e blocchi restano. `ripristina` controlla la copia prima di usarla. Dopo il ripristino i blocchi si riallineano dal registro.

La finestra accende anche la pagina del telefono: HTTPS sulla porta 8443 e media UDP 3478. Il certificato è di prova, nella cartella dati. Il QR usa l’indirizzo della rete locale quando il centralino ascolta su `0.0.0.0`.

I testi della finestra del server sono in italiano, come gli altri comandi di `ters-industry-server`.

## Schermate

Finestra del server acceso in laboratorio:

![Finestra del server acceso](finestra-accesa.png)

<!-- inizio-auto -->
## Aggiornamento automatico

Questa sezione la scrive `python scripts/documentazione.py --aggiorna`.
Il testo sopra e le schermate si rivedono a mano quando cambia il comportamento.

- Impronta dei sorgenti: `86f61bfe34b8a1aac891917840b70039ba1b747d5399a219308c690ed66aa507`
- Sorgenti: `crates/server`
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
