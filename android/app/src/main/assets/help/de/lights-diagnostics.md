# Licht: Test und Diagnose

Du erreichst es über [Licht zur Musik](lights-music) → **Test und Diagnose**. Die Tests nutzen die für die Musik gewählten Lampen; die Wiedergabe pausiert, solange sie laufen.

## Zeitabgleich (Synchrontest)
Eine Minute lang klicken die Lautsprecher einmal pro Sekunde, und die Lampen blitzen mit jedem Klick. Verschiebe währenddessen den Regler **Früher senden**, bis Blitz und Klick zusammenfallen: Kommt der Blitz nach dem Klick, erhöhe den Wert; kommt er davor, verringere ihn. Der neue Wert gilt ab dem nächsten Blitz und bleibt für die Musik erhalten.

## Mitkommen (Ratentest)
Stufen mit 1, 2, 4 und 8 Änderungen pro Sekunde, jede mit einem Klick. Jede Änderung muss die Lampe bestätigen; nach jeder Stufe wird sie nach ihrer Helligkeit gefragt, die der zuletzt gesendeten entsprechen muss. Verpasst eine Lampe ab einer Rate Änderungen oder bestätigt sie nicht mehr, können Effekte, die sich öfter ändern, auf ihr nicht gut wirken. Der Test flackert schnell: starte ihn nicht, wenn blinkendes Licht jemanden im Raum stört.

## Musikanalyse
Während Musik mit eingeschalteten Lampen läuft, zeigt sie, was der Effekt **Takt** in der Musik findet: Einsätze (Töne und Schläge), das Tempo und wie sicher es ist, und wie viele Impulse daraus wurden. Schläge werden nur aus dem Tempo vorhergesagt, wenn es zu mindestens 30 % sicher ist; sonst pulsieren starke Einsätze. Als verspätet oder als zu viele verworfene Befehle deuten auf einen zu großen Vorlauf oder zu viele Lampen ohne [Gruppe](lights-groups) hin.

## Zigbee
Mit prmps eigenem Zigbee-Stick: wie viele Rahmen gesendet und bestätigt wurden, wie lange die Bestätigungen dauerten, Fehler nach Ursache, die Verbindungsqualität jedes Geräts und die letzten Probleme. **Zigbee-Probleme melden** zeigt jedes Problem sofort als Meldung, höchstens 30 Minuten lang.

Häufige Fehler „nicht bestätigt“ oder „keine Funkantwort“ heißen, dass die Lampe schwer erreichbar ist: Setze den Stick mit einem USB-Verlängerungskabel vom Player ab, oder stelle ein Zigbee-Gerät mit Netzstrom dazwischen. „Funkkanal belegt“ bedeutet Störungen (WLAN auf denselben Frequenzen).

Auf dem Player zeigen `prmpctl lights diag` und `prmpctl lights test sync|rate|stop` dasselbe.
