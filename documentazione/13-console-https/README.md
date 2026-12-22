# Console HTTPS

La console del centralino è solo HTTPS. Si entra con il certificato dell’amministratore e la firma della sfida (`irss-server firma-console`), non con una password.

Pagine: salute, macchine, tecnici, sessioni, richieste, revoche, registro. Azioni: chiudere una sessione, bloccare o sbloccare, caricare certificati e revoche già firmati.

La console governa il servizio. Non legge schermo, chat, file né i registri di sessione cifrati. Ogni azione va nel registro eventi. La pagina sessioni si aggiorna da sola ogni 5 secondi.

In laboratorio: `https://127.0.0.1:8443/console` con un certificato PEM di prova. Il dominio pubblico resta a Dima.

## Schermate

![Accesso](01-accesso.png)

![Salute](02-salute.png)

![Macchine](03-macchine.png)

![Tecnici](04-tecnici.png)

![Sessioni](05-sessioni.png)

![Richieste](06-richieste.png)

![Revoche](07-revoche.png)

![Registro](08-registro.png)
