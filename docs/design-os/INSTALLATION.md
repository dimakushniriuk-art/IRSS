> Nota 0C: documento storico. Dove compare **IRSS** è il nome in uso al momento dei fatti. Il prodotto si chiama TERS Industry.

# Installazione Design OS

## Prerequisiti

- Python 3.12+
- Node.js 20+ e npm
- Git
- Chrome o Chromium
- Rust 1.97 (già richiesto da IRSS)

## Passi

1. `git pull origin main`
2. `python scripts/design-os.py setup`
3. In Cursor: Settings → MCP, abilitare i server di `.cursor/mcp.json`
4. `python scripts/design-os.py doctor`

`setup` è idempotente: backup, `npm install` con versioni fissate, Chromium di Playwright, unione MCP globale senza cancellare server già presenti.

## Cosa non installa

React, shadcn nel prodotto, Storybook, ESLint, Prettier, Vitest, BackstopJS, GSAP, Three.js. Non servono allo stack egui e aggiungerebbero dipendenze inutili.

## Figma e Better Design

- Figma MCP remoto è in `.cursor/mcp.json`. Serve l'accesso Figma di Dima. Finché non autentica, il server non è operativo.
- Better Design MCP richiede `npx better-design` e una chiave. Non eseguito: serve autorizzazione. La skill è installata come guida, con fallback locale.
- shadcn MCP non è attivo su IRSS: spingerebbe componenti React.
