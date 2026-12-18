# Licht

prmp steuert Zigbee-Lampen, -Fernbedienungen und -Steckdosen über einen Zigbee-USB-Stick am Player (ConBee II oder III; alternativ ein vorhandenes Zigbee2MQTT). Nichts wird ins Internet gesendet, und es sind weder ein Gateway noch eine Hersteller-App nötig.

## Der Reiter Licht
- Jeder **Raum** ist eine Karte: Der Schalter schaltet den ganzen Raum ein oder aus, der Regler dimmt ihn, und ein Tippen auf die Karte öffnet ihn mit seinen Lampen und [Szenen](lights-rooms).
- Darunter stehen die Szenen des Raums und die [Atmosphären](lights-atmospheres), die du für die Übersicht gewählt hast: Ein Tippen ruft eine Szene ab oder startet eine Atmosphäre; ein Tippen auf die laufende Atmosphäre beendet sie.
- Lampen, die in keinem Raum sind, stehen unter den Räumen.
- **Gerät hinzufügen** führt dich durch das [Koppeln von Lampen und Fernbedienungen](lights-add).
- Das Menü führt zu den [Gruppen](lights-groups), zu den Paletten für [Atmosphären](lights-atmospheres) und zum [Licht zur Musik](lights-music).

## Erste Schritte
- [Füge](lights-add) deine Lampen hinzu und gib jeder einen eindeutigen Namen („Sofa“, „Regal“).
- Lege für jedes echte Zimmer einen [Raum](lights-rooms) an und wähle seine Lampen.
- Füge eine [Fernbedienung](lights-remotes) hinzu und ordne sie dem Raum zu.
- Stelle die Lampen nach Wunsch ein und speichere das Ergebnis als Szene.

Alles, was du einrichtest (Räume, Gruppen, Szenen, Fernbedienungen), wird auf dem Player gespeichert, sodass alle gekoppelten Geräte es sehen. Geräte hinzufügen, umbenennen und entfernen sowie Räume bearbeiten erfordert die [Rolle](pairing) **Administrator**; Lampen schalten und Szenen abrufen geht mit jedem gekoppelten Gerät.

Erscheint die Meldung „Das Zigbee-Netz ist nicht erreichbar“, ist der Stick nicht eingesteckt oder wurde an einen anderen Anschluss umgesteckt (starte den Player dann neu), oder bei Zigbee2MQTT läuft Mosquitto nicht; siehe Installationsanleitung.

## Widget auf dem Startbildschirm
Lege das Widget **prmp-Licht** auf deinen Startbildschirm (lange auf den Startbildschirm tippen → Widgets → prmp) und wähle seine Tasten in der Reihenfolge, die du magst (die Pfeile verschieben sie):
- **Lampen, Räume und Gruppen**: Ein Tipp schaltet sie an oder aus; leuchtende Tasten sind bernsteinfarben.
- **Szenen** eines Raums oder einer Gruppe: Ein Tipp ruft die Szene ab; die zuletzt abgerufene ist bernsteinfarben. **Nächste Szene** schaltet durch die Szenen, wie die Pfeiltasten einer Fernbedienung.
- **Atmosphären** eines Raums: Ein Tipp startet die [Atmosphäre](lights-atmospheres) (bernsteinfarben, solange sie läuft), ein weiterer beendet sie.

Um die Tasten zu ändern, tippe auf den Rand des Widgets oder halte es auf den meisten Telefonen gedrückt und wähle seine Einstellungen; das Kreuz entfernt eine Taste. Tasten, deren Licht, Raum oder Szene es auf dem Player nicht mehr gibt, fallen dort weg, und umbenannte zeigen ihren neuen Namen. Das Widget braucht, wie die App, Verbindung zum Player. Es zeigt die Zustände, wie der Player sie zuletzt gemeldet hat: sofort bei Änderungen in der App oder mit einer Fernbedienung, nach einem Tippen aufs Widget, beim Entsperren des Telefons, wenn sich das Telefon mit einem Netz verbindet (wenn du nach Hause kommst), und sonst mindestens jede halbe Stunde. Unterwegs sind seine Tasten grau, da es den Player nicht erreicht.
