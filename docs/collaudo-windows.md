# TERS Industry: collaudo di Dima

Un solo elenco, in ordine di importanza. Aggiornato il 31/12/2026.

- Segni: `[x]` riuscito, `[!]` non riuscito (scrivi che cosa vedi), `[-]` saltato.
- Solo prove: chiavi simulate su chiavette USB comuni. **Non usare con clienti veri.**
- Servono **due PC Windows** 10 o 11, uno per il tecnico e uno per il cliente. Con un PC solo si provano le
  finestre, ma il mouse del tecnico muove lo stesso PC.
- Se una prova della parte 1 non riesce, **fermati lì** e scrivimi: il resto può aspettare.
- Le finestre seguono la lingua di Windows. Qui i pulsanti sono scritti in italiano.

## 0. Preparazione

| Passo | Che cosa fare | Che cosa deve succedere | Se non succede |
|---|---|---|---|
| [x] 0.1 | Scarica il pacchetto `ters-industry-prova-windows` dal link che ti do io ed estrai **tutto** lo zip | Nella cartella ci sono `PREPARA-CHIAVETTE.bat`, `AVVIA-SERVER.bat` e `LEGGIMI.txt` | Il link vale 14 giorni: chiedimene uno nuovo |
| [x] 0.2 | Avvia `PREPARA-CHIAVETTE.bat` con due chiavette **che si possono cancellare** | Propone solo chiavette USB, mai il disco del PC. Alla fine dice che il controllo è riuscito | Manda la foto della finestra e il file `registro-chiavette.log` |
| [x] 0.3 | Avvia `AVVIA-SERVER.bat` sul PC del tecnico | Si apre la finestra del server, con la scritta che lavora | Se Windows avvisa: **Ulteriori informazioni**, poi **Esegui comunque** |
| [x] 0.4 | Apri il programma dalle due chiavette | Ogni PC nuovo mostra un codice come `A1B2-C3D4-E5F6`; nella finestra del server compare in «PC da approvare» | Controlla che il server sia acceso e che i due PC siano sulla stessa rete |
| [x] 0.5 | Confronta i codici e premi **Approva** | I due programmi vanno avanti da soli in pochi secondi | Scrivi che cosa dice la finestra |

## 1. Lo stop

Apri un’assistenza con **Consenti accesso completo**, poi prova uno stop per volta. Ogni volta: il tecnico
non vede più lo schermo, il suo mouse non muove più nulla e per rientrare servono codice e consenso nuovi.

| Prova | Che cosa fare | Che cosa deve succedere | Se non succede |
|---|---|---|---|
| [ ] 1.1 | Togli la chiavetta del cliente | Tutto chiuso entro 1 secondo | Togli la rete e scrivimi subito |
| [ ] 1.2 | Tieni **Ctrl + Maiusc + F12** per 2 secondi sulla tastiera del cliente | Chiuso | Prova anche con un altro programma in primo piano e dimmi quale |
| [ ] 1.3 | Premi **Termina** sulla barra del cliente | Chiuso | Foto della barra |
| [ ] 1.4 | Il **tecnico** preme Ctrl + Maiusc + F12 | **Non** deve chiudersi nulla: quei tasti valgono solo dal cliente | Annota se si chiude |
| [ ] 1.5 | Togli la chiavetta del tecnico | L’assistenza si chiude | Annota dopo quanti secondi |
| [ ] 1.6 | Premi **Blocca mouse e tastiera** mentre il tecnico muove il mouse | Il mouse del tecnico si ferma subito, nessun tasto resta premuto | Scrivi quale tasto è rimasto premuto |
| [ ] 1.7 | Il tecnico oscura lo schermo del cliente, poi usa 1.2 | Lo schermo torna visibile e tutto si chiude | Riavvia il PC e scrivimi |

## 2. Il consenso

