# Documentazione delle funzioni di TERS Industry

Questa cartella è separata da `docs/`. `docs/` resta la memoria di progetto (stato, piano, decisioni). Qui c’è la descrizione di ogni funzione completa, con le schermate prese dal laboratorio.

Le finestre dei programmi cliente e tecnico si possono mettere in italiano o in inglese. I testi di questa documentazione sono in italiano.

Le schermate vengono da una prova su Linux (Xvfb), con chiavi USB simulate (`sim-usb`, solo sviluppo), macchina `MAC-0001`, cliente `Cliente Prova`, tecnico `Mario Rossi`. Lo schermo della macchina è sintetico: fuori da Windows TERS Industry non cattura lo schermo vero.

## Funzioni

<!-- inizio-indice -->
| Cartella | Funzione |
|---|---|
| [01-ca-e-chiavette](01-ca-e-chiavette/README.md) | CA di sviluppo e chiavette USB |
| [02-codice-di-assistenza](02-codice-di-assistenza/README.md) | Codice di assistenza (QR e testo) |
| [03-programma-cliente](03-programma-cliente/README.md) | Programma del cliente |
| [04-programma-tecnico](04-programma-tecnico/README.md) | Programma del tecnico |
| [05-consenso-e-sessione](05-consenso-e-sessione/README.md) | Accetta / Rifiuta e sessione |
| [06-centralino-e-canale](06-centralino-e-canale/README.md) | Centralino e canale cifrato |
| [07-schermo-mouse-tastiera](07-schermo-mouse-tastiera/README.md) | Schermo, mouse e tastiera |
| [08-file](08-file/README.md) | Trasferimento file |
| [09-chat-e-istruzioni](09-chat-e-istruzioni/README.md) | Chat e istruzioni critiche |
| [10-traduzione](10-traduzione/README.md) | Traduzione della chat |
| [11-telefono](11-telefono/README.md) | Video e audio dal telefono |
| [12-registro-e-rapporto-pdf](12-registro-e-rapporto-pdf/README.md) | Registro di sessione e rapporto PDF |
| [13-console-https](13-console-https/README.md) | Nessuna console web |
| [14-postazione-ca](14-postazione-ca/README.md) | Postazione CA |
| [15-piu-tecnici](15-piu-tecnici/README.md) | Più tecnici sulla stessa macchina |
| [16-sessioni-e-schede](16-sessioni-e-schede/README.md) | Fino a 100 sessioni e schede |
| [17-installatore-e-aggiornamenti](17-installatore-e-aggiornamenti/README.md) | Installatore e aggiornamenti firmati |
| [18-rete-tcp-e-proxy](18-rete-tcp-e-proxy/README.md) | Rete: QUIC, TCP e proxy |
| [19-interfaccia-server](19-interfaccia-server/README.md) | Interfaccia del server |
| [20-servizio-windows](20-servizio-windows/README.md) | Servizio Windows |
| [21-passi-movimento-e-segni](21-passi-movimento-e-segni/README.md) | Passi, conferma dei movimenti e segni |
<!-- fine-indice -->

La galleria completa delle pagine con TERS Design System 1.0 è in [ters-pagine](ters-pagine/README.md).

## Come aggiornare

Il catalogo è [funzioni.toml](funzioni.toml): ogni funzione elenca i sorgenti e i programmi.

Dopo una modifica al codice:

```
cargo build --workspace --features ters-industry-ca-tool/sim-usb,ters-industry-client/sim-usb,ters-industry-server/sim-usb,ters-industry-technician/sim-usb
python scripts/documentazione.py --aggiorna
python scripts/documentazione.py --controlla
```

`--aggiorna` ricalcola l’impronta dei sorgenti, riscrive l’indice e aggiorna i comandi dei programmi. Se cambia il comportamento o l’interfaccia, si rivedono anche il testo e le schermate della cartella.

La CI esegue `--controlla`. Sulle pull request, se i sorgenti di una funzione sono cambiati, deve cambiare anche la sua cartella.

## Come rifare le schermate

Servono i binari di laboratorio (`--features sim-usb`), il centralino, le due finestre e un display. I comandi di prova sono in [docs/stato.md](../docs/stato.md).
