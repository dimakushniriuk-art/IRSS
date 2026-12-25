---
name: irss-ui
description: Identità e vincoli dell'interfaccia TERS. Usare per ogni modifica a finestre egui, console HTTPS o pagina del telefono. Prevale sulle skill generiche di design web.
---

# Interfaccia TERS

Il prodotto visibile si chiama **TERS**. I nomi tecnici, i crate e i codici `IRSS1-` / `IRSSJ-` restano. Non è un sito React, non è una dashboard SaaS, non è una landing page.

## Identità approvata

- TERS Design System 1.0, richiesto da Dima il 25/12/2026. Sostituisce il tema chiaro con accento corallo.
- Tema chiaro predefinito, tema scuro disponibile. Token in `crates/ui-common/src/theme.rs`.
- Azione primaria: inchiostro `#0D0D0D` sul chiaro, `#F3F3F3` sullo scuro. Pulsanti a pillola.
- Verde `#108462` / `#6BDFB9` = conferma e stato. Rosso `#C52E32` / `#FF8888` = errore e arresto.
- Marchio: scudo 24×24. Icone tratto 1,75, misura base 19 px.
- Caratteri di sistema (Segoe UI / DejaVu). Non includere font OFL/UFL, Inter o OpenAI Sans.
- Programmi in inglese. Documenti di progetto in italiano.
- Non ridisegnare senza una richiesta esplicita di Dima.

## Superfici

| Superficie | Dove | Come si verifica |
|---|---|---|
| Cliente, tecnico, server, chat | crate egui | finestra vera, Xvfb su Linux, screenshot |
| Console HTTPS | `crates/server/src/console.rs` | browser, Playwright / Chrome DevTools |
| Pagina telefono | `crates/phone/web/telefono.html` | browser, viewport telefono |

## Divieti

- Non introdurre shadcn, React, Tailwind, GSAP, Three.js, Material Web nel prodotto.
- Non cambiare i consensi di sicurezza (Accetta, mouse, istruzione critica, Termina).
- Non applicare glassmorphism, gradienti viola/blu, neon, hero marketing.
- Le skill UI UX Pro Max / Taste / shadcn MCP sono riferimenti. Se contraddicono questo file, vince questo file.

## Workflow

Seguire `docs/design-os/README.md`. Per ogni modifica visiva: capire, implementare sul sistema TERS, renderizzare, verificare, criticare, correggere. Non dichiarare finito un lavoro con overflow, contrasto insufficiente o regressione visibile.
