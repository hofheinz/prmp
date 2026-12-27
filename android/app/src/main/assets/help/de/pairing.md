# Geräte koppeln und Rollen

Nur gekoppelte Geräte können den Player verwenden. Um ein neues Smartphone oder Tablet zu koppeln, führe auf dem Player diesen Befehl aus:

**doas prmpctl pair**

(Läuft das Programm des Players unter einem eigenen Benutzer, führt dieser den Befehl ohne **doas** aus.)

Öffne dann auf dem neuen Gerät prmp, tippe auf **QR-Code scannen** und scanne den QR-Code, den der Befehl anzeigt. Der QR-Code enthält auch den Fingerabdruck des Players. So stellst du sicher, dass du mit deinem eigenen Player verbunden bist. Wurde der Code mit einer anderen App geöffnet, etwa mit der Kamera, fragt prmp vor dem Koppeln nach.

Oder gib Adresse, Port und Code selbst ein (**Code von Hand eingeben**). Die App zeigt dann den Fingerabdruck des Players: Kopple nur, wenn er mit dem übereinstimmt, den der Befehl anzeigt.

## Rollen
- **Administrator**: alles, auch Geräte entfernen, die Bibliothek ändern und das [Licht](lights) (Geräte hinzufügen, Räume, Gruppen) und die [Infoseiten](info-pages) einrichten.
- **Steuerung**: Musik, Radio, Filme, Fernsehen, Aufnahmen, Online-Videos und Webseiten abspielen, Warteschlange, Playlists und Favoriten ändern, Lampen schalten und Szenen abrufen.

Das zuerst gekoppelte Gerät wird Administrator. Alle weiteren Geräte erhalten die Rolle Steuerung. Um die Rolle beim Koppeln festzulegen, führe **doas prmpctl pair --role admin** (oder **--role control**) aus.

Die Rolle dieses Geräts auf dem bedienten Player steht unter [Einstellungen](settings) → Player. Administratoren sehen dort unter **Gekoppelte Geräte** alle Geräte. Tippe auf ein Gerät, um seine Rolle zu ändern. Der letzte Administrator kann seine Rolle so nicht abgeben. Auf dem Player ändert **doas prmpctl devices role ID admin** (oder **control**) die Rolle jedes Geräts. **doas prmpctl devices** zeigt die IDs.

Ein verlorenes Gerät kann ein Administrator in den Einstellungen unter **Gekoppelte Geräte** entfernen. Auf dem Player geht das mit **doas prmpctl devices remove ID**.

## Mehrere Player
Ein Gerät kann mit mehreren Playern gekoppelt sein, etwa mit einem im Wohnzimmer und einem im Schlafzimmer. Führe **doas prmpctl pair** auf dem weiteren Player aus. Tippe dann unter [Einstellungen](settings) → Player auf **Mit einem weiteren Player koppeln** und scanne seinen QR-Code.

Die App bedient jeweils einen Player. Um zu wechseln, tippe in den Einstellungen unter Player auf einen anderen. Jeder Player hat seine eigene Rolle für dieses Gerät, seine Bibliothek, Playlists, sein Licht und seine Einstellungen. Einstellungen mit dem Hinweis „Nur für dieses Gerät“ gelten für alle Player. Den Wiedergabeverlauf der [intelligenten Zufallswiedergabe](smart-shuffle) teilen sich alle Player. Ein [Licht-Widget](lights) bleibt beim Player, für den es eingerichtet wurde.