| Prova | Che cosa fare | Che cosa deve succedere | Se non succede |
|---|---|---|---|
| [ ] 2.1 | Il tecnico scrive il codice e si collega | Il cliente vede nome e azienda giusti. Il tecnico non vede ancora nulla | Foto di tutte e due le finestre |
| [ ] 2.2 | Premi **Consenti accesso completo** | Un solo clic basta. Il tecnico vede lo schermo e usa mouse e tastiera | Scrivi quanti clic sono serviti |
| [ ] 2.3 | Rifai, ma premi **Parziale** | Il tecnico vede soltanto. Mouse e tastiera si accendono solo quando li abiliti tu | Annota che cosa passa |
| [ ] 2.4 | Rifai, ma premi **Rifiuta** | Il tecnico legge che hai rifiutato. Quel codice non vale più | Prova a riusare il codice e dimmi che cosa risponde |
| [ ] 2.5 | Non rispondere per 2 minuti | La richiesta si rifiuta da sola | Annota il tempo |
| [ ] 2.6 | Su uno schermo **a tocco** premi Consenti con il dito | Il consenso vale. Se non vale, è un limite noto da annotare | Scrivi marca e modello del PC |
| [ ] 2.7 | Scrivi 5 volte un codice sbagliato | Sempre lo stesso messaggio, poi blocco per 15 minuti | Copia i messaggi diversi |

## 3. Finestre di amministratore

Serve il servizio di Windows sul PC del cliente. Fai prima le parti 1 e 2 senza servizio, poi installalo e
**rifai 1.1, 1.2, 1.3, 1.6 e 2.4**: con il servizio passano da un’altra strada.

| Prova | Che cosa fare | Che cosa deve succedere | Se non succede |
|---|---|---|---|
| [ ] 3.0 | Sulla chiavetta del cliente avvia `TERS Industry\INSTALLA-SERVIZIO.bat` e accetta la richiesta di Windows | Dice «servizio installato». Sul desktop compare **TERS Industry** con l’icona blu | Foto della finestra nera |
| [ ] 3.0b | Apri TERS Industry dal desktop con la chiavetta inserita. La prima volta mostra un codice del PC: approvalo nella finestra del server | Compare il codice di assistenza | Scrivi che cosa dice la finestra |
| [ ] 3.0c | Il tecnico si collega | Compare una finestra di Windows con **Consenti tutto**, **Solo vedere**, **Rifiuta**. Prova prima **Solo vedere**: il tecnico vede e non comanda nulla | Annota che cosa passa |
| [ ] 3.0d | Rifai con **Consenti tutto**, poi chat, un file per verso, REC e un secondo tecnico | Tutto come senza servizio | Scrivi che cosa manca |
| [ ] 3.0e | Chiudi il programma del cliente con la X durante l’assistenza | L’assistenza finisce entro 15 secondi | Usa uno stop e scrivimi |
| [ ] 3.1 | Il tecnico apre un programma che chiede i permessi di amministratore | Il tecnico vede la richiesta e può usare il mouse | Schermo nero o fermo: annota per quanti secondi |
| [ ] 3.2 | In quella finestra il tecnico prova a scrivere | **Nessun tasto passa.** La password la scrivi tu | Fermati e scrivimi subito |
| [ ] 3.3 | Blocca Windows con Win + L; il tecnico preme il pulsante Ctrl+Alt+Canc | Compare la schermata di accesso e il tecnico la vede | Copia il messaggio che legge il tecnico |
| [ ] 3.4 | Il tecnico prova a cliccare sulla tastiera a schermo | Il clic non passa | Fermati e scrivimi subito |

## 4. Riavvio

Serve il servizio, come la parte 3. Dopo il riavvio entra in Windows: il programma del cliente si apre da solo
e mostra un codice nuovo da dare allo stesso tecnico.

| Prova | Che cosa fare | Che cosa deve succedere | Se non succede |
|---|---|---|---|
| [ ] 4.1 | Il tecnico preme **Riavvia**; lascia la chiavetta inserita | Entro 10 minuti lo stesso tecnico rientra **una volta** con il codice nuovo, senza un nuovo Consenti | Annota dove si ferma |
| [ ] 4.2 | Rifai, ma dopo il riavvio usa subito uno stop della parte 1 | Il tecnico **non** rientra più da solo | Fermati e scrivimi subito |
| [ ] 4.3 | Rifai, ma togli la chiavetta durante il riavvio | Il tecnico non rientra | Come 4.2 |
| [ ] 4.4 | Rifai, e aspetta più di 10 minuti con il PC spento | Serve un nuovo Consenti | Annota che cosa succede |

### Togliere il servizio

| Prova | Che cosa fare | Che cosa deve succedere | Se non succede |
|---|---|---|---|
| [ ] 4.5 | Alla fine avvia `TERS Industry\TOGLI-SERVIZIO.bat` dalla chiavetta | Dice che servizio e programma sono tolti; l’icona sparisce dal desktop, i rapporti restano | Foto della finestra |

