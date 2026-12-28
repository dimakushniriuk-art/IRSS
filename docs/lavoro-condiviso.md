# TERS Industry: lavoro da Claude Code e da Cursor

Dima può lavorare su TERS Industry da Claude Code e da Cursor. I due strumenti non condividono la chat, la memoria interna né i file non salvati. Condividono solo ciò che è nel repository GitHub.

Repository: https://github.com/dimakushniriuk-art/ters-industry  
Ramo ufficiale: `main`

## Cosa è salvato e sincronizzato

| Cosa | Dove sta | Si vede da entrambi? |
|---|---|---|
| Codice | repository, dopo commit e push | sì, dopo pull |
| Stato, piano, decisioni | `docs/stato.md`, `docs/piano.md`, `docs/decisioni.md` | sì, dopo pull |
| Documentazione delle funzioni | `documentazione/` (catalogo `funzioni.toml`, script `scripts/documentazione.py`) | sì, dopo pull |
| Istruzioni per gli assistenti | `CLAUDE.md` (Claude Code) e `AGENTS.md` (Cursor), testo identico | sì |
| Pull request e CI | GitHub | sì |
| Chat di una sessione | nello strumento in cui è avvenuta | no |
| Memoria interna di Cursor o di Claude | fuori dal repository | no |
| File modificati e non pushati | solo su quella macchina o su quella VM | no |

Regola: se una cosa deve sopravvivere e essere vista dall'altro strumento, va scritta nel repository e pushata.

## Prima di lavorare

1. `git fetch origin`
2. Allinearsi a `origin/main` (`git pull origin main` se si è su `main`).
3. Leggere `docs/stato.md` e `docs/piano.md`.
4. Controllare le pull request aperte su GitHub. Se l'altro strumento ha un lavoro in corso, non toccare gli stessi file.

## Durante il lavoro

- Un ramo per lavoro. Claude Code usa rami `claude/…`. Cursor usa rami `cursor/…`.
- Non lavorare in due sessioni contemporanee sulla stessa modifica.
- Ogni decisione nuova va in `docs/decisioni.md` con il perché.
- Se cambia una funzione, aggiornare la sua cartella in `documentazione/` (`python scripts/documentazione.py --aggiorna`, poi testo e schermate se serve).

## A fine lavoro

1. Spuntare `docs/piano.md`.
2. Aggiornare `docs/stato.md`: data, cosa è stato fatto, da dove ripartire.
3. Commit.
4. Push del ramo.
5. Pull request verso `main`.
6. Merge quando la CI è verde.
7. Dall'altro strumento: `git pull origin main` prima di riprendere.

Senza push e merge, l'altro strumento resta sul lavoro vecchio.

## Cosa non si sincronizza da solo

- Il testo delle chat.
- I todo tenuti solo dentro una sessione.
- I file di prova locali (`ca/`, chiavette simulate, `target/`, modelli di traduzione scaricati).
- Il PC Windows di Dima: il collaudo resta un passo manuale, da annotare poi in `docs/stato.md`.

## Se i due lati divergono

Vince `origin/main`. Recuperare il lavoro rimasto su un ramo o in una pull request, unirlo, aggiornare `docs/stato.md`. Non copiare a mano pezzi di chat: riscrivere nei documenti solo i fatti e le decisioni.
