# IRSS: istruzioni per chi lavora nel repository

- Prima di tutto leggere `docs/stato.md` (dove siamo, da dove ripartire) e `docs/piano.md` (lista dei lavori).
- A ogni lavoro chiuso: spuntare `docs/piano.md`, aggiornare `docs/stato.md`, e scrivere in `docs/decisioni.md` ogni nuova scelta con il suo perché.
- Il prodotto si chiama solo **IRSS** (Industrial Remote Support System). Proprietario: Dima. Lingua dei documenti e dei messaggi: italiano.
- Regole: niente `unsafe`; solo licenze permissive (`cargo deny check`); `cargo fmt`, `cargo clippy -D warnings` e test con e senza `--features irss-ca-tool/sim-usb,irss-ui-client/sim-usb,irss-server/sim-usb,irss-ui-tech/sim-usb`.
- La feature `sim-usb` è solo per sviluppo: non deve mai compilare in rilascio.
- Clean room: non leggere né copiare codice GPL/AGPL (per esempio RustDesk); registrare le fonti consultate in `docs/clean-room.md`.
