> Nota 0C: documento storico. Dove compare **IRSS** è il nome in uso al momento dei fatti. Il prodotto si chiama TERS Industry.

# Rapporto di installazione Design OS

Data: 24 dicembre 2026, ora di Roma.

Il 25 dicembre 2026 Dima ha sostituito il tema corallo con TERS Design System 1.0. I numeri di contrasto e di axe di questo rapporto restano quelli misurati il 24 dicembre sul tema precedente.

## Ambiente

IRSS è Rust + egui. Superfici web: console HTTPS e `telefono.html`. Node 22.24.0, npm 10.9.9, Python 3.12.3, Chrome 157, cargo 1.97.0.

## Verifica eseguita

| Controllo | Esito |
|---|---|
| `python scripts/design-os.py doctor` | 70/70 ok |
| MCP Playwright `initialize` | operativo, server Playwright |
| MCP Chrome DevTools `initialize` | operativo, versione 1.17.0 |
| MCP Context7 `initialize` | operativo, versione 4.9.19 |
| MCP Figma | configurato, **non verificato**: serve login Figma |
| MCP shadcn | non attivato sul prodotto |
| MCP Better Design | skill presente, server **non collegato**: serve chiave |
| Audit contrasto token egui | TEXT/MUTED/OK/DANGER AA sì; bianco su accento `#D94A1E` = 4,24:1, sotto 4,5:1 |
| Pagina telefono, 5 viewport | nessuno overflow orizzontale, console vuota |
| axe pagina telefono | 1 violazione serious: contrasto logo IRSS bianco su `#E8604C` = 3,38:1 |
| Lighthouse pagina telefono | performance 100, accessibility 89, best-practices 96 |
| `npm audit` strumenti | 0 vulnerabilità |

I difetti di contrasto sono **già nel prodotto**. Non sono stati corretti in questa installazione: serve una richiesta di Dima, poi aggiornare `documentazione/`.

## Non installato, e perché

- React, shadcn, Storybook, Vitest, ESLint, Prettier, Stylelint, BackstopJS, GSAP, Three.js: fuori stack o licenza non permissiva (GSAP).
- `T-Milind/design-skills`: nessuna licenza, duplicato.
- CI di produzione: non modificata, serve autorizzazione.

## Passi che restano a Dima

1. In Cursor: abilitare i server MCP di `.cursor/mcp.json` e, se vuole, autenticare Figma.
2. Sul PC Windows: `python scripts/design-os.py setup` (Node e Chrome richiesti).
3. Dire se correggere il contrasto del logo telefono e del testo bianco sull'accento.
4. Merge della pull request quando la CI è verde.
