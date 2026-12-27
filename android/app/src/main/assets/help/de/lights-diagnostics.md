# Licht: Test und Diagnose

Du öffnest diese Ansicht über [Licht zur Musik](lights-music): Tippe bei **Test und Diagnose** auf **Öffnen**. Die Tests nutzen die Lampen, die für die Musik gewählt sind. Solange ein Test läuft, pausiert die Wiedergabe.

## Zeitabgleich (Synchrontest)
Eine Minute lang klicken die Lautsprecher einmal pro Sekunde, und die Lampen blitzen mit jedem Klick. Verschiebe währenddessen den Regler **… ms früher senden**, bis Blitz und Klick zusammenfallen. Kommt der Blitz nach dem Klick, erhöhe den Wert. Kommt er davor, verringere ihn. Der neue Wert gilt ab dem nächsten Blitz und bleibt für die Musik erhalten.

## Mitkommen (Ratentest)
Der Test läuft in Stufen mit 1, 2, 4 und 8 Änderungen pro Sekunde, jede mit einem Klick. Jede Änderung wird so gesendet wie die Änderungen zur Musik (siehe unten), und der Funk muss sie bestätigen. Nach jeder Stufe wird die Lampe nach ihrer Helligkeit gefragt. Diese muss der zuletzt gesendeten Helligkeit entsprechen. Verpasst eine Lampe ab einer bestimmten Rate Änderungen oder bestätigt sie sie nicht mehr, wirken Effekte, die sich öfter ändern, auf dieser Lampe nicht gut.

Der Test flackert schnell. Starte ihn nicht, wenn blinkendes Licht jemanden im Raum stört.

## Musikanalyse
Während Musik läuft und die Lampen ihr folgen, zeigt dieser Abschnitt, was der Effekt **Takt** in der Musik findet:
- die Einsätze (Töne und Schläge),
- das Tempo und wie sicher es erkannt ist,
- wie viele Impulse daraus wurden.

Schläge werden nur dann aus dem Tempo vorhergesagt, wenn es zu mindestens 30 % sicher ist. Sonst pulsieren starke Einsätze. Viele Befehle, die als verspätet oder als zu viele verworfen wurden, deuten auf einen zu großen Vorlauf oder auf zu viele Lampen hin.

**Taktung** zeigt, wie viele Änderungen verworfen wurden, weil eine Lampe noch mit der vorigen beschäftigt war. Außerdem zeigt sie, wie oft deshalb der Abstand vergrößert wurde, und den größten Abstand jetzt. Bleibt dieser Abstand bei etwa 2 s, kommt das Netz mit diesem Effekt nicht mit. Wähle dann den Effekt **Stimmung**.

## Zigbee
Mit prmps eigenem Zigbee-Stick zeigt dieser Abschnitt:
- wie viele Rahmen gesendet und bestätigt wurden und wie lange die Bestätigungen dauerten,
- Fehler nach Ursache,
- die Verbindungsqualität jedes Geräts,
- die letzten Probleme.

**Zigbee-Probleme melden** zeigt jedes Problem sofort als Meldung an, höchstens 30 Minuten lang.

Häufige Fehler „nicht bestätigt“ oder „keine Funkantwort“ bedeuten, dass die Lampe schwer erreichbar ist. Setze den Stick mit einem USB-Verlängerungskabel vom Player ab, oder stelle ein Zigbee-Gerät mit Netzstrom dazwischen. „Funkkanal belegt“ bedeutet Störungen, etwa durch WLAN auf denselben Frequenzen.

Änderungen zur Musik gehen sofort und nur einmal hinaus. Nur der Funk bestätigt sie. Eine Änderung, die nicht ankommt, wird nicht wiederholt, denn eine Sekunde später passt sie nicht mehr in den Takt. Änderungen für eine Lampe, die noch mit der vorigen beschäftigt ist, warten und werden zu einer Änderung zusammengefasst („mit der nächsten zusammengefasst“). Beim Schalten und Dimmen aus der App bestätigt dagegen die Lampe selbst den Befehl, und der Player wiederholt ihn, wenn nötig.

Was du erwarten kannst: Viele Lampen (darunter IKEA Trådfri) schaffen einige Änderungen pro Sekunde und verpassen gelegentlich eine. Das passt zu Farbe und Helligkeit, die sich mit der Musik ändern, aber weniger zu einem Blitz auf jedem Schlag eines schnellen Stücks. Läuft es eine Weile gut, stockt dann aber und gehen Änderungen verloren, ist das Netz überlastet. Oft liegt das an Gruppen-Rundrufen, die prmp für die Musik nicht mehr verwendet. Der Effekt **Stimmung** sendet nur wenige Änderungen pro Minute. Mehr Lampen mit Netzstrom machen das Netz robuster, weil jede Lampe Rahmen weiterreicht. Eine einzelne Lampe wird dadurch aber nicht schneller.

Auf dem Player zeigen **prmpctl lights diagnostics** und **prmpctl lights test sync|rate|stop** dasselbe.
