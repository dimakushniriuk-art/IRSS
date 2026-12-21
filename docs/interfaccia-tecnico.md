# Interfaccia del tecnico

Programma `irss-ui-tech`: senza argomenti apre la finestra completa. Il comando `assisti` resta per le prove automatiche e gli script.

## Da chi e per cosa

Il tecnico lavora spesso al telefono con un operatore in reparto, sotto pressione, e può seguire più clienti nella stessa giornata. L'interfaccia deve quindi:

1. **Dire sempre con chi è collegato e cosa può fare.** Cliente e macchina vengono dal certificato verificato, non da un nome scritto a mano. I permessi concessi dal cliente sono sempre visibili.
2. **Evitare gli errori costosi.** Il codice del cliente vale una sola volta: un clic sbagliato su «Termina» obbliga il cliente a crearne un altro. Per questo «Termina» e la chiusura della finestra chiedono conferma.
3. **Pochi passi, niente impostazioni.** Il tecnico inserisce la chiave, scrive il PIN, incolla il codice. Indirizzi e file di fiducia sono nel file di configurazione preparato da chi installa.
4. **Errori in italiano semplice, con cosa fare.** Esempio: «Il cliente ha rifiutato. Chiedi al cliente un codice nuovo.»
5. **Mai più di quanto serve.** Si chiede solo il controllo predefinito (vedere + mouse e tastiera); i file solo se spuntati.

Volutamente **non** c'è una rubrica di macchine da aprire con un clic (come in altri prodotti): ogni sessione parte dal codice firmato dal cliente, che deve essere presente con la sua chiave.

## Schermate

| Schermata | Cosa mostra | Come si esce |
|---|---|---|
| 1. Chiave | «Inserisci la tua chiave IRSS»: la chiave viene trovata da sola (unità D:…Z: su Windows, `/media`, `/run/media`, `/mnt`, `/Volumes` altrove). Campo PIN. | PIN giusto: certificato del tecnico verificato su questo PC (firma CA, scadenza, revoca, chiave corrispondente) → 2 |
| 2. Nuova assistenza | Riquadro con nome, ruolo, clienti abilitati e giorni di validità del certificato (arancione sotto 14 giorni). Campo del codice: accetta il codice copiato da una e-mail anche spezzato su più righe o con i «>» delle risposte. Controllo immediato: «Codice per la macchina MAC-0001 · scade tra 9:58», codice incompleto o scaduto. Permessi da chiedere. | «Invia richiesta» → 3. Chiave tolta → 1 |
| 3. Richiesta in corso | Quattro passi con lo stato: login, verifica del codice da parte del centralino, attesa di «Accetta» con il conto alla rovescia di 2 minuti, canale cifrato. «Annulla». | Accettata → 4. Rifiutata, scaduta, annullata, errore → 2 con il motivo; se il codice era già stato consumato il campo si svuota e si chiede un codice nuovo |
| 4. Sessione | Barra: stato, **cliente · macchina verificati**, durata, permessi (verdi se concessi, barrati se no), banda ricevuta, «Dimensione reale / Adatta», «Chat», «Termina» rosso. Seconda riga: dove vanno mouse e tastiera. Schermo del cliente e chat libera (come prima). Se il cliente concede meno di quanto chiesto, la chat lo dice. | «Termina» o chiusura della finestra → conferma → 5 |
| 5. Fine | Finestra sopra lo schermo: motivo, durata, esito del registro di sessione (salvato, consegnato). «Nuova assistenza», «Rileggi la chat», «Esci». | 2 (o 1 se la chiave è stata tolta) |

### Mouse e tastiera

Il clic sullo schermo del cliente passa mouse e tastiera alla macchina; la barra lo scrive in arancione: «Mouse e tastiera comandano la macchina del cliente. Clic fuori dallo schermo per riprenderli.» Un clic fuori dall'immagine (barra, chat, bordo) li riprende e rilascia ogni tasto o pulsante tenuto premuto. Le finestre di conferma li riprendono sempre. In «Dimensione reale» la rotella scorre l'immagine solo quando mouse e tastiera sono del tecnico.

Con il solo permesso di vedere, la barra scrive «Solo visualizzazione» e nessun evento parte (il filtro vero resta comunque sulla macchina).

## Configurazione

File `irss-tecnico.cfg` accanto al programma (oppure `irss-ui-tech finestra --config FILE`). Una voce per riga, `#` per i commenti, percorsi relativi alla cartella del file.

```
server = 203.0.113.10:4433      # centralino (obbligatorio)
cert-server = server.der        # certificato del centralino (obbligatorio)
radice = radice.anchor          # radice di fiducia IRSS (obbligatorio)
revoche = revoche.crl           # elenco di revoca (obbligatorio, riletto a ogni richiesta)
chiave-registri = registri.pub  # chiave pubblica dei registri (facoltativa)
modelli = modelli-traduzione    # modelli di traduzione (facoltativa)
lingua = it                     # it, en, de, fr, es
cartella-file = D:\IRSS         # file ricevuti e registri (predefinita: IRSS-ricevuti)
chiave = E:\                    # solo se la chiave non va cercata da sola
```

Voci sconosciute, ripetute o vuote sono un errore con il numero di riga: un errore di battitura non deve passare inosservato. Senza configurazione la finestra spiega cosa manca e mostra un esempio.

## Prova

Provato su Linux con finestre vere (Xvfb + xdotool), centralino e cliente veri: chiave trovata in `/mnt`, PIN sbagliato, codice da e-mail su due righe con «>», attesa, sessione con controllo, conferma di «Termina», riepilogo con registro salvato, «Nuova assistenza», rifiuto del cliente (campo svuotato), permessi ridotti a «solo visualizzazione» (nessun clic inviato), chiave tolta sulla schermata del codice. Il comando `assisti` funziona come prima. Su Windows: `prova-windows.ps1 -FinestraTecnico` (vedi [prova-windows.md](prova-windows.md)).

## Da fare

- Lettura del QR dalla fotocamera o da un'immagine (oggi solo codice testo o base45 incollato).
- Chiave FIDO2 vera al posto della chiavetta simulata (PIN + tocco).
- «Annulla» avvisato al centralino: oggi il cliente vede la richiesta finché non risponde o scade (2 minuti); se accetta, nessuno entra nella sessione e il relay la scarta dopo 2 minuti.
- Ritardo di andata e ritorno nella barra (oggi solo la banda ricevuta: il tecnico invia pochi dati e non ha misure di ritardo affidabili).
- Scelta del file con la finestra di dialogo del sistema; più schermi; testi dell'interfaccia in altre lingue.
- Prova su Windows vero e su schermi con scala diversa da 100%.
