# Architettura Design OS

Due livelli.

## Progetto (prevale)

Regole, skill, MCP, token, script e documenti nel repository TERS. È la memoria che Cursor e Claude Code vedono dopo il pull.

## Globale Cursor

`python scripts/design-os.py setup` copia i server MCP in `~/.cursor/mcp.json` unendo, senza sovrascrivere l'intero file. Le skill di progetto restano la fonte: una VM cloud non conserva per sempre `~/.cursor`.

## Superfici

- egui: cliente, tecnico, server, chat
- HTML: console HTTPS, pagina telefono

Playwright e Chrome DevTools verificano le superfici HTML. Le finestre egui si verificano con finestra vera.
