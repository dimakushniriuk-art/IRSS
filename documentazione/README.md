# Documentazione delle funzioni IRSS

Questa cartella è separata da `docs/`. `docs/` resta la memoria di progetto (stato, piano, decisioni). Qui c’è la descrizione di ogni funzione completa, con le schermate prese dal laboratorio.

Le finestre dei programmi cliente e tecnico sono in inglese. I testi di questa documentazione sono in italiano.

Le schermate vengono da una prova su Linux (Xvfb), con chiavi USB simulate (`sim-usb`, solo sviluppo), macchina `MAC-0001`, cliente `Cliente Prova`, tecnico `Mario Rossi`. Lo schermo della macchina è sintetico: fuori da Windows IRSS non cattura lo schermo vero.

## Funzioni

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
| [13-console-https](13-console-https/README.md) | Console HTTPS del centralino |
| [14-postazione-ca](14-postazione-ca/README.md) | Postazione CA |
| [15-piu-tecnici](15-piu-tecnici/README.md) | Fino a 10 tecnici sulla stessa macchina |
| [16-sessioni-e-schede](16-sessioni-e-schede/README.md) | Fino a 100 sessioni e schede |
| [17-installatore-e-aggiornamenti](17-installatore-e-aggiornamenti/README.md) | Installatore e aggiornamenti firmati |
| [18-rete-tcp-e-proxy](18-rete-tcp-e-proxy/README.md) | Rete: QUIC, TCP e proxy |

## Come rifare le schermate

Servono i binari di laboratorio (`--features sim-usb`), il centralino, le due finestre e un display. I comandi di prova sono in [docs/stato.md](../docs/stato.md).
