# Progetto 1E: uso completo del PC (solo progetto)

28 dicembre 2026. Nessun codice. Attende le decisioni di Dima.

Oggi il programma del cliente gira nella sessione dell’utente. Vede e comanda il desktop normale. Non vede le finestre di amministratore sul desktop sicuro, non vede la schermata di blocco o di accesso, non può mandare Ctrl+Alt+Canc, e un riavvio chiude l’assistenza. La 1E serve a coprire tutto il PC, con lo stesso stop (chiave, combinazione, barra) che già c’è.

La decisione del 21 dicembre («niente servizio SYSTEM in V1») resta valida finché Dima non la sostituisce.

## 1. Che cosa deve fare

Con consenso completo e chiave del cliente inserita, il tecnico deve:

- vedere e usare le finestre che Windows alza come amministratore (UAC);
- mandare tutti i tasti, anche Ctrl+Alt+Canc (la sequenza di attenzione sicura);
- vedere e usare la schermata di blocco e quella di accesso;
- riavviare il PC e riprendere l’assistenza una sola volta, come al punto 5.

Con consenso parziale, o senza chiave, niente di tutto questo. Il desktop normale resta come oggi.

Il cliente resta padrone: può chiudere in ogni momento, anche su quelle schermate.

## 2. Architettura

Windows tiene i servizi in **sessione 0**, senza schermo. Il desktop dell’utente, il desktop sicuro (UAC, blocco, accesso) e la sessione 0 sono tre posti diversi. Un solo programma nella sessione dell’utente non può coprire gli altri due.

Tre pezzi:

| Pezzo | Dove gira | Ruolo |
|---|---|---|
| Servizio `irss-servizio` | LocalSystem, sessione 0, avvio automatico | Resta acceso. Da solo non cattura, non scrive tasti, non apre finestre. Accende e spegne l’aiuto, ascolta lo stop, tiene il biglietto di ripresa. |
| Programma del cliente `irss-ui-client` | sessione dell’utente, come oggi | Chiave, codice, consenso, chat, barra, canale col centralino. È l’unico che parla col tecnico. |
| Aiuto di sessione | lanciato dal servizio nella sessione console, sul desktop **attuale** (normale o Winlogon) | Cattura lo schermo di quel desktop e ci scrive mouse e tastiera. Sulla barra di quel desktop: nome del tecnico, REC, **End**. |

Come si parlano:

1. Il servizio apre una named pipe locale, solo su quel PC, con elenco di chi può collegarsi: SYSTEM e l’utente della sessione.
2. Il programma del cliente si collega dopo che la chiave è stata verificata e il consenso è completo.
3. I comandi sul tubo sono pochi e fissi: accendi aiuto, spegni aiuto, manda Ctrl+Alt+Canc, prepara ripresa, spegni. Nessun «esegui questo file», nessun percorso scelto dal chiamante.
4. Lo schermo e i tasti **non** passano dal servizio: l’aiuto li manda al programma del cliente (o, dopo un riavvio prima del login, il servizio inoltra solo mentre l’aiuto è sul desktop di accesso).

Come si riconoscono:

- il tubo rifiuta chi non è quel servizio o quel programma;
- il servizio legge il processo collegato (pid, percorso del file) e lo accetta solo se è il binario installato, con la stessa impronta SHA-256 del manifesto firmato;
- il primo scambio è una sfida firmata con la chiave della macchina: un programma locale che copia il tubo non ha la chiave;
- l’aiuto è avviato solo dal servizio, dallo stesso file in `Program Files`, mai da una cartella scrivibile dall’utente.

Il servizio segue il cambio di sessione e di desktop (login, blocco, UAC, cambio utente). Quando il desktop attivo cambia, spegne l’aiuto vecchio e ne avvia uno nuovo lì. Non resta attaccato a uno schermo spento.

## 3. Quando il servizio è attivo

Dopo l’installazione il servizio **parte con Windows**. Questo non significa che assista. Senza chiave del cliente e senza consenso completo è **inerte**.

Può fare:

- esistere, scrivere nel registro eventi di Windows che è inerte;
- ascoltare il tubo;
- vedere se la chiave USB della macchina è inserita;
- dopo un riavvio, leggere il biglietto di ripresa (punto 5) e, solo se è valido, ricollegarsi.

Non può mai fare, in nessuno stato:

