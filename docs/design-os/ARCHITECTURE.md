> Nota 0C: documento storico. Dove compare **IRSS** è il nome in uso al momento dei fatti. Il prodotto si chiama TERS Industry.

# Architettura Design OS

Due livelli.

## Progetto (prevale)

Regole, skill, MCP, token, script e documenti nel repository IRSS. È la memoria che Cursor e Claude Code vedono dopo il pull.

## Globale Cursor

`python scripts/design-os.py setup` copia i server MCP in `~/.cursor/mcp.json` unendo, senza sovrascrivere l'intero file. Le skill di progetto restano la fonte: una VM cloud non conserva per sempre `~/.cursor`.

## Superfici

- egui: cliente, tecnico, server, chat
- HTML: console HTTPS, pagina telefono

Playwright e Chrome DevTools verificano le superfici HTML. Le finestre egui si verificano con finestra vera.
