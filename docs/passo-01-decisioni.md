> Nota 0C: documento storico. Dove compare **IRSS** è il nome in uso al momento dei fatti. Il prodotto si chiama TERS Industry.

# Passo 1: decisioni legali e organizzative

Queste risposte servono prima di scrivere codice di produzione. Per ognuna c'è una proposta: rispondi con "ok" o con la tua scelta. Dove serve un parere legale è indicato.

## Proprietà e uso

1. **Chi è il titolare legale di IRSS?** Tu come persona fisica, una tua società, o altro? Serve per LICENSE, firma dei binari (certificato Authenticode) e dichiarazione UE di conformità.
2. **Uso:** IRSS sarà venduto o fornito a clienti/aziende terze, o usato solo da te/un'azienda per i propri clienti? *Parere legale:* decide il ruolo di "fabbricante" nel Cyber Resilience Act.
3. **Rapporto con MEI:** IRSS è nato da un documento MEI. Serve un accordo scritto che chiarisca che il codice e il nome sono tuoi (rischio di rivendicazioni da parte del datore di lavoro o committente). *Parere legale.*

## Conformità

4. **Classe CRA:** default o Classe I (Reg. di esecuzione 2025/2392)? Proposta: farla valutare dal legale con la descrizione del prodotto.
5. **Livello di sicurezza obiettivo IEC 62443:** proposta SL 2 come minimo, SL 3 per i componenti a contatto con le macchine; da confermare nell'analisi dei rischi (passo 2).
6. **Ente di certificazione:** ne hai già uno in mente (es. TÜV, DEKRA, Bureau Veritas)? Proposta: chiedere due preventivi già ora, perché i tempi di attesa sono lunghi.

## Clean room

7. **Chi studia il codice open source** (RustDesk e altri) e **chi scrive il codice IRSS** devono essere persone diverse, oppure si studiano solo documentazione e protocolli pubblici. Proposta: nessuno che scrive IRSS legge codice AGPL; si studiano solo documenti, RFC e API.
8. **Registro clean room:** proposta: file `docs/clean-room.md` nel repository con chi ha consultato cosa e quando.

## Persone e organizzazione

9. **Chi sviluppa:** solo tu con l'aiuto di Claude, team interno, esterno o misto?
10. **Revisione del codice:** IEC 62443-4-1 richiede revisione indipendente. Chi è il secondo revisore?
11. **Chi custodisce la CA IRSS offline** (due persone per la cerimonia di firma) e dove (cassaforte)?

## Infrastruttura

12. **Dove gira il server/relay:** DMZ aziendale o VPS europeo? Proposta: VPS in UE (es. Hetzner o OVH) per la fase 0, con dati solo in UE.
13. **Dominio** per server e aggiornamenti (es. irss.eu / ters-industry-support.com): da registrare?
14. **Chiavi hardware:** chi le compra e le consegna ai clienti, e come si gestiscono smarrimento e sostituzione? Proposta: YubiKey 5 (PIV) per le macchine, YubiKey 5 o Security Key per i tecnici, 2 per tecnico.

## Privacy

15. **Registrazione video** (seconda versione): sempre, opzionale o mai? Proposta: opzionale con consenso nella finestra «Accetta».
16. **Valutazione d'impatto GDPR** per registri, chat e video: chi la fa? Il titolare del trattamento è chi usa IRSS per assistere i clienti.
17. **DeepL come riserva per la traduzione:** sì o no? Proposta: no nella prima versione.

## Per la fase 0 (prototipo)

18. **Hai già delle YubiKey** per le prove? Servono almeno 2 (una "cliente", una "tecnico"), meglio 3.
19. **PC Windows di prova** con Windows 10/11 a disposizione?
20. **Programma QR in Python** citato nel documento: puoi caricarlo nel progetto? Lo usiamo solo come riferimento, non come codice.