- catturare lo schermo o scrivere tasti senza consenso completo in corso;
- mandare Ctrl+Alt+Canc senza consenso completo in corso;
- avviare l’aiuto su un desktop senza quel consenso (eccezione: la sola ripresa del punto 5, con biglietto valido e chiave inserita);
- eseguire un file scelto da altri, aprire una shell, cambiare altri servizi;
- accettare comandi da rete: il centralino parla solo col programma del cliente (o, in ripresa, col servizio che usa lo stesso canale già previsto, legato alle chiavi);
- tenere un aiuto acceso dopo lo stop, dopo la chiave tolta, dopo il consenso revocato o a fine sessione.

Il consenso parziale non accende l’aiuto. Oscuramento e blocco locale restano come oggi, solo sul desktop dell’utente.

## 4. Stop sul desktop sicuro e in accesso

Oggi: togliere la chiave, **End** sulla barra, Ctrl+Maiusc+F12 tenuto 2 secondi. Tutto deve valere anche su UAC, blocco e accesso.

- **Chiave.** Il servizio, in sessione 0, vede la rimozione USB anche a schermo bloccato. Toglie l’aiuto e chiude. Non aspetta il programma dell’utente, che lì non c’è.
- **Combinazione.** Gli hook di oggi vivono nel programma dell’utente e non coprono Winlogon. L’aiuto sul desktop attivo installa gli stessi hook lì. Contano solo i tasti fisici, non quelli del tecnico. Stesso tempo (`stop-hold-ms`).
- **Barra.** L’aiuto disegna la stessa barra piccola (nome, REC, **End**) sul desktop dove si trova, in primo piano, non riducibile a icona. Il rettangolo di End per gli hook è quello. Sulla schermata di accesso non c’è la chat: solo la barra.

Dopo lo stop: aiuto spento, niente oscuramento né blocco, niente Ctrl+Alt+Canc, niente nuovo aiuto fino a una sessione nuova. Come già deciso per il blocco 1.

## 5. Riavvio e ripresa

Una sola ripresa, a scadenza, solo con la chiave inserita, solo per il tecnico che ha chiesto il riavvio.

Prima del riavvio il programma del cliente chiede al servizio di scrivere un **biglietto** in una cartella di sistema non scrivibile dall’utente. Il biglietto è cifrato e firmato. Contiene: identificativo di sessione, seriale del certificato di quel tecnico, permessi già concessi, scadenza, numero usa-e-getta. Proposta di scadenza: 10 minuti, configurabile, minimo sopra `resume-secs` (600).

Al riavvio:

1. il servizio parte, inerte;
2. se manca il biglietto, o è scaduto, o è già stato usato: lo cancella e resta inerte;
3. se la chiave USB non c’è: aspetta fino alla scadenza, poi cancella;
4. se chiave e biglietto tornano: avvia l’aiuto sul desktop di accesso, si ricollega al centralino come ripresa di quella sessione, solo con quel tecnico;
5. al primo collegamento riuscito, o alla scadenza, il biglietto si cancella. Non esiste una seconda ripresa.

Se al riavvio entra un altro utente, o un altro tecnico, la ripresa non parte. I comandi restano bloccati finché non c’è la prima immagine, come già in 1C.

Il centralino deve accettare questa ripresa senza un codice nuovo. Oggi la ripresa di rete è un’altra cosa (caduta, stessi processi). Serve una regola nuova, da confermare.

## 6. Minacce

| Minaccia | Difesa |
|---|---|
| Un programma locale si fa passare per il cliente e chiede al servizio cattura, tasti o Ctrl+Alt+Canc | Tubo con elenco chiuso; si accetta solo il binario installato (percorso e SHA-256 del manifesto); sfida firmata dalla chiave della macchina; elenco corto di comandi, senza percorsi scelti dal chiamante |
| Il programma dell’utente (o un infetto) usa il servizio per diventare SYSTEM: lanciare un file, una shell, scrivere in cartelle protette | Il servizio non lancia mai un eseguibile scelto da altri: solo l’aiuto, dallo stesso installato. Non espone una shell. L’aiuto non eredita un token SYSTEM sul desktop utente: sul desktop normale gira nel token dell’utente; sul desktop Winlogon gira SYSTEM **solo** per cattura, input, barra e stop, mai per aprire file dell’utente |
| Si sostituisce `irss-ui-client.exe`, l’aiuto o il servizio (cartella, aggiornamento fasullo, DLL accanto) | I file stanno in `Program Files`, non scrivibili senza amministratore. Il servizio verifica l’impronta prima di parlare e prima di lanciare. Aggiornamento solo con manifesto firmato, come oggi. Dopo la rimozione non resta il servizio. Finché la firma Authenticode manca (scelta attuale «Aspettare»), resta il buco di Windows sugli eseguibili non firmati: va detto al cliente |

