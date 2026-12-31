> Nota 0C: documento storico. Dove compare **IRSS** è il nome in uso al momento dei fatti. Il prodotto si chiama TERS Industry.

# Registro librerie

Nessuna di queste librerie è stata aggiunta al prodotto. Restano riferimenti. IRSS usa egui 0.38.

| Libreria | Licenza | Compatibile col prodotto | Uso |
|---|---|---|---|
| shadcn/ui | MIT | no (React) | solo riferimento web |
| React Bits | MIT | no | riferimento |
| Aceternity UI | da verificare in uso | no | riferimento |
| Magic UI | MIT | no | riferimento |
| Motion Primitives | MIT | no | riferimento |
| Motion | MIT | no | riferimento |
| GSAP | licenza GreenSock, non SPDX permissiva | no | non usare |
| React Three Fiber / Drei / Three.js | MIT | no | non usare |
| Radix UI | MIT | no | riferimento accessibilità |
| Base UI | MIT | no | riferimento |
| React Aria | Apache-2.0 | no | riferimento |
| Tremor | Apache-2.0 | no | riferimento |
| Lucide / Tabler | ISC / MIT | no nel binario | IRSS disegna icone in egui |
| Recharts / ECharts | MIT / Apache-2.0 | no | riferimento |
| TanStack Table / Virtual | MIT | no | riferimento |
| Floating UI | MIT | no | riferimento |
| egui | MIT/Apache-2.0 | sì, già in uso | toolkit del prodotto |
| Playwright | Apache-2.0 | strumento, non prodotto | verifica HTML |
| axe-core | MPL-2.0 | strumento di test, non linkato nel prodotto | audit pagina telefono |
| Lighthouse | Apache-2.0 | strumento | prestazioni pagina telefono |

MPL-2.0 di axe-core: usato solo come strumento di sviluppo, non entra nei binari.
