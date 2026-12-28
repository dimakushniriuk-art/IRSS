> Nota 0C: documento storico. Dove compare **IRSS** è il nome in uso al momento dei fatti. Il prodotto si chiama TERS Industry.

# Design system TERS

Fonte unica: `crates/ui-common/src/theme.rs`. Specifica: TERS Design System 1.0.

Stile approvato da Dima il 25/12/2026: fondo chiaro o scuro, testo inchiostro, azione primaria nera (chiara sul tema scuro), verde solo per conferma e stato, rosso per errore e arresto. Marchio visibile: **TERS**. I codici tecnici restano `IRSS1-` / `IRSSJ-`.

Funzioni condivise: `apply`, `set_dark`, `toggle`, `primary`, `danger`, `card`, `sheet`, `composer`, `kicker`, `page`, `page_both`, `modal_body`, `stacked`, `fit_width`, `theme_toggle`.

Disegni: `crates/ui-common/src/art.rs` (scudo TERS e icone 24×24, tratto 1,75).

Console e telefono ripetono i ruoli di colore, non il layout desktop.

Caratteri: sistema (Segoe UI / DejaVu). Nessun font incluso.
