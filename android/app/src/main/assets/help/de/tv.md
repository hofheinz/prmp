# Fernsehen

Im Reiter Fernsehen zeigt der Player Fernsehsender live auf dem Fernseher. Alle Sender stehen in einer gemeinsamen Senderliste:
- die Sender, die dein Anbieter über dein Heimnetz schickt (IPTV),
- die Kabelsender einer FRITZ!Box Cable,
- die Internet-Streams der Sender selbst.

Die Sender laufen wie Filme, mit denselben Einstellungen für Bild und Ton.

Die **Kalender**-Schaltfläche oben wechselt zwischen der Senderliste und dem TV-Programm, einer bebilderten Seite wie in einer Programmzeitschrift (siehe unten). Sie ist hervorgehoben, solange das TV-Programm zu sehen ist. Beim nächsten Mal zeigt der Reiter die Ansicht, die du zuletzt benutzt hast. Haben oben nicht alle Schaltflächen Platz, findest du Hilfe und Videotext im Menü **⋮**.

## Einrichten
Das Fernsehen wird in der Konfiguration des Players eingeschaltet (**[live_tv] enabled = true**). Danach füllt ein Administrator-Gerät die Senderliste:
- Tippe oben auf das Menü **⋮** und dort auf **Sender bearbeiten**.
- Tippe auf **+** und **Senderliste importieren**. Solange es keine Sender gibt, hat auch der Reiter Fernsehen eine Schaltfläche dafür.
- Gib die Adresse einer Playlist (M3U) ein und tippe auf **Herunterladen**, oder wähle mit **Aus Datei…** eine Playlist-Datei.

Gibt es schon Sender, wählst du außerdem, was mit der Playlist geschieht. **Zur Liste hinzufügen** hängt ihre Sender, die noch nicht in der Liste stehen, hinten an. Die übrigen Sender bleiben, wie sie sind. So kann eine Liste Sender aus mehreren Quellen enthalten. **Liste ersetzen** macht die Playlist zur Liste. Sender, die schon darin waren, behalten ihre Einstellungen.

Der Player lädt die Liste herunter, wie auch das TV-Programm. Sind Downloads auf dem Player ausgeschaltet ([downloads] enabled = false), lädt stattdessen dieses Gerät sie herunter, aber nur von https-Adressen.

Einige Playlists:
- Eine **FRITZ!Box Cable** schickt die unverschlüsselten Kabelsender, die sie empfängt: **http://192.168.178.1/dvb/m3u/tvhd.m3u** (HD-Sender), **tvsd.m3u** (SD-Sender) und **radio.m3u**. Der Player braucht dafür Port 554 in **[live_tv] tcp_ports**.
- Die **eigenen Streams der öffentlich-rechtlichen Sender** (Das Erste, ZDF, 3sat, arte, phoenix, KiKA, ZDFneo, ZDFinfo, tagesschau24, ARD alpha und die Dritten, meist nur in Deutschland): **https://raw.githubusercontent.com/hofheinz/prmp/main/deploy/channels/de-public.m3u**. Sie brauchen Port 443.

Auf dem Player tut **prmpctl live-tv import DATEI** dasselbe, mit **--add** zum Hinzufügen.

