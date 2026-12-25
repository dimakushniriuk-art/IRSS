# TERS: checklist di collaudo

Spuntare solo ciò che è stato eseguito. Ambiente cloud Linux: finestre vere con Xvfb, console e telefono nel browser. Windows, DPI e hardware restano a Dima.

## Visivo

- [x] Logo e icona TERS dai master SVG, senza deformazioni
- [x] Nessun marchio IRSS visibile sulle superfici utente provate (cliente, tecnico, server, console, telefono)
- [x] Tema scuro predefinito; tema chiaro coerente
- [x] Token da `assets/ters/design_tokens.json` in `theme.rs` e CSS locale
- [x] 29 icone UI, 6 simboli, 4 icone telefono, 8 icone console
- [x] Varianti dark / light / mono
- [x] Nessun overflow visibile sulle schermate di avvio, QR, console e telefono
- [x] QR reale su fondo bianco, senza logo sopra
- [ ] Contrasto testo ≥ 4,5:1 sulle coppie principali (non misurato con strumento in questa sessione)

## Flussi e sicurezza

- [ ] Sessione non mostrata attiva senza chiave, tecnico e Accetta
- [ ] Richiesta senza Accetta resta in attesa
- [ ] Sola visione: Viewer, mouse/tastiera/file bloccati
- [ ] Un solo titolare del controllo
- [ ] Rimozione chiave, revoca e Termina chiudono come prima
- [ ] Console senza schermo, chat, file, video
- [ ] Telefono: permessi media, Gira, Luce, Microfono, Chiudi
- [ ] Nessun controllo PLC, assi o arresto di emergenza

## Tecnico

- [x] `cargo fmt`, clippy `-D warnings`, test con e senza `sim-usb`
- [x] `sim-usb` rifiutato in rilascio
- [x] Asset locali, nessuna CDN
- [x] Documentazione funzioni aggiornata (`--aggiorna`); schermate di avvio, QR, console, telefono e server sostituite. Le altre schermate di sessione restano da rifare.

## Non disponibile in cloud

- [ ] Windows 10/11, DPI 125/150/175/200
- [ ] Chiavette USB vere
- [ ] Telefoni veri
