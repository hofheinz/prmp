# Geräte koppeln und Rollen

Nur gekoppelte Geräte können den Player verwenden. Um ein neues Smartphone oder Tablet zu koppeln, führe auf dem Player diesen Befehl aus:

**prmpctl pair**

Tippe dann auf dem neuen Gerät in prmp auf **QR-Code scannen** und scanne den QR-Code, den prmpctl anzeigt. Der QR-Code enthält auch den Fingerabdruck des Players. So stellst du sicher, dass du mit deinem eigenen Player verbunden bist. Wurde der Code mit einer anderen App geöffnet, etwa mit der Kamera, fragt prmp vor dem Koppeln nach.

Oder gib Adresse, Port und Code selbst ein (**Code von Hand eingeben**). Die App zeigt dann den Fingerabdruck des Players: Kopple nur, wenn er mit dem übereinstimmt, den prmpctl ausgibt.

## Rollen
- **Administrator**: alles, auch Geräte entfernen, die Bibliothek ändern und das [Licht](lights) einrichten (Geräte hinzufügen, Räume, Gruppen).
- **Steuerung**: Musik, Radio, Filme und Fernsehen abspielen, Warteschlange und Playlists ändern, Lampen schalten und Szenen abrufen.

Das zuerst gekoppelte Gerät wird Administrator. Alle weiteren Geräte erhalten die Rolle Steuerung. Um die Rolle beim Koppeln festzulegen, führe **prmpctl pair --role admin** (oder **--role control**) aus.

Die Rolle dieses Geräts steht in den [Einstellungen](settings) unter Player. Administratoren sehen dort unter **Gekoppelte Geräte** alle Geräte. Tippe auf ein Gerät, um seine Rolle zu ändern. Der letzte Administrator kann seine Rolle so nicht abgeben. Auf dem Player ändert **prmpctl role ID admin** (oder **control**) die Rolle jedes Geräts. **prmpctl devices** zeigt die IDs.

Ein verlorenes Gerät kann ein Administrator in den Einstellungen unter **Gekoppelte Geräte** entfernen. Auf dem Player geht das mit **prmpctl revoke ID**.
