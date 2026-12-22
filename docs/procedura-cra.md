# Procedura per difetti e vulnerabilità (CRA)

Bozza interna. La classe CRA e gli obblighi di segnalazione vanno confermati con il legale prima della vendita.

## Chi
- Titolare: Dima.
- Segnalazioni: un indirizzo pubblico da attivare prima della vendita.
- Secondo revisore: ancora da nominare.

## Difetto interno
1. Chi lo trova apre una nota in `docs/stato.md` (cosa, dove, gravità).
2. Si riproduce con una prova automatica, se possibile.
3. Si corregge sul ramo di lavoro, con prova che falliva prima.
4. `cargo fmt`, `cargo clippy -D warnings`, test con e senza `sim-usb`.
5. Pull request verso `main`. Merge quando la CI è verde.

## Vulnerabilità
1. Non pubblicare i dettagli finché non c'è la correzione.
2. Valutare: accesso, dati, macchina industriale, relay cieco.
3. Correzione, prova, SBOM aggiornato.
4. Se il prodotto è in vendita: valutare la segnalazione CRA con il legale (vulnerabilità sfruttata, tempi).
5. Avvisare chi ha il pilota, con istruzioni di aggiornamento firmato.

## Gravità
- Critica: sessione aperta senza «Accetta», relay che legge, chiave falsa accettata.
- Alta: chiusura lenta dopo revoca o chiave tolta, file fuori cartella.
- Media: interfaccia, traduzione, misura.
- Bassa: testo, documento.

## Cosa non fare
- Non leggere codice GPL/AGPL per «vedere come fanno gli altri».
- Non mettere `sim-usb` in un rilascio.
- Non firmare un aggiornamento con la chiave della CA.
