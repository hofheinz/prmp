# Fernsehen

Der zweite Teil des Reiters Video (ohne Videobibliothek der ganze Reiter). Der Player kann Fernsehsender live auf dem Fernseher zeigen: die Sender, die Ihr Anbieter über Ihr Heimnetz schickt (IPTV), zum Beispiel als Multicast. Die Sender laufen wie Filme, mit denselben Bild- und Toneinstellungen.

## Einrichten
Das Fernsehen wird in der Konfiguration des Players eingeschaltet (**[live_tv] enabled = true**). Dann importiert ein Administrator-Gerät die Senderliste: Tippen Sie auf **Sender** (den Stift oben) und geben Sie entweder die Adresse der Senderliste Ihres Anbieters (eine M3U-Playlist) ein und tippen auf **Herunterladen**, oder wählen Sie eine Playlist-Datei. Dieses Gerät lädt die Liste herunter und gibt sie weiter; der Player selbst braucht also keinen Internetzugang. Auf dem Player tut **prmpctl tv import** *Datei* dasselbe.

Ein erneuter Import aktualisiert die Liste: Sender, die noch darin sind, behalten ihre Einstellungen.

## Sender auswählen
Unter **Sender** blendet ein Schalter neben jedem Sender diesen ein oder aus. Ausgeblendete Sender fehlen in der Liste und beim Umschalten, und die übrigen werden ohne sie nummeriert.

## Fernsehen
Tippen Sie auf einen Sender, um ihn auf dem Fernseher zu zeigen. Die Seite [Wiedergabe](now-playing) zeigt dann den Sender; die Sprungtasten schalten zum nächsten oder vorherigen Sender. Bei langen Listen helfen die Suche und die Gruppen-Schaltflächen oben.

Mit der Fernbedienung des Fernsehers (HDMI-CEC, siehe [Einstellungen](settings)):
- **CH+** und **CH−**, oder die Pfeile **nach oben** und **nach unten**, während das Fernsehen läuft, schalten um; **CH+/CH−** starten das Fernsehen auch mit dem zuletzt gesehenen Sender.
- Die **Zifferntasten** wählen einen Sender über seine Nummer (nach der letzten Ziffer kurz warten).
- **Wiedergabe**, **Pause** und **Stopp** funktionieren wie bei Filmen.

Nicht jeder Fernseher gibt die Sender- und Zifferntasten an den Player weiter; die Pfeile funktionieren meist.

## Kein Bild?
Zeigt ein Sender „kein Signal“, erreicht der Stream den Player nicht. Multicast-Sender brauchen einen Router, der sie ins Netz des Players weiterleitet. Sender, die über HTTP kommen, brauchen ihren Port in **[tv] tcp_ports** in der Konfiguration. Siehe auch [Fehlerbehebung](troubleshooting).
