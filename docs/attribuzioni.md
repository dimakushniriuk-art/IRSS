> Nota 0C: documento storico. Dove compare **IRSS** è il nome in uso al momento dei fatti. Il prodotto si chiama TERS Industry.

# Attribuzioni

## Modelli di traduzione OPUS-MT

IRSS usa, sul PC del tecnico, i modelli di traduzione **OPUS-MT** del gruppo
Language Technology dell'Università di Helsinki (Helsinki-NLP):

- Jörg Tiedemann e Santhosh Thottingal, «OPUS-MT – Building open translation
  services for the World», EAMT 2020.
- Modelli: `Helsinki-NLP/opus-mt-<da>-<a>` su Hugging Face.
- Licenza: quella indicata nella scheda di ogni modello, copiata in
  `ATTRIBUZIONE.txt` nella sua cartella insieme alla revisione usata.
  Verificato il 21/12/2026: `opus-mt-it-en` e `opus-mt-en-it` sono Apache-2.0;
  per gli altri modelli del progetto OPUS-MT può valere CC-BY 4.0. In ogni
  caso si citano autori e fonte.
- Modifiche fatte per IRSS: pesi convertiti in float16, vocabolario esportato
  in JSON (`scripts/prepara-modelli-traduzione.py`).

I modelli non fanno parte del codice di IRSS e non sono coperti dalla licenza
proprietaria di IRSS.

## Generatore di QR

Il programma del cliente disegna il codice QR con la libreria **qrcodegen**
(Project Nayuki, licenza MIT, https://www.nayuki.io/page/qr-code-generator-library),
usata come dipendenza senza modifiche.

## Crittografia WebRTC

`crates/phone/src/cripto.rs` è adattato da **str0m-rust-crypto** 0.7.0
(https://github.com/algesten/str0m, licenza MIT OR Apache-2.0, Copyright gli
autori di str0m). Modifiche: certificato creato con `rcgen` + `ring` invece di
`aws-lc`, niente `expect`/`assert`, errori al posto dei panic.

## Carattere Geist

I due programmi includono il carattere **Geist** (Regular, Medium, SemiBold),
Copyright (c) 2023 Vercel, in collaborazione con basement.studio (https://github.com/vercel/geist-font),
licenza **SIL Open Font License 1.1**, senza modifiche. Il testo della licenza è
in `crates/ui-common/assets/Geist-OFL.txt`.
