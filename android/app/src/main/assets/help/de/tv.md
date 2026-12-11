# Fernsehen

Der Reiter Fernsehen. Der Player kann Fernsehsender live auf dem Fernseher zeigen: die Sender, die dein Anbieter über dein Heimnetz schickt (IPTV), zum Beispiel als Multicast. Die Sender laufen wie Filme, mit denselben Bild- und Toneinstellungen.

## Einrichten
Das Fernsehen wird in der Konfiguration des Players eingeschaltet (**[live_tv] enabled = true**). Dann importiert ein Administrator-Gerät die Senderliste: Tippe auf **Sender** (den Stift oben) und gib entweder die Adresse der Senderliste deines Anbieters (eine M3U-Playlist) ein und tippe auf **Herunterladen**, oder wähle eine Playlist-Datei. Dieses Gerät lädt die Liste herunter und gibt sie weiter; der Player selbst braucht also keinen Internetzugang. Auf dem Player tut **prmpctl live-tv import** *Datei* dasselbe.

Ein erneuter Import aktualisiert die Liste: Sender, die noch darin sind, behalten ihre Einstellungen.

## Sender auswählen
Unter **Sender** blendet ein Schalter neben jedem Sender diesen ein oder aus. Ausgeblendete Sender fehlen in der Liste und beim Umschalten, und die übrigen werden ohne sie nummeriert.

## Fernsehen
Tippe auf einen Sender, um ihn auf dem Fernseher zu zeigen. Die Seite [Wiedergabe](now-playing) zeigt dann den Sender; die Sprungtasten schalten zum nächsten oder vorherigen Sender. Bei langen Listen helfen die Suche und die Gruppen-Schaltflächen oben.

Mit der Fernbedienung des Fernsehers (HDMI-CEC, siehe [Einstellungen](settings)):
- **CH+** und **CH−**, oder die Pfeile **nach oben** und **nach unten**, während das Fernsehen läuft, schalten um; **CH+/CH−** starten das Fernsehen auch mit dem zuletzt gesehenen Sender (während das [Radio](radio) läuft, wechseln sie stattdessen den Radiosender).
- Die **Zifferntasten** wählen einen Sender über seine Nummer (nach der letzten Ziffer kurz warten).
- **Wiedergabe**, **Pause** und **Stopp** funktionieren wie bei Filmen.

Nicht jeder Fernseher gibt die Sender- und Zifferntasten an den Player weiter; die Pfeile funktionieren meist.

## Programm
Der Player holt das Programm selbst, von einer Adresse, die unter [Einstellungen](settings) → Online → **TV-Programm** festgelegt ist (von einem Administrator-Gerät; andere Geräte sehen die Einstellung und das letzte Ergebnis). **Programm jetzt aktualisieren** holt es sofort; ist **Automatisch aktualisieren** eingeschaltet, holt der Player es wieder, sobald es älter als der gewählte Abstand ist (alle 12 Stunden, wenn du nichts änderst). Sonst lädt der Player von sich aus nichts herunter. Die vorgeschlagene Adresse umfasst Schweizer Sender; jede XMLTV-Adresse (.xml oder .xml.gz) funktioniert. Sender werden über die tvg-id der Senderliste oder über ihren Namen zugeordnet. Auf dem Player zeigt und ändert **prmpctl live-tv guide** dasselbe.

Mit Programm zeigt die Senderliste, was gerade läuft (mit Fortschrittsbalken) und was danach kommt; die Kalender-Schaltfläche neben einem Sender öffnet sein Programm nach Tagen: Tippe auf eine Sendung für ihre Beschreibung oder auf **Ansehen**, um zum Sender zu wechseln. [Wiedergabe](now-playing) zeigt die laufende Sendung mit Beschreibung und was folgt, und der Fernseher blendet beim Umschalten Sender und Sendung ein.

## Aufnehmen
Ist das Aufnehmen auf dem Player eingerichtet, hat das Programm neben jeder Sendung eine Aufnahmetaste und „Läuft gerade“ eine für die laufende Sendung; siehe [Aufnahmen](recordings).

## Kein Bild?
Zeigt ein Sender „kein Signal“, erreicht der Stream den Player nicht. Multicast-Sender brauchen einen Router, der sie ins Netz des Players weiterleitet. Sender, die über HTTP kommen, brauchen ihren Port in **[live_tv] tcp_ports** in der Konfiguration. Siehe auch [Fehlerbehebung](troubleshooting).
