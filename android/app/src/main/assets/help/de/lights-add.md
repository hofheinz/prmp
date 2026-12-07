# Lampen und Fernbedienungen hinzufügen

Neue Geräte dürfen dem Zigbee-Netz nur beitreten, während der Player sucht. Die Anleitung hat drei Schritte:

- **Was**: eine Lampe, eine Fernbedienung oder etwas anderes.
- **Vorbereiten und suchen**: Tippen Sie auf **Suchen**; drei Minuten lang dürfen neue Geräte beitreten. Versetzen Sie dann das Gerät in den Kopplungsmodus.
- **Name und Raum**: Sobald das Gerät beigetreten ist, geben Sie ihm einen Namen und ordnen Sie es einem [Raum](lights-rooms) zu.

## Kopplungsmodus
- **IKEA-Lampen**: Schalten Sie die Lampe sechsmal hintereinander aus und ein (jeweils etwa eine Sekunde an). Sie blinkt und tritt bei.
- **Philips-Hue-Lampen**: Nie gekoppelte Lampen treten sofort bei. Mit einer Hue Bridge gekoppelte Lampen müssen zuerst zurückgesetzt werden, etwa mit einem Hue-Dimmschalter (Ein und Aus nahe der Lampe gleichzeitig gedrückt halten) oder indem Sie sie in der Hue-App entfernen.
- **IKEA-Fernbedienungen** (runde Fernbedienung, STYRBAR, RODRET): Halten Sie sie nahe an den Stick und drücken Sie viermal die Kopplungstaste (oder halten Sie sie je nach Modell zehn Sekunden gedrückt).
- **Andere**: siehe Anleitung des Geräts; oft eine Taste fünf Sekunden lang gedrückt halten.

## Wenn es nicht klappt
- Bringen Sie das Gerät näher an den Player; das erste Koppeln gelingt am besten innerhalb eines Meters (Fernbedienungen: etwa 10 cm).
- Der Beitritt kann bis zu einer Minute dauern. Geschieht nichts, setzen Sie das Gerät erneut zurück und tippen Sie auf **Erneut suchen**.
- „Der Beitritt ist fehlgeschlagen“ bedeutet, dass das Gerät begonnen, aber nicht abgeschlossen hat: Setzen Sie es zurück und versuchen Sie es nahe am Player erneut.
- prmp kennt Lampen, Steckdosen und Fernbedienungen, die dem Zigbee-Standard folgen (Licht, Ein/Aus, Helligkeit, Farbe); andere Geräte funktionieren eventuell nur teilweise.

Die Suche erfordert die [Rolle](pairing) **Administrator**.
