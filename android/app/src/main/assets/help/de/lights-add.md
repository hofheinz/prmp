# Lampen und Fernbedienungen hinzufügen

Neue Geräte können dem Zigbee-Netz nur beitreten, während der Player sucht. **+** → **Gerät** im Reiter [Licht](lights) führt dich in drei Schritten durch das Koppeln:

- Unter **1 · Was möchtest du hinzufügen?** wählst du eine Lampe, eine Fernbedienung (oder einen Dimmer) oder etwas anderes, etwa eine Steckdose oder einen Sensor.
- Unter **2 · Vorbereiten und suchen** tippst du auf **Suchen**. Drei Minuten lang dürfen dann neue Geräte beitreten, höchstens bis du die Ansicht verlässt. Versetze das Gerät in dieser Zeit in den Kopplungsmodus (siehe unten).
- Unter **3 · Benennen und Raum wählen** gibst du dem Gerät einen Namen, sobald es beigetreten ist, und ordnest es einem [Raum](lights-rooms) zu. Der Name wird gespeichert, wenn du die Ansicht verlässt.

## Kopplungsmodus
- **IKEA-Lampen**: Schalte die Lampe sechsmal hintereinander aus und wieder ein. Lass sie dabei jedes Mal etwa eine Sekunde lang an. Sie blinkt und tritt bei.
- **Philips-Hue-Lampen**: Lampen, die noch nie gekoppelt waren, treten sofort bei. Lampen, die mit einer Hue Bridge gekoppelt waren, musst du zuerst zurücksetzen. Das geht mit einem Hue-Dimmschalter: Halte nahe an der Lampe Ein und Aus gleichzeitig gedrückt. Alternativ entfernst du die Lampe in der Hue-App.
- **IKEA-Fernbedienungen** (runde Fernbedienung, STYRBAR, RODRET): Halte die Fernbedienung nahe an den Stick und drücke viermal die Kopplungstaste. Je nach Modell hältst du die Taste stattdessen zehn Sekunden lang gedrückt.
- **Andere Geräte**: Siehe die Anleitung des Geräts. Oft hältst du eine Taste fünf Sekunden lang gedrückt.

## Wenn das Koppeln nicht gelingt
- Bring das Gerät näher an den Player. Das erste Koppeln gelingt am besten im Abstand von höchstens einem Meter, bei Fernbedienungen von etwa 10 cm.
- Der Beitritt kann bis zu einer Minute dauern. Geschieht nichts, setze das Gerät erneut zurück und tippe auf **Erneut suchen**.
- „Der Beitritt ist fehlgeschlagen“ bedeutet: Das Gerät hat den Beitritt begonnen, aber nicht abgeschlossen. Setze es zurück und versuche es nahe am Player erneut.
- Eine Lampe, die weiter pulsiert, hat das Netz nie gefunden. Halte den Zigbee-Stick von USB-3-Anschlüssen und USB-3-Datenträgern fern, denn ihr Rauschen überdeckt den Funk bei 2,4 GHz. Stecke den Stick an einen USB-2-Anschluss, am besten mit einem Verlängerungskabel. Während der Suche zeigt das Protokoll des Players „devices may join“.
- prmp kennt Lampen, Steckdosen und Fernbedienungen, die dem Zigbee-Standard folgen (Licht, Ein/Aus, Helligkeit, Farbe). Andere Geräte funktionieren eventuell nur teilweise.

Die Suche erfordert die [Rolle](pairing) **Administrator**.
