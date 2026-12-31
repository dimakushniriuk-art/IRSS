# TERS Industry

**Technical Equipment Remote Support**

Software di assistenza remota sicura per macchinari industriali. Il tecnico vede lo schermo della macchina e, se il cliente lo permette, usa mouse e tastiera, scambia file e scrive in chat.

> **In sviluppo, non ancora pronto per l'uso in produzione.** Le chiavi hardware sono simulate e il collaudo su PC Windows veri è da fare. Lo stato aggiornato è in [docs/stato.md](docs/stato.md).

## Come funziona

Una sessione si apre solo con tre prove:

1. la chiave hardware del cliente, inserita nella macchina;
2. la chiave hardware del tecnico, inserita nel suo PC;
3. il consenso del cliente, completo o parziale.

Il cliente comunica al tecnico un codice monouso, valido un'ora. Il codice da solo non basta per collegarsi.

La macchina non ha porte in ascolto verso l'esterno: si collega lei al server. Il server mette in contatto i due PC e inoltra i dati, ma non può leggere schermo, file e chat, perché sono cifrati da un capo all'altro.

## Da dove partire

| Documento | Contenuto |
|---|---|
| [Stato del progetto](docs/stato.md) | Dove siamo e da dove ripartire |
| [Piano di lavoro](docs/piano.md) | Lavori fatti e da fare |
| [Registro delle decisioni](docs/decisioni.md) | Ogni scelta con il suo perché |
| [Lavoro da Claude Code e da Cursor](docs/lavoro-condiviso.md) | Regole per lavorare con i due strumenti |
| [Funzioni, con schermate](documentazione/README.md) | Una cartella per ogni funzione completa |
| [Collaudo su Windows](docs/collaudo-windows.md) | Un solo elenco di prove sul PC, in ordine di importanza |
| [Istruzioni per l’operatore](docs/istruzioni-operatore.md) | Una pagina per chi sta alla macchina |
| [Manuale per l’IT](docs/manuale-it.md) | Server, rete, copie di sicurezza, chiavi |
| [Manuale per il costruttore](docs/manuale-costruttore.md) | Che cosa fa, limiti, che cosa valutare |
| [Prove di accettazione](docs/accettazione.md) | Che cosa è garantito e quale prova lo controlla |
| [Specifica tecnica v1](docs/specifica-tecnica-v1.md) | Architettura e protocollo |
| [Fasi di sviluppo](docs/fasi-di-sviluppo.md) | Le tappe del progetto |
| [Decisioni legali e organizzative](docs/passo-01-decisioni.md) | Domande del passo 1 |
| [Registro clean room](docs/clean-room.md) | Fonti consultate |

## Struttura

| Cartella | Contenuto |
|---|---|
| `crates/ui-client`, `crates/ui-tech` | Programmi del cliente e del tecnico |
| `crates/ui-common` | Parti comuni delle finestre |
| `crates/server` | Server: mette in contatto i PC e inoltra i dati |
| `crates/core-crypto` | Firme, verifica dei token, chiavi di sessione |
| `crates/proto` | Messaggi del protocollo |
| `crates/transport` | Trasporto QUIC e canale cifrato |
| `crates/hwkey-client`, `crates/hwkey-tech` | Chiave hardware del cliente e del tecnico |
| `crates/screen`, `crates/input` | Cattura dello schermo, mouse e tastiera |
| `crates/files`, `crates/chat`, `crates/translate` | File, chat, traduzione locale |
| `crates/phone` | Video e audio dal cellulare del cliente |
| `crates/installer`, `crates/updater` | Installatore e aggiornamenti firmati |
| `crates/ca-tool` | Strumento offline che firma i certificati |
| `crates/robustezza`, `fuzz` | Prove con dati casuali e alterati |
| `docs` | Memoria di progetto: stato, piano, decisioni |
| `documentazione` | Descrizione delle funzioni, con schermate |
| `scripts` | Prove su Windows, chiavette, documentazione |

## Comandi

```
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
python scripts/documentazione.py --aggiorna
python scripts/documentazione.py --controlla
python scripts/controlla-pin.py --prova
python scripts/controlla-pin.py
```

Le prove vanno eseguite anche con le chiavi simulate. Le opzioni esatte sono in [AGENTS.md](AGENTS.md).

## Regole

- `unsafe` è vietato: `#![forbid(unsafe_code)]` in ogni crate.
- Si usano solo librerie con licenza permissiva.
- Le chiavi simulate servono solo allo sviluppo e non compilano in rilascio.
- Se cambia una funzione, si aggiorna la sua cartella in `documentazione`.
- Le modifiche passano da una pull request. Si unisce quando i controlli automatici sono verdi.

## Controlli automatici

| Quando | Che cosa parte |
|---|---|
| Pull request che tocca il codice | Prove Windows, telefono, traduzione e documentazione |
| Pull request di soli documenti | Solo il controllo della documentazione |
| Codice unito a `main`, o avvio a mano | Tutto, più il pacchetto di prova Windows |

Per l'avvio a mano: scheda «Actions», controllo «ci», «Run workflow».

## Sicurezza e norme

Il progetto segue come riferimento IEC 62443-4-1, IEC 62443-4-2 e il Cyber Resilience Act. **Non ha ancora nessuna certificazione.**

## Nome

Il progetto si chiamava TERS Industry. Il vecchio nome è ancora in crate, comandi, script e in parte dei documenti: si cambia tutto insieme in un lavoro dedicato.

## Licenza

Software proprietario, tutti i diritti riservati. Vedi [LICENSE](LICENSE).
