# Attribuzioni

## Modelli di traduzione OPUS-MT

IRSS usa, sul PC del tecnico, i modelli di traduzione **OPUS-MT** del gruppo
Language Technology dell'Università di Helsinki (Helsinki-NLP):

- Jörg Tiedemann e Santhosh Thottingal, «OPUS-MT – Building open translation
  services for the World», EAMT 2020.
- Modelli: `Helsinki-NLP/opus-mt-<da>-<a>` su Hugging Face.
- Licenza: CC-BY 4.0 (progetto OPUS-MT); la licenza indicata nella scheda di
  ogni modello è copiata in `ATTRIBUZIONE.txt` nella sua cartella.
- Modifiche fatte per IRSS: pesi convertiti in float16, vocabolario esportato
  in JSON (`scripts/prepara-modelli-traduzione.py`).

I modelli non fanno parte del codice di IRSS e non sono coperti dalla licenza
proprietaria di IRSS.
