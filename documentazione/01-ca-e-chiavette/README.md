# CA e chiavette USB

La CA TERS Industry firma i certificati delle macchine, della chiave master del cliente, dei tecnici e dell’amministratore della console. Ogni sessione parte solo se la chiave è presente e il certificato è valido, non revocato e firmato dalla CA attesa. Il PC del cliente fa questo controllo da solo, senza dipendere dal centralino. Ogni macchina accetta la propria chiave oppure la master dello stesso cliente. La master di un altro cliente è rifiutata.

In laboratorio si usa la CA di sviluppo (`ters-industry-ca-tool init --ca DIR --dev`) e chiavette simulate (`sim-usb`). Per aggiungere una chiave serve la chiave madre sulla postazione CA. Il server non crea la CA e non tiene la chiave madre. Un eventuale PIN vale solo su quella postazione; oggi i comandi non chiedono PIN. La revoca non chiede la chiave madre. L’emissione è completa solo dopo una prova riuscita della chiave consegnata: certificato verificato e firma di presenza. Se la prova fallisce, il certificato non resta sulla chiavetta. La simulazione non entra nei rilasci. Cliente, tecnico, rete e centralino distinguono laboratorio e produzione: in sviluppo accettano la radice di laboratorio; in rilascio rifiutano radice, certificati e chiavi di laboratorio, con il nome TERS Industry nel messaggio. In produzione le chiavi vere restano dietro `HwKey` / `TechKey`. L’interfaccia PIV chiede ECDSA P-256, senza PIN: presenza senza tocco, approvazione con tocco, senza dipendere da una marca. Senza chiave vera `open()` rifiuta e il programma di rilascio non parte, con il nome TERS Industry nel messaggio.

Su Unix i file delle chiavi private (CA, aggiornamenti, registri, firme del registro, chiave del centralino, chiave simulata) restano leggibili solo dal proprietario (`0600`). Su Windows valgono le ACL della cartella.

Il nuovo collegamento usa anche un’identità di installazione: in sviluppo sta in `install.id` e `install.key` nella cartella della chiave simulata. Il TPM vero arriva dopo.

## Cosa fa

- Crea la CA di sviluppo e l’elenco di revoca.
- Prepara una chiavetta: chiave, PIN, certificato.
- Configura le chiavette da Windows: `PREPARA-CHIAVETTE.bat` prepara prima quella del tecnico e poi quella del cliente. Su ciascuna scrive la licenza, copia il programma e mette lo script di avvio (`TERS Industry\AVVIA-TECNICO.bat` oppure `TERS Industry\AVVIA-CLIENTE.bat`). Il centralino resta sul PC del tecnico (`AVVIA-SERVER.bat`). Prima di formattare, lo script ricontrolla che la lettera sia ancora lo stesso disco USB. Si avvia solo il `.bat`: `configura-chiavetta.ps1` non si incolla in PowerShell. Per creare `server.der` lo script accende il centralino, aspetta il certificato e, se manca, ritenta una volta e mostra il messaggio del centralino.
- Aggiorna una versione nuova senza rifare le chiavette: `AGGIORNA.bat` si avvia dalla cartella del pacchetto nuovo. Sul PC sostituisce programmi, script e modelli e lascia CA, dati e certificato del centralino. Sulle chiavette già preparate sostituisce programma, avvio, file di fiducia e modelli. Non formatta e non tocca `TERS-INDUSTRY-SIM`. Si avvia solo il `.bat`: `aggiorna.ps1` non si incolla in PowerShell.
- Emette certificati macchina, master, tecnico e amministratore.
- Rinnova, emette una chiave di riserva, revoca.
- Apre i registri di sessione cifrati (`leggi-registro`).

Togliere la chiavetta del cliente chiude la sessione in circa un secondo.

## Compiti delle chiavi