## Die Senderliste
Im Menü **⋮** → **Sender bearbeiten**:
- Der Schalter neben einem Sender blendet ihn ein oder aus. Ausgeblendete Sender fehlen in der Liste und beim Umschalten. Die übrigen Sender werden ohne sie nummeriert.
- Ziehe einen Sender an seinem Griff, um ihn zu verschieben. Soll er weiter weg, als der Bildschirm zeigt, halte ihn am oberen oder unteren Rand: Dann läuft die Liste weiter, je weiter außen, desto schneller. **An den Anfang verschieben** und **Ans Ende verschieben** in seinem Menü **⋮** tun das in einem Schritt.
- **+** und **Sender hinzufügen** fügen einen Sender über seine Stream-Adresse hinzu (rtsp://, https://, udp://…).
- Tippe auf einen Sender oder auf **Bearbeiten** in seinem Menü, um Name, Adresse, Gruppe, Logo oder **ID im TV-Programm (optional)** zu ändern. **Entfernen** in seinem Menü nimmt ihn nach einer Rückfrage aus der Liste.
- Die Lupe findet Sender über Name, Gruppe, Nummer oder das Gerät oder die Webseite, von der sie kommen.

Die Sender sind in der Reihenfolge der Liste nummeriert. Auf dem Player kann **prmpctl live-tv** dasselbe: **add**, **edit** (auch zum Ausblenden), **move** und **remove**.

## Sender ansehen
Tippe auf einen Sender, um ihn auf dem Fernseher zu zeigen. Die Ansicht [Läuft gerade](now-playing) zeigt dann den Sender. Die Schaltflächen **Nächster Sender** und **Vorheriger Sender** schalten um. Bei langen Listen helfen die Suche und die Gruppen-Schaltflächen oben.

Mit der TV-Fernbedienung (HDMI-CEC) oder einer Fernbedienung, die mit dem Player verbunden ist:
- **CH+** und **CH−** schalten um, ebenso die Pfeiltasten **Nach oben** und **Nach unten**, während das Fernsehen läuft. **CH+** und **CH−** starten das Fernsehen auch mit dem zuletzt gesehenen Sender. Während das [Radio](radio) läuft, wechseln sie stattdessen den Radiosender.
- Die **Zifferntasten** wählen einen Sender über seine Nummer, auch mit mehreren Ziffern. Der Fernseher zeigt die Nummer und den Namen des Senders oben rechts, während du tippst. Der Player schaltet zwei Sekunden nach der letzten Ziffer um, mit **OK** sofort.
- **Zurück** führt zu dem Sender, den du davor gesehen hast. Drückst du die Taste noch einmal, schaltest du zwischen beiden hin und her. Eine Taste „Letzter Sender“ tut dasselbe, wenn die Fernbedienung eine hat. Sender, die du mit **CH+**, **CH−** oder den Pfeiltasten in wenigen Sekunden nur überspringst, zählen nicht. Auch [Läuft gerade](now-playing) hat dafür eine Schaltfläche.
- Die Tasten für Wiedergabe, Pause und Stopp funktionieren wie bei Filmen. Zum Pausieren des Fernsehens siehe unten.
- **OK** zeigt das TV-Programm auf dem Fernseher (siehe unten). **Info** zeigt Sender und Sendung noch einmal an.
- **Text** und die **Farbtasten** zeigen den [Videotext](teletext) des Senders auf dem Fernseher.

Nicht jeder Fernseher gibt die Sender- und Zifferntasten an den Player weiter. Die Pfeiltasten funktionieren meist. Manche Tasten behält der Fernseher immer für sich, was der Player auch tut: seine eigene Programmtaste und bei vielen Fernsehern (etwa von Panasonic) die Lautstärketasten, die dann über den Fernseher die Lautstärke der Soundbar einstellen. Das Protokoll des Players nennt jede Taste, die der Fernseher weitergibt, die aber noch nichts tut („CEC: the TV passed on …“). Solchen Tasten kannst du wie allen anderen eine Funktion geben (siehe [Tasten der Fernbedienung](remote-keys)). Eine Bluetooth-Fernbedienung am Player selbst kennt diese Grenzen nicht: Alle ihre Tasten erreichen den Player, auch Ein/Aus und die Lautstärke.

Sendet ein Sender auch eine Audiodeskription (für Blinde), beginnt der Player mit dem gewöhnlichen Ton. Die Audiodeskription kannst du in [Läuft gerade](now-playing) beim Ton wählen. Soll er immer mit der Audiodeskription beginnen, setze **[mpv] audio_description = true** in der Konfiguration des Players.

## Das bebilderte TV-Programm
Die **Kalender**-Schaltfläche oben im Reiter Fernsehen zeigt einen ganzen Tag auf einer Seite: für jeden Sender eine Spalte mit Zeiten, Titeln, Bildern und kurzen Texten.
- Wische nach links und rechts zu den anderen Sendern, nach oben und unten durch den Tag. Der Tag beginnt um 5 Uhr und ist in Abschnitte geteilt, die bei allen Sendern auf gleicher Höhe beginnen. Der Abend ab 20:15 Uhr ist gelb hervorgehoben.
- Die Seite öffnet sich beim Abend, spät am Abend bei dem, was gerade läuft. **Jetzt** und **20.15** unten springen dorthin.
- Blätterst du nach unten, macht die Leiste oben der Seite Platz. Blättere ein wenig nach oben, und sie ist wieder da.
- Oben wählst du den Tag. Hat deine Senderliste Gruppen, wählst du davor, welche Sender zu sehen sind.
- Ein roter Strich steht neben dem, was gerade läuft, ein roter Punkt neben geplanten Aufnahmen. Was vorbei ist, ist blass.
- Die Farbe der Titel zeigt die Art der Sendung, z. B. Rot für Filme, Blau für Serien und Grün für Sport. Der Player erkennt sie aus den Angaben des TV-Programms. Ist er sich nicht sicher, bleibt der Titel schwarz.
- Passen nicht alle Sendungen eines Senders in einen Abschnitt, steht dort, wie viele fehlen.

Tippe auf eine Sendung, um alles über sie zu sehen. Dort kannst du sie ansehen, während sie läuft, sie [aufnehmen](recordings) oder, wenn sie vorbei ist, in der Mediathek ansehen, sofern es sie dort gibt. Tippe auf den Namen eines Senders, um alle seine Sendungen untereinander zu sehen.

Die Lupe unten neben **Jetzt** (und oben) sucht im TV-Programm aller Sender, die in der Liste zu sehen sind: von jetzt an, solange das TV-Programm reicht. Zuerst kommen Sendungen, deren Titel oder Untertitel alle Wörter enthält, danach solche, bei denen die Wörter in der Beschreibung stehen, etwa die Namen der Mitwirkenden. Groß- und Kleinschreibung und Akzente spielen keine Rolle. In der Senderliste findet die Lupe Sender und darunter ebenfalls Sendungen.

**Schmale Spalten** im Menü **⋮** zeigt mehr Sender nebeneinander, mit etwas kleinerer Schrift.

Ob es Bilder und Texte gibt, hängt von der Quelle des TV-Programms ab (siehe unten). Die App lädt die Bilder aus dem Internet, von den Adressen, die im TV-Programm stehen. Viele davon sind groß und brauchen deshalb einen Moment. Schaltest du unter Einstellungen → TV & Video → TV-Programm **Kleine Bilder** ein, lädt der Player die Bilder für die nächsten zwei Tage vorab und verkleinert sie. Dann sind sie sofort da. Das tut er für die ersten 30 Sender deiner Liste oder für so viele, wie du unter **Kleine Bilder vorab** wählst. Die Bilder der übrigen Sender und späterer Tage, und kurz nach dem Einschalten alle, brauchen beim ersten Mal einen Moment. Willst du das TV-Programm direkt vom Startbildschirm öffnen, lege dort ein [Symbol für diese Ansicht](settings) an.

## Fernsehen pausieren
**Pause** hält die Sendung an. Der Player behält, was inzwischen gesendet wird, in seinem Speicher. **Abspielen** macht dort weiter, wo du pausiert hast, und die Sendung läuft dann entsprechend zeitversetzt. Der Fernseher zeigt das an, z. B. „3 min zeitversetzt“.
- Der Player behält einige Minuten. Wie viele, hängt vom Sender und vom Arbeitsspeicher des Players ab: etwa 10 Minuten eines HD-Senders auf einem Pi mit 4 GB, bei einem Web-Stream mehr. Pausierst du länger, startet **Abspielen** den Sender live, und der Fernseher zeigt „Live (zu lange pausiert)“.
- Schaltest du den Fernseher aus, stoppt das Fernsehen. Schaltest du ihn wieder ein, startet der letzte Sender live (siehe [Einstellungen](settings) → TV & Video → **Wenn der Fernseher wieder angeht**).
- Zurück zum Live-Bild kommst du jederzeit, indem du den Sender noch einmal wählst: in der Liste, über seine Nummer oder mit **OK** im TV-Programm auf dem Fernseher.

## Das TV-Programm auf dem Fernseher
Während ein Sender läuft, zeigt **OK** auf der TV-Fernbedienung die Sender und ihre laufenden Sendungen auf dem Fernseher an, wie bei einem Receiver:
- **Nach oben** und **Nach unten** wählen einen Sender. **CH+** und **CH−** blättern eine Seite weiter.
- **Rechts** zeigt, was danach kommt, und dann eine Sendung des gewählten Senders nach der anderen. Die anderen Sender zeigen, was zu dieser Zeit läuft: mit einem Balken, wenn die Sendung dann schon läuft, mit ihrer Länge, wenn sie beginnt. **Links** geht zurück, auch zu dem, was schon vorbei ist.
- Die **grüne** Taste zeigt den Abend ab 20:15 Uhr und bei jedem weiteren Druck den nächsten Abend. **Vorspulen** und **Zurückspulen** gehen einen Tag weiter oder zurück.
- Die **blaue** Taste zeigt die Sendungen des gewählten Senders untereinander. Dort wählen **Nach oben** und **Nach unten** eine Sendung, **Links** und **Rechts** einen anderen Sender. **Zurück** zeigt wieder alle Sender, und zwar zur Zeit der gewählten Sendung. Noch einmal **Blau** zeigt das bebilderte TV-Programm (siehe unten).
- Die **rote** Taste [nimmt die gewählte Sendung auf](recordings). Noch einmal gedrückt, sagt sie die Aufnahme wieder ab. Ein roter Punkt steht bei den Sendungen, die aufgenommen werden.
- Unter der Liste stehen die Zeit der gewählten Sendung, der Anfang ihrer Beschreibung und was danach kommt.
- **Info** oder die **gelbe** Taste zeigt alles, was das TV-Programm über die gewählte Sendung enthält: die ganze Beschreibung, das Genre, das Jahr, die Mitwirkenden und ob es Untertitel oder eine Audiodeskription gibt. **Nach oben** und **Nach unten** blättern im Text. Darunter stehen die Schaltflächen **Ansehen** (oder **Zum Sender**) und **Aufnehmen**: **Links** und **Rechts** wählen eine davon und führen weiter zur Sendung davor oder danach, **OK** drückt sie. **Zurück** führt wieder zur Liste. Wie viel dort steht und für wie viele Tage, hängt von der Quelle des TV-Programms ab. Was vorbei ist, bleibt etwa einen Tag lang erhalten.
- **OK** schaltet auf den gewählten Sender, auch von einer späteren Sendung aus. **Zurück** oder **Exit** führt von einer anderen Zeit zurück zu jetzt und schließt dann das TV-Programm. Die meisten anderen Tasten schließen es ebenfalls. Es schließt sich auch von selbst: nach einer halben Minute, bei einer anderen Zeit oder den Sendungen eines Senders nach einer Minute, bei einer Beschreibung nach 3 Minuten.
- Die Programm-Taste der Fernbedienung öffnet es ebenfalls, wenn der Fernseher diese Taste weitergibt (bei Samsung die Senderlisten-Taste), und schließt auch beide Ansichten des TV-Programms. Läuft kein Sender, öffnet sie das bebilderte TV-Programm (siehe unten). Unter [Einstellungen](settings) → TV & Video → **Tasten der Fernbedienung** kannst du außerdem jeder Taste *TV-Programm auf dem Fernseher* zuweisen.

Die wenigen Wörter darin sind deutsch, wenn die bevorzugte Tonsprache in der Konfiguration des Players (**[mpv] audio_languages**) Deutsch ist. Ohne TV-Programm (siehe unten) zeigt es nur die Sender.

## Das bebilderte TV-Programm auf dem Fernseher
Auch das bebilderte TV-Programm gibt es auf dem Fernseher: sechs Sender nebeneinander und jeweils ein Abschnitt des Tages. Die **blaue** Taste im TV-Programm auf dem Fernseher führt dorthin. Soll eine Taste es direkt öffnen, auch wenn kein Sender läuft, wähle für sie unter [Einstellungen](settings) → TV & Video → **Tasten der Fernbedienung** die Funktion *Bebildertes TV-Programm auf dem Fernseher*.
- **Links** und **Rechts** zeigen andere Sender, **Nach oben** und **Nach unten** einen früheren oder späteren Abschnitt des Tages. **Vorspulen** und **Zurückspulen** gehen einen Tag weiter oder zurück, die **grüne** Taste zeigt den Abend ab 20:15 Uhr.
- Mit **OK** kannst du eine Sendung auswählen. Die Pfeiltasten gehen dann von einer Sendung zur nächsten und am Rand weiter zur nächsten Seite. Die **rote** Taste [nimmt die gewählte Sendung auf](recordings). Noch einmal gedrückt, sagt sie die Aufnahme wieder ab.
- Noch einmal **OK** zeigt alles über die Sendung und darunter die Schaltflächen **Ansehen** (oder **Zum Sender**) und **Aufnehmen**. **Links** und **Rechts** wählen eine davon und führen weiter zur Sendung davor oder danach, **OK** drückt sie.
- **Zurück** geht immer einen Schritt zurück: von den Details zur Seite, vom Auswählen zum Blättern, von einer anderen Zeit zu jetzt. Danach schließt es das TV-Programm. Die meisten anderen Tasten schließen es ebenfalls.
- Während ein Sender läuft, führt die **blaue** Taste zur Liste der Sender.

Was gerade läuft, läuft dahinter weiter. Nach fünf Minuten ohne Tastendruck schließt sich das TV-Programm von selbst. Die Bilder lädt der Player selbst. Zu sehen sind sie also nur, wenn Downloads auf ihm eingeschaltet sind (**[downloads] enabled**).

## Das TV-Programm einrichten
Der Player holt das TV-Programm selbst, von einer Adresse, die unter [Einstellungen](settings) → TV & Video → **TV-Programm** festgelegt ist. Ein Administrator-Gerät legt sie fest. Andere Geräte sehen die Einstellung und das letzte Ergebnis. Solange es noch kein TV-Programm gibt, führt in der bebilderten Ansicht die Schaltfläche **TV-Programm einrichten** dorthin.
- **TV-Programm jetzt aktualisieren** holt das TV-Programm sofort.
- Ist **Automatisch aktualisieren** eingeschaltet, holt der Player es wieder, sobald es älter als der gewählte **Abstand** ist (ohne Änderung alle 12 Stunden). Sonst holt der Player das TV-Programm nicht von sich aus.
- Die vorgeschlagene Adresse umfasst Schweizer Sender. Jede XMLTV-Adresse (.xml oder .xml.gz) funktioniert. Für deutsche Sender eignet sich z. B. eine Adresse von epgshare01 (https://epgshare01.online/epgshare01/epg_ripper_DE1.xml.gz).
- Auf dem Player zeigt und ändert **prmpctl live-tv guide** dasselbe.

Bei jeder Aktualisierung ordnet der Player die Sender des TV-Programms deinen Sendern zu. Er nutzt dafür die ID des Senders im TV-Programm (die tvg-id der Playlist), sonst den Namen. Groß- und Kleinschreibung, Leerzeichen und „HD“ zählen dabei nicht („Das Erste HD“ ist „Das Erste“). Passt ein Sender mit seinem ganzen Namen zu keinem, bekommt er den Sender des TV-Programms, mit dem sein Name beginnt: „WDR HD Köln“ bekommt „WDR“ (oder „WDR Köln“, wenn das TV-Programm ihn führt). Sender, die du hinzufügst, bekommen ihre Sendungen also bei der nächsten Aktualisierung. Ist **Automatisch aktualisieren** eingeschaltet, liest der Player das TV-Programm ein paar Minuten nach dem Hinzufügen oder Umbenennen von Sendern neu ein.

Weicht ein Name von dem im TV-Programm ab (eine FRITZ!Box nennt das BR Fernsehen Süd „BR Süd HD“), bearbeite den Sender. Tippe neben **ID im TV-Programm (optional)** auf **Aus dem TV-Programm wählen**. Die Liste zeigt die Sender des TV-Programms, sobald es einmal aktualisiert wurde. Der gewählte Sender wird ab der nächsten Aktualisierung zugeordnet.

Mit TV-Programm gibt es die bebilderte Ansicht (siehe oben), und die Senderliste zeigt, was gerade läuft (mit Fortschrittsbalken) und was danach kommt. Die Kalender-Schaltfläche neben einem Sender oder langes Drücken auf den Sender öffnet seine Sendungen nach Tagen. Tippe auf eine Sendung, um ihre Beschreibung zu sehen, oder auf **Ansehen**, um zum Sender zu wechseln. [Läuft gerade](now-playing) zeigt die laufende Sendung mit Beschreibung und was folgt. Beim Umschalten blendet der Fernseher Sender und Sendung ein.

## Details aus dem ARD-Programm
Für Das Erste, die Dritten Programme der ARD (mit ihren Regionalsendungen, etwa der Lokalzeit von WDR Köln), ONE, ARD alpha, tagesschau24, phoenix, arte, 3sat, KiKA, ZDFinfo und ZDFneo holt der Player auch das eigene Programm der ARD, etwa eine Woche im Voraus. Für diese Sender tritt es an die Stelle des anderen TV-Programms: ausführliche Beschreibungen mit Besetzung und Stab, ein Bild, Folgennummern und ob eine Sendung Untertitel oder Audiodeskription hat. Das ZDF selbst ist nicht dabei und behält das andere TV-Programm.
- Tippe auf eine Sendung, um alles zu sehen. Eine Sendung, die schon lief und in der ARD Mediathek ist, hat **In der Mediathek ansehen**: Der Player spielt sie wie ein Online-Video ab.
- Der Player erkennt die ARD-Sender an ihren Namen in deiner Liste („WDR HD Köln“, „BR Süd HD“, „NDR FS HH HD“ und ähnlich). Ein Sender, den er nicht erkennt, behält das andere TV-Programm.
- Ein Sender, den du hinzufügst, bekommt seine Sendungen aus dem ARD-Programm in wenigen Sekunden, wenn das TV-Programm automatisch aktualisiert wird.
- **Details aus dem ARD-Programm** in den [Einstellungen](settings) → TV & Video → **TV-Programm** schaltet es aus und ein (anfangs ein).

## Details aus dem Kabelsignal
Die Sender schicken mit ihrem Signal im Kabel ein TV-Programm mit, meist eine Woche im Voraus und mit ausführlichen Beschreibungen. Für Sender von einer FRITZ!Box Cable liest der Player es nach jeder Aktualisierung des TV-Programms: etwa für das ZDF und für jeden anderen Sender, den das ARD-Programm nicht abdeckt. Für diese Sender tritt es an die Stelle des anderen TV-Programms. Was nur das andere kennt (eine Folgennummer, ein Bild), bleibt erhalten.
- Dazu stellt der Player jede Frequenz deiner Sender bis zu eineinviertel Minuten ein, eine nach der anderen. Das tut er nur, solange die Box nicht gebraucht wird: nicht, während du einen Sender von ihr siehst, und nicht, während eine Aufnahme läuft oder in den nächsten zehn Minuten beginnt. Schaltest du währenddessen das Fernsehen ein, hört der Player sofort auf zu lesen. Den Rest liest er, wenn das Fernsehen etwa eine Minute aus ist. Bis dahin steht in den Einstellungen, wie viele Sender noch fehlen.
- Bei vielen Sendern dauert das mehrere Minuten. Das übrige TV-Programm ist schon da, bevor es beginnt.
- Die Box braucht dafür einen freien Tuner. Ist keiner frei, steht das nach der Aktualisierung in den Einstellungen.
- Ob das Signal eines Senders ein TV-Programm mitbringt und wie ausführlich, liegt beim Sender. Auf dem Player zeigt **prmpctl live-tv guide dvb SENDER**, was das Signal eines Senders mitbringt.
- **Details aus dem Kabelsignal** in den [Einstellungen](settings) → TV & Video → **TV-Programm** schaltet es aus und ein (anfangs ein).

## Aufnehmen
Ist das Aufnehmen auf dem Player eingerichtet, hat das TV-Programm neben jeder Sendung eine Aufnahme-Schaltfläche. Auch [Läuft gerade](now-playing) hat eine für die laufende Sendung. Auf dem Fernseher nimmt die rote Taste die Sendung auf, die im TV-Programm ausgewählt ist, und die Aufnahmetaste die laufende. Siehe [Aufnahmen](recordings).

## Kein Bild?
Zeigt ein Sender „kein Signal“, erreicht der Stream den Player nicht.
- Multicast-Sender brauchen einen Router, der sie ins Netz des Players weiterleitet.
- Sender, die über HTTP, HTTPS oder RTSP kommen, brauchen ihren Port in **[live_tv] tcp_ports** in der Konfiguration: 443 für die Streams der Sender, 554 für eine FRITZ!Box.
- Eine FRITZ!Box liefert nur so viele Sender gleichzeitig, wie sie freie Tuner hat.
- Die Streams der Sender funktionieren meist nur in Deutschland.

Startet ein Sender nicht oder bleibt er stehen, öffnet der Player ihn von selbst neu, bis zu fünfmal. Danach geht es live weiter. Warum ein Sender stehen geblieben ist, steht im Protokoll des Players in einer Zeile mit „stands still“.

Siehe auch [Fehlerbehebung](troubleshooting).
