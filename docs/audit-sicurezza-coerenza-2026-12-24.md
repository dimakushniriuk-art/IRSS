> Nota 0C: documento storico. Dove compare **IRSS** è il nome in uso al momento dei fatti. Il prodotto si chiama TERS Industry.

# TERS Industry: audit sicurezza e coerenza (24 dicembre 2026)

Richiesta di Dima: CONFIG-Sicurezza/coerenza su tutto il progetto. Base: `main` a `0454cb6`. Nessuna pull request aperta; le PR #41 e #42 erano già mergiate.

Si correggono solo problemi verificati, reversibili, senza riscrivere autenticazione, protocollo o crittografia.

## Controllato e a posto

- Nessun `unsafe` nel codice IRSS; ogni crate ha `forbid(unsafe_code)`.
- `AGENTS.md` e `CLAUDE.md` identici.
- `sim-usb` ha `compile_error!` in rilascio; la CI ora lo verifica anche per ca-tool, cliente, tecnico e centralino.
- Licenze: `cargo deny check` (avvisi, divieti, licenze, fonti).
- TLS 1.3 con provider `ring`; certificato del centralino fissato.
- Pagina del telefono in HTTP solo su indirizzo locale; console solo HTTPS.
- Login tecnico, «Accetta» firmato, revoca, legame del canale: già coperti dall’esame del 23/12.

## Corretto in questo lavoro

| Gravità | Problema | Correzione |
|---|---|---|
| P1 | File di chiave privata scritti con i permessi predefiniti (`0644` con umask `0022`) | `write_secret_file` / `restrict_secret_file` (`0600` su Unix) per CA, aggiornamenti, registri, firme del registro, `server.key`, chiave simulata |
| P1 | Script USB: formattazione per lettera senza ricontrollare il disco | `Stesso-Disco` prima di `Format-Volume` in `programma-chiavetta.ps1` e `configura-chiavetta.ps1` |
| P1 | Un modello in cartella ma fuori da `PACCHETTO.sha256` si poteva caricare | `verify_package` rifiuta il pacchetto; prova `modello_fuori_dal_pacchetto_rifiutato` |
| P2 | La pagina del telefono ignorava una riga `a=fingerprint` anomala | Rifiuto, come `impronta_sdp` del tecnico |
| P2 | Un solo IP poteva occupare tutte le 512 connessioni della pagina | Tetto 32 connessioni aperte per IP |
| P2 | `ters-industry-server.cfg` accettava chiavi ripetute e valori vuoti | Stesse regole dei `.cfg` di cliente e tecnico |
| P2 | CI: prove solo con `sim-usb`; rifiuto in rilascio solo per i crate hwkey | Prove anche senza feature; rifiuto anche per i programmi |
| P3 | `docs/minacce.md` T4 diceva «firma del manifesto da fare» | Allineato: manifesto, firma e modello fuori elenco |
| P3 | `piano.md` / `stato.md` dicevano ancora «PR da mergiare» dopo i merge | Allineati a `main` |
| P3 | Piano chiedeva ancora l’approvazione dei testi di sicurezza nei programmi | Nota: Dima li ha tolti il 24/12; il catalogo resta in `chat` |

## Aperto (non corretto qui)

### Serve una decisione di Dima

- **REQ-013 e chiave del tecnico:** togliere la chiave del cliente chiude la sessione; togliere quella del tecnico, oggi, no. Il requisito dice «la chiave». Da decidere se vale anche per il tecnico.

### Alto impatto, da fare a parte

- Qualità dello schermo su QUIC ferma a circa 300 kbit/s.
- Telefono: a sessione finita il centralino non chiude da sé il collegamento.
- `ters-industry-updater` scrive `attiva.txt` ma nessun programma lo legge per avviare la nuova versione.
- Installatore: se un programma è in uso, si ferma a metà e lascia versioni miste.

### Medio / basso, già nell’esame del 23/12

Restano aperti, tra gli altri: finestra file che blocca «Block» e «End»; file in arrivo accumulati in memoria; conversioni Hugging Face da richieste di chiunque; cattura Windows che non riparte; registro oltre 7 giorni ritentato senza fine; rifiuti anonimi del centralino senza tetto; 8 indirizzi video del telefono occupabili.

### Limiti accettati

- Su Windows i permessi delle chiavi restano le ACL della cartella: non si impostano ACL esplicite in questo lavoro.
- Chiavi di sviluppo su file; YubiKey vere ancora da collegare.
- Chiavi PEM della console e della pagina HTTPS: file forniti da chi installa, non scritti da IRSS.

## Prove

Qualità su questa macchina: `cargo fmt --all --check`; clippy `-D warnings` con e senza `sim-usb`; test del workspace con e senza le feature di sviluppo; build di rilascio; `sim-usb` rifiutato in rilascio per hwkey-client, hwkey-tech, ca-tool, ui-client, ui-tech e server; `cargo deny check` (advisories, bans, licenses, sources ok); `documentazione.py --controlla` allineato (19 funzioni). Prove nuove: `chiave_privata_solo_proprietario`, `modello_fuori_dal_pacchetto_rifiutato`, `parse_rifiuta_chiave_ripetuta_e_vuota`.
