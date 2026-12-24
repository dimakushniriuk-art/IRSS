# Standard di qualità

Categorie 0–100, solo dopo test reali:

Visual Design, Originality, Design Consistency, Typography, Color System, Layout, Responsive Design, Accessibility, User Experience, Interaction Design, Motion Design, Performance, Code Quality, Production Readiness.

## Misure oggettive

- contrasto token (`design-os.py audit`)
- overflow e screenshot (`visual`)
- axe (`accessibility`)
- Lighthouse (`performance`)
- cargo fmt / clippy / test

## Soglie

- nessun errore axe critical/serious sulla pagina telefono, se il test è stato eseguito
- nessun overflow orizzontale non voluto
- contrasto testo ≥ 4,5:1
- build e test verdi

Un voto estetico si scrive solo dopo screenshot visti. Altrimenti: «non valutato».
