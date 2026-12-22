# IRSS: prova su due PC, stessa rete Wi-Fi (solo sviluppo)

Due PC, due chiavette già programmate, stesso Wi-Fi. Il centralino di prova gira **sul PC del tecnico**. Sulla chiavetta del cliente e su quella del tecnico c'è un `.bat` che avvia tutto da solo.

PIN di prova: cliente `123456`, tecnico `222222`.

Tutto è **solo sviluppo**: chiavi simulate, CA di sviluppo, centralino in casa. Non usare con clienti veri.

## Cosa serve

- PC del tecnico (Windows 10/11) e PC del cliente, **stessa rete Wi-Fi** (non la rete ospiti).
- Chiavetta cliente e chiavetta tecnico già programmate (`2-chiavetta-cliente.bat`, `3-chiavetta-tecnico.bat`).
- Pacchetto `irss-prova-windows` nuovo, scaricato dall'esecuzione verde della pull request che porta il collaudo su `main` (non dall'esecuzione di `main` dopo la sola PR 19) ed estratto sul PC del tecnico.
- Profilo di rete **Privato** su entrambi i PC.

## Una volta sola: preparare le chiavette

Sul **PC del tecnico**, con **tutte e due** le chiavette inserite:

1. Doppio clic su `PREPARA-DUE-PC.bat`.
2. Atteso: `IRSS-CLIENTE` sulla chiavetta del cliente, `IRSS-TECNICO` su quella del tecnico, cartella `%USERPROFILE%\IRSS-due-pc` per il centralino.

Le chiavette **non** vengono formattate: restano le chiavi già create.

## Ogni prova

1. Sul PC del tecnico, chiavette ancora inserite: doppio clic su `AVVIA-SERVER.bat`. Accetta l'amministratore (serve al firewall, UDP 4433 e UDP 3478, reti private). La prima volta scarica `cloudflared`.
2. Atteso: finestra del centralino, riga con l'indirizzo di questo PC (es. `192.168.1.10:4433`), pagina del telefono `https://….trycloudflare.com/t`, chiavette aggiornate.
3. Togli la chiavetta del **cliente**, mettila nel **PC cliente**. Aprila e doppio clic su `IRSS-CLIENTE\AVVIA-CLIENTE.bat`.
4. Sul PC del tecnico, chiavetta del tecnico inserita: doppio clic su `IRSS-TECNICO\AVVIA-TECNICO.bat`.
5. Cliente: PIN `123456`, **Copy code**. Tecnico: PIN `222222`, Ctrl+V, **Connect to the machine**. Cliente: **ACCEPT**.
6. Cellulare, stesso Wi-Fi: sul cliente **Connect phone**, oppure sul tecnico **Show the QR to the customer**. Il QR compare sul **PC del cliente**. Il telefono inquadra il QR, apre la pagina, **Start camera**.

Se Windows mostra SmartScreen: **Ulteriori informazioni** → **Esegui comunque**. I programmi di sviluppo non sono firmati.

## Se qualcosa non parte

| Cosa vedi | Cosa fare |
|---|---|
| `manca server.txt` sulla chiavetta | Sul PC del tecnico inserisci quella chiavetta, `AVVIA-SERVER.bat` oppure `AGGIORNA-CHIAVI.bat`, poi rimettila nel suo PC. |
| Cliente non raggiunge il centralino | Stesso Wi-Fi; rete Privata; `AVVIA-SERVER.bat` ancora aperto; se il Wi-Fi ha cambiato indirizzo, aggiorna di nuovo le chiavette. |
| Chiavetta non trovata | Lettera diversa: va bene, gli script cercano `IRSS-SIM`. Controlla che sia la chiavetta giusta (cliente = `machine.cert`, tecnico = `technician.cert`). |
| Firewall | `AVVIA-SERVER.bat` deve girare come amministratore. |
| `Phone not available` / `cellulare non attivo` | Il centralino è partito senza cellulare. Chiudi con `CHIUDI-DUE-PC.bat` e rilancia `AVVIA-SERVER.bat` dal pacchetto nuovo. |
| QR del cellulare non si vede sul tecnico | Normale: il QR compare sul PC del cliente. Sul tecnico resta la finestra «Customer's phone». |

A fine prova: `CHIUDI-DUE-PC.bat` sul PC del tecnico.

La chiave privata del centralino (`server.key`) resta solo in `%USERPROFILE%\IRSS-due-pc`. Non copiarla sulle chiavette.

## File sulle chiavette

| Chiavetta | Cartella | Avvio |
|---|---|---|
| Cliente | `IRSS-CLIENTE` | `AVVIA-CLIENTE.bat` |
| Tecnico | `IRSS-TECNICO` | `AVVIA-TECNICO.bat` |

Il PIN si scrive nella finestra, come nella prova su un solo PC.
