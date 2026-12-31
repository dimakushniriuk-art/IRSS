# Postazione CA

La postazione CA è separata dal centralino. Qui si firmano certificati e revoche; sul centralino si caricano solo file già firmati. La chiave della CA non deve stare sul server. Per aggiungere una chiave serve la chiave madre. La revoca non la chiede. Un eventuale PIN vale solo su questa postazione; oggi i comandi non chiedono PIN.

Comando: `ters-industry-ca-tool postazione --ca DIR --dev`.

Si rinnova solo un certificato emesso da questa CA e non revocato. Se l'elenco dei revocati non si legge, il comando si ferma.

Menu: emetti macchina, emetti tecnico, emetti amministratore, rinnova, chiave di riserva, revoca.

Senza `--dev` la postazione rifiuta: la produzione richiede hardware e cerimonia a due persone. Oggi, in laboratorio, si usano le chiavette simulate. PIV e FIDO2 hanno l’interfaccia pronta; `open()` rifiuta senza YubiKey.

Su Unix i file delle chiavi private della CA, degli aggiornamenti e dei registri restano leggibili solo dal proprietario (`0600`). Su Windows valgono le ACL della cartella.

## Schermate

Menu della postazione di sviluppo:

![Menu postazione](menu-postazione.png)

Comandi di `ters-industry-ca-tool`, compreso `postazione`:

![Comandi CA](comandi-ca-tool.png)

<!-- inizio-auto -->
## Aggiornamento automatico

Questa sezione la scrive `python scripts/documentazione.py --aggiorna`.
Il testo sopra e le schermate si rivedono a mano quando cambia il comportamento.

- Impronta dei sorgenti: `d5de0616ce646197ec888d49f873865b481f0ea3f2b4634eb144ae11e5084e49`
- Sorgenti: `crates/ca-tool`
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
