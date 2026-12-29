# TERS Industry: istruzioni per chi lavora nel repository

Queste istruzioni valgono per Claude Code, Cursor e qualsiasi altro strumento. `CLAUDE.md` e `AGENTS.md` devono restare identici: se ne cambi uno, copia lo stesso testo nell'altro.

## Fonte unica

- La memoria del progetto è il repository GitHub `dimakushniriuk-art/ters-industry`, ramo `main`. Codice, documenti, stato e decisioni vivono solo lì.
- Le chat di Claude Code e di Cursor **non si vedono tra loro**. Ogni scelta, avanzamento o lavoro aperto va scritto nei documenti del repository, altrimenti l'altro strumento non lo sa.
- Prima di iniziare: `git fetch origin`. Se c'è una pull request aperta dell'altro strumento, leggerla prima di partire. Il lavoro in corso sta sul ramo della richiesta, non si riallinea a `main` se Dima ha chiesto di restare su quel ramo.
- A fine lavoro: commit, push e pull request verso `main`. Non unire a `main` e non chiudere richieste finché Dima non lo dice. Dopo un merge fatto da Dima, l'altro strumento deve fare pull. Un lavoro non pushato non esiste per l'altro lato.
- Un solo lavoro alla volta sugli stessi file. Non tenere due sessioni aperte sulla stessa modifica.
- Dettaglio: [docs/lavoro-condiviso.md](docs/lavoro-condiviso.md). Avanzamento dei punti: [docs/avanzamento.md](docs/avanzamento.md).

## Memoria di progetto

- Prima di tutto leggere `docs/stato.md` (dove siamo, da dove ripartire), `docs/piano.md` (lista dei lavori) e `docs/avanzamento.md` se esiste.
- A ogni punto chiuso: aggiornare `docs/avanzamento.md`. A ogni lavoro chiuso: spuntare `docs/piano.md`, aggiornare `docs/stato.md`, e scrivere in `docs/decisioni.md` ogni nuova scelta con il suo perché.
- Il nome unico è **TERS Industry** (Technical Equipment Remote Support), ovunque. Dove non si possono usare spazi: `ters-industry`. IRSS è il vecchio nome: non usarlo in testi nuovi. Crate e comandi usano `ters-industry`. I vecchi codici e inviti di assistenza sono rifiutati. Proprietario: Dima. Lingua dei documenti e dei messaggi: italiano.
- `unsafe` solo in `crates/sessione-nt`, ogni blocco con commento `SAFETY`. Tutti gli altri crate restano `forbid`. Solo licenze permissive.
- Dopo una modifica prova solo ciò che hai toccato: `cargo check -p <crate>`, poi la prova collegata o i test di quel crate. Non lanciare test, clippy o compilazioni di tutto il workspace a ogni modifica. A fine blocco: formato, clippy e test dei crate cambiati e di quelli che li usano direttamente. Codice solo Windows: cargo di Windows, da una copia separata su `C:`. Niente modelli di traduzione (né download, né prove, né pacchetto); i test leggeri del crate, senza modelli, sono ammessi. La prova di tutto il progetto si fa solo alla fine.
- Commit locali piccoli, uno per punto, con il numero del punto. Push solo a fine blocco. Mai push forzati, rebase o squash. Dopo il blocco 0 un push su una richiesta fa partire solo formato, PIN, nome e documentazione. Le prove pesanti si lanciano a mano, per gruppo (`check`, `servizi`, `telefono`, `traduzione`, `pacchetto`, `completo`). I servizi Windows installati si provano solo con il gruppo `servizi` su GitHub, mai sul PC di Dima.
- La feature `sim-usb` è solo per sviluppo: non deve mai compilare in rilascio.
- Clean room: non leggere né copiare codice GPL/AGPL (per esempio RustDesk); registrare le fonti consultate in `docs/clean-room.md`.
- Interfaccia: seguire `docs/design-os/README.md`. Non cambiare lo stile approvato senza richiesta di Dima. Non introdurre React o shadcn nel prodotto.
- Nessun PIN, chiave, certificato privato o segreto nel repository, nei log o nei report. Se identità, permessi o firma non si possono verificare, si nega. Il server non è considerato affidabile: i PC verificano da soli.

## Documentazione delle funzioni

- Ogni funzione completa sta in `documentazione/<cartella>/`, con testo e schermate. Il catalogo è `documentazione/funzioni.toml`. `docs/` resta la memoria di progetto.
- Se cambia il codice di una funzione, aggiornare quella cartella: compilare, `python scripts/documentazione.py --aggiorna`, poi rivedere testo e schermate se il comportamento o l’interfaccia sono cambiati. Una funzione nuova si aggiunge al catalogo, con la sua cartella.
- Prima del commit: `python scripts/documentazione.py --controlla`. La CI lo rifà e, sulle pull request, rifiuta un cambio di sorgenti senza aggiornare la cartella della funzione.
