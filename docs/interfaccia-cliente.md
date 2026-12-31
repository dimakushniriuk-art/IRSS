> Nota 0C: documento storico. Dove compare **IRSS** è il nome in uso al momento dei fatti. Il prodotto si chiama TERS Industry.


> **Superato il 31/12/2026.** L’interfaccia attuale è in [documentazione/03-programma-cliente](../documentazione/03-programma-cliente/README.md) e in [21-passi-movimento-e-segni](../documentazione/21-passi-movimento-e-segni/README.md). Sotto resta la storia.

# Interfaccia del cliente

Programma `ters-industry-client`: senza argomenti apre la finestra completa. Il comando `collega` resta per le prove automatiche e gli script. I comandi `qr` e `attendi` rifiutano il vecchio codice.

## Da chi e per cosa

Il cliente è l'operatore davanti alla macchina: spesso non è un informatico, ha poco tempo e deve sentirsi padrone del suo PC. La finestra deve quindi:

1. **Dire in ogni momento chi è collegato e cosa può fare.** Nome e ruolo del tecnico vengono dal suo certificato IRSS verificato, non da un testo scritto a mano.
2. **Chiedere il consenso due volte, per due cose diverse.** Prima «Accetta / Rifiuta» per far entrare il tecnico (vede lo schermo). Poi, a sessione aperta, un secondo consenso per **mouse e tastiera**: partono sempre bloccati.
3. **Rendere facile togliere i permessi.** «Blocca mouse e tastiera» e «Termina» sono sempre in vista, grandi; togliere la chiave chiude tutto all'istante.
4. **Pochi passi.** Chiave, dare il codice al tecnico. Nessun PIN. Indirizzi e file di fiducia sono in `ters-industry-cliente.cfg`, preparato da chi installa.

## Schermate

Schermate vere (Linux, Xvfb, schermo di prova): cartella del progetto `irss/interfaccia-cliente/`.

| Schermata | Cosa mostra | Come si esce |
|---|---|---|
| 1. Chiave | Chiave trovata da sola (unità D:…Z: su Windows, `/media`, `/run/media`, `/mnt`, `/Volumes` altrove, oppure `chiave =` nella configurazione). Icona chiave, campo PIN e «UNLOCK». Il lucchetto al passaggio del mouse ricorda che senza chiave nessuno entra. | PIN giusto: certificato della macchina verificato su questo PC (firma CA, scadenza, revoca, chiave corrispondente) → 2 |
| 2. Codice di assistenza | Al centro il **QR** grande (nero su bianco), barra e orologio del tempo, nome macchina con spunta, tre icone: copia, e-mail (apre il programma di posta), nuovo codice. Il testo del codice resta sotto, in piccolo. Stato del centralino: pallino verde, arancio o rosso. Le frasi lunghe stanno al passaggio del mouse. Il codice si rinnova da solo prima della scadenza; se il centralino cade, si riprova da soli ogni 3 secondi. | Richiesta del tecnico → 3. Chiave tolta → 1 |
| 3. Richiesta | Finestra in primo piano (e richiamo dell'attenzione): scudo, nome del tecnico, ruolo con spunta, macchina. Tre riquadri: **View** sempre acceso, **Control** e **Files** spenti finché il cliente non li accende. **ACCEPT** / **Refuse**, orologio di 2 minuti; dietro il QR diventa un lucchetto. | Accetta → 4. Rifiuta o tempo scaduto → 2 con un codice nuovo |
| 4. Sessione | Barra: «Sessione attiva», durata, Chat, **Termina** (subito, senza domande). A sinistra: chi assiste; la scheda **Mouse e tastiera del tecnico**: BLOCCATI con «ABILITA MOUSE E TASTIERA», oppure ABILITATI (bordo ambra) con «BLOCCA MOUSE E TASTIERA» (rosso); i permessi. A destra la chat comune (`ChatWindow`), aperta all’avvio; **Hide** la riduce a una striscia. I messaggi sono gli stessi del tecnico. | Termina, chiave tolta o tecnico che chiude → 5 |
| 4a. Consenso | Appena la sessione si apre (se il tecnico ha chiesto il comando) e ogni volta che il tecnico preme «Chiedi comando»: «Mario Rossi chiede di usare mouse e tastiera di questo PC.» **ABILITA** / **Non ora**. | — |
| 5. Riepilogo | Tecnico, durata, mouse e tastiera (mai abilitati / abilitati da te), file, dove è il registro. **NUOVA ASSISTENZA** (nuovo codice, senza rifare il PIN) o **Chiudi IRSS**. | — |

## Mouse e tastiera: come funziona il secondo consenso

- Il profilo firmato all'«Accetta» dice il **massimo** possibile (se il tecnico ha chiesto il controllo). Sulla macchina il filtro `InputGate` parte comunque **bloccato** (`InputGate::paused`): nessun evento del tecnico arriva al sistema.
- Il clic su «Abilita» cambia prima il filtro sulla macchina e poi avvisa il tecnico (messaggio `Control` nel canale cifrato). Il clic su «Blocca» fa lo stesso e rilascia tasti e pulsanti rimasti premuti.
- Il tecnico non può abilitarsi da solo: finché è bloccato, nulla di suo arriva al PC, quindi non può premere «Abilita». Può solo **chiedere** («Ask for control» nella colonna della chat), e la richiesta riapre la finestra del consenso.
- Mentre il tecnico usa mouse e tastiera, i pulsanti che solo il cliente deve premere («Ho capito, confermo» delle istruzioni critiche) sono sospesi per 1 secondo dopo ogni suo evento: un clic in quel momento potrebbe essere del tecnico.
- Il tecnico vede «Comando» barrato e la scritta «Mouse e tastiera bloccati: il cliente deve abilitarli»; il suo programma non invia nulla finché il cliente non abilita.
- Ogni abilitazione, blocco e richiesta finisce nel registro di sessione di entrambi i capi.

Nel terminale (`attendi --senza-finestra`): `/comando si`, `/comando no`; il tecnico in terminale: `/comando` per chiedere.

## Configurazione `ters-industry-cliente.cfg`

```
server = 203.0.113.10:4433
cert-server = server.der
# proxy = proxy.azienda:8080     # facoltativo: HTTP CONNECT, passa da TCP
radice = radice.anchor
revoche = revoche.crl           # riletto a programma aperto; una copia più vecchia si rifiuta
# facoltative
chiave-registri = registri.pub
lingua = en                     # lingua iniziale della chat (una delle 15); la finestra è sempre in inglese
cartella-file = C:\TERS-Industry-ricevuti
chiave = E:\
schermo-finto = no
senza-perdita = no
```

Voci sconosciute, ripetute o senza valore fermano il programma con il numero di riga. I percorsi relativi partono dalla cartella del file.

## Limiti noti

- Finestra sempre in inglese (decisione di Dima del 22/12; testi in `ui-common/src/testi.rs`): da far rileggere, soprattutto consenso a mouse e tastiera e conferme. `lingua` decide solo la lingua iniziale della chat, che il cliente può cambiare dal menu «Language».
- Il tecnico, quando ha mouse e tastiera, può anche scrivere nella finestra IRSS del cliente (per esempio nella chat). Le conferme restano protette dalla sospensione di 1 secondo.
- «E-mail» usa il programma di posta predefinito del sistema; senza programma di posta resta «Copy».
- Lettura del QR dal lato tecnico: per ora con il telefono o un lettore (il testo letto si incolla nel programma del tecnico, che accetta anche la forma QR); fotocamera nel programma del tecnico da fare.
