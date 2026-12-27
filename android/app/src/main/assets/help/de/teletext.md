# Videotext

Viele Sender senden noch Videotext: Nachrichten, Sportergebnisse, das TV-Programm und mehr, auf nummerierten Seiten von 100 bis 899. Der Player liest ihn für den laufenden Sender und zeigt ihn auf dem Fernseher und in dieser App.

## Woher die Seiten kommen
- **Sender mit Videotext im Web** – Das Erste, WDR, NDR, SWR (Baden-Württemberg und Rheinland-Pfalz), SR sowie ORF 1, 2, III und Sport + – kommen von deren Webseiten, egal ob der Sender von deinem Anbieter oder aus dem Internet läuft. Diese Seiten sind sofort da und brauchen kaum Daten. Der Player erkennt diese Sender an ihrem Namen oder an dem Sender des TV-Programms, dem sie zugeordnet sind (siehe [Fernsehen](tv)). Ein anders benannter Sender bekommt seinen Videotext also, sobald du ihn zuordnest.
- **Andere Sender deines Anbieters** (zum Beispiel von einem Kabel-Router, der Fernsehsender weitergibt) enthalten den Videotext in ihrer Sendung. Der Player öffnet dafür eine zweite Verbindung zum Sender und braucht dazu **ffmpeg**. Die Seiten kommen, wie sie gesendet werden: die ersten nach wenigen Sekunden, alle nach bis zu einer halben Minute. Manche Router erlauben nur eine begrenzte Zahl gleichzeitiger Verbindungen. Bleibt der Videotext leer, kann das der Grund sein. Bei einer FRITZ!Box überträgt die zweite Verbindung nur den Videotext, wenige Kilobyte pro Sekunde.
- **Internet-Streams** enthalten keinen Videotext. Sender ohne Videotext-Webseite, etwa ZDF und 3sat, die ihre nicht mehr anbieten, haben dann keinen; die App sagt das.

Hast du ihn einmal geöffnet, empfängt der Player den Videotext eines Senders, solange der Sender läuft. Danach hört er damit auf, einige Minuten nachdem du zuletzt hineingeschaut hast. Sein Protokoll sagt in Zeilen, die mit „teletext for“ beginnen, woher der Videotext eines Senders kommt und ob seine Ausstrahlung welchen enthält.

## In der App
Während ein Sender läuft, öffnen die Seiten-Schaltfläche im Reiter [Fernsehen](tv) und die Schaltfläche **Videotext** in [Läuft gerade](now-playing) den Videotext:
- Tippe eine Seitennummer ein oder nimm die Pfeile daneben für die vorherige und nächste Seite. Tippst du auf eine Seitennummer auf der Seite, springst du dorthin.
- Seiten mit mehreren Unterseiten (z. B. 1/3) haben dafür ebenfalls Pfeile.
- Die vier farbigen Schaltflächen führen dorthin, wohin die farbigen Verweise der Seite zeigen.
- Die Augen-Schaltfläche zeigt verdeckten Text (zum Beispiel Lösungen eines Rätsels).
- Die Fernseher-Schaltfläche zeigt dieselbe Seite auf dem Fernseher, und sie folgt dir, wenn du hier umblätterst. Tippst du sie noch einmal an, verschwindet der Videotext vom Fernseher.

## Auf dem Fernseher
Während ein Sender läuft, zeigt die **Text**-Taste der TV-Fernbedienung oder eine der **Farbtasten** den Videotext auf dem Fernseher (wenn der Fernseher diese Tasten an den Player weitergibt). Dann:
- Die **Zifferntasten** wählen eine Seite. Ihre Ziffern stehen beim Tippen oben.
- **Nach oben** und **Nach unten** oder **CH+** und **CH−** zeigen die nächste und vorherige Seite. **Links** und **Rechts** zeigen die anderen Unterseiten.
- Die **Farbtasten** folgen den farbigen Verweisen unten auf der Seite.
- **OK** zeigt die Seite über dem Bild und wieder davor. **Text** tut dasselbe und schließt den Videotext beim zweiten Mal.
- **Zurück** oder **Exit** löscht die zuletzt getippte Ziffer oder schließt den Videotext. Auch die Taste, die ihn geöffnet hat, schließt ihn, wenn sie im Videotext nichts anderes bewirkt.
- Wiedergabe und Pause, Aufnahme und Lautstärke wirken wie sonst und lassen den Videotext offen. Die meisten anderen Tasten schließen ihn.

Unter [Einstellungen](settings) → TV & Video → **Tasten der Fernbedienung** kannst du außerdem einer Taste *Videotext auf dem Fernseher* zuweisen, auf Wunsch mit einer bestimmten Seite, für Fernseher, die die Text-Taste für sich behalten.

## Einrichten
Der Videotext ist an, solange das Fernsehen an ist. In der Konfiguration des Players schaltet **teletext = false** im Abschnitt **[live_tv]** ihn aus.
