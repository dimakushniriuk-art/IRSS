# Strategia di test visivi

| Superficie | Strumento | Equivalente già in TERS |
|---|---|---|
| Pagina telefono | Playwright, axe, Lighthouse | CI telefono con Chromium/Firefox/WebKit |
| Console | browser / Playwright MCP | prove `console.rs` |
| Finestre egui | Xvfb + screenshot | prove già usate in sviluppo |

Non introdotti: Storybook, Vitest, ESLint, Prettier, Stylelint, BackstopJS. Ridondanti o fuori stack.

Viewport web: 1920×1080, 1440×900, 1366×768, 768×1024, 390×844.
