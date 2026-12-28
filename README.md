# TERS Industry

**Technical Equipment Remote Support**

TERS Industry è un software di assistenza remota sicura per macchine industriali. Una sessione si apre solo con tre prove fisiche: la chiave hardware del cliente nella macchina, la chiave FIDO2 del tecnico e il clic «Accetta» del cliente. Nessuna porta in ascolto sulla macchina; il server fa da centralino e relay ma non legge i contenuti.

Codice 100% proprietario in Rust, sviluppato per la certificazione IEC 62443-4-1/4-2 e la conformità al Cyber Resilience Act.

> Il vecchio nome IRSS (Industrial Remote Support System) è ancora in crate, comandi e script. Il cambio nel codice è un lavoro a parte: vedi il [registro delle decisioni](docs/decisioni.md).

## Documenti

- **[Stato del progetto: da qui si riparte](docs/stato.md)**
- [Lavoro da Claude Code e da Cursor](docs/lavoro-condiviso.md)
- [Piano di lavoro](docs/piano.md)
- [Specifica tecnica v1](docs/specifica-tecnica-v1.md)
- [Fasi di sviluppo](docs/fasi-di-sviluppo.md)
- [Passo 1: decisioni legali e organizzative](docs/passo-01-decisioni.md)
- [Registro delle decisioni](docs/decisioni.md)
- [Registro clean room](docs/clean-room.md)
- [Documentazione delle funzioni, con schermate](documentazione/README.md)

## Struttura

| Cartella | Contenuto |
|---|---|
| `crates/core-crypto` | Firme, verifica token, chiavi di sessione |
| `crates/proto` | Messaggi CBOR del protocollo |
| `crates/hwkey-client` | Chiave PIV del cliente, firma QR, presenza |
| `crates/hwkey-tech` | Chiave FIDO2 del tecnico |
| `crates/transport` | Relay QUIC e canale cifrato |
| `crates/screen`, `crates/input` | Cattura schermo, mouse e tastiera (Windows) |
| `crates/files`, `crates/chat`, `crates/translate` | File, chat, traduzione locale |
| `crates/updater` | Aggiornamenti firmati |
| `crates/ui-client`, `crates/ui-tech` | Programmi del cliente e del tecnico |
| `crates/server` | Centralino e relay |
| `crates/ca-tool` | Strumento offline della CA IRSS |
| `documentazione/` | Una cartella per ogni funzione completa, con schermate |

## Regole

- `unsafe` vietato (`#![forbid(unsafe_code)]` in ogni crate).
- Solo dipendenze con licenza permissiva.
- Ogni modifica passa da `cargo fmt`, `cargo clippy -D warnings`, `cargo test` e la CI su Windows.
- Se cambia una funzione, si aggiorna `documentazione/` (`python scripts/documentazione.py --aggiorna`). La CI controlla che resti allineata.

## Comandi

```
cargo build --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
python scripts/documentazione.py --aggiorna
python scripts/documentazione.py --controlla
```

## Licenza

Proprietaria. Vedi [LICENSE](LICENSE).