## 5. Rete

| Prova | Che cosa fare | Che cosa deve succedere | Se non succede |
|---|---|---|---|
| [ ] 5.1 | Stacca la rete del cliente per 30 secondi | L’assistenza riprende da sola. I clic fatti nel frattempo non arrivano | Annota dopo quanto riprende |
| [ ] 5.2 | Stacca la rete per più di 2 minuti | L’assistenza si chiude su tutti e due i PC | Annota che cosa resta aperto |
| [ ] 5.3 | Lavora 10 minuti con una rete lenta, per esempio il telefono come modem | Lo schermo resta leggibile, senza fermarsi per più di 2 secondi | Scrivi la velocità della linea e quanto si ferma |
| [ ] 5.4 | Stacca la rete durante l’invio di un file grande, poi ricollegala | Il file riprende da dove era e si apre | Annota la percentuale a cui riparte |

## 6. Il resto

| Prova | Che cosa fare | Che cosa deve succedere | Se non succede |
|---|---|---|---|
| [ ] 6.1 | Imposta lo schermo del cliente al 125% e al 150%, poi il tecnico clicca su un’icona piccola | Il clic arriva nel punto giusto | Scrivi di quanto è spostato e la scala |
| [ ] 6.2 | Scrivi lettere accentate, `@`, `€` e usa Copia e Incolla dal tecnico | Arriva tutto uguale | Copia che cosa è arrivato |
| [ ] 6.3 | Chat nei due sensi, con un’immagine incollata | Arriva subito e si apre con un clic | Foto della chat |
| [ ] 6.4 | Trascina un file da un PC all’altro, poi una cartella | Il cliente conferma; il file finisce nella cartella dei ricevuti | Scrivi il messaggio |
| [ ] 6.5 | Il tecnico accende **REC** per un minuto | Il cliente vede sempre REC. Il video si apre e dura un minuto | Scrivi con quale programma non si apre |
| [ ] 6.6 | Un secondo tecnico entra con il codice nuovo | Il cliente vede solo un avviso. Comanda uno per volta. Se il primo esce, il secondo resta | Annota chi viene chiuso |
| [ ] 6.7 | Il tecnico lavora su due clienti insieme | Le schede non si mescolano: chat, file e nome sono quelli giusti | Fermati e scrivimi |
| [ ] 6.8 | Termina e salva il rapporto | PDF in `Documenti\Assistenza` sui due PC, ognuno nella sua lingua | Scrivi dove finisce il file, per esempio in OneDrive |
| [ ] 6.9 | Collega il telefono con il QR, stessa rete Wi-Fi | Il tecnico vede il video e ci si sente. Prova iPhone e Android | Modello del telefono, browser e foto del messaggio |
| [ ] 6.10 | Nella finestra del server premi **Blocca** su una chiave in uso | L’assistenza si chiude subito e la chiave non entra più | Scrivimi subito |
| [ ] 6.11 | Lascia un’assistenza aperta per 24 ore | È ancora viva e il PC non rallenta | Memoria usata all’inizio e alla fine, da Gestione attività |
| [ ] 6.12 | Usa le finestre solo con la tastiera, poi con l’Assistente vocale di Windows | Si arriva a ogni pulsante. Il programma del tecnico legge i nomi a voce; quello del cliente no, per sicurezza | Annota i pulsanti che mancano |

## Alla fine

Mandami: i numeri con `[x]`, `[!]` o `[-]`; per ogni `[!]` che cosa vedevi e una foto; versione di Windows dei due
PC e scala dello schermo.

| File utili | Dove |
|---|---|
| Dati e registri di prova | `%USERPROFILE%\TERS-Industry-prova` |
| File ricevuti e video | `%USERPROFILE%\TERS-Industry-ricevuti` |
| Rapporti | `Documenti\Assistenza` |

Per prove singole con gli script numerati (`1-controlla-pc.bat` … `9-chiudi-tutto.bat`) c’è
[prova-windows.md](prova-windows.md).

## Numeri vecchi

I documenti più vecchi citano altri codici: P5 e P7 corrispondono alle parti 1, 2 e 6; P8 alla 6.9; C1E.3 e
C1E.6 alla 2.6 e 2.2 con il servizio installato; C1E.7 alla parte 1; Winlogon e Ctrl+Alt+Canc alla parte 3.
