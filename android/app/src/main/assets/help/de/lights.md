# Licht

prmp steuert Zigbee-Lampen, -Fernbedienungen und -Steckdosen über einen Zigbee-USB-Stick am Player (ConBee II oder III; alternativ ein vorhandenes Zigbee2MQTT). Nichts wird ins Internet gesendet, und es sind weder ein Gateway noch eine Hersteller-App nötig.

## Der Reiter Licht
- Jeder **Raum** ist eine Karte: Der Schalter schaltet den ganzen Raum ein oder aus, der Regler dimmt ihn, und ein Tippen auf die Karte öffnet ihn mit seinen Lampen und [Szenen](lights-rooms).
- Lampen, die in keinem Raum sind, stehen unter den Räumen.
- **Gerät hinzufügen** führt Sie durch das [Koppeln von Lampen und Fernbedienungen](lights-add).
- Das Menü führt zu den [Gruppen](lights-groups) und zum [Licht zur Musik](lights-music).

## Erste Schritte
- [Fügen Sie](lights-add) Ihre Lampen hinzu und geben Sie jeder einen eindeutigen Namen („Sofa“, „Regal“).
- Legen Sie für jedes echte Zimmer einen [Raum](lights-rooms) an und wählen Sie seine Lampen.
- Fügen Sie eine [Fernbedienung](lights-remotes) hinzu und ordnen Sie sie dem Raum zu.
- Stellen Sie die Lampen nach Wunsch ein und speichern Sie das Ergebnis als Szene.

Alles, was Sie einrichten (Räume, Gruppen, Szenen, Fernbedienungen), wird auf dem Player gespeichert, sodass alle gekoppelten Geräte es sehen. Geräte hinzufügen, umbenennen und entfernen sowie Räume bearbeiten erfordert die [Rolle](pairing) **Administrator**; Lampen schalten und Szenen abrufen geht mit jedem gekoppelten Gerät.

Erscheint die Meldung „Das Zigbee-Netz ist nicht erreichbar“, ist der Stick nicht eingesteckt oder wurde an einen anderen Anschluss umgesteckt (starten Sie den Player dann neu), oder bei Zigbee2MQTT läuft Mosquitto nicht; siehe Installationsanleitung.