Ctrl+Alt+Canc da programma è permesso da Windows solo a un servizio, e solo se la politica `SoftwareSASGeneration` lo consente. Anche con la politica aperta, un programma utente normale non può mandarla.

## 7. Senza `unsafe` nel progetto

Regola attuale: `#![forbid(unsafe_code)]` nei crate TERS. Usare una libreria che al suo interno ha `unsafe` è già accettato (come `winsafe`, `enigo`, il decoder VP8). Scrivere `unsafe` nei crate TERS no.

| Pezzo della 1E | Si può senza `unsafe` nei crate TERS? | Libreria | Licenza | Ultima versione vista (crates.io, 28/12/2026) | Alternativa |
|---|---|---|---|---|---|
| Ciclo di vita del servizio (avvio, stop, installa) | Sì | `windows-service` | MIT OR Apache-2.0 | 0.8.1, 8 maggio 2026 | `windows` 0.101.0 (MIT OR Apache-2.0, 30 novembre 2026): le API del gestore servizi sono `unsafe fn` |
| Tubo locale | Sì, per aprire e leggere | `tokio` named pipe, già in TERS | MIT | in lock 1.55.0; su crates.io 1.55.1 del 27 dicembre 2026 | `interprocess` 2.4.11 (0BSD OR Apache-2.0, 30 novembre 2026) |
| Lanciare l’aiuto in un’altra sessione / su Winlogon (`WTSQueryUserToken`, `CreateProcessAsUser`, desktop) | No | `windows` 0.101.0 espone queste funzioni come `unsafe fn` | MIT OR Apache-2.0 | 0.101.0, 30 novembre 2026 | `win_run` 0.2.1 (MIT, 16 maggio 2023): poco usato, fermo, copre solo il lancio, non SAS né cattura Winlogon. `winsafe` 0.0.29 (MIT, 1 settembre 2026), già in TERS: non copre WTS né SAS |
| Ctrl+Alt+Canc (`SendSAS` in `sas.dll`) | No | `windows::…::SendSAS` è `unsafe fn` | MIT OR Apache-2.0 | stessa `windows` 0.101.0 | Caricare `sas.dll` con `libloading` 0.9.1 (ISC, 13 novembre 2026) richiede comunque `unsafe` |
| Cattura del desktop sicuro | No in TERS oggi | DXGI / `xcap` non coprono Winlogon. Serve GDI sul desktop giusto dopo `SetThreadDesktop`, API `unsafe` in `windows` | — | — | `winsafe` ha pezzi GDI sicuri per il chiamante, ma non il cambio di desktop WTS |

Esito: **il servizio inerte e il tubo si possono scrivere rispettando il divieto. L’uso completo del PC (UAC, blocco, accesso, Ctrl+Alt+Canc, aiuto sull’altro desktop) no**, se il divieto resta chiuso.

Tre strade, da scegliere:

1. **Permettere un isolotto** in un crate solo Windows (`irss-sessione-nt`), con `unsafe` elencato, corto, rivisto a mano, senza copiare codice GPL. Il resto di TERS resta `forbid`.
2. **Aspettare** una libreria permissiva che copra lancio in sessione, SAS e desktop Winlogon con API sicure. Oggi non c’è.
3. **Non fare la 1E.** Resta il limite attuale: l’operatore gestisce UAC, blocco e riavvio a mano.

Senza una di queste tre, il codice della 1E non si può accettare.

Fonti consultate (solo documentazione pubblica, niente codice GPL): schede crates.io delle librerie sopra; `SendSAS` su Microsoft Learn. Registro in [clean-room.md](clean-room.md).

## 8. Installazione, aggiornamento e rimozione

