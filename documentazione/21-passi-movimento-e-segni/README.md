# Passi, conferma dei movimenti e segni

Tre aiuti durante l’assistenza. Li manda solo il primo tecnico; il PC del cliente li rifiuta se arrivano da un invitato.

## Passi

Il tecnico scrive una lista breve di cose da fare. Il cliente vede sempre il passo di adesso in cima alla chat, con un solo pulsante: **Fatto**. Tutti e due possono segnare un passo. I passi arrivano nella lingua del cliente se la traduzione è installata. Con la chat ridotta resta solo il passo.

## Conferma prima di un movimento

Prima di muovere un asse, il mandrino o un ciclo il tecnico preme **Movimento**. Sul PC del cliente compaiono uno schema con la parte in giallo e due caselle: «Nessuno è vicino alla macchina» e «Porte e protezioni sono chiuse». **Conferma il movimento** si accende solo con tutte e due.

- Finché il cliente non risponde, il suo PC scarta ogni clic e ogni tasto del tecnico e rilascia i tasti premuti. Non è il programma del tecnico a fermarsi: decide il PC del cliente.
- **Non ora** blocca anche i comandi. Li riabilita il cliente dalla barra.
- Richiesta e risposta restano nel registro dell’assistenza.

**Limite importante.** È un promemoria tra persone. TERS Industry non sa che cosa fa la macchina e non la ferma: non sostituisce ripari, consenso alla marcia e arresto di emergenza. Il tecnico può muovere la macchina anche senza chiedere. Lo schema è generico, non è la macchina del cliente.

## Segni sullo schermo

Con **Indica** il tecnico disegna archi, frecce, riquadri, ovali, tratti, testi e numeri. Se «Il cliente li vede» è acceso, i segni compaiono sopra lo schermo del cliente in una finestra trasparente che copre solo la zona dei segni e lascia passare i clic. Il cliente può nasconderli. Mentre si disegna, mouse e tastiera non partono verso la macchina. Cornice e segni non entrano nella cattura: il tecnico non li vede doppi.

Se il PC del cliente non sa disegnare finestre trasparenti i segni non compaiono: il cliente vede solo l’avviso.

## Schermate

Lista dei passi del tecnico:

![Lista dei passi del tecnico](passi-tecnico.png)

Il passo sul PC del cliente:

![Il passo sul PC del cliente](passi-cliente.png)

Il tecnico chiede conferma:

![Il tecnico chiede conferma](movimento-tecnico.png)

Il tecnico aspetta, comandi fermi:

![Il tecnico aspetta, comandi fermi](movimento-attesa.png)

Il cliente risponde:

![Il cliente risponde](movimento-cliente.png)

Segni del tecnico:

![Segni del tecnico](segni-tecnico.png)

Telefono: il QR sul PC del cliente:

![Telefono: il QR sul PC del cliente](telefono-cliente.png)

Trasparenza, clic che passano sotto e cattura restano da provare su Windows vero: parte 7 del [collaudo](../../docs/collaudo-windows.md).

<!-- inizio-auto -->
## Aggiornamento automatico

Questa sezione la scrive `python scripts/documentazione.py --aggiorna`.
Il testo sopra e le schermate si rivedono a mano quando cambia il comportamento.

- Impronta dei sorgenti: `bcb83a621a24aeb50e20c61ab21ad3edd213cf11b0d123fefabe8753c6b4aafe`
- Sorgenti: `crates/chat/src/intervento.rs`, `crates/ui-client/src/finestre.rs`, `crates/ui-tech/src/viewer/disegno.rs`, `crates/ui-common/src/segni.rs`
- Programmi: `ters-industry-client`, `ters-industry-technician`

### Comandi di `ters-industry-client`

Programma non compilato in questa macchina. Compilare e rilanciare `--aggiorna`.

### Comandi di `ters-industry-technician`

Programma non compilato in questa macchina. Compilare e rilanciare `--aggiorna`.

<!-- fine-auto -->
