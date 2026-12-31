> Nota 0C: documento storico. Dove compare **IRSS** è il nome in uso al momento dei fatti. Il prodotto si chiama TERS Industry.


> **Superato il 31/12/2026.** L’interfaccia attuale è in [documentazione/04-programma-tecnico](../documentazione/04-programma-tecnico/README.md) e in [21-passi-movimento-e-segni](../documentazione/21-passi-movimento-e-segni/README.md). Sotto resta la storia.

# Interfaccia del tecnico

Programma `ters-industry-technician`: senza argomenti apre la finestra completa. Il comando `collega` resta per le prove automatiche e gli script. Il comando `assisti` rifiuta il vecchio codice.

## Da chi e per cosa

Il tecnico lavora spesso al telefono con un operatore in reparto, sotto pressione, e può seguire più clienti nella stessa giornata. L'interfaccia deve quindi:

1. **Dire sempre con chi è collegato e cosa può fare.** Cliente e macchina vengono dal certificato verificato, non da un nome scritto a mano. I permessi concessi dal cliente sono sempre visibili.
2. **Evitare gli errori costosi.** Il codice del cliente vale una sola volta: un clic sbagliato su «Termina» obbliga il cliente a crearne un altro. Per questo «Termina» e la chiusura della finestra chiedono conferma.
3. **Pochi passi, niente impostazioni.** Il tecnico inserisce la chiave e incolla il codice. Nessun PIN. Indirizzi e file di fiducia sono nel file di configurazione preparato da chi installa.
4. **Errori in italiano semplice, con cosa fare.** Esempio: «Il cliente ha rifiutato. Chiedi al cliente un codice nuovo.» Se l'elenco delle chiavi bloccate non si aggiorna, la finestra dice da quando, in italiano e in inglese, con il nome TERS Industry.
5. **Mai più di quanto serve.** Si chiede solo il controllo predefinito (vedere + mouse e tastiera); i file solo se spuntati.

Volutamente **non** c'è una rubrica di macchine da aprire con un clic (come in altri prodotti): ogni sessione parte dal codice firmato dal cliente, che deve essere presente con la sua chiave.

## Stile

