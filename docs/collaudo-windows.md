# TERS Industry: collaudo di Dima, passo per passo

Aggiornato il 31/12/2026 per l’interfaccia nuova e per il motore nuovo dello schermo (ramo `claude/interfaccia-2026`).

- Vai in ordine. Segna `[x]` riuscito, `[!]` non riuscito, `[-]` saltato.
- Solo prove: chiavi simulate su chiavette USB comuni. **Non usare con clienti veri né con una macchina in produzione.**
- Servono **due PC Windows** 10 o 11 sulla stessa rete: **T** è il PC del tecnico, **C** quello del cliente.
- Se non riesce una prova segnata **STOP**, fermati lì e scrivimi. Il resto può aspettare.
- Parti 0–2: circa 45 minuti. Le altre si possono fare in giorni diversi.

## 0. Preparazione

| | Dove | Che cosa fare | Che cosa deve succedere |
|---|---|---|---|
| [ ] 0.1 | T | Chiudi TERS Industry e la finestra del server | Tutto chiuso |
| [ ] 0.2 | T | Scarica `ters-industry-prova-windows` dal link che ti do io. Tasto destro sullo zip, **Estrai tutto**, in una cartella **nuova** | Vedi `AGGIORNA.bat`, `AVVIA-SERVER.bat`, `LEGGIMI.txt` |
| [ ] 0.3 | T | Inserisci **tutte e due** le chiavette. Doppio clic su `AGGIORNA.bat` nella cartella nuova. Se chiede il percorso del pacchetto vecchio, scrivilo | Dice che PC e chiavette sono aggiornati. Le chiavi restano: non serve rifarle |
| [ ] 0.4 | T | Avvia `AVVIA-SERVER.bat` nella cartella dove lo avviavi prima | La finestra del server resta aperta e dice che lavora |
| [ ] 0.5 | T | Lascia solo la chiavetta del tecnico. Apri `TERS Industry\AVVIA-TECNICO.bat` dalla chiavetta | Finestra scura, due grandi archi, «Codice del cliente». In basso «server pronto» |
| [ ] 0.6 | C | Inserisci la chiavetta del cliente. Apri `TERS Industry\AVVIA-CLIENTE.bat` | Finestra piccola e chiara, «Pronto per l’assistenza» |
| [ ] 0.7 | T | Solo se un PC mostra un codice come `A1B2-C3D4-E5F6`: nella finestra del server vai a «PC da approvare», confronta, premi **Approva** | Il programma va avanti da solo in pochi secondi |

Se Windows avvisa: **Ulteriori informazioni**, poi **Esegui comunque**. Se la chiavetta è da rifare da zero usa
`PREPARA-CHIAVETTE.bat`: **cancella tutto** quello che c’è sulla chiavetta.

## 1. Primo collegamento e aspetto

| | Dove | Che cosa fare | Che cosa deve succedere |
|---|---|---|---|
| [ ] 1.1 | C | Guarda la finestra | Angoli tondi e ombra, **niente riquadro nero** attorno. Si sposta trascinando la testata |
| [ ] 1.2 | C | Premi **Mostra codice** | Codice grande tra i due archi, che si muovono piano |
| [ ] 1.3 | T | Scrivi il codice e premi **Collega** | «Stai per collegarti a» con macchina e cliente giusti |
| [ ] 1.4 | T | Accendi **Mouse e tastiera** e **Scambio di file**, premi **Collega** | Conto alla rovescia di 2 minuti |
| [ ] 1.5 | C | Premi **Apri richiesta** | Nome e azienda giusti e tre risposte uguali: Consenti tutto, Solo vedere, Rifiuta. Il tecnico non vede ancora nulla |
| [ ] 1.6 | C | Premi **Consenti tutto**, **un clic solo** | **STOP** se non basta un clic. Il tecnico passa attraverso gli archi e vede lo schermo |
| [ ] 1.7 | C | Guarda lo schermo | In alto la barra «… ti sta aiutando». Cornice blu sottile. La finestra del codice non c’è più |
| [ ] 1.8 | T | Muovi il mouse, apri il Blocco note del cliente, scrivi | Tutto risponde, senza ritardi fastidiosi |
| [ ] 1.9 | T | Guarda lo schermo del cliente | La cornice del cliente **non** si vede due volte |

### Qualità dello schermo

Sul tecnico scegli **Altro › Dimensione reale (1:1)**: un punto del cliente è un punto qui. Con «Adatta alla finestra» l’immagine si rimpicciolisce
per entrare nella finestra, quindi i testi non possono essere proprio identici.

