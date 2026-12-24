---
name: irss-ui
description: Identità e vincoli dell'interfaccia IRSS. Usare per ogni modifica a finestre egui, console HTTPS o pagina del telefono. Prevale sulle skill generiche di design web.
---

# Interfaccia IRSS

IRSS è un sistema di assistenza remota industriale. Non è un sito React, non è una dashboard SaaS, non è una landing page.

## Identità già approvata

- Tema chiaro «grafico»: fondo `#EEF1F7`, schede bianche, testo blu notte `#15233D`, un solo accento corallo `#D94A1E`.
- Verde = a posto, rosso = sicurezza e Termina, blu = vedere, verde acqua = file.
- Token e componenti: `crates/ui-common/src/theme.rs` e `art.rs`.
- Caratteri di sistema (Segoe UI / DejaVu). Non includere font OFL/UFL.
- Icone disegnate in egui, non emoji.
- Programmi in inglese. Documenti di progetto in italiano.
- Dima ha approvato questo stile il 21/12/2026. Non ridisegnare senza una sua richiesta esplicita.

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
