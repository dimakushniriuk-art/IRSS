> Nota 0C: documento storico. Dove compare **IRSS** è il nome in uso al momento dei fatti. Il prodotto si chiama TERS Industry.

# TERS Industry: requisiti di sicurezza tracciabili (passo 2)

Versione 0.1, 21 dicembre 2026. Ogni requisito ha un ID `REQ-xxx`, il riferimento IEC 62443-4-2
(CR = requisito di componente; numeri a memoria, **da verificare sul testo della norma**), lo SL-T
(vedi [rischi.md](rischi.md)) e la **prova** che lo verifica (nome del test automatico, o «manuale»).

Stato: ✅ fatto e provato · 🟡 fatto in sviluppo, manca un pezzo · ⬜ da fare.

## Identità e accesso
| ID | Requisito | 62443-4-2 | SL | Prova | Stato |
|---|---|---|---|---|---|
| REQ-001 | Nessun programma IRSS ascolta porte in ingresso: solo connessioni in uscita verso il centralino | CR 5.1 | 3 | revisione del codice (`RelayClient` unico punto di rete) | ✅ |
| REQ-002 | La macchina si identifica con una chiave hardware certificata dalla CA | CR 1.2, CR 1.8 | 3 | `chiavetta_della_macchina_trovata_solo_con_il_certificato`, `certificato_di_altra_ca` | 🟡 YubiKey vera |
| REQ-003 | Il codice QR scade dopo al massimo 10 minuti | CR 1.5 | 3 | `qr_scaduto`, `qr_con_validita_troppo_lunga`, `qr_dal_futuro_oltre_tolleranza` | ✅ |
| REQ-004 | Il codice QR vale una sola volta, anche dopo il riavvio del centralino | CR 1.5 | 3 | `qr_valido_accettato_una_sola_volta`, `codici_usati_ricordati_dopo_il_riavvio` | ✅ |
| REQ-005 | Il tecnico entra solo firmando una sfida casuale monouso (60 s) con la sua chiave | CR 1.1, CR 1.9 | 3 | `sfida_di_login_monouso`, `sfida_di_login_scaduta`, `login_con_chiave_sbagliata` | 🟡 FIDO2 vera |
| REQ-006 | La sessione parte solo dopo l'«Accetta» firmato dalla chiave del cliente | CR 2.1 | 3 | `il_server_non_puo_falsificare_l_accetta`, `ingresso_fuori_tempo_o_senza_accetta` | ✅ |
| REQ-007 | Un tecnico entra solo nei clienti scritti nel suo certificato | CR 2.1 | 3 | `tecnico_non_abilitato_per_il_cliente` | ✅ |
| REQ-008 | La revoca vale subito, anche a login già fatto | CR 1.8 | 3 | `tecnico_revocato_dopo_il_login`, `macchina_revocata`, `elenco_di_revoca_vecchio` | ✅ |
| REQ-009 | I certificati di sviluppo sono rifiutati dal software di produzione | CR 1.8 | 3 | `certificato_di_sviluppo_rifiutato_in_produzione` + CI (sim-usb mai in release) | ✅ |

## Canale
| ID | Requisito | 62443-4-2 | SL | Prova | Stato |
|---|---|---|---|---|---|
| REQ-010 | Dati cifrati da capo a capo (TLS 1.3); il relay vede solo byte cifrati | CR 4.1, CR 4.3 | 3 | `il_relay_vede_solo_dati_cifrati` | ✅ |
| REQ-011 | Il canale è legato alle chiavi hardware dei due capi: un intermediario viene scoperto | CR 3.1 | 3 | `relay_intermediario_scoperto`, `chiave_sbagliata_per_il_certificato` | ✅ |
| REQ-012 | Entra nel canale solo il tecnico accettato | CR 2.1 | 3 | `tecnico_diverso_da_quello_accettato`, `ingresso_nel_relay_solo_per_i_due_autorizzati` | ✅ |
| REQ-013 | Togliere la chiave chiude la sessione entro 1 s | CR 2.6 | 3 | `chiave_tolta_chiude_entro_un_secondo` | ✅ |
| REQ-014 | Firme con separazione dei domini: una firma non vale per un altro tipo di dato | CR 1.9 | 3 | `dominio_diverso_rifiutato` | ✅ |

## Controllo della macchina e persone
| ID | Requisito | 62443-4-2 | SL | Prova | Stato |
|---|---|---|---|---|---|
| REQ-020 | Il cliente può concedere meno di quanto chiesto, mai di più | CR 2.1 | 3 | `il_cliente_non_puo_concedere_piu_del_richiesto`, `flusso_completo_accettato_con_profilo_ridotto` | ✅ |
| REQ-021 | Con «solo visione» nessun comando arriva alla macchina | CR 2.1 | 3 | `solo_visione_nessun_comando`, `solo_visualizzazione_blocca_tutto` | ✅ |
| REQ-022 | Mouse e tastiera del tecnico restano bloccati finché il cliente non li abilita | CR 2.1 | 3 | `mouse_e_tastiera_solo_dopo_il_consenso_del_cliente`, `solo_il_cliente_decide_mouse_e_tastiera` | ✅ |
| REQ-023 | Tasti pericolosi (tasto Windows ecc.) e raffiche di comandi sono bloccati sulla macchina | CR 3.5, CR 7.1 | 3 | `tasti_e_testi_non_consentiti`, `limite_di_frequenza`, `raffica_di_comandi_tagliata` | ✅ |
| REQ-024 | Il cliente può terminare in ogni momento | CR 2.6 | 3 | manuale (prova Windows) | 🟡 |
| REQ-025 | Le istruzioni critiche vanno confermate e non si accavallano | — (sicurezza persone) | 3 | `istruzione_critica_va_confermata`, `istruzioni_critiche_non_si_accavallano` | ✅ |
| REQ-026 | Traduzione: codici e valori protetti, originale sempre visibile | — | 2 | `termini_protetti_tornano_uguali`, `traduzione_diretta_con_termini` | ✅ |
| REQ-027 | Testi di sicurezza pre-tradotti e approvati, mai tradotti a macchina | — | 3 | `testo_di_sicurezza_nella_lingua_del_cliente` | 🟡 approvazione testi |