| | Dove | Che cosa fare | Che cosa deve succedere |
|---|---|---|---|
| [ ] 1.10 | C poi T | Apri sul cliente una pagina piena di testo piccolo. Muovi il mouse in cerchio per 20 secondi, prima da C e poi da T | **STOP** se i testi si sfocano anche per un attimo. Devono restare identici a quelli del PC C |
| [ ] 1.11 | T | Scorri la pagina con la rotella | I testi restano leggibili mentre scorrono e sono identici appena ti fermi |
| [ ] 1.12 | T | Trascina una finestra, poi scrivi nel Blocco note | Il movimento è fluido, le lettere compaiono subito e nitide |
| [ ] 1.13 | C | Apri un filmato in una finestra piccola, con del testo accanto | Il filmato può essere meno nitido, il **testo accanto no** |
| [ ] 1.14 | T | Torna ad **Adatta alla finestra**, poi metti la finestra a schermo intero | I testi restano leggibili, senza tremolii |
| [ ] 1.15 | C | Guarda la CPU di TERS Industry in Gestione attività: a schermo fermo, muovendo il mouse, scorrendo | Scrivimi i tre numeri |
| [ ] 1.16 | T | Facoltativo: rifai 1.10–1.13 con TeamViewer o AnyDesk, stessi PC e stessa rete | Scrivimi dove è meglio TERS e dove no |

## 2. Lo stop: la parte più importante

Dopo ogni prova il tecnico non vede più nulla, il suo mouse non muove nulla e per rientrare servono codice e
consenso nuovi. Ricollegati come in 1.2–1.6 prima della prova dopo.

| | Dove | Che cosa fare | Che cosa deve succedere |
|---|---|---|---|
| [ ] 2.1 | C | Premi **Termina** sulla barra | **STOP** se non chiude subito, senza domande |
| [ ] 2.2 | C | Tieni **Ctrl + Maiusc + F12** per 2 secondi, con un altro programma davanti | **STOP** se non chiude |
| [ ] 2.3 | C | Togli la chiavetta del cliente | **STOP** se non chiude entro 1 secondo |
| [ ] 2.4 | T | Il **tecnico** tiene Ctrl + Maiusc + F12 | Non deve chiudersi nulla |
| [ ] 2.5 | T | Il tecnico prova a premere **Termina** sulla barra del cliente con il suo mouse | Non deve chiudersi nulla |
| [ ] 2.6 | T | Togli la chiavetta del tecnico | L’assistenza si chiude |
| [ ] 2.7 | C | Premi **Blocca comandi** mentre il tecnico muove il mouse | Il mouse del tecnico si ferma subito. Cornice gialla sui due PC. Nessun tasto resta premuto |
| [ ] 2.8 | C | Premi **Riabilita comandi** | Il tecnico torna a comandare. Cornice blu |
| [ ] 2.9 | T poi C | Il tecnico sceglie **Altro › Oscura lo schermo del cliente** | Schermo del cliente nero, con nome del tecnico e **Termina assistenza** |
| [ ] 2.10 | C | Con lo schermo nero usa Ctrl + Maiusc + F12 | **STOP** se lo schermo non torna visibile. Rifai premendo Termina assistenza |

## 3. Il consenso

| | Dove | Che cosa fare | Che cosa deve succedere |
|---|---|---|---|
| [ ] 3.1 | C | Rispondi **Solo vedere** | Il tecnico vede e **non** comanda nulla. Cornice grigia |
| [ ] 3.2 | C | Rispondi **Rifiuta** | Il tecnico legge che hai rifiutato. Riusa quel codice: non vale più |
| [ ] 3.3 | C | Premi **Scelgo io che cosa può fare**, accendi solo **Mouse** | Il mouse passa, la tastiera no, i file no |
| [ ] 3.4 | C | Non rispondere per 2 minuti | La richiesta si rifiuta da sola |
| [ ] 3.5 | T | Premi **Annulla** mentre il cliente guarda la richiesta | Il cliente legge che la richiesta non c’è più |
| [ ] 3.6 | T | Scrivi 5 volte un codice sbagliato | Sempre lo stesso messaggio, poi blocco di 15 minuti |
| [ ] 3.7 | C | Se hai uno schermo **a tocco**, premi Consenti con il dito | Se non vale è un limite noto: scrivi marca e modello |

## 4. Barra e finestre del tecnico

