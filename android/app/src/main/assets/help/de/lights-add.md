# Lampen und Fernbedienungen hinzufügen

Neue Geräte dürfen dem Zigbee-Netz nur beitreten, während der Player sucht. Die Anleitung hat drei Schritte:

- **Was**: eine Lampe, eine Fernbedienung oder etwas anderes.
- **Vorbereiten und suchen**: Tippe auf **Suchen**; drei Minuten lang dürfen neue Geräte beitreten. Versetze dann das Gerät in den Kopplungsmodus.
- **Name und Raum**: Sobald das Gerät beigetreten ist, gib ihm einen Namen und ordne es einem [Raum](lights-rooms) zu.

## Kopplungsmodus
- **IKEA-Lampen**: Schalte die Lampe sechsmal hintereinander aus und ein (jeweils etwa eine Sekunde an). Sie blinkt und tritt bei.
- **Philips-Hue-Lampen**: Nie gekoppelte Lampen treten sofort bei. Mit einer Hue Bridge gekoppelte Lampen müssen zuerst zurückgesetzt werden, etwa mit einem Hue-Dimmschalter (Ein und Aus nahe der Lampe gleichzeitig gedrückt halten) oder indem du sie in der Hue-App entfernst.
- **IKEA-Fernbedienungen** (runde Fernbedienung, STYRBAR, RODRET): Halte sie nahe an den Stick und drücke viermal die Kopplungstaste (oder halte sie je nach Modell zehn Sekunden gedrückt).
- **Andere**: siehe Anleitung des Geräts; oft eine Taste fünf Sekunden lang gedrückt halten.

## Wenn es nicht klappt
- Bring das Gerät näher an den Player; das erste Koppeln gelingt am besten innerhalb eines Meters (Fernbedienungen: etwa 10 cm).
- Der Beitritt kann bis zu einer Minute dauern. Geschieht nichts, setze das Gerät erneut zurück und tippe auf **Erneut suchen**.
- „Der Beitritt ist fehlgeschlagen“ bedeutet, dass das Gerät begonnen, aber nicht abgeschlossen hat: Setze es zurück und versuche es nahe am Player erneut.
- Eine Lampe, die weiter pulsiert, hat das Netz nie gefunden. Halte den Zigbee-Stick fern von USB-3-Anschlüssen und USB-3-Datenträgern (ihr Rauschen überdeckt den 2,4-GHz-Funk): an einen USB-2-Anschluss, am besten mit Verlängerungskabel. Das Protokoll des Players zeigt beim Suchen „devices may join“.
- prmp kennt Lampen, Steckdosen und Fernbedienungen, die dem Zigbee-Standard folgen (Licht, Ein/Aus, Helligkeit, Farbe); andere Geräte funktionieren eventuell nur teilweise.

Die Suche erfordert die [Rolle](pairing) **Administrator**.
