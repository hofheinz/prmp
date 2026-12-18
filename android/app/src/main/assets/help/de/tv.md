# Fernsehen

Der Reiter Fernsehen. Der Player kann Fernsehsender live auf dem Fernseher zeigen: die Sender, die dein Anbieter über dein Heimnetz schickt (IPTV), die Kabelsender einer FRITZ!Box Cable oder die Internet-Streams der Sender selbst, alle in einer Senderliste. Die Sender laufen wie Filme, mit denselben Bild- und Toneinstellungen.

## Einrichten
Das Fernsehen wird in der Konfiguration des Players eingeschaltet (**[live_tv] enabled = true**). Dann füllt ein Administrator-Gerät die Senderliste: Tippe auf **Sender** (den Stift oben) und gib entweder die Adresse einer Senderliste (einer M3U-Playlist) ein und tippe auf **Herunterladen**, oder wähle eine Playlist-Datei. Dieses Gerät lädt die Liste herunter und gibt sie weiter; der Player selbst braucht also keinen Internetzugang. Wähle vorher, was damit geschieht:
- **Zur Liste hinzufügen**: Die Sender der Playlist, die noch nicht in der Liste sind, kommen an ihr Ende; die übrigen bleiben, wie sie sind. So enthält eine Liste Sender aus mehreren Quellen.
- **Liste ersetzen**: Die Playlist wird zur Liste. Sender, die schon darin waren, behalten ihre Einstellungen.

Einige Playlists:
- Eine **FRITZ!Box Cable** schickt die Kabelsender, die sie empfängt (die unverschlüsselten): **http://192.168.178.1/dvb/m3u/tvhd.m3u** (HD-Sender), **tvsd.m3u** (SD) und **radio.m3u**. Der Player braucht Port 554 in **[live_tv] tcp_ports**.
- Die **eigenen Streams der öffentlich-rechtlichen Sender** (Das Erste, ZDF, 3sat, arte, phoenix, KiKA, ZDFneo, ZDFinfo, tagesschau24, ARD alpha und die Dritten; meist nur in Deutschland): **https://raw.githubusercontent.com/hofheinz/prmp/main/deploy/channels/de-public.m3u**. Sie brauchen Port 443.

Auf dem Player tut **prmpctl live-tv import** *Datei* (mit **--add** zum Hinzufügen) dasselbe.

