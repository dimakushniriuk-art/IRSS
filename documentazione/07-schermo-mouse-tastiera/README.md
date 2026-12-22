# Schermo, mouse e tastiera

Il cliente invia lo schermo al tecnico. In movimento usa VP8; a schermo fermo l’immagine torna nitida. Il tecnico vede lo schermo nella sua finestra.

Mouse e tastiera del tecnico arrivano alla macchina solo se:

- il cliente ha accettato il permesso di comando;
- il cliente ha poi abilitato mouse e tastiera;
- il tecnico ha il gettone di comando (se ci sono più tecnici).

Sulla macchina il filtro `InputGate` parte bloccato. Il tecnico non può abilitarsi da solo: può solo chiedere («Ask for control»).

Su Windows la cattura usa DXGI / Windows.Graphics.Capture. Fuori da Windows, in laboratorio, lo schermo è sintetico (gradiente e un quadrato bianco).

## Schermate

Schermo sintetico visto dal tecnico:

![Schermo sintetico](schermo-sintetico.png)

Mouse e tastiera ancora bloccati, con la richiesta di consenso:

![Mouse bloccato](mouse-bloccato.png)

Cliente: mouse e tastiera abilitati:

![Mouse abilitato](mouse-abilitato.png)

Tecnico dopo il consenso del cliente:

![Tecnico dopo il consenso](tecnico-dopo-consenso.png)

Le due finestre durante la sessione:

![Due finestre](due-finestre.png)

La cattura e l’input veri su Windows restano da collaudare con Dima.
