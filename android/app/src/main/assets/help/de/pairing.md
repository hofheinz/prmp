# Geräte koppeln und Rollen

Nur gekoppelte Geräte können den Player verwenden. Um ein neues Telefon oder Tablet zu koppeln, führe auf dem Player aus:

**prmpctl pair**

und scanne den angezeigten QR-Code mit dem neuen Gerät (oder gib Adresse, Port und Code von Hand ein). Der in der App angezeigte Fingerabdruck muss mit dem übereinstimmen, den prmpctl ausgibt: So stellst du sicher, dass du mit deinem eigenen Player verbunden sind.

## Rollen
- **Administrator**: alles, auch Geräte entfernen, die Bibliothek ändern und das [Licht](lights) einrichten (Geräte hinzufügen, Räume, Gruppen).
- **Steuerung**: Musik, Radio, Filme und Fernsehen abspielen, Warteschlange und Playlists ändern, Lampen schalten und Szenen abrufen.

Das zuerst gekoppelte Gerät wird Administrator, alle weiteren erhalten die Rolle Steuerung. Um die Rolle beim Koppeln festzulegen, führe **prmpctl pair --role admin** (oder **--role control**) aus.

Rollen und Geräte sind in den [Einstellungen](settings) aufgeführt. Als Administrator kannst du dort auf ein Gerät tippen, um seine Rolle zu ändern; der letzte Administrator kann seine Rolle so nicht abgeben. Auf dem Player ändert **prmpctl role** *ID* **admin** (oder **control**) die Rolle jedes Geräts; **prmpctl devices** zeigt die IDs. Ein verlorenes Gerät kann ein Administrator in den Einstellungen entfernen oder du auf dem Player mit **prmpctl revoke** *ID*.
