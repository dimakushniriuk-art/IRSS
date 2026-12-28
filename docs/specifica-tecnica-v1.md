> Nota 0C: documento storico. Dove compare **IRSS** è il nome in uso al momento dei fatti. Il prodotto si chiama TERS Industry.

# TERS Industry (Technical Equipment Remote Support): specifica tecnica v1

21 dicembre 2026 · copia nel repository della specifica su https://claude.ai/artifact/A3ZnfCUuBmwvP2fcShfS9W

Complemento al documento di progetto iniziale. Fissa le scelte tecniche per una prima versione il più sicura, veloce, chiara e leggera possibile. Le parti segnate *(inferenza)* sono valutazioni da verificare con prototipo o fonte.

## Principi

- **Sicurezza:** nessuna porta in ascolto, nessuna fiducia nel server, chiavi solo in hardware, crittografia standard, chiusura in caso di errore.
- **Velocità:** un solo salto via relay, QUIC (niente blocco in testa alla coda), video a bassa latenza.
- **Chiarezza:** un solo protocollo, un solo formato di messaggi, un solo sistema operativo cliente (Windows).
- **Leggerezza:** client Windows piccolo, nessun modello di traduzione sulla macchina, nessun runtime esterno.

## Decisioni v1

| Tema | Scelta | Motivo |
|---|---|---|
| Sistema operativo cliente | Windows (confermato) | Copre le macchine dei clienti |
| Trasporto | Solo relay, QUIC su UDP/443 in uscita, ripiego TLS su TCP/443 | Nessun socket raggiungibile; passa i firewall |
| Garante delle chiavi | CA IRSS offline | Il server distribuisce ma non può inventare tecnici o macchine |
| Legame canale-chiavi | TLS 1.3 con chiavi temporanee + firma hardware dell'exporter TLS | Il relay non può leggere né sostituirsi |
| Video | VP8 (poi VP9) con libvpx | Nessun costo di brevetto H.264 *(inferenza, verificare col legale)* |
| Interfaccia | egui | Licenza MIT/Apache, leggera |
| Profilo predefinito | Solo visualizzazione | Privilegio minimo, sicurezza macchina |

## Modello di fiducia

- **CA IRSS offline** (radice su HSM o YubiKey in cassaforte, cerimonia a due persone). Firma certificati brevi per:
  - macchina: ID macchina, seriale chiave, chiave pubblica PIV P-256, cliente;
  - tecnico: nome, ruolo, chiave pubblica FIDO2, clienti autorizzati, scadenza (es. 90 giorni).
- I software contengono solo la chiave pubblica della radice. Il server fornisce i certificati e l'elenco di revoca firmato dalla CA con scadenza breve; senza elenco fresco la sessione non parte.
- Il server ha una sua chiave solo per il TLS verso i client e per firmare i registri (catena di hash), mai per autorizzare sessioni.

## Protocollo di sessione

1. **QR**: CBOR compatto `{v, m, n, iat, exp}` + firma ECDSA P-256 dalla PIV, codificato base45 nel QR o base32 come testo. Il server applica la scadenza dal momento di ricezione (tolleranza sull'orologio del cliente).
2. **Tecnico**: login FIDO2 sul server (webauthn-rs lato server; su Windows il client usa webauthn.dll), invia il token; il server controlla firma, certificati, revoche, monouso.
3. **Richiesta**: il server inoltra al client cliente la richiesta con il certificato del tecnico; il client verifica la firma della CA, mostra nome e profilo, attende «Accetta» (2 min).
4. **Canale**: entrambi aprono una connessione QUIC in uscita al relay; il relay unisce i due flussi per ID sessione. Dentro, TLS 1.3 tra i due capi con chiavi temporanee.
5. **Legame**: ciascun capo firma l'exporter TLS + ID sessione: il cliente con la PIV, il tecnico con un'asserzione FIDO2 il cui challenge è l'hash dell'exporter. Ognuno verifica la firma dell'altro sul certificato CA. Se fallisce, chiusura.
6. **Presenza chiave**: ogni 500 ms il client fa firmare alla PIV una sfida casuale; mancata risposta o rimozione (evento PC/SC) = chiusura entro 1 s.
7. **Chiusura**: cancellazione delle chiavi di sessione, motivo registrato, ritorno allo stato inerte.

## Client Windows

- Nessun servizio a riposo. Con la chiave inserita e dopo «Accetta» parte un processo per la sola sessione.
- Cattura: Windows.Graphics.Capture / DXGI Desktop Duplication. Input: SendInput, filtrato dal profilo.
- Limite v1 da accettare o no: senza servizio SYSTEM non si controllano UAC, finestre elevate e schermata di login *(inferenza)*.
- Binari firmati (Authenticode), aggiornamenti firmati con chiave IRSS offline.

## Prestazioni e leggerezza (obiettivi da misurare)

- Latenza schermo end-to-end < 150 ms su relay europeo; 1080p a 15–30 fps adattivi.
- Client Windows < 15 MB, RAM < 150 MB in sessione.
- Traduzione OPUS-MT int8 solo sul PC del tecnico.

## Struttura del codice

Workspace Cargo in `crates/`: `core-crypto`, `proto`, `hwkey-client`, `hwkey-tech`, `transport`, `screen`, `input`, `files`, `chat`, `translate`, `ui-client`, `ui-tech`, `server`, `updater`, `ca-tool`.
Regole: `#![forbid(unsafe_code)]` salvo moduli Windows motivati, solo licenze permissive.

## Da decidere

- Servizio SYSTEM su Windows per UAC e login: sì o no.
- Dove gira il relay (DMZ aziendale o VPS europeo).
