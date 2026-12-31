# Installatore e aggiornamenti firmati

`ters-industry-installer` copia i programmi del pilota, gli script e i modelli di traduzione se presenti. Non chiede privilegi di amministratore se la destinazione è scrivibile. Un file `.cfg` già presente non viene sostituito. Per ora l’installatore del pilota può stare senza firma Authenticode: Dima ha detto di aspettare il certificato.

Gli aggiornamenti passano da un manifesto firmato offline. `ters-industry-updater` verifica firma, scadenza, versione (niente downgrade) e SHA-256 di ogni file. `scarica` prende manifesto e file dal centralino. I file vanno in `versioni/` e la nuova versione diventa attiva. Se un programma è ancora aperto, l’aggiornamento si rifiuta: non si mescolano due versioni. All’avvio ogni programma legge `attiva.txt` e, se serve, riparte dalla cartella attiva.

La chiave degli aggiornamenti in sviluppo è un file. In produzione deve stare offline, su hardware. Su Unix quel file resta leggibile solo dal proprietario (`0600`).

## Schermate

Comandi di `ters-industry-installer` e `ters-industry-updater`:

![Comandi installatore e aggiornamenti](comandi.png)

I servizi Windows si installano solo da Program Files, con rete e aiuti nella stessa cartella. L’aggiornamento sostituisce i programmi a servizi fermi. La rimozione toglie servizi, biglietto e impostazione SAS. L’installazione sul PC Windows di Dima resta da collaudare. Dopo LTO e strip, la finestra di laboratorio Windows GNU misura 14,69 MB per il cliente e 22,06 MB per il tecnico. Il cliente sta sotto 15 MB. Il tecnico resta sopra: tiene il motore di traduzione, che non si toglie.

<!-- inizio-auto -->
## Aggiornamento automatico

Questa sezione la scrive `python scripts/documentazione.py --aggiorna`.
Il testo sopra e le schermate si rivedono a mano quando cambia il comportamento.

- Impronta dei sorgenti: `a139ced854434aa1c6449daf9881c1fff7a084140e92709c73764e7e47a65291`
- Sorgenti: `crates/installer`, `crates/updater`, `crates/ca-tool`
- Programmi: `ters-industry-installer`, `ters-industry-updater`, `ters-industry-ca-tool`

### Comandi di `ters-industry-installer`

```
ters-industry-installer: installatore del pilota TERS Industry (anche senza firma)

Uso:
  ters-industry-installer --origine DIR --destinazione DIR
      copia ters-industry-*.exe (o i programmi senza estensione), gli script e
      modelli-traduzione se presenti. Non chiede privilegi di amministratore
      se la destinazione è scrivibile.
```

### Comandi di `ters-industry-updater`

```
ters-industry-updater: aggiornamenti firmati

Comandi:
  installa --chiave-pubblica FILE --componente tecnico|cliente|centralino [--canale dev|prod]
           --manifesto FILE --cartella FILE_DIR --installazione DIR
      verifica firma, scadenza, versione (niente downgrade) e SHA-256 di ogni file,
      copia in DIR/versioni/<versione>/ e rende attiva la nuova versione
  stato --installazione DIR
      mostra la versione attiva e la più alta mai installata
  scarica --server HOST:PORTA --cert-server FILE --chiave-pubblica FILE
          --componente tecnico|cliente|centralino [--canale dev|prod] --cartella DIR
      scarica manifesto e file dal centralino, verifica la firma e li salva in DIR
```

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

<!-- fine-auto -->