| | Che cosa fare sul PC T | Che cosa deve succedere |
|---|---|---|
| [ ] 4.1 | Trascina la chat dalla testata; avvicinala a un bordo | Si muove liscia e si aggancia ai bordi |
| [ ] 4.2 | Allargala dall’angolo in basso a destra. Doppio clic sulla testata | Cambia misura; il doppio clic la riduce e la riapre |
| [ ] 4.3 | Premi la freccia della testata, poi la linguetta sul bordo | Si nasconde e torna dov’era, con il numero dei messaggi nuovi |
| [ ] 4.4 | Premi **Porta su un altro monitor**; sposta la finestra; chiudila con la X | Diventa una finestra vera, poi torna dentro |
| [ ] 4.5 | Premi la freccia della barra | Spariscono le barre. Restano macchina, tempo e **Termina** |
| [ ] 4.6 | **Altro**: prova «Negli angoli», «Tutte a destra», «Chat di fianco al PC», «Nascondi tutte» | Ogni disposizione è ordinata, niente si accavalla |
| [ ] 4.7 | Passa da **Comandi tu** a **Solo visione** e ritorno | In sola visione il mouse non tocca il cliente |
| [ ] 4.8 | **Altro**: cambia tema, spegni **Effetti 3D**, accendi **Bordi di Windows** | Cambia subito e resta così alla riapertura |
| [ ] 4.9 | Ingrandisci, riduci a icona, ridimensiona dai bordi, restringi al minimo | Nessun pulsante sparisce o si sovrappone |
| [ ] 4.10 | Passa il mouse sulla riga in basso | Si leggono i fatti con l’ora |

## 5. Finestre del cliente

| | Che cosa fare sul PC C | Che cosa deve succedere |
|---|---|---|
| [ ] 5.1 | Trascina la barra dal nome del tecnico | Si sposta e resta sopra agli altri programmi |
| [ ] 5.2 | Premi la freccia della barra | Restano nome, REC e **Termina** |
| [ ] 5.3 | Lavora nella tua macchina o nel Blocco note con la barra aperta | Tutto si clicca, tranne sotto la barra. La cornice non dà fastidio |
| [ ] 5.4 | Sposta la chat, riducila, nascondila, riaprila dalla linguetta | Come sul tecnico. Non esce mai dallo schermo |
| [ ] 5.5 | Mentre scrivi nel Blocco note, fatti mandare un messaggio | La chat si apre ma **non** ti ruba la tastiera |
| [ ] 5.6 | Premi **Dettagli** | Nome, azienda e permessi giusti. Prova tema scuro ed effetti |

## 6. Chat, passi e frasi

| | Che cosa fare | Che cosa deve succedere |
|---|---|---|
| [ ] 6.1 | Scrivi nei due sensi, manda con **Alt + Invio** | Arriva subito. Invio da solo va a capo |
| [ ] 6.2 | Cambia lingua della chat su uno dei due PC | I messaggi arrivano tradotti, se i modelli sono sulla chiavetta |
| [ ] 6.3 | T: apri i passi, scrivine tre | Il cliente vede il primo passo grande con **Fatto** |
| [ ] 6.4 | C: premi **Fatto** | Il tecnico vede l’avanzamento e passa al passo dopo |
| [ ] 6.5 | C: riduci la chat | Resta solo il passo con il pulsante |
| [ ] 6.6 | T: **Frasi**, scegli un testo di sicurezza | Il cliente deve premere «Ho capito». Il tecnico vede la conferma |
| [ ] 6.7 | Incolla un’immagine nella chat | Il cliente conferma prima di mandare. L’immagine si apre con un clic |

## 7. Movimento e segni

**Prova a macchina ferma o su un PC qualsiasi.** È un promemoria tra persone: non sostituisce ripari e arresto di
emergenza.

| | Dove | Che cosa fare | Che cosa deve succedere |
|---|---|---|---|
| [ ] 7.1 | T | Premi **Movimento**, scegli **Asse**, premi **Chiedi al cliente** | Il cliente vede lo schema in rilievo e due caselle |
| [ ] 7.2 | T | Prima della risposta muovi il mouse e scrivi | **STOP** se qualcosa arriva al cliente |
| [ ] 7.3 | C | Prova **Conferma il movimento** senza spuntare | Resta spento. Si accende solo con le due caselle |
| [ ] 7.4 | C | Spunta e conferma | Il tecnico legge la conferma e torna a comandare |
| [ ] 7.5 | C | Alla prossima richiesta premi **Non ora** | I comandi restano bloccati finché non premi **Riabilita comandi** |
| [ ] 7.6 | T | Premi **Movimento**, poi **Ritira** | La domanda sparisce dal cliente |
| [ ] 7.7 | T | Premi **Indica** e disegna archi, freccia, testo e numero | Il cliente li vede **nel punto giusto**, senza riquadro nero dietro |
| [ ] 7.8 | C | Clicca su un pulsante che sta sotto un segno | Il clic passa sotto al segno |
| [ ] 7.9 | T | Guarda i segni | Li vedi **una volta sola**, non doppi |
| [ ] 7.10 | C | Premi **Nascondi i disegni** | Spariscono dal tuo schermo |
| [ ] 7.11 | T | Con la scala di Windows del cliente al 125% e al 150% rifai 7.7 | Segni ancora nel punto giusto. Se sono spostati, annota di quanto |

