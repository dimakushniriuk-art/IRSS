# TERS: piano di implementazione del design system

Data: 25 dicembre 2026. Richiesta di Dima: applicare la specifica TERS a tutte le interfacce esistenti, usare asset e token allegati, rinominare IRSS in TERS ovunque, tema scuro predefinito più tema chiaro, preservare funzioni, sicurezza e autorizzazioni.

Fonte visiva: `assets/ters/` (specifica, `design_tokens.json`, logo, 141 SVG). I due rendering di concept non sono nel pacchetto: il codice reale vince sul mockup.

Checklist di collaudo: [collaudo-ters.md](collaudo-ters.md).

## Vincoli

- Funzioni, consensi, protocollo di sicurezza, chiavi e cifratura restano quelli del prodotto. Cambia il marchio e l’aspetto.
- Prefissi, crate, file e cartelle passano da IRSS a TERS perché Dima ha chiesto la sostituzione completa. I dati già emessi con prefisso `IRSS1-` / `IRSSJ-` non restano validi: serve riemissione.
- Niente React, shadcn, Tailwind, font o icone da rete. SVG locali.
- `signal` e `ring` restano dinamici, legati ai valori veri.
- Non si inventano dashboard, macchine o stati assenti dal codice.
- Interfaccia in inglese. Documenti in italiano.

## Blocchi

1. Token, tema scuro/chiaro, logo TERS sulle finestre.
2. Icone SVG TERS (29 UI + 6 simboli) al posto del disegno precedente.
3. Finestra del tecnico: avvio, richiesta, sessione, barra, riepilogo.
4. Finestra del cliente: chiave, QR, Accetta/Rifiuta, sessione, consensi.
5. Console HTTPS e pagina del telefono.
6. Finestra del server, chat, file, rapporto PDF, schermate residue.
7. Rinomina completa IRSS → TERS (crate, binari, prefissi, cfg, script, documenti).
8. Verifica, documentazione funzioni, pull request.

Dopo ogni blocco: schermata vera della superficie toccata.

## Revisione pagina per pagina (25/12, richiesta di Dima)

Dima ha chiesto di correggere logo e icone e di rifare il design una pagina alla volta. Si parte dalla prima pagina del cliente (chiave e PIN). Le pagine successive si toccano solo dopo la sua conferma.

- [x] Prima pagina cliente: lockup master, icone Key/Lock, stato chiave. Confermata da Dima.
- [x] Pagina QR cliente: stato, istruzione, QR, macchina, chiave, codice. In attesa di conferma.
- [ ] Accetta/Rifiuta e pagine successive, dopo conferma di Dima.

## Fuori da questa sessione cloud

Collaudo su PC Windows di Dima, DPI 125–200%, chiavette già programmate, telefoni veri. Si dichiarano non provati.