La chiave della macchina prova la presenza, apre il programma del cliente e firma Consenti. La master dello stesso cliente può fare gli stessi compiti sulla macchina. La chiave del tecnico prova la presenza, apre il programma del tecnico e firma Collegati. Una chiave non fa il compito dell’altra: il certificato del tecnico non apre il cliente, e il certificato della macchina non apre il tecnico.

Dopo un rinnovo il certificato vecchio resta valido per 7 giorni. Poi la postazione lo mette nell’elenco di revoca e vale solo il nuovo.

Se una chiave si perde, `smarrita` revoca il seriale e emette una chiave nuova senza la chiave originale. La postazione conserva i certificati emessi in `emessi/`. La riserva della macchina si prova come le altre emissioni.

A fine incarico `ritira --persona` revoca tutte le chiavi e i certificati di quella persona. Non serve la chiave madre.

La revoca è confermata solo quando il seriale è nell’elenco firmato. Lo storico resta in `storico-revoche.txt`. Cliente, tecnico, rete e centralino ricaricano l’elenco e rifiutano una copia più vecchia.

Il certificato del tecnico distingue ruolo, azienda e clienti. L’azienda vuota si mostra come non verificata: non si deduce dal ruolo. La schermata Consenti mostra ruolo, azienda e clienti. Il consenso locale non inventa il nome dell’operatore: il registro distingue macchina autenticata e decisione al banco. Il catalogo clienti usa un identificativo stabile; `catalogo-rinomina` cambia il nome e tiene l’id. `inventario` elenca le chiavi senza segreti, anche per persona o seriale. `anteprima` mostra i dati e firma solo con `--conferma`; se i dati cambiano, serve una nuova conferma. Se ci sono più chiavi inserite, il programma si ferma. Più certificati sulla stessa chiavetta non si scelgono da soli. Il rinnovo chiede `--conferma-diritti` e può ricevere i clienti attuali con `--clienti`. `radice-prossima` prepara la radice successiva; apertura, canale e centralino accettano attuale o successiva. Le finestre mostrano fino a quando vale l’elenco bloccati. `scadenza-elenco` e `incidente` servono prima della scadenza e a chiudere un caso; una sede offline lascia lo stato parzialmente verificato. Una sola persona basta in laboratorio (D52). Non c’è PIN (D11).

## Schermate

Comandi di `ters-industry-ca-tool`:

![Comandi della CA](comandi-ca-tool.png)

Le schermate sotto mostrano ancora la vecchia richiesta di PIN. Il campo è vuoto: non ci sono cifre. Non si cancellano. Oggi le finestre trovano la chiave da sole e non chiedono PIN.

Il programma del tecnico trova la chiave e, nella schermata storica, chiedeva il PIN:

![Tecnico: chiave trovata](tecnico-chiave-trovata.png)

Il programma del cliente, nella schermata storica, chiedeva il PIN della chiave della macchina:

![Cliente: PIN](cliente-pin.png)

## Limiti di laboratorio

La chiave simulata è un file copiabile. Le finestre e i comandi attuali non chiedono PIN. I comandi `qr`, `attendi` e `assisti` rifiutano il vecchio codice. C’è l’interfaccia `HardwareKey` (certificato, firma di presenza, firma di approvazione) per il nuovo collegamento. Sulla simulazione la firma di approvazione non ha un tocco hardware. La CA di sviluppo ha la chiave in un file. Le YubiKey vere restano da provare con Dima.

<!-- inizio-auto -->
## Aggiornamento automatico

Questa sezione la scrive `python scripts/documentazione.py --aggiorna`.
Il testo sopra e le schermate si rivedono a mano quando cambia il comportamento.

- Impronta dei sorgenti: `8de21206a64602de77ec76bab0e4ffb19f1cf977408770b5456d339bf392516e`
- Sorgenti: `crates/ca-tool`, `crates/hwkey-client`, `crates/hwkey-tech`, `crates/core-crypto`, `crates/proto`
- Programmi: `ters-industry-ca-tool`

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
