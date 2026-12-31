> Nota 0C: documento storico. Dove compare **IRSS** è il nome in uso al momento dei fatti. Il prodotto si chiama TERS Industry.

# Registro MCP

Versioni fissate il 24/12/2026. Config: `.cursor/mcp.json`. Ultima verifica: `doctor` dello stesso giorno, 70/70.

| Server | Pacchetto | Versione | Licenza | Stato |
|---|---|---|---|---|
| Playwright | `@playwright/mcp` | 0.0.88 | Apache-2.0 | verificato: `initialize` ok |
| Chrome DevTools | `chrome-devtools-mcp` | 1.17.0 | BSD-3-Clause | verificato: `initialize` ok |
| Context7 | `@upstash/context7-mcp` | 4.9.19 | MIT | verificato: `initialize` ok |
| Figma | `https://mcp.figma.com/mcp` | remoto | servizio Figma | configurato, attende autenticazione |
| shadcn | `shadcn mcp` | — | MIT | non attivato su IRSS |
| Better Design | `better-design` | — | MIT | skill presente, MCP non collegato |

Flag Chrome DevTools: `--headless --no-performance-crux --no-usage-statistics`.

In Cursor i server vanno abilitati in Settings → MCP. Un `initialize` riuscito in terminale non sostituisce l'abilitazione nell'IDE.
