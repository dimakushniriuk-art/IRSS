# Prova di schermo e controllo su Windows (passo 9)

Prova su un solo PC Windows 10/11, con chiavi simulate (solo sviluppo).

1. Scaricare il pacchetto `irss-prova-windows` dall'ultima esecuzione verde di GitHub Actions (sezione «Artifacts») ed estrarlo, per esempio in `Desktop\irss-prova`.
2. Aprire PowerShell in quella cartella ed eseguire:
   `powershell -ExecutionPolicy Bypass -File .\prova-windows.ps1`
   Con due chiavette USB: aggiungere `-ChiaveCliente E:\ -ChiaveTecnico F:\` (lettere delle chiavette).
3. Se Windows avvisa (SmartScreen o firewall), consentire: i programmi non sono firmati e il centralino ascolta solo su 127.0.0.1.
4. Si aprono il centralino, il cliente e il tecnico. Nella finestra del cliente rispondere `v` e Invio.
   Atteso: finestra «IRSS - MAC-0001» con lo schermo (effetto specchio, normale su un solo PC); i clic nella finestra non fanno nulla.
5. Chiudere la finestra del tecnico, aprire il Blocco note, rilanciare lo script e rispondere `a`.
   Atteso: clic nella finestra del tecnico sul Blocco note → il mouse vero va lì; scrivere `ciao` → compare nel Blocco note.
6. Togliere la chiavetta del cliente (oppure chiudere la finestra del cliente).
   Atteso: la sessione si chiude entro un secondo e la barra del tecnico diventa rossa.

7. Facoltativo, chat e file: nella finestra del tecnico scrivere un messaggio, spuntare «Istruzione critica» e premere Invio; nella finestra del cliente scrivere `/ok 1`. Inviare un file con «File: … Invia file»: arriva in `%USERPROFILE%\IRSS-ricevuti`.

Da riportare: versione di Windows, esito dei punti 4-6, fluidità (fluido / a scatti / lento), se il clic arriva nel punto giusto (con scala dello schermo diversa da 100%), eventuali errori e una foto della finestra del tecnico.