Il servizio non può vivere sulla chiavetta: se si toglie la chiavetta sparisce il file, e Windows non avvia un servizio da USB in modo stabile. **Va installato sul disco**, in `Program Files\TERS Industry\` (o `IRSS` finché non si cambia il nome nel codice), con diritti di amministratore **una volta**.

- **Installazione.** L’installatore (con UAC) copia servizio, cliente, aiuto; registra il servizio ad avvio automatico; crea la cartella dati di sistema per il biglietto; non accende cattura. La chiave resta sulla chiavetta. Il programma del cliente si può ancora avviare a mano; se il servizio manca, la sessione funziona come oggi, senza UAC né blocco.
- **Aggiornamento.** Come oggi: manifesto firmato, niente downgrade. Si ferma il servizio, si sostituiscono i file, si ricontrolla l’impronta, si riavvia il servizio. `AGGIORNA.bat` deve coprire anche questo. Una sessione aperta si chiude prima.
- **Rimozione.** Si ferma e si cancella il servizio, si toglie il biglietto, si toglie la cartella, si rimette la politica SAS com’era se l’installazione l’aveva cambiata. Non resta un ascolto SYSTEM.

Finché gli eseguibili non sono firmati (decisione «Aspettare»), Windows può avvisare SmartScreen. Va detto in collaudo.

Politica SAS: Windows ignora `SendSAS` se `SoftwareSASGeneration` non consente i servizi. Proposta: in installazione, se la voce manca o è 0, metterla a «servizi» e ricordare il valore vecchio per la rimozione. Se un criterio di dominio la vieta, Ctrl+Alt+Canc remoto non parte e si avvisa. Dima deve dire sì o no.

## 9. Passi di sviluppo

Niente codice finché Dima non sceglie al punto 7 e al punto 10. Poi, un passo alla volta. Ogni passo ha una prova prima del successivo.

1. **Servizio vuoto.** Si installa, parte, si ferma, non apre rete, non cattura. Prova: `sc query`, nessun tubo ancora, processo in sessione 0.
2. **Tubo e riconoscimento.** Solo il cliente installato si collega; un exe copiato in Temp è rifiutato; senza firma della chiave è rifiutato. Prove automatiche su Windows.
3. **Inerte.** Con servizio acceso e senza consenso: nessuna cattura, nessun tasto, nessun SAS. Prova: tentativo a mano e prova automatica «comando rifiutato».
4. **Aiuto sul desktop utente.** Con consenso completo l’aiuto parte; a fine sessione muore. Prova: processo visibile, poi assente.
5. **Finestre elevate sul desktop utente.** Se UAC è sul desktop sicuro, questo passo non basta: si annota e si va al 6.
6. **Aiuto su Winlogon.** Si vede la schermata di blocco. Prova manuale su PC Windows.
7. **Ctrl+Alt+Canc.** Con politica aperta funziona; con politica chiusa si avvisa e non si insite. Prova manuale.
8. **Stop.** Chiave, combinazione, End sulla barra, su blocco e su accesso. Prova manuale (P7.8e da aggiungere al collaudo).
9. **Riavvio.** Un biglietto, un tecnico, scadenza, chiave tolta = niente ripresa, secondo tentativo = niente. Prove automatiche sul biglietto; riavvio vero a mano.
10. **Installazione e rimozione.** Installare, aggiornare, togliere: niente servizio residuo. Prova su PC di Dima.

Le prove 1–4 e il biglietto del 9 si possono automatizzare. UAC, Winlogon e SAS no: restano nel collaudo Windows.

## 10. Domande aperte per Dima

1. Si sostituisce la decisione del 21 dicembre e si installa un servizio SYSTEM su ogni PC cliente?
2. Il divieto di `unsafe` nei crate TERS: isolotto Windows rivisto, oppure la 1E non si fa?
3. Il servizio sta in `Program Files` (consigliato). La chiavetta resta solo per la chiave, non per il servizio. Va bene?
4. Si può cambiare `SoftwareSASGeneration` in installazione, con ripristino in rimozione?
5. Scadenza della ripresa dopo riavvio: va bene 10 minuti, minimo 601 secondi?
6. Consenso parziale: mai UAC, mai blocco, mai riavvio assistito. Va bene?
7. Il tecnico, su UAC e accesso, **scrive la password** dell’amministratore o dell’utente. La vede. È accettabile per l’assistenza in fabbrica?
8. Cambio utente veloce e più sessioni Windows sullo stesso PC: fuori dalla 1E, o in?
9. Firma Authenticode: ancora «Aspettare», sapendo che il servizio SYSTEM senza firma è un rischio che il cliente deve conoscere?
10. Il centralino accetta la ripresa dopo riavvio senza codice nuovo, solo con biglietto e lo stesso tecnico?
