# TERS Industry: avanzamento dei punti

Ultimo punto finito: **C24**
Punto in corso: **C32, T33**
Prossima azione precisa: verificare la ripresa di rete entro 2 minuti.

Niente segreti in questo file.

## Tabella principale

| Punto | Stato | Commit | Prova eseguita | Note |
|---|---|---|---|---|
| 2D CI servizi | parziale | 1171d4b | CI #224 servizi rossa su `feb1feed` | Consenti a integrità alta; FindWindow non vedeva la finestra. Correzione locale, gruppo `servizi` da rilanciare |
| 2D C1E.6 clic vero | serve Dima | | | Collaudo sul PC |
| 2D C1E.3 tocco | serve Dima | | | Se il tocco è marcato iniettato, annotare; non si indebolisce il rifiuto |
| 0.1 | parziale | a908383 | CI #225 su `94ca7fd`: solo `leggeri` verde; check, servizi, telefono, traduzione, pacchetto saltati | `servizi` a mano: dispatch HTTP 403, da rilanciare |
| 0.2 | parziale | f3790f2 | `senza_cartella_modelli_il_traduttore_resta_spento` | Pacchetto Windows senza modelli da creare con gruppo `pacchetto` |
| 0.3 | fatto | 668f20a | `cmp` AGENTS/CLAUDE, controllo nome | `unsafe` solo in `sessione-nt` |
| 0.4 | fatto | 94ca7fd | formato, clippy e test del tecnico; controlli nome, PIN e documentazione | Questo file |
| 1.0 | parziale | 3221709 | `consenti_secs_predefinito_e_modificabile`; clippy `sessione-nt`; check Windows GNU | Codice, Consenti alto, chat, stop e seconda assistenza già nel programma. Attesa Consenti 120 s, `consenti-secs` 30–600. Finestra Windows da ripassare con `servizi` |
| 1.1 | parziale | ebfde7a | `comando_valido_passa`, `comando_rifiutato`, `tubo_aiuto_assente_senza_consenso`; clippy e check Windows GNU | Aiuto elevato dopo consenso completo; comandi solo dalla rete. Finestra di amministratore e gruppo `servizi` da provare. Clic vero: serve Dima |
| 1.2 | parziale | ee0e42b | `tasto_windows_passa`, `combinazione_stop_del_tecnico_si_scarta`, `combinazione_iniettata_non_ferma` | Tasto Windows nel filtro e nel tecnico. Stop del tecnico scartato. Rilascio a fine aiuto. Prova Windows con `servizi` |
| 1.3 | parziale | 43a200b | `winlogon_niente_tasti_mouse_si`, `winlogon_clic_su_tastiera_schermo_rifiutato`, `desktop_e_aiuto`; clippy e check Windows GNU | Aiuto SYSTEM su Winlogon, solo mouse. Tasti e testo del tecnico scartati. Clic sulla tastiera a schermo scartati. Accesso/UAC veri: gruppo `servizi` e collaudo |
| 1.4 | parziale | 4afe406 | `sas_politica`, `sas_parte_solo_con_consenso_completo`, `inerte_rifiuta_schermo_comandi_sas`; clippy e check Windows GNU | SAS dal tecnico alla rete al servizio. Politica salvata in installazione. SendSAS vero: gruppo `servizi` |
| 1.5 | parziale | c3a21e7 | `biglietto_valido_passa`, `rifiuti_del_biglietto` | Biglietto cifrato e firmato, rifiuti di altro tecnico, riuso, chiave, copia e scadenza. Riavvio Windows vero e ripresa: gruppo `servizi` e collaudo. Senza `sim-usb` il biglietto resta spento |
| 1.6 | parziale | | `combinazione_tenuta_due_secondi_ferma`, `combinazione_iniettata_non_ferma`, `comando_rifiutato` | Gli aiuti armano la combinazione fisica e chiedono ferma. Chiave tolta già vista dal servizio. Stop su UAC, oscuramento e rete assente: gruppo `servizi` e collaudo |
| 1.7 | parziale | | `install_fuori_program_files_rifiuta` | Install rifiuta fuori Program Files e se mancano rete o aiuti. Remove ripristina SAS e toglie il biglietto. Gruppo `servizi` da rilanciare: dispatch ancora 403 |
| C01 | fatto | | `radice_di_laboratorio_ammessa_in_laboratorio`, `radice_di_laboratorio_rifiutata_in_produzione`, `certificato_di_sviluppo_rifiutato_in_produzione` | Laboratorio in sviluppo e profilo `prova`; produzione in rilascio. Radice, certificati e chiavi di laboratorio rifiutati in produzione |
| C17, C19, T10 | fatto | | `richiesta_annullata_non_accetta_la_successiva`, `rifiuto_con_coda_piena`, `annulla_prima_del_consenso_rifiuta_il_consenso`, `annulla_dopo_consenso_vince_se_il_tecnico_non_e_entrato` | C17 e C19 già nel programma. T10: Annulla vince su Consenti finché il tecnico non è entrato |
| C21, C22, C23, T13 | fatto | | `stop_con_coda_piena_chiude_senza_il_messaggio_end`, `dopo_lo_stop_oscuramento_e_blocco_non_tornano`, `blocco_del_cliente_passa_anche_senza_coda` | End e blocco senza coda. Stop spegne oscuramento, blocco, video e file. Clic vero a schermo oscurato: collaudo |
| C24 | fatto | | `un_clic_valido`, `clic_iniettato_si_nega`, `rettangolo_end_e_origine_del_puntatore` | Consenti alto e finestra: solo origine fisica. Senza hook su Windows si nega. Clic vero: C1E.6 serve Dima |
| C32, T33 | da fare | | | |
| C33 | da fare | | | |
| C39, B32 | da fare | | | |
| C42, T28 | da fare | | | |
| T01, T02, I24 | da fare | | | |
| T14, T15, T16 | da fare | | | |
| B41, D53 | da fare | | | |
| I25 | da fare | | | |
| 2.1 | da fare | | | |
| 2.2 | da fare | | | Kit logo 2.0: serve Dima se manca |
| 2.3 | da fare | | | |
| 3.1 | da fare | | | |
| 3.2 | da fare | | | |
| 3.3 | da fare | | | |
| 4.1 | da fare | | | |
| 4.2 | da fare | | | Chiave vera: serve Dima |
| C05, T04 | da fare | | | |
| T03, I21 | da fare | | | |
| I01, I29 | da fare | | | |
| I14, I15, I26 | da fare | | | |
| I18 | da fare | | | |
| I22, I23 | da fare | | | |
| I31 | da fare | | | |
| I33, I34 | da fare | | | |
| I35 | da fare | | | |
| I36, I37, I38 | da fare | | | |
| 4.3 | da fare | | | I02, I04, I05, I06, I16, I19, I20, I27, I28, I30, I32, I39, I41 |
| 5.1 | da fare | | | |
| 5.2 | da fare | | | |
| 5.3 | da fare | | | |
| 5.4 | da fare | | | |
| 5.5 | da fare | | | |
| 5.6 | da fare | | | |
| 5.7 | da fare | | | |
| B07, B10, I12, B21 | da fare | | | |
| B14, B15 | da fare | | | |
| B20, B22 | da fare | | | |
| I03 | da fare | | | |
| I40 | da fare | | | |
| 6.1 | da fare | | | |
| 6.2 | da fare | | | C02–C04, C06–C08, C10, C11, C13, C14, C16, C18, C20, C26–C28, C30, C31, C34–C37, C40, C41, C43–C46, C48–C51, C53 |
| 6.3 | da fare | | | T05–T09, T11, T12, T17–T24, T26, T27, T29, T30, T32, T35–T39, T41–T46 |
| 6.4 | da fare | | | B08, B09, B11–B13, B16–B19, B23–B31, B33, B34, B39, B42–B45, B49, B50 |
| 7.1 | da fare | | | |
| 7.2 | da fare | | | |
| 7.3 | da fare | | | Prova 24 ore: serve Dima |
| 7.4 | da fare | | | |
| 7.5 | da fare | | | |
| 7.6 | da fare | | | Elenco collaudo; esecuzione serve Dima |
| 8 | da fare | | | Solo dopo i blocchi 0–7 |

## Tentativi

| Punto | Errore, prima riga | Causa ipotizzata | Modifica provata | Esito |
|---|---|---|---|---|
| 2D CI servizi | finestra Consenti non trovata | PowerShell 5.1 passa `$null` a FindWindow come stringa vuota | Cerca classe `TERSConsenti` e titolo `TERS Industry` | in attesa del gruppo `servizi` |

## Punti bloccati

| Punto | Errore | Tentativi | Ipotesi rimasta | Che cosa servirebbe |
|---|---|---|---|---|
| 0.1 dispatch `servizi` | HTTP 403 Resource not accessible by integration | 2 | il token dell'integrazione non può avviare workflow a mano | permesso di dispatch, oppure Dima lancia il gruppo |
