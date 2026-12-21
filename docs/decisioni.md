# IRSS: registro delle decisioni (passo 1)

Decisioni prese il 21 dicembre 2026. Dalla domanda 5 in poi Dima ha accettato le proposte consigliate «per adesso»: si possono rivedere. Le domande sono in [passo-01-decisioni.md](passo-01-decisioni.md).

| # | Tema | Decisione | Stato |
|---|---|---|---|
| 1 | Titolare | Dima Kushniriuk, persona fisica | Deciso |
| 2 | Uso | Prima per assistere i propri clienti, poi vendita; sviluppo conforme CRA da subito | Deciso |
| 3 | Rapporto con MEI | Progetto personale. Dopo la presentazione MEI potrà ricevere una licenza d'uso e modifica; l'originale resta di Dima. Sviluppo fuori orario e strumenti MEI | Deciso; rileggere il contratto di lavoro |
| 4 | Classe CRA | Si progetta come Classe I | Deciso; conferma legale prima della vendita |
| 5 | Livello IEC 62443 | SL 3 per autenticazione, canale e controllo remoto; SL 2 per il resto | Provvisorio, da confermare al passo 2 |
| 6 | Ente di certificazione | Chiedere due preventivi già ora | Da fare |
| 7 | Clean room | Chi scrive IRSS non legge codice AGPL; si studiano solo documenti, RFC e API | Provvisorio |
| 8 | Registro clean room | `docs/clean-room.md` nel repository | Attivo |
| 9 | Chi sviluppa | Dima con l'aiuto di Claude | Provvisorio |
| 10 | Revisione del codice | Revisione automatica + revisione indipendente esterna prima della certificazione | Aperto: serve un secondo revisore umano |
| 11 | Custodia CA offline | Cerimonia a due persone, chiave radice in cassaforte | Aperto: seconda persona da scegliere |
| 12 | Server e relay | VPS in UE (es. Hetzner o OVH) per la fase 0, dati solo in UE | Provvisorio |
| 13 | Dominio | Da registrare | Aperto |
| 14 | Chiavi hardware | YubiKey 5 (PIV) per le macchine; YubiKey 5 o Security Key per i tecnici, 2 per tecnico | Provvisorio |
| 15 | Registrazione video (v2) | Opzionale con consenso nella finestra «Accetta» | Provvisorio |
| 16 | GDPR | Valutazione d'impatto a carico di chi usa IRSS come titolare del trattamento; IRSS fornisce il modello | Provvisorio |
| 17 | DeepL | No nella prima versione | Deciso |
| 18 | Chiavi per le prove | Fase 0: due chiavette USB normali che simulano le chiavi hardware (backend `sim-usb`, solo sviluppo, mai nei rilasci). Le YubiKey vere servono prima di chiudere il passo 6 (chiave del cliente) | Deciso per la fase 0 |
| 19 | PC di prova | Windows 10 e Windows 11 (cliente e tecnico), Mac disponibile per sviluppo | Deciso |
| 20 | Programma QR in Python | Da caricare nel progetto solo come riferimento | Aperto |

## Nota sulla simulazione con chiavette USB

Una chiavetta USB normale si copia: la chiave privata è un file. Serve solo a sviluppare il protocollo, le finestre e il flusso di sessione senza comprare hardware. Regole:

- tutto il codice delle chiavi passa da un'interfaccia comune (`HwKey`) con due implementazioni: `piv` (YubiKey reale) e `sim-usb` (simulazione);
- `sim-usb` è attivabile solo con una feature di compilazione di sviluppo; la CI verifica che i binari di rilascio non la contengano;
- i certificati emessi per chiavi simulate sono firmati da una CA di sviluppo separata, che i software di produzione rifiutano;
- presenza della chiave simulata = chiavetta montata e file presente; la firma della sfida ogni 500 ms si prova comunque.
