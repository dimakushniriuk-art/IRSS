# TERS Industry: manuale per il costruttore della macchina

Versione di sviluppo del 30/12/2026. Da non usare ancora con clienti veri.

TERS Industry è uno strumento di assistenza remota. Non è un dispositivo di sicurezza della macchina.
Non sostituisce ripari, arresti di emergenza e valutazione dei rischi del costruttore.

## Che cosa fa

- Mostra al tecnico lo schermo del PC della macchina, solo dopo il **Consenti** di chi è lì.
- Con **Consenti accesso completo** il tecnico usa subito mouse, tastiera e scambio di file. Con **Parziale**
  li accende chi è alla macchina, uno per uno.
- Fino a tre tecnici insieme. Comanda uno per volta.
- Chi è alla macchina ferma tutto in ogni momento: tasti, pulsante o chiavetta tolta.

## Che cosa non fa

- Non parla con PLC, assi o circuiti di sicurezza. Ma il tecnico usa i programmi del PC: se da quei
  programmi si muove la macchina, può muoverla anche lui.
- Non apre assistenze da solo e non tiene porte aperte sul PC della macchina.
- Non registra la tua macchina sul server: chat, file e schermo passano cifrati e non restano lì.

## Che cosa deve fare il costruttore

1. Mettere l’assistenza remota nella valutazione dei rischi della macchina ([rischi.md](rischi.md)).
2. Decidere quali operazioni a distanza sono vietate e scriverlo nel manuale della macchina.
3. Consegnare [istruzioni-operatore.md](istruzioni-operatore.md) insieme alla macchina.
4. Tenere un proprio server e le proprie chiavi. Ogni costruttore ha i suoi: vedi [manuale-it.md](manuale-it.md).
5. Dare una chiave a ogni tecnico, con il suo nome. Mai una chiave per più persone.
6. Bloccare subito la chiave di chi lascia l’azienda o la perde.

## Che cosa serve sul PC della macchina

- Windows 10 o 11 a 64 bit, aggiornato.
- Uscita verso il server del costruttore, su una sola porta. Nessuna porta in entrata.
- Una porta USB libera per la chiave.

## Limiti da conoscere

- Le chiavi hardware vere non sono state ancora provate: per ora si usano chiavette USB che le simulano e
  **non proteggono**.
- Il prodotto non ha certificazioni e nessun esterno ha ancora controllato la sicurezza.
- I programmi non sono firmati: Windows mostra un avviso.
- Un PC già infettato non si può proteggere del tutto. Un virus con i permessi di amministratore può
  vedere lo schermo e interferire.
- Con una rete lenta lo schermo arriva in ritardo: con 4 Mbit/s e un file in corso anche 1-2 secondi. Non si
  devono fare a distanza movimenti che richiedono una reazione pronta.

## Aggiornamenti

Il programma accetta solo versioni firmate, mai una più vecchia. Un file cambiato non si installa.

## Contatti

Titolare: Dima. Per segnalare un problema di sicurezza: [procedura-cra.md](procedura-cra.md).
