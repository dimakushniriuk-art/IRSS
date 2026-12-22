# Video e audio dal telefono

Durante la sessione il cliente può mostrare la macchina con la fotocamera del telefono e parlare con il tecnico. Non serve un’app: si apre una pagina nel browser.

Il QR compare sul PC del cliente («Connect phone»). Il tecnico può anche chiedere il telefono dalla barra o da Ctrl+K. Il video va solo al tecnico collegato e non viene registrato. L’audio è nei due sensi.

Il centralino inoltra la pagina e i pacchetti media; non legge il video. L’invito nel QR contiene id, segreto e impronta: telefono e tecnico si verificano a vicenda.

In laboratorio la pagina è HTTP solo su indirizzo locale. In produzione serve un dominio HTTPS (resta a Dima). I telefoni veri restano da provare.

## Schermate

QR del telefono sul PC del cliente:

![QR telefono](qr-sul-pc-cliente.png)

Pagina del telefono senza un invito valido (codice mancante o già usato):

![Pagina telefono](pagina-telefono.png)

Il tecnico vede che il cliente ha aperto l’invito del telefono:

![Invito visto dal tecnico](invito-visto-dal-tecnico.png)

Porte web e media del centralino di laboratorio:

![Porte web e media](porte-web-e-media.png)
