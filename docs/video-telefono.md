> Nota 0C: documento storico. Dove compare **IRSS** è il nome in uso al momento dei fatti. Il prodotto si chiama TERS Industry.

# TERS Industry: video e audio dal cellulare del cliente

Richiesta di Dima (22/12/2026): durante una sessione il cliente mostra la macchina al tecnico con la fotocamera del telefono e i due parlano. Niente app da installare.

## Requisiti di Dima

- Video **solo dal telefono al tecnico** (camera posteriore o anteriore, a scelta del cliente).
- Audio **nei due sensi**.
- Qualsiasi telefono iOS o Android e i browser più comuni (Safari, Chrome, Firefox, Samsung Internet, Edge).
- Il **QR sta nell'interfaccia del programma sul PC della macchina**. Lo può aprire il cliente da solo, oppure il tecnico da remoto con un clic (il QR compare sullo schermo del cliente).
- Tempo reale, mentre il tecnico è collegato alla macchina.

## Come funziona

```
Telefono (browser)  ── HTTPS: pagina + offerta/risposta ──►  Centralino  ◄── QUIC (già esistente) ──  Tecnico
Telefono (browser)  ══ WebRTC DTLS-SRTP, UDP ════════════►  Relay media (cieco) ══ dentro QUIC ═══►  Tecnico (str0m)
PC della macchina   ◄── canale IRSS cifrato da capo a capo: invito (id, segreto, impronta) ──────────  Tecnico
```

1. Il cliente (o il tecnico) preme «Collega il cellulare». Il programma del tecnico crea un **certificato DTLS nuovo** e un **invito**: `id` casuale (16 byte), `segreto` (32 byte), `impronta` SHA-256 del certificato. L'invito arriva al PC della macchina nel canale cifrato già esistente; il centralino riceve solo `id`.
2. Il PC della macchina mostra il QR: `https://<centralino>/t#1.<id>.<segreto>.<impronta>`. La parte dopo `#` **non viene mai inviata al server** dal browser; la pagina la cancella subito dalla cronologia.
3. Il telefono apre la pagina, chiede il permesso per fotocamera e microfono, prepara l'offerta WebRTC e firma con HMAC-SHA256(`segreto`) l'impronta del **proprio** certificato DTLS. Invia offerta e firma al centralino, che le passa al tecnico.
4. Il tecnico accetta solo se la firma è giusta; risponde con il proprio certificato. Il telefono accetta la risposta solo se l'impronta è quella del QR.
5. Video e audio viaggiano cifrati DTLS-SRTP. Il relay del centralino inoltra pacchetti che non può leggere.