**Versione grafica (21/12, approvata da Dima: «Mi piace tutto»).** Richiesta: «più grafica e meno stile IT». Bozza: [IRSS: interfaccia del tecnico, versione grafica](https://claude.ai/artifact/CBF4QJFFLsMRh2aUQ1XxKs). Sostituisce lo stile scuro precedente ([bozza](https://claude.ai/artifact/V2aLudvcgRH2DogsLXgFXJ)).

- **TERS Design System 1.0 (25/12/2026):** fondo chiaro o scuro, testo inchiostro, azione primaria nera (chiara sul tema scuro), verde solo per conferma e stato, rosso per errore e arresto. Lo stile è in `ters-industry-ui-common::theme` ed è lo stesso anche per il programma del cliente. Il tema corallo del 21/12 è sostituito.
- **Disegni al posto delle parole** (`ters-industry-ui-common::art`, tracciati con le primitive di egui: nessuna immagine né carattere di icone incluso, quindi nessuna licenza in più): tu, il centralino e la macchina del cliente collegati da una linea che diventa verde passo per passo; chiavetta con la chiave; anello dei giorni di certificato; tacche del segnale per il centralino; macchina sistemata a fine sessione.
- **Icone**: permessi come grandi riquadri con icona (occhio, mouse, cartella), barra della sessione fatta di pulsanti a icona con spiegazione al passaggio del mouse.
- **Caratteri di sistema** (Segoe UI su Windows, DejaVu su Linux): nessun carattere incluso (licenze OFL/UFL vietate).
- **Pochi pulsanti, nessuna funzione nascosta:** i comandi di sessione stanno nella barra e nella colonna della chat.

## Schermate

| Schermata | Cosa mostra | Come si esce |
|---|---|---|
| 1. Chiave | «Scrivi il PIN della chiave.»: la chiave viene trovata da sola (unità D:…Z: su Windows, `/media`, `/run/media`, `/mnt`, `/Volumes` altrove). Campo PIN grande e «SBLOCCA». | PIN giusto: certificato del tecnico verificato su questo PC (firma CA, scadenza, revoca, chiave corrispondente) → 2 |
| 2. Nuova assistenza (schermata unica) | Al centro: grande campo del codice (bordo verde se leggibile, rosso se no, ambra se scaduto) con «Codice per la macchina MAC-0001 · scade tra 9:58»; tre riquadri con interruttori (Vedere sempre, Comandare, File); pulsante pieno **COLLEGATI** (anche con Invio). A sinistra: tecnico, giorni del certificato, centralino raggiungibile con il ritardo in ms, traduzione, clienti abilitati. A destra: **ultime sessioni** su questo PC (solo cronologia: per ricollegarsi serve sempre un codice nuovo). Le colonne laterali spariscono sotto i 1180 pixel. | COLLEGATI → 3. Chiave tolta → 1 |
| 3. Collegamento in corso | Anello con il conto alla rovescia dei 2 minuti, tre nodi (Tu, Centralino, macchina) che diventano verdi uno dopo l'altro, «Annulla (Esc)». | Accettata → 4. Rifiutata, scaduta, annullata, errore → 2 con il motivo; se il codice era già stato consumato il campo si svuota |
| 4. Sessione | Schermo del cliente a sinistra, **cornice ambra** quando mouse e tastiera vanno alla macchina. **Barra** in alto, a tutta larghezza, in gruppi: cliente · macchina verificati e durata; pausa video, occhio, lucchetto (blocco mouse locale), cartella; pulsante **REC**; schermo e 1:1; penna per i segni locali; Chat, telefono, invio file; **End**. **Chat** in colonna a destra, aperta; **Hide** la riduce a una striscia. Nella colonna: partecipanti, invito, stato del mouse e «Ask for control». Il telefono resta una finestra spostabile, a sinistra della chat. I segni restano su questo PC. Niente ricerca e niente testi di sicurezza. | «Termina» o chiusura della finestra → conferma → 5 |
| 5. Fine | Schermata intera: esito, durata, file ricevuti e inviati, esito del registro di sessione. **NUOVA ASSISTENZA**, «Rileggi la chat», «Esci». | 2 (o 1 se la chiave è stata tolta) |

### Cronologia

File `cronologia-sessioni.txt` nella cartella dei file ricevuti: una riga per sessione (data, cliente, macchina, durata, permessi, esito), separata da tabulazioni, solo su questo PC. Contiene anche le richieste fallite dopo l'invio del codice (rifiutate, scadute). Non contiene testo della chat né codici.

## Configurazione

File `ters-industry-tecnico.cfg` accanto al programma (oppure `ters-industry-technician finestra --config FILE`). Una voce per riga, `#` per i commenti, percorsi relativi alla cartella del file.

```
server = 203.0.113.10:4433      # centralino (obbligatorio; anche nome:porta)
cert-server = server.der        # certificato del centralino (obbligatorio)
# proxy = proxy.azienda:8080    # facoltativo: HTTP CONNECT, passa da TCP
radice = radice.anchor          # radice di fiducia IRSS (obbligatorio)
revoche = revoche.crl           # elenco di revoca (obbligatorio; riletto a programma aperto)
chiave-registri = registri.pub  # chiave pubblica dei registri (facoltativa)
modelli = modelli-traduzione    # modelli di traduzione (facoltativa)
lingua = it                     # lingua iniziale della chat (una delle 15)
lingua-ui = it                  # lingua delle finestre: it oppure en (predefinita)
cartella-file = D:\IRSS         # file ricevuti e registri (predefinita: TERS-Industry-ricevuti)
chiave = E:\                    # solo se la chiave non va cercata da sola
```

Voci sconosciute, ripetute o vuote sono un errore con il numero di riga: un errore di battitura non deve passare inosservato. Senza configurazione la finestra spiega cosa manca e mostra un esempio.

## Prova

**Versione grafica (21/12 sera):** provata con finestre vere su Linux: chiave, codice con scheda della macchina, permessi a icone, attesa con il disegno animato, sessione con barra a icone, chat, istruzione critica confermata, testo di sicurezza da Ctrl+K, conferma di «Termina», riepilogo, cronologia; finestra del cliente controllata con il nuovo tema.

**Stile scuro (21/12):** provato di nuovo con finestre vere su Linux: PIN, codice con controllo immediato, permessi, attesa, sessione con chat a fumetti, istruzione critica confermata dal cliente, testo di sicurezza da Ctrl+K, conferma di Termina, riepilogo, cronologia aggiornata.

Provato su Linux con finestre vere (Xvfb + xdotool), centralino e cliente veri: chiave trovata in `/mnt`, PIN sbagliato, codice da e-mail su due righe con «>», attesa, sessione con controllo, conferma di «Termina», riepilogo con registro salvato, «Nuova assistenza», rifiuto del cliente (campo svuotato), permessi ridotti a «solo visualizzazione» (nessun clic inviato), chiave tolta sulla schermata del codice. Il comando `collega` usa lo stesso flusso. Su Windows: `prova-windows.ps1 -FinestraTecnico` (vedi [prova-windows.md](prova-windows.md)).

## Da fare

- Lettura del QR dalla fotocamera o da un'immagine (oggi solo codice testo o base45 incollato).
- Chiave FIDO2 vera al posto della chiavetta simulata (PIN + tocco).
- «Annulla» avvisato al centralino: oggi il cliente vede la richiesta finché non risponde o scade (2 minuti); se accetta, nessuno entra nella sessione e il relay la scarta dopo 2 minuti.
- Ritardo di andata e ritorno nella barra durante la sessione (oggi: banda ricevuta in sessione; ritardo verso il centralino solo nella schermata iniziale).
- Più schermi: da provare su Windows vero.
- Prova su Windows vero e su schermi con scala diversa da 100%.

## Mouse e tastiera: consenso del cliente

Dal 21/12 mouse e tastiera del tecnico partono **bloccati** anche se il cliente ha accettato il controllo: il cliente li abilita con un secondo clic nella sua finestra e li può bloccare quando vuole ([interfaccia-cliente.md](interfaccia-cliente.md)). Nella barra «Comando» resta barrato; nella colonna della chat compare «Mouse blocked · Ask for control». Il pulsante **Ask for control** (anche `/comando` nel terminale) riapre la domanda sul PC del cliente. Se il cliente blocca durante l'uso, il programma riprende subito mouse e tastiera e rilascia i tasti premuti.
