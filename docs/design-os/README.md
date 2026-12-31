> Nota 0C: documento storico. Dove compare **IRSS** è il nome in uso al momento dei fatti. Il prodotto si chiama TERS Industry.

# Design OS TERS

Sistema permanente per qualità visiva, UX e verifica delle interfacce IRSS.

Il prodotto resta Rust + egui. Questo sistema **non** introduce React, shadcn o un secondo toolkit.

## Cosa c'è

| Livello | Dove |
|---|---|
| Identità prodotto | `.cursor/skills/ters-industry-ui/SKILL.md`, `crates/ui-common/src/theme.rs` |
| Regole Cursor | `.cursor/rules/00-design-os-core.mdc` (sempre attiva) e `01`–`22` (sui file UI) |
| Comandi | `.cursor/commands/design-*.md` |
| Skill | `.cursor/skills/` |
| MCP di progetto | `.cursor/mcp.json` |
| Cataloghi | questa cartella |
| Script | `python scripts/design-os.py` e `scripts/design-os.ps1` |
| Strumenti npm fissati | `tools/design-os/` (fuori dal prodotto) |

## Workflow obbligatorio

1. **Understand** — prodotto, utente, vincoli, componenti esistenti.
2. **Research** — skill pertinenti, catalogo librerie, Context7 se serve un'API.
3. **Design** — restare sull'identità approvata, salvo redesign chiesto da Dima.
4. **Implement** — token e componenti esistenti.
5. **Render** — finestra vera o browser.
6. **Test** — overflow, contrasto, tastiera, viewport.
7. **Critique** — difetti e regressioni.
8. **Refine** — correggere, al massimo poche iterazioni.
9. **Final validation** — fmt, clippy, test, documentazione funzioni se serve.
10. **Report** — fatti, test eseguiti, limiti. Nessun punteggio inventato.

## Comandi rapidi

```
python scripts/design-os.py setup
python scripts/design-os.py doctor
python scripts/design-os.py audit
python scripts/design-os.py visual
python scripts/design-os.py accessibility
python scripts/design-os.py performance
python scripts/design-os.py validate
```

Su Windows: `powershell -File scripts\design-os.ps1 doctor`.
