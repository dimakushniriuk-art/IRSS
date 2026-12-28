# Console HTTPS

La console del centralino è solo HTTPS. Si entra con il certificato dell’amministratore e la firma della sfida (`ters-industry-server firma-console`), non con una password.

Pagine: salute, macchine, tecnici, sessioni, richieste, revoche, registro. Azioni: chiudere una sessione, bloccare o sbloccare, caricare certificati e revoche già firmati.

La console governa il servizio. Non legge schermo, chat, file né i registri di sessione cifrati. Nella pagina del registro elenca le assistenze con tecnico, cliente, macchina, inizio e fine in data e ora UTC, e i registri già conservati solo per impronta. Le assistenze chiuse si scorrono a pagine. Ogni azione va nel registro eventi. La pagina sessioni si aggiorna da sola ogni 5 secondi.

In laboratorio: `https://127.0.0.1:8443/console` con un certificato PEM di prova. Il dominio pubblico resta a Dima. La pagina si adatta alla larghezza: menu a capo, tabelle con scorrimento, campi a tutta larghezza.

## Schermate

![Accesso](01-accesso.png)

![Salute](02-salute.png)

![Macchine](03-macchine.png)

![Tecnici](04-tecnici.png)

![Sessioni](05-sessioni.png)

![Richieste](06-richieste.png)

![Revoche](07-revoche.png)

![Registro](08-registro.png)

<!-- inizio-auto -->
## Aggiornamento automatico

Questa sezione la scrive `python scripts/documentazione.py --aggiorna`.
Il testo sopra e le schermate si rivedono a mano quando cambia il comportamento.

- Impronta dei sorgenti: `8482acbcbd95374a3e34678c30b642b649988f950bc5455e8a4ff5f19bf3bccb`
- Sorgenti: `crates/server/src/console.rs`, `crates/server`
- Programmi: `ters-industry-server`

### Comandi di `ters-industry-server`

```
(aiuto non letto: [WinError 193] %1 non è un'applicazione di Win32 valida)
```

<!-- fine-auto -->
