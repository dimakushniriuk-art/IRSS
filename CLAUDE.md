# TERS Industry: istruzioni per chi lavora nel repository

Queste istruzioni valgono per Claude Code, Cursor e qualsiasi altro strumento. `CLAUDE.md` e `AGENTS.md` devono restare identici: se ne cambi uno, copia lo stesso testo nell'altro.

## Fonte unica

- La memoria del progetto è il repository GitHub `dimakushniriuk-art/ters-industry`, ramo `main`. Codice, documenti, stato e decisioni vivono solo lì.
- Le chat di Claude Code e di Cursor **non si vedono tra loro**. Ogni scelta, avanzamento o lavoro aperto va scritto nei documenti del repository, altrimenti l'altro strumento non lo sa.
- Prima di iniziare: `git fetch origin` e allinearsi a `origin/main`. Se c'è una pull request aperta dell'altro strumento, leggerla prima di partire.
- A fine lavoro: commit, push e pull request verso `main`. Merge quando la CI è verde. Dopo il merge, l'altro strumento deve fare pull. Un lavoro non pushato non esiste per l'altro lato.
- Un solo lavoro alla volta sugli stessi file. Non tenere due sessioni aperte sulla stessa modifica.
- Dettaglio: [docs/lavoro-condiviso.md](docs/lavoro-condiviso.md).

## Memoria di progetto

- Prima di tutto leggere `docs/stato.md` (dove siamo, da dove ripartire) e `docs/piano.md` (lista dei lavori).
- A ogni lavoro chiuso: spuntare `docs/piano.md`, aggiornare `docs/stato.md`, e scrivere in `docs/decisioni.md` ogni nuova scelta con il suo perché.
- Il nome unico è **TERS Industry** (Technical Equipment Remote Support), ovunque. Dove non si possono usare spazi: `ters-industry`. IRSS è il vecchio nome: non usarlo in testi nuovi. Crate e comandi usano `ters-industry`. I codici `IRSS1-` e `IRSSJ-` restano fino alla fase 7. Proprietario: Dima. Lingua dei documenti e dei messaggi: italiano.
- Regole: niente `unsafe`; solo licenze permissive; `cargo fmt`, `cargo clippy -D warnings` e test con e senza `--features ters-industry-ca-tool/sim-usb,ters-industry-client/sim-usb,ters-industry-server/sim-usb,ters-industry-technician/sim-usb`.
- La feature `sim-usb` è solo per sviluppo: non deve mai compilare in rilascio.
- Clean room: non leggere né copiare codice GPL/AGPL (per esempio RustDesk); registrare le fonti consultate in `docs/clean-room.md`.
- Interfaccia: seguire `docs/design-os/README.md`. Non cambiare lo stile approvato senza richiesta di Dima. Non introdurre React o shadcn nel prodotto.

## Documentazione delle funzioni

- Ogni funzione completa sta in `documentazione/<cartella>/`, con testo e schermate. Il catalogo è `documentazione/funzioni.toml`. `docs/` resta la memoria di progetto.
- Se cambia il codice di una funzione, aggiornare quella cartella: compilare, `python scripts/documentazione.py --aggiorna`, poi rivedere testo e schermate se il comportamento o l’interfaccia sono cambiati. Una funzione nuova si aggiunge al catalogo, con la sua cartella.
- Prima del commit: `python scripts/documentazione.py --controlla`. La CI lo rifà e, sulle pull request, rifiuta un cambio di sorgenti senza aggiornare la cartella della funzione.