## Die Senderliste
Unter **Sender**:
- Der Schalter neben einem Sender blendet ihn ein oder aus. Ausgeblendete Sender fehlen in der Liste und beim Umschalten, und die übrigen werden ohne sie nummeriert.
- Ziehe einen Sender an seinem Griff, um ihn zu verschieben; das Menü schiebt ihn auch ganz nach oben.
- **Sender hinzufügen** fügt einen über seine Stream-Adresse hinzu (rtsp://, https://, udp://…). Tippe auf einen Sender oder auf **Bearbeiten** in seinem Menü, um Name, Adresse, Gruppe, Logo oder ID im Programm zu ändern; **Entfernen** nimmt ihn aus der Liste.

Die Sender sind in der Reihenfolge der Liste nummeriert. Auf dem Player kann **prmpctl live-tv** dasselbe: **add**, **edit**, **move**, **hide**, **show** und **remove**.

## Fernsehen
Tippe auf einen Sender, um ihn auf dem Fernseher zu zeigen. Die Seite [Wiedergabe](now-playing) zeigt dann den Sender; die Sprungtasten schalten zum nächsten oder vorherigen Sender. Bei langen Listen helfen die Suche und die Gruppen-Schaltflächen oben.

Mit der Fernbedienung des Fernsehers (HDMI-CEC, siehe [Einstellungen](settings)):
- **CH+** und **CH−**, oder die Pfeile **nach oben** und **nach unten**, während das Fernsehen läuft, schalten um; **CH+/CH−** starten das Fernsehen auch mit dem zuletzt gesehenen Sender (während das [Radio](radio) läuft, wechseln sie stattdessen den Radiosender).
- Die **Zifferntasten** wählen einen Sender über seine Nummer (nach der letzten Ziffer kurz warten).
- **Wiedergabe**, **Pause** und **Stopp** funktionieren wie bei Filmen (Live-TV anhalten: siehe unten).
- **OK** zeigt das Programm auf dem Fernseher (siehe unten); **Info** zeigt Sender und Sendung noch einmal.

Nicht jeder Fernseher gibt die Sender- und Zifferntasten an den Player weiter; die Pfeile funktionieren meist.

## Live-TV anhalten
**Pause** hält die Sendung an: Der Player behält, was inzwischen gesendet wird, in seinem Speicher, und **Wiedergabe** macht dort weiter, wo du angehalten hast, nun um so viel zeitversetzt (der Fernseher zeigt es, z. B. „3 min zeitversetzt“).
- Der Player behält einige Minuten: wie viele, hängt vom Sender und vom Speicher des Players ab (etwa 10 Minuten eines HD-Senders auf einem Pi mit 4 GB, mehr bei einem Web-Stream). Hältst du länger an, startet **Wiedergabe** den Sender live, und der Fernseher zeigt „Live (zu lange angehalten)“. Schaltest du den Fernseher aus, stoppt das Fernsehen; schaltest du ihn wieder ein, startet der letzte Sender live (siehe Einstellungen, Bedienung).
- Zurück zu live kommst du jederzeit, indem du den Sender noch einmal wählst: in der Liste, über seine Nummer oder mit **OK** im Programm auf dem Fernseher.

## Das Programm auf dem Fernseher
Während ein Sender läuft, zeigt **OK** auf der Fernbedienung die Sender mit dem, was darauf läuft, auf dem Fernseher, wie bei einem Receiver:
- **Hoch** und **Runter** wählen einen Sender, **CH+** und **CH−** eine Seite weiter; **links** und **rechts** zeigen, was jetzt oder danach läuft.
- Unter der Liste stehen Zeit und Beschreibung der gewählten Sendung und was danach kommt.
- **OK** schaltet auf den gewählten Sender; **Zurück** (oder **Exit**) schließt das Programm, ebenso jede andere Taste, und nach einer halben Minute schließt es sich von selbst.
- Die Programm-Taste der Fernbedienung öffnet es auch, wo der Fernseher sie weitergibt (bei Samsung die Senderlisten-Taste), und startet auch das Fernsehen, wenn nichts läuft. Unter [Einstellungen](settings) → Filme & TV → **Tasten der TV-Fernbedienung** kann auch eine Taste *Programm auf dem Fernseher* bekommen.

Seine wenigen Wörter sind deutsch, wenn die bevorzugte Tonsprache in der Konfiguration des Players (**[mpv] audio_languages**) Deutsch ist. Ohne Programm (siehe unten) zeigt es nur die Sender.

## Programm
Der Player holt das Programm selbst, von einer Adresse, die unter [Einstellungen](settings) → Online → **TV-Programm** festgelegt ist (von einem Administrator-Gerät; andere Geräte sehen die Einstellung und das letzte Ergebnis). **Programm jetzt aktualisieren** holt es sofort; ist **Automatisch aktualisieren** eingeschaltet, holt der Player es wieder, sobald es älter als der gewählte Abstand ist (alle 12 Stunden, wenn du nichts änderst). Sonst lädt der Player von sich aus nichts herunter. Die vorgeschlagene Adresse umfasst Schweizer Sender; jede XMLTV-Adresse (.xml oder .xml.gz) funktioniert, für deutsche Sender zum Beispiel eine von epgshare01 (https://epgshare01.online/epgshare01/epg_ripper_DE1.xml.gz). Auf dem Player zeigt und ändert **prmpctl live-tv guide** dasselbe.

Die Sender des Programms werden bei jeder Aktualisierung deinen zugeordnet: über die ID des Senders im Programm (die tvg-id der Playlist), sonst über den Namen, ohne Groß- und Kleinschreibung, Leerzeichen und „HD“ („Das Erste HD“ ist „Das Erste“). Sender, die du hinzufügst, bekommen ihr Programm also bei der nächsten Aktualisierung; ist **Automatisch aktualisieren** eingeschaltet, liest der Player das Programm ein paar Minuten, nachdem du Sender hinzugefügt oder umbenannt hast, neu. Weicht ein Name von dem im Programm ab (eine FRITZ!Box nennt das BR Fernsehen Süd „BR Süd HD“), bearbeite den Sender und tippe auf die Suchtaste neben **ID im Programm**: Sie listet die Sender des Programms auf (nach der ersten Aktualisierung), und der gewählte wird dem Sender ab der nächsten Aktualisierung zugeordnet.

Mit Programm zeigt die Senderliste, was gerade läuft (mit Fortschrittsbalken) und was danach kommt; die Kalender-Schaltfläche neben einem Sender öffnet sein Programm nach Tagen: Tippe auf eine Sendung für ihre Beschreibung oder auf **Ansehen**, um zum Sender zu wechseln. [Wiedergabe](now-playing) zeigt die laufende Sendung mit Beschreibung und was folgt, und der Fernseher blendet beim Umschalten Sender und Sendung ein.

## Aufnehmen
Ist das Aufnehmen auf dem Player eingerichtet, hat das Programm neben jeder Sendung eine Aufnahmetaste und „Läuft gerade“ eine für die laufende Sendung; siehe [Aufnahmen](recordings).

## Kein Bild?
Zeigt ein Sender „kein Signal“, erreicht der Stream den Player nicht. Multicast-Sender brauchen einen Router, der sie ins Netz des Players weiterleitet. Sender, die über HTTP, HTTPS oder RTSP kommen, brauchen ihren Port in **[live_tv] tcp_ports** in der Konfiguration (443 für die Streams der Sender, 554 für eine FRITZ!Box). Eine FRITZ!Box zeigt nur so viele Sender gleichzeitig, wie sie freie Tuner hat, und die Streams der Sender funktionieren meist nur in Deutschland. Siehe auch [Fehlerbehebung](troubleshooting).
