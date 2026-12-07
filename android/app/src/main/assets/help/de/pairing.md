# Geräte koppeln und Rollen

Nur gekoppelte Geräte können den Player verwenden. Um ein neues Telefon oder Tablet zu koppeln, führen Sie auf dem Player aus:

**prmpctl pair**

und scannen Sie den angezeigten QR-Code mit dem neuen Gerät (oder geben Sie Adresse, Port und Code von Hand ein). Der in der App angezeigte Fingerabdruck muss mit dem übereinstimmen, den prmpctl ausgibt: So stellen Sie sicher, dass Sie mit Ihrem eigenen Player verbunden sind.

## Rollen
- **Administrator**: alles, auch Geräte entfernen, die Bibliothek ändern und das [Licht](lights) einrichten (Geräte hinzufügen, Räume, Gruppen).
- **Steuerung**: Musik und Videos abspielen, Warteschlange und Playlists ändern, Lampen schalten und Szenen abrufen.

Rollen und Geräte sind in den [Einstellungen](settings) aufgeführt. Ein verlorenes Gerät kann dort ein Administrator entfernen oder auf dem Player mit prmpctl.
