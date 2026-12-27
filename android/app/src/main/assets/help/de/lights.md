# Licht

prmp steuert Zigbee-Lampen, -Fernbedienungen und -Steckdosen über einen Zigbee-USB-Stick am Player (ConBee II oder III). Alternativ nutzt prmp ein vorhandenes Zigbee2MQTT. Nichts wird ins Internet gesendet. Du brauchst weder ein Gateway noch eine Hersteller-App.

## Der Reiter Licht
- Jeder **Raum** ist eine Karte. Der Schalter schaltet den ganzen Raum ein oder aus, der Regler dimmt ihn. Ein Tippen auf die Karte öffnet den Raum mit seinen Lampen und [Szenen](lights-rooms).
- Auf der Karte stehen auch die Szenen des Raums und die [Atmosphären](lights-atmospheres), die du für diesen Reiter gewählt hast. Ein Tippen ruft eine Szene ab oder startet eine Atmosphäre. Die zuletzt abgerufene Szene und die laufende Atmosphäre haben einen Haken. Ein Tippen auf die laufende Atmosphäre beendet sie.
- Lampen, die zu keinem Raum gehören, stehen unter den Räumen.
- Die Schaltfläche mit der Farbpalette neben einer Lampe wählt ihre Farbe oder einen Weißton.
- **+** fügt ein Gerät (siehe [Lampen und Fernbedienungen hinzufügen](lights-add)) oder einen [Raum](lights-rooms) hinzu.
- Das Menü führt zum [Licht zur Musik](lights-music), zu den Paletten der [Atmosphären](lights-atmospheres), zu den [Routinen](lights-routines) (etwa einem Lichtwecker) und zu den [Gruppen](lights-groups).

## Erste Schritte
- Füge deine Lampen hinzu (siehe [Lampen und Fernbedienungen hinzufügen](lights-add)). Gib jeder Lampe einen eindeutigen Namen, z. B. „Sofa“ oder „Regal“.
- Lege für jedes echte Zimmer einen [Raum](lights-rooms) an und wähle seine Lampen.
- Füge eine [Fernbedienung](lights-remotes) hinzu und ordne sie dem Raum zu.
- Stelle die Lampen nach Wunsch ein und speichere das Ergebnis als Szene.

Alles, was du einrichtest (Räume, Gruppen, Szenen, Fernbedienungen), wird auf dem Player gespeichert. So sehen es alle gekoppelten Geräte. Geräte hinzufügen, umbenennen und entfernen sowie Räume bearbeiten erfordert die [Rolle](pairing) **Administrator**. Lampen schalten und Szenen abrufen kann jedes gekoppelte Gerät.

Meldet die App, dass das Zigbee-Netz nicht erreichbar ist, hilft [Wenn das Zigbee-Netz nicht erreichbar ist](lights-stick).

## Widget auf dem Startbildschirm
Lege das Widget **prmp-Licht** auf deinen Startbildschirm. Halte dazu eine freie Stelle des Startbildschirms gedrückt und wähle Widgets → prmp. Wähle dann die Schaltflächen des Widgets. Die gewählten stehen oben. Ziehe sie an ihrem Griff in die gewünschte Reihenfolge. Eine Schaltfläche, die an ist, ist bernsteinfarben und hat einen Haken (✓).
- **Lampen, Räume und Gruppen**: Ein Tippen schaltet sie ein oder aus.
- **Szenen** eines Raums oder einer Gruppe: Ein Tippen ruft die Szene ab. Die zuletzt abgerufene hat den Haken. **Nächste Szene** schaltet durch die Szenen, wie die Pfeiltasten einer Fernbedienung.
- **Atmosphären** eines Raums: Ein Tippen startet die [Atmosphäre](lights-atmospheres), ein weiteres beendet sie.
- **Routinen**: Ein Tippen startet die [Routine](lights-routines) jetzt, ein weiteres beendet sie.

Um die Schaltflächen zu ändern, tippe auf den Rand des Widgets. Auf den meisten Geräten kannst du das Widget auch gedrückt halten und seine Einstellungen wählen. **Entfernen** im Menü einer Schaltfläche nimmt sie vom Widget. Schaltflächen für Lampen, Räume oder Szenen, die es auf dem Player nicht mehr gibt, verschwinden aus dem Widget. Umbenannte zeigen ihren neuen Namen.

Sind mehrere Player gekoppelt, bleibt das Widget beim Player, den die App beim Einrichten bediente, auch wenn sie später einen anderen bedient. Das Widget braucht wie die App eine Verbindung zum Player. Es zeigt die Zustände so, wie der Player sie zuletzt gemeldet hat. Diese Angaben werden aktualisiert:
- sofort bei Änderungen in der App oder mit einer Fernbedienung,
- nach einem Tippen auf das Widget,
- wenn du dieses Gerät entsperrst,
- wenn sich dieses Gerät mit einem Netz verbindet, etwa wenn du nach Hause kommst,
- sonst mindestens jede halbe Stunde.

Unterwegs sind die Schaltflächen grau, weil das Widget den Player nicht erreicht.