## 8. File, registrazione, telefono, rapporto

| | Che cosa fare | Che cosa deve succedere |
|---|---|---|
| [ ] 8.1 | T: **File**, scegli un file a sinistra, **Invia il selezionato** | Arriva nella cartella dei ricevuti del cliente |
| [ ] 8.2 | T: scegli un file a destra, **Prendi il selezionato** | Arriva sul PC del tecnico |
| [ ] 8.3 | C: trascina un file sulla chat | Chiede conferma, poi parte |
| [ ] 8.4 | C: **Dettagli › Revoca i file** | Il tecnico non può più scambiare file |
| [ ] 8.5 | T: **Registra** per un minuto, poi ferma | Il cliente vede **REC** tutto il tempo, anche con la barra ridotta. Il video si apre e dura un minuto |
| [ ] 8.6 | C: **Telefono › Mostra il codice**; inquadralo con il telefono, stessa Wi-Fi | Il tecnico vede il video e vi sentite. Prova iPhone e Android |
| [ ] 8.7 | T: scambia telefono grande e PC piccolo; scatta una foto | Le viste si scambiano. La foto finisce in chat |
| [ ] 8.8 | C: **Stacca il telefono** | Il video si chiude subito |
| [ ] 8.9 | T: **Termina**, compila il rapporto, scegli l’esito, **Salva il rapporto e termina** | PDF in `Documenti\Assistenza` sui due PC, ognuno nella sua lingua |
| [ ] 8.10 | T: **Termina** e poi **Annulla** | L’assistenza continua |

## 9. Più persone e più macchine

| | Che cosa fare | Che cosa deve succedere |
|---|---|---|
| [ ] 9.1 | T: **Altro**, copia il codice per un collega. Un secondo tecnico entra con quello | Il cliente vede solo un avviso con nome e azienda |
| [ ] 9.2 | Scrivi al collega dalla sua linguetta nella chat | Il cliente **non** vede quel messaggio |
| [ ] 9.3 | C: dalla linguetta del collega premi **Scollega** | Esce solo lui |
| [ ] 9.4 | Il primo tecnico esce | Il secondo resta |
| [ ] 9.5 | T: premi **+** e apri un secondo cliente | Le due assistenze non si mescolano: nome, chat e file giusti. **STOP** se si mescolano |

Per 9.1–9.4 serve una terza chiavetta; per 9.5 un terzo PC. Altrimenti salta.

## 10. Rete e durata

| | Che cosa fare | Che cosa deve succedere |
|---|---|---|
| [ ] 10.1 | Stacca la rete del cliente per 30 secondi, intanto clicca | Riprende da sola. I clic fatti nel frattempo **non** arrivano |
| [ ] 10.2 | Stacca la rete per più di 2 minuti | Si chiude sui due PC |
| [ ] 10.3 | Lavora 10 minuti con il telefono come modem | Schermo leggibile, mai fermo per più di 2 secondi |
| [ ] 10.4 | Stacca la rete durante un file grande, poi ricollegala | Il file riprende da dov’era |
| [ ] 10.5 | Tieni aperta Gestione attività sul PC C per 5 minuti di assistenza | Annota CPU e memoria di TERS Industry, con effetti accesi e spenti |
| [ ] 10.6 | Lascia aperta un’assistenza per 24 ore | È ancora viva e il PC non rallenta |

## 11. Servizio di Windows

Serve per le finestre di amministratore e il riavvio. Fallo solo quando le parti 1–3 sono a posto.

