---
name: ters-ui
description: Identità e vincoli dell'interfaccia TERS. Usare per ogni modifica a finestre egui, console HTTPS o pagina del telefono. Prevale sulle skill generiche di design web.
---

# Interfaccia TERS

TERS è un sistema di assistenza remota industriale. Non è un sito React, non è una dashboard SaaS, non è una landing page.

## Identità già approvata

- Tema scuro predefinito: fondo `#101417`, superfici grafite `#191D21`, testo `#F4F6F8`, un solo accento lime `#B5FF00`. Tema chiaro coerente, commutabile.
- Lime = azione principale e conferma con etichetta. Rosso = sicurezza e Termina. Lime non significa macchina sicura.
- Token e componenti: `crates/ui-common/src/theme.rs`, `art.rs`, `brand.rs`. Asset in `assets/ters/`.
- Caratteri di sistema (Segoe UI / DejaVu). Non includere font OFL/UFL.
- Icone SVG TERS locali, non emoji.
- Programmi in inglese. Documenti di progetto in italiano.
- Dima ha chiesto il sistema TERS il 25/12/2026. Non ridisegnare senza una sua richiesta esplicita.

## Superfici

| Superficie | Dove | Come si verifica |
|---|---|---|
| Cliente, tecnico, server, chat | crate egui | finestra vera, Xvfb su Linux, screenshot |
| Console HTTPS | `crates/server/src/console.rs` | browser, Playwright / Chrome DevTools |
| Pagina telefono | `crates/phone/web/telefono.html` | browser, viewport telefono |

## Divieti

- Non introdurre shadcn, React, Tailwind, GSAP, Three.js nel prodotto.
- Non cambiare i consensi di sicurezza (Accetta, mouse, istruzione critica, Termina).
- Non applicare glassmorphism, gradienti viola/blu, neon, hero marketing.
- Le skill UI UX Pro Max / Taste / shadcn MCP sono riferimenti. Se contraddicono questo file, vince questo file.

## Workflow

Seguire `docs/design-os/README.md`. Per ogni modifica visiva: capire, implementare sul sistema esistente, renderizzare, verificare, criticare, correggere. Non dichiarare finito un lavoro con overflow, contrasto insufficiente o regressione visibile.
