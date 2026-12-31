# Più tecnici sulla stessa macchina

Sul nuovo collegamento, dopo il primo tecnico il cliente registra subito un codice nuovo. Quel codice arriva ai tecnici già collegati solo sul canale cifrato e compare come «Codice per un collega» nel menu Altro. Il collega lo scrive nella stessa casella del codice cliente e usa la propria chiave. Il cliente non preme nulla e vede l’avviso con nome, ruolo o azienda e numero di persone collegate. Il secondo tecnico riceve al massimo i permessi già dati. Tutti vedono l’elenco. Mouse e tastiera di tutti restano attivi insieme, ciascuno solo se quel dispositivo è stato concesso. Limite: 3 tecnici. Se il codice scade, se ne crea uno nuovo. Se il primo tecnico esce o toglie la chiave, il suo collegamento si chiude e gli altri restano. Quando esce l’ultimo tecnico, l’intervento finisce.

Il vecchio invito testuale è rifiutato. Il secondo tecnico entra con un codice nuovo, senza un nuovo clic del cliente.

Nella chat ogni persona ha la sua linguetta: si può scrivere a tutti o a una sola. Dalla linguetta di un invitato il cliente può **Scollegare** quella persona, dopo una conferma; l’assistenza continua con gli altri. La persona tolta sparisce subito da questo PC e resta una nota numerata. **Termina** sulla barra chiude per tutti. Solo il primo tecnico manda passi, richieste di movimento e segni.

## Schermate

Tre persone nella chat:

![Tre persone nella chat](barra-partecipanti.png)

Il cliente e un collega che entra:

![Il cliente e un collega che entra](cliente-in-sessione.png)

La prova con due tecnici insieme sul PC Windows resta da fare.

<!-- inizio-auto -->
## Aggiornamento automatico

Questa sezione la scrive `python scripts/documentazione.py --aggiorna`.
Il testo sopra e le schermate si rivedono a mano quando cambia il comportamento.

- Impronta dei sorgenti: `43f6d86567599b0adb6d4ab36bff8fc218b979585261c26d0edec362ab7ac4a7`
- Sorgenti: `crates/server`, `crates/ui-common`, `crates/ui-tech`, `crates/ui-client`
- Programmi: `ters-industry-technician`, `ters-industry-client`

### Comandi di `ters-industry-technician`

```
ters-industry-technician: technician program (phase 0)

Commands:
  (none) | finestra [--config FILE]
      full window: insert the key, enter the customer's short code, connect
      after the customer allows access. Without a valid key no window appears.
      Settings in ters-industry-tecnico.cfg next to the program (see docs/interfaccia-tecnico.md).
  collega --server IP:PORT --cert-server FILE --usb DIR --radice FILE --revoche FILE --codice CODE
      new connection with the customer's one-time code and simulated keys, no PIN.
      Looks up the code, sends the signed request, waits for consent and opens
      the encrypted channel.
```

### Comandi di `ters-industry-client`

```
ters-industry-client: customer program

Commands:
  (none) | finestra [--config FILE]
      full window: insert the key, give support the short code, allow full or
      partial access. Without a valid key no window appears.
      Settings in ters-industry-cliente.cfg next to the program (or --config FILE).
  collega --server IP:PORT --cert-server FILE --usb DIR --radice FILE --revoche FILE [--consenti completo|parziale] [--mouse] [--tastiera] [--file] [--si]
      connection with a one-time code and simulated keys, no PIN. Prints the
      first part, waits for the technician, verifies the certificate alone, then
      opens the encrypted channel.
```

<!-- fine-auto -->