## File
| ID | Requisito | 62443-4-2 | SL | Prova | Stato |
|---|---|---|---|---|---|
| REQ-030 | File solo se concessi dal cliente | CR 2.1 | 2 | `senza_permesso_file_rifiutati` | ✅ |
| REQ-031 | Integrità controllata con SHA-256 riletto dal disco; file alterati scartati | CR 3.4 | 2 | `contenuto_alterato_rifiutato_e_scartato` | ✅ |
| REQ-032 | Nomi resi sicuri, nessuna sovrascrittura, nessuna uscita dalla cartella | CR 3.5 | 2 | `nomi_di_file_sicuri`, `non_si_sovrascrive_un_file_esistente`, `file_ostili_restano_nella_cartella` | ✅ |
| REQ-033 | Avviso al cliente sugli eseguibili; nessuna esecuzione automatica | CR 3.5 | 2 | revisione del codice | ✅ |

## Aggiornamenti
| ID | Requisito | 62443-4-2 | SL | Prova | Stato |
|---|---|---|---|---|---|
| REQ-040 | Aggiornamenti firmati con chiave offline separata | CR 3.4, EDR 3.10 | 3 | `manifesto_aggiornamento_alterato_rifiutato`, `file_alterato_non_attiva_nulla` | ✅ |
| REQ-041 | Niente ritorno a versioni vecchie | CR 3.4 | 3 | `installa_e_rifiuta_downgrade_e_ripetizione` | ✅ |
| REQ-042 | Programmi firmati Authenticode | CR 3.4 | 2 | — | ⬜ scelta «Aspettare» |

## Disponibilità
| ID | Requisito | 62443-4-2 | SL | Prova | Stato |
|---|---|---|---|---|---|
| REQ-050 | Limite alle sfide di login aperte | CR 7.1 | 2 | `raffica_di_sfide_anonime_limitata` | ✅ |
| REQ-051 | Limite di connessioni per indirizzo e in totale; indirizzo verificato | CR 7.1, CR 7.2 | 2 | `relay_limita_le_connessioni_per_indirizzo` | ✅ |
| REQ-052 | Limite di richieste API al secondo per connessione | CR 7.1 | 2 | `relay_chiude_chi_manda_troppe_richieste` | ✅ |
| REQ-053 | Sessione stabile anche con rete scarsa (1 Mbit/s, 150 ms, 1% perdite) | CR 7.1 | 2 | `rete_scarsa_sessione_reattiva` | ✅ |
| REQ-054 | Dati malformati rifiutati senza blocchi né crash | CR 3.5 | 2 | 7 prove a dati casuali (`dati_casuali.rs`), `video_malformato_rifiutato`, `ritocco_compresso_esatto_e_bomba_rifiutata` | ✅ |

## Registri
| ID | Requisito | 62443-4-2 | SL | Prova | Stato |
|---|---|---|---|---|---|
| REQ-060 | Ogni sessione registrata da entrambi i capi, senza testo della chat | CR 2.8 | 2 | `registra_eventi_non_il_testo_della_chat` | ✅ |
| REQ-061 | Registro firmato e cifrato; il centralino lo conserva senza leggerlo | CR 3.9, CR 2.12 | 3 | `registro_di_sessione_firmato_e_cifrato`, `registro_di_sessione_alterato_rifiutato` | ✅ |
| REQ-062 | Registro del centralino a catena di hash: righe cancellate o cambiate scoperte | CR 3.9 | 2 | `riga_cancellata_scoperta`, `modifica_scoperta` | ✅ |
| REQ-063 | Rifiuti e tentativi falliti registrati con il motivo | CR 2.8 | 2 | `i_rifiuti_finiscono_nel_registro` | ✅ |

## Chiavi e processo
| ID | Requisito | 62443-4-2 / 4-1 | SL | Prova | Stato |
|---|---|---|---|---|---|
| REQ-070 | CA su postazione offline, due custodi | CR 1.8 | 3 | manuale | ⬜ |
| REQ-080 | Niente `unsafe` nel nostro codice; solo licenze permissive | 4-1 SI-1 | — | CI (`forbid(unsafe_code)`) | ✅ |
| REQ-081 | Vulnerabilità note delle librerie controllate a ogni build | 4-1 SM-9 | — | Non più in CI: `cargo-deny` tolto il 26/12 | aperto |
| REQ-082 | SBOM a ogni build | CRA Allegato I | — | CI (job `sbom`) | ✅ |
| REQ-083 | Build riproducibili | 4-1 SM-6 | — | CI (job `riproducibile`) | ✅ |

## Come si mantiene
- Un requisito nuovo prende il primo numero libero del suo gruppo; non si rinumera mai.
- Ogni test di sicurezza nuovo va aggiunto alla riga del suo requisito.
- Prima della certificazione: rivedere la tabella con la norma in mano e completare i CR mancanti.