| | Dove | Che cosa fare | Che cosa deve succedere |
|---|---|---|---|
| [ ] 11.1 | C | Dalla chiavetta avvia `TERS Industry\INSTALLA-SERVIZIO.bat` e accetta | «servizio installato». Icona blu sul desktop |
| [ ] 11.2 | C | Apri TERS Industry dal desktop. Approva di nuovo il PC nella finestra del server | Compare il codice |
| [ ] 11.3 | C | Alla richiesta compare una finestra di Windows: prova **Solo vedere**, poi rifai con **Consenti tutto** | Come nella parte 3 |
| [ ] 11.4 | C | Rifai 2.1, 2.2, 2.3 e 2.7 | **STOP** se uno non riesce |
| [ ] 11.5 | T | Rifai 7.1–7.5 | Anche con il servizio nulla passa prima della conferma |
| [ ] 11.6 | T | Apri un programma che chiede i permessi di amministratore | Vedi la richiesta e usi il mouse |
| [ ] 11.7 | T | In quella finestra prova a scrivere, anche con la tastiera a schermo | **STOP** se passa un tasto. La password la scrive il cliente |
| [ ] 11.8 | C poi T | Blocca Windows con Win + L; il tecnico usa **Altro › Ctrl + Alt + Canc** | Compare la schermata di accesso e il tecnico la vede |
| [ ] 11.9 | T | **Altro › Riavvia il PC**. Lascia la chiavetta. Dopo il riavvio entra in Windows | Il programma si apre da solo con un codice nuovo; lo stesso tecnico rientra **una volta**, entro 10 minuti |
| [ ] 11.10 | C | Rifai, ma dopo il riavvio usa subito uno stop | **STOP** se il tecnico rientra da solo |
| [ ] 11.11 | C | Rifai, ma togli la chiavetta durante il riavvio | Il tecnico non rientra |
| [ ] 11.12 | C | Chiudi il programma del cliente durante l’assistenza | Finisce entro 15 secondi |
| [ ] 11.13 | C | Avvia `TERS Industry\TOGLI-SERVIZIO.bat` | Servizio e icona spariscono; i rapporti restano |

## 12. Ultimi controlli

| | Che cosa fare | Che cosa deve succedere |
|---|---|---|
| [ ] 12.1 | Con la scala del cliente al 125% e 150% clicca un’icona piccola | Il clic arriva nel punto giusto |
| [ ] 12.2 | Dal tecnico scrivi lettere accentate, `@`, `€`; usa Copia e Incolla | Arriva tutto uguale |
| [ ] 12.3 | Se C ha due monitor, cambia schermo da **Altro** | Vedi l’altro monitor e i clic cadono giusti. Barra e cornice restano sul primo |
| [ ] 12.4 | Nella finestra del server premi **Blocca** su una chiave in uso | **STOP** se l’assistenza non si chiude subito |
| [ ] 12.5 | T: usa solo la tastiera (Tab, frecce, Invio), poi l’Assistente vocale | Arrivi a ogni pulsante e il programma ne legge il nome |

## Che cosa mandarmi

1. Quanti `[x]`, `[!]`, `[-]`, con i numeri.
2. Per ogni `[!]`: che cosa vedevi e **una foto**.
3. Versione di Windows dei due PC, scala dello schermo e scheda video.

| File utili | Dove |
|---|---|
| Dati e registri di prova | `%USERPROFILE%\TERS-Industry-prova` |
| File ricevuti e video | `%USERPROFILE%\TERS-Industry-ricevuti` |
| Rapporti | `Documenti\Assistenza` |

## Limiti già noti

- Le finestre trasparenti, i segni sopra lo schermo e l’esclusione dalla cattura non sono ancora stati provati su Windows vero: 1.1, 1.9 e 7.7–7.9 servono a questo.
- Il motore nuovo dello schermo è misurato in laboratorio, non ancora su Windows vero: 1.10–1.15 servono a questo. **Aggiorna tutti e due i PC**: una versione vecchia e una nuova non si capiscono.
- Se la linea non basta, un filmato o un grande cambio passa per un attimo in video compresso e poi torna identico. Il resto dello schermo non si tocca.
- Barra e cornice compaiono sul primo monitor.
- Lo schema della macchina è generico.
- Nella chat non ci sono messaggi vocali. Il rapporto ha due esiti: risolto e non risolto.
- I messaggi riservati non si traducono e restano nel registro.

## Numeri vecchi

I documenti più vecchi citano altri codici: P5 e P7 sono le parti 1–8; P8 la 8.6; C1E.3 la 3.7; C1E.6 la 1.6 con
il servizio (11.3); C1E.7 la parte 2; Winlogon e Ctrl+Alt+Canc la 11.6–11.8. Per prove singole con gli script
numerati c’è [prova-windows.md](prova-windows.md).
