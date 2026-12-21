# IRSS: stato del progetto (memoria)

Leggere questo file per ripartire senza rileggere chat o codice. Aggiornarlo a ogni sessione di lavoro.

## Dove siamo (21 dicembre 2026)

- **Fase 0, tappa 1 completata:** CA di sviluppo, firme, certificati, elenco di revoca e codice di assistenza (QR) firmato da una chiavetta USB simulata.
- **Fase 0, tappa 2 completata:** logica del centralino in memoria: login del tecnico con la sua chiave, richiesta di sessione con controllo «tecnico abilitato per questo cliente», risposta «Accetta / Rifiuta» firmata dalla chiave del cliente, profilo riducibile, rifiuto automatico dopo 2 minuti, registro eventi. Provabile con `irss-server prova-sessione`.
- **Prossimo lavoro:** tappa 3 della fase 0: relay QUIC con canale cifrato legato alle chiavi e chiusura alla rimozione della chiave (passo 8). In parallelo: SBOM e fuzzing (passo 3).
- **Limite noto da chiudere al passo 6:** il registro dei codici già usati è in memoria e si azzera a ogni avvio.
- **Serve da Dima:** secondo revisore, secondo custode della CA, dominio; YubiKey vere prima di chiudere il passo 6.

## Cosa è stato fatto e perché

| Data | Fatto | Perché |
|---|---|---|
| 2026-12-21 | Specifica tecnica v1 e schema dei 16 passi | Fissare le scelte prima del codice |
| 2026-12-21 | Nome IRSS, proprietà di Dima | Decisione di Dima |
| 2026-12-21 | Repository, workspace Cargo, CI Linux+Windows, cargo-deny | Processo sicuro fin dal primo commit (IEC 62443-4-1) |
| 2026-12-21 | Risposte alle 20 domande del passo 1 | Vedi [decisioni.md](decisioni.md) |
| 2026-12-21 | `core-crypto`: firme P-256 con dominio | Una firma non può essere riusata in un altro contesto |
| 2026-12-21 | `proto`: certificati con ambiente Dev/Prod | Una CA di sviluppo non può mai autorizzare in produzione |
| 2026-12-21 | Elenco di revoca con scadenza breve (7 giorni) | Senza elenco fresco nessuna sessione parte |
| 2026-12-21 | Simulazione `sim-usb` con blocco in rilascio | Sviluppare senza YubiKey senza rischiare che finisca nel prodotto |
| 2026-12-21 | Token QR CBOR + base32/base45 | Compatto (codice testo ~165 caratteri), QR in modo alfanumerico |
| 2026-12-21 | Centralino `Broker`: login tecnico, richiesta, risposta firmata | Il centralino non può aprire sessioni da solo: servono certificato del tecnico, QR e «Accetta» firmati |
| 2026-12-21 | Tecnico con chiave simulata al posto di FIDO2 | FIDO2 su Windows richiede webauthn.dll e hardware; il flusso si sviluppa ora, la chiave vera si collega dopo |
| 2026-12-21 | Finestra «Accetta» testuale | Prova del flusso senza grafica; la finestra egui viene al passo 7 |

## Come provare il flusso (sviluppo)

```
F=irss-ca-tool/sim-usb,irss-ui-client/sim-usb,irss-server/sim-usb
cargo build --workspace --features $F
B=target/debug
$B/irss-ca-tool init --ca ./ca --dev
$B/irss-ca-tool prepara-chiavetta --usb /percorso/chiavetta --seriale SIM-0001 --pin 123456
$B/irss-ca-tool emetti-macchina --ca ./ca --usb /percorso/chiavetta --pin 123456 --macchina MAC-0001 --cliente "Cliente Prova"
$B/irss-ui-client qr --usb /percorso/chiavetta --pin 123456
$B/irss-server verifica-qr --radice ca/radice.anchor --cert /percorso/chiavetta/IRSS-SIM/machine.cert --revoche ca/revoche.crl IRSS1-...
$B/irss-ca-tool revoca --ca ./ca --seriale <seriale del certificato>

# Tappa 2: tecnico, richiesta e «Accetta» (seconda chiavetta per il tecnico)
$B/irss-ca-tool prepara-chiavetta --usb /percorso/chiavetta-tecnico --seriale SIM-T1 --pin 222222
$B/irss-ca-tool emetti-tecnico --ca ./ca --usb /percorso/chiavetta-tecnico --pin 222222 --nome "Mario Rossi" --ruolo "Tecnico IRSS" --clienti "Cliente Prova"
$B/irss-server prova-sessione --ca ./ca --usb-cliente /percorso/chiavetta --pin-cliente 123456 --usb-tecnico /percorso/chiavetta-tecnico --pin-tecnico 222222
```

Su Windows le chiavette hanno una lettera di unità: per esempio `--usb E:\\`.

## Limiti noti (accettati per la fase 0)

- La chiave simulata è un file copiabile; il PIN non la cifra.
- La CA di sviluppo ha la chiave in un file.
- Il registro anti-riuso è in memoria: `verifica-qr` e `prova-sessione` accettano di nuovo lo stesso codice a ogni avvio. Diventerà persistente nel server (passo 6).
- Il login del tecnico usa una chiave simulata al posto di FIDO2.
- Centralino senza rete: `prova-sessione` simula tecnico, centralino e cliente in un solo processo.
- La finestra «Accetta» è testuale.
- L'ora del QR viene dall'orologio della macchina, con tolleranza di 2 minuti.

## Mappa del codice

| Crate | Stato |
|---|---|
| `core-crypto` | Fatto per la tappa 1 |
| `proto` | Certificati, revoca, QR, anti-riuso in memoria, base45 |
| `hwkey-client` | Interfaccia `HwKey`, simulazione USB; manca PIV |
| `ca-tool` | CA di sviluppo: macchine, tecnici, revoche |
| `ui-client` | Comando `qr` |
| `server` | Libreria `Broker` (login, richieste, risposte, registro) + comandi `verifica-qr` e `prova-sessione` |
| Altri | Vuoti |
