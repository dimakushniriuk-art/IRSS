# TERS Industry: lavoro da Claude Code e da Cursor

Dima può lavorare su TERS Industry da Claude Code e da Cursor. I due strumenti non condividono la chat, la memoria interna né i file non salvati. Condividono solo ciò che è nel repository GitHub.

Repository: https://github.com/dimakushniriuk-art/ters-industry  
Ramo ufficiale: `main`

## Cosa è salvato e sincronizzato

| Cosa | Dove sta | Si vede da entrambi? |
|---|---|---|
| Codice | repository, dopo commit e push | sì, dopo pull |
| Stato, piano, decisioni, avanzamento | `docs/stato.md`, `docs/piano.md`, `docs/decisioni.md`, `docs/avanzamento.md` | sì, dopo pull |
| Documentazione delle funzioni | `documentazione/` (catalogo `funzioni.toml`, script `scripts/documentazione.py`) | sì, dopo pull |
| Istruzioni per gli assistenti | `CLAUDE.md` (Claude Code) e `AGENTS.md` (Cursor), testo identico | sì |
| Pull request e CI | GitHub | sì |
| Chat di una sessione | nello strumento in cui è avvenuta | no |
| Memoria interna di Cursor o di Claude | fuori dal repository | no |
| File modificati e non pushati | solo su quella macchina o su quella VM | no |

Regola: se una cosa deve sopravvivere e essere vista dall'altro strumento, va scritta nel repository e pushata.

## Prima di lavorare

1. `git fetch origin`
2. Se Dima ha chiesto di restare su un ramo di richiesta, restare lì. Altrimenti allinearsi a `origin/main`.
3. Leggere `docs/stato.md`, `docs/piano.md` e `docs/avanzamento.md`.
4. Controllare le pull request aperte su GitHub. Se l'altro strumento ha un lavoro in corso, non toccare gli stessi file.

## Durante il lavoro

- Un ramo per lavoro. Claude Code usa rami `claude/…`. Cursor usa rami `cursor/…`.
- Non lavorare in due sessioni contemporanee sulla stessa modifica.
- Ogni decisione nuova va in `docs/decisioni.md` con il perché.
- Ogni punto chiuso va in `docs/avanzamento.md`.
- Dopo una modifica prova solo ciò che hai toccato. A fine blocco: formato, clippy e test dei crate cambiati e di quelli che li usano direttamente.
- Commit locali piccoli, uno per punto. Push solo a fine blocco. Mai push forzati, rebase o squash.
- Dopo il blocco 0 un push su una richiesta fa partire solo i controlli leggeri. Le prove pesanti si lanciano a mano, per gruppo. I servizi Windows installati si provano solo con il gruppo `servizi` su GitHub.
- Se cambia una funzione, aggiornare la sua cartella in `documentazione/` (`python scripts/documentazione.py --aggiorna`, poi testo e schermate se serve).
- `unsafe` solo in `crates/sessione-nt`, ogni blocco con commento `SAFETY`. Gli altri crate restano `forbid`.

## A fine lavoro

1. Spuntare `docs/piano.md`.
2. Aggiornare `docs/stato.md` e `docs/avanzamento.md`: data, cosa è stato fatto, da dove ripartire.
3. Commit.
4. Push del ramo, senza force.
5. Pull request verso `main`.
6. Non unire e non chiudere la richiesta finché Dima non lo dice.
7. Dall'altro strumento: `git pull` del ramo di lavoro, oppure `git pull origin main` dopo un merge fatto da Dima.

Senza push, l'altro strumento resta sul lavoro vecchio.

## Cosa non si sincronizza da solo

- Il testo delle chat.
- I todo tenuti solo dentro una sessione.
- I file di prova locali (`ca/`, chiavette simulate, `target/`, modelli di traduzione scaricati).
- Il PC Windows di Dima: il collaudo resta un passo manuale, da annotare poi in `docs/stato.md`. Non installare servizi TERS e non cambiare le impostazioni di Windows su quel PC.

## Se i due lati divergono

Vince `origin/main` per ciò che Dima ha già unito. Recuperare il lavoro rimasto su un ramo o in una pull request, aggiornare `docs/stato.md`. Non copiare a mano pezzi di chat: riscrivere nei documenti solo i fatti e le decisioni.
