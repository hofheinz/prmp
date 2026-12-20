# Licht

prmp steuert Zigbee-Lampen, -Fernbedienungen und -Steckdosen über einen Zigbee-USB-Stick am Player (ConBee II oder III). Alternativ nutzt prmp ein vorhandenes Zigbee2MQTT. Nichts wird ins Internet gesendet. Du brauchst weder ein Gateway noch eine Hersteller-App.

## Der Reiter Licht
- Jeder **Raum** ist eine Karte. Der Schalter schaltet den ganzen Raum ein oder aus, der Regler dimmt ihn. Ein Tippen auf die Karte öffnet den Raum mit seinen Lampen und [Szenen](lights-rooms).
- Auf der Karte stehen auch die Szenen des Raums und die [Atmosphären](lights-atmospheres), die du für die Übersicht gewählt hast. Ein Tippen ruft eine Szene ab oder startet eine Atmosphäre. Ein Tippen auf die laufende Atmosphäre beendet sie.
- Lampen, die zu keinem Raum gehören, stehen unter den Räumen.
- **Gerät hinzufügen** führt dich Schritt für Schritt durch das Koppeln (siehe [Lampen und Fernbedienungen hinzufügen](lights-add)).
- Das Menü führt zu den [Gruppen](lights-groups), zu den Paletten der [Atmosphären](lights-atmospheres), zu den [Routinen](lights-routines) (etwa einem Lichtwecker) und zum [Licht zur Musik](lights-music).

## Erste Schritte
- Füge deine Lampen hinzu (siehe [Lampen und Fernbedienungen hinzufügen](lights-add)). Gib jeder Lampe einen eindeutigen Namen, z. B. „Sofa“ oder „Regal“.
- Lege für jedes echte Zimmer einen [Raum](lights-rooms) an und wähle seine Lampen.
- Füge eine [Fernbedienung](lights-remotes) hinzu und ordne sie dem Raum zu.
- Stelle die Lampen nach Wunsch ein und speichere das Ergebnis als Szene.

Alles, was du einrichtest (Räume, Gruppen, Szenen, Fernbedienungen), wird auf dem Player gespeichert. So sehen es alle gekoppelten Geräte. Geräte hinzufügen, umbenennen und entfernen sowie Räume bearbeiten erfordert die [Rolle](pairing) **Administrator**. Lampen schalten und Szenen abrufen kann jedes gekoppelte Gerät.

Erscheint die Meldung „Das Zigbee-Netz ist nicht erreichbar“, hat das eine dieser Ursachen:
- Der Stick ist nicht eingesteckt.
- Der Stick wurde an einen anderen Anschluss umgesteckt. Starte den Player dann neu.
- Bei Zigbee2MQTT läuft Mosquitto nicht.

Siehe dazu auch die Installationsanleitung des Players.

## Widget auf dem Startbildschirm
Lege das Widget **prmp-Licht** auf deinen Startbildschirm. Halte dazu eine freie Stelle des Startbildschirms gedrückt und wähle Widgets → prmp. Wähle dann die Schaltflächen des Widgets und ihre Reihenfolge. Die Pfeile verschieben eine Schaltfläche.
- **Lampen, Räume und Gruppen**: Ein Tippen schaltet sie ein oder aus. Die Schaltflächen eingeschalteter Lampen, Räume und Gruppen sind bernsteinfarben.
- **Szenen** eines Raums oder einer Gruppe: Ein Tippen ruft die Szene ab. Die zuletzt abgerufene Szene ist bernsteinfarben. **Nächste Szene** schaltet durch die Szenen, wie die Pfeiltasten einer Fernbedienung.
- **Atmosphären** eines Raums: Ein Tippen startet die [Atmosphäre](lights-atmospheres), ein weiteres beendet sie. Solange sie läuft, ist die Schaltfläche bernsteinfarben.
- **Routinen**: Ein Tippen startet die [Routine](lights-routines) jetzt, ein weiteres beendet sie. Solange sie läuft, ist die Schaltfläche bernsteinfarben.

Um die Schaltflächen zu ändern, tippe auf den Rand des Widgets. Auf den meisten Geräten kannst du das Widget auch gedrückt halten und seine Einstellungen wählen. Das Kreuz entfernt eine Schaltfläche. Schaltflächen für Lampen, Räume oder Szenen, die es auf dem Player nicht mehr gibt, verschwinden aus dem Widget. Umbenannte zeigen ihren neuen Namen.

Sind mehrere Player gekoppelt, bleibt das Widget beim Player, den die App beim Einrichten bediente, auch wenn sie später einen anderen bedient. Das Widget braucht wie die App eine Verbindung zum Player. Es zeigt die Zustände so, wie der Player sie zuletzt gemeldet hat. Diese Angaben werden aktualisiert:
- sofort bei Änderungen in der App oder mit einer Fernbedienung,
- nach einem Tippen auf das Widget,
- wenn du dieses Gerät entsperrst,
- wenn sich dieses Gerät mit einem Netz verbindet, etwa wenn du nach Hause kommst,
- sonst mindestens jede halbe Stunde.

Unterwegs sind die Schaltflächen grau, weil das Widget den Player nicht erreicht.
