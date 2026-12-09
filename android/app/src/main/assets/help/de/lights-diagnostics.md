# Licht: Test und Diagnose

Du erreichst es über [Licht zur Musik](lights-music) → **Test und Diagnose**. Die Tests nutzen die für die Musik gewählten Lampen; die Wiedergabe pausiert, solange sie laufen.

## Zeitabgleich (Synchrontest)
Eine Minute lang klicken die Lautsprecher einmal pro Sekunde, und die Lampen blitzen mit jedem Klick. Verschiebe währenddessen den Regler **Früher senden**, bis Blitz und Klick zusammenfallen: Kommt der Blitz nach dem Klick, erhöhe den Wert; kommt er davor, verringere ihn. Der neue Wert gilt ab dem nächsten Blitz und bleibt für die Musik erhalten.

## Mitkommen (Ratentest)
Stufen mit 1, 2, 4 und 8 Änderungen pro Sekunde, jede mit einem Klick. Jede Änderung wird so gesendet wie Änderungen zur Musik (siehe unten), und der Funk muss sie bestätigen; nach jeder Stufe wird sie nach ihrer Helligkeit gefragt, die der zuletzt gesendeten entsprechen muss. Verpasst eine Lampe ab einer Rate Änderungen oder bestätigt sie nicht mehr, können Effekte, die sich öfter ändern, auf ihr nicht gut wirken. Der Test flackert schnell: starte ihn nicht, wenn blinkendes Licht jemanden im Raum stört.

## Musikanalyse
Während Musik mit eingeschalteten Lampen läuft, zeigt sie, was der Effekt **Takt** in der Musik findet: Einsätze (Töne und Schläge), das Tempo und wie sicher es ist, und wie viele Impulse daraus wurden. Schläge werden nur aus dem Tempo vorhergesagt, wenn es zu mindestens 30 % sicher ist; sonst pulsieren starke Einsätze. Als verspätet oder als zu viele verworfene Befehle deuten auf einen zu großen Vorlauf oder zu viele Lampen hin. **Taktung** zeigt Änderungen, die verworfen wurden, weil eine Lampe noch mit der vorigen beschäftigt war, wie oft ihr Abstand deshalb vergrößert wurde, und den größten Abstand jetzt: Bleibt er bei etwa 2 s, kommt das Netz mit diesem Effekt nicht mit; wähle **Stimmung**.

## Zigbee
Mit prmps eigenem Zigbee-Stick: wie viele Rahmen gesendet und bestätigt wurden, wie lange die Bestätigungen dauerten, Fehler nach Ursache, die Verbindungsqualität jedes Geräts und die letzten Probleme. **Zigbee-Probleme melden** zeigt jedes Problem sofort als Meldung, höchstens 30 Minuten lang.

Häufige Fehler „nicht bestätigt“ oder „keine Funkantwort“ heißen, dass die Lampe schwer erreichbar ist: Setze den Stick mit einem USB-Verlängerungskabel vom Player ab, oder stelle ein Zigbee-Gerät mit Netzstrom dazwischen. „Funkkanal belegt“ bedeutet Störungen (WLAN auf denselben Frequenzen).

Änderungen zur Musik gehen sofort und einmal hinaus, bestätigt nur vom Funk: Eine Änderung, die nicht ankommt, wird nicht eine Sekunde später wiederholt, wenn sie nicht mehr in den Takt passt. Änderungen für eine Lampe, die noch mit der vorigen beschäftigt ist, warten und werden zu einer zusammengefasst („mit der nächsten zusammengefasst“). Schalten und Dimmen aus der App bestätigt die Lampe selbst, und es wird nötigenfalls wiederholt.

Was du erwarten kannst: Viele Lampen (darunter IKEA Trådfri) schaffen einige Änderungen pro Sekunde und verpassen gelegentlich eine; das passt zu Farbe und Helligkeit, die sich mit der Musik ändern, weniger zu einem Blitz auf jedem Schlag eines schnellen Stücks. Läuft es eine Weile gut und hakt dann und verliert Änderungen, ist das Netz überlastet (oft durch Gruppen-Rundrufe, die prmp für die Musik nicht mehr verwendet): Der Effekt **Stimmung** sendet nur wenige Änderungen pro Minute. Mehr Lampen mit Netzstrom machen das Netz robuster (jede reicht Rahmen weiter), machen aber eine einzelne Lampe nicht schneller.

Auf dem Player zeigen `prmpctl lights diag` und `prmpctl lights test sync|rate|stop` dasselbe.
