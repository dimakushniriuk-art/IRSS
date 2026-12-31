# Token

Da `crates/ui-common/src/theme.rs`, interfaccia del 31/12/2026. Il codice è la fonte: qui ci sono i valori principali.

| Token | Chiaro | Scuro | Ruolo |
|---|---|---|---|
| accent | `#1766E8` | `#1F69E6` | azione principale |
| text | `#0D1118` | vedi codice | testo |
| bg | vedi codice | `#090B10` | fondo |
| ok | `#08764E` | `#46D39A` | conferma |
| COMANDA | blu | blu | mouse e tastiera al cliente |
| FERMO | giallo | giallo | comandi fermi o movimento in attesa |
| GUARDA | grigio | grigio | sola visione |

Tecnico scuro e cliente chiaro all’avvio; ognuno può cambiare.

Carattere Geist: 12, 13, 14, 16, 18, 20, 24 (32, 44, 60 per codice e tempo). Raggi 8, 10, 12, 16, 20. Comandi 32 px nei pannelli, 36 nella barra del tecnico, 48 nella barra del cliente e per Termina.

La prova `contrasto_testo_tecnico` e `contrasto_testo_cliente` controlla almeno 4,5:1 nei due temi.
