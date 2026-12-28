# Registro di sessione e rapporto PDF

Ogni capo scrive un registro di sessione firmato e cifrato e lo tiene sul proprio PC. Il centralino non conserva i registri nuovi: di ogni assistenza restano tecnico, cliente, macchina, inizio e fine. I registri già presenti sul centralino non si cancellano; in console se ne vedono solo nome, dimensione e SHA-256. `ters-industry-ca-tool leggi-registro` apre un registro con la chiave dei registri.

Il registro contiene gli eventi e il testo dei messaggi, i file con dimensione, durata e SHA-256, la durata della sessione. Durante la sessione se ne salva una copia firmata ogni 10 secondi: togliere la chiave o chiudere il programma non lo fa perdere.

A fine sessione «Termina» sul tecnico apre il modulo del rapporto: problema, causa, soluzione, esito. «Salva rapporto» crea il PDF in `Documenti\Assistenza` sul PC del tecnico e invia i testi al cliente, che crea il suo PDF nella sua lingua, con le immagini della chat. Se la sessione è già chiusa, il modulo resta nel riepilogo, solo sul PC del tecnico.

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

- Impronta dei sorgenti: `9adb212dcd043036d45e0cb4e104657a815fbe28fb545e219be5cd6468a46dce`
- Sorgenti: `crates/ui-common/src/report.rs`, `crates/ca-tool`, `crates/server`
- Programmi: `ters-industry-ca-tool`, `ters-industry-server`

### Comandi di `ters-industry-ca-tool`

```
ters-industry-ca-tool: CA TERS Industry di sviluppo

Comandi:
  init --ca DIR --dev                     crea la CA di sviluppo
  prepara-chiavetta --usb DIR --seriale S --pin P
                                          crea una chiave simulata sulla chiavetta (feature sim-usb)
  emetti-macchina --ca DIR --usb DIR --pin P --macchina ID --cliente NOME [--giorni N]
                                          firma il certificato della macchina e lo scrive sulla chiavetta
  emetti-tecnico --ca DIR --usb DIR --pin P --nome NOME --ruolo RUOLO --clienti "A,B" [--giorni N]
                                          firma il certificato del tecnico (chiave simulata al posto di FIDO2)
  emetti-amministratore --ca DIR --usb DIR --pin P --nome NOME [--giorni N]
                                          firma il certificato dell'amministratore della console
  rinnova --ca DIR --usb DIR --pin P [--giorni N]
                                          riemette il certificato della stessa chiave
  riserva --ca DIR --usb DIR --pin P --usb-riserva DIR --pin-riserva P [--giorni N]
                                          emette un secondo certificato per lo stesso soggetto, su un'altra chiave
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
(aiuto non letto: [WinError 193] %1 non è un'applicazione di Win32 valida)
```

<!-- fine-auto -->