Il centralino quindi non può fingersi né il telefono (non conosce il segreto) né il tecnico (l'impronta è nel QR).

## Scelte tecniche

| Parte | Scelta | Perché |
|---|---|---|
| Telefono | Pagina web con WebRTC (`getUserMedia`, `RTCPeerConnection`, `crypto.subtle`) | Unico modo che funziona in tutti i browser mobili senza app, con cancellazione dell'eco, adattamento alla rete e cambio camera già pronti |
| Tecnico | `str0m` 0.26 (MIT/Apache-2.0, `forbid(unsafe_code)`), modo «sans-IO», ICE lite | Libreria WebRTC in Rust senza rete propria: si collega al nostro relay e alle nostre prove |
| Crittografia | Fornitore proprio (`crates/phone/src/cripto.rs`) con `dimpl` + RustCrypto; certificato con `rcgen` + `ring` | Il fornitore pronto in Rust si porta dietro `aws-lc` (codice C) solo per creare il certificato |
| Video | VP8, decodificato con `vp8-decoder` (lo stesso dello schermo) | Tutti i browser lo inviano in WebRTC; niente codice C |
| Audio | Opus 48 kHz se il telefono lo offre; altrimenti G.711 µ-law 8 kHz | Opus è la qualità normale di WebRTC. G.711 resta il ripiego obbligatorio dei browser |
| Codec Opus | `opus-rs` 0.1.42 (BSD-3) dietro involucro IRSS senza `unsafe` | Le prove a dati casuali passano; l'`unsafe` resta nella dipendenza, non nei crate IRSS |
| WebTransport | Scartato | Safari lo ha solo da marzo 2026 (26.4); mancano eco, jitter e controllo della congestione |
| App nativa | Rimandata | Più attrito per il cliente; si valuta se servono funzioni che il browser non ha |

## Sicurezza

- Il telefono riceve solo l'audio del tecnico e invia solo video e audio: **non può comandare nulla**. Per questo non serve una chiave hardware sul telefono.
- Invito monouso, valido 5 minuti, legato alla sessione aperta. Fine sessione, «Termina» o chiave tolta chiudono anche il telefono.
- Il tecnico chiude il collegamento dopo 5 secondi senza pacchetti (telefono spento, pagina chiusa).
- Cliente e tecnico vedono sempre «Cellulare collegato» e possono staccarlo.
- Nessuna registrazione (V1). Avviso privacy sulla pagina (persone e documenti inquadrati).
- **Rischio residuo:** la pagina web la serve il centralino. Un centralino compromesso potrebbe servire una pagina modificata che manda il video altrove. Riduzione: pagina statica senza risorse esterne, Content-Security-Policy stretta con impronta dello script, pagina firmata e controllata in CI. Scritto in [rischi.md](rischi.md) (R13).

## Come avviarlo

```
ters-industry-server avvia ... --web 0.0.0.0:443 --web-cert fullchain.pem --web-chiave privkey.pem \
                      --media 0.0.0.0:3478 [--media-pubblico IP:3478] \
                      --web-indirizzo https://assistenza.dominio
```

`--web-indirizzo` è l'indirizzo che finisce nel QR (senza, quello locale di `--web`).

Uso nella sessione:

- **Cliente**: nella finestra della sessione, scheda «Mostra la macchina con il cellulare» → «Collega il cellulare». Compare il QR (con il nome della pagina sotto); a telefono collegato, «Stacca il cellulare». I pulsanti sono fermi mentre il tecnico usa mouse e tastiera.
- **Tecnico**: pulsante con il telefono nella barra: il QR compare sul PC del cliente. Serve il centralino con `--web` e `--media`; la finestra del server e `TERS-Industry-server.bat` da soli non li accendono. Se è il cliente a chiederlo, il tecnico risponde da solo. Finestra «Cellulare del cliente» spostabile e ridimensionabile, microfono acceso/spento, «Stacca». Meglio la cuffia: il PC del tecnico non cancella l'eco.
- Fine sessione, «Termina» o chiave tolta chiudono anche il telefono.

Senza `--web-cert` la pagina va in HTTP solo su un indirizzo locale (prove). Prova completa senza telefono: `scripts/prova-telefono.sh` (centralino vero, tecnico in rete, Chromium con fotocamera finta).

## Prova con un telefono vero senza dominio

`prova-windows.ps1 -Telefono` (vedi [prova-windows.md](prova-windows.md), punto 10). La pagina passa da un tunnel HTTPS temporaneo di Cloudflare (`cloudflared`, indirizzo `*.trycloudflare.com`, senza account), e video e audio vanno dal telefono al PC in rete locale (UDP 3478). Il tunnel vede solo la pagina e l'offerta SDP. Il segreto dell'invito sta nel frammento `#`, che il browser non invia, e i media sono cifrati da capo a capo, quindi il tunnel non può fingersi il tecnico. Solo per prova: con il dominio vero il tunnel non serve.

## Cosa serve

- **Dominio con certificato HTTPS pubblico** (per esempio Let's Encrypt): i browser aprono fotocamera e microfono solo da pagine HTTPS. È il punto «Dominio» ancora aperto.
- Porta UDP per il relay media sul centralino (oltre a 443/UDP del QUIC e 443/TCP per la pagina). Nessun server TURN: il centralino inoltra i pacchetti al tecnico dentro QUIC.

## Stato

Vedi [piano.md](piano.md), punto 9.2.
