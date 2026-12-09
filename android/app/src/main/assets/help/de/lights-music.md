# Licht zur Musik

Während Musik läuft, nehmen gewählte Lampen die Farben des Albumcovers an. Endet die Musik oder startet ein [Video](videos), kehren die Lampen in ihren vorherigen Zustand zurück.

## Effekte
- **Coverfarben**: ruhig, die Farben des Covers, die sich mit jedem Titel sanft ändern.
- **Stimmung**: ruhig; alle paar Sekunden gleiten die Lampen zu den Coverfarben, wärmer getönt bei mehr Bass, kühler bei mehr Höhen, heller in lauten Passagen. Ändert sich die Musik stark (ein lauter Refrain), folgen sie innerhalb von ein, zwei Sekunden. Es braucht nur wenige Befehle pro Minute und passt zu jedem Zigbee-Netz: die beste Wahl, wenn die anderen Effekte stocken.
- **Atmen**: die Coverfarben, heller, wenn die Musik lauter ist.
- **Takt**: ein Puls auf jedem zweiten Schlag (hell auf dem einen, abklingend über den nächsten) und neue Farben alle paar Takte. Höchstens 2,5 Blitze pro Sekunde; verzichte darauf, wenn Anwesende blinkendes Licht stört.

**Intensität** bestimmt, wie stark der Effekt ist.

## Welche Lampen
Wähle einen [Raum](lights-rooms): Alle seine Lampen folgen dann der Musik. Oder wähle einzelne Lampen.

Änderungen zur Musik gehen an jede Lampe einzeln, nie an eine Gruppe: Ein Gruppenbefehl ist ein Rundruf durch das ganze Zigbee-Netz, und das Netz verkraftet nur etwa einen Rundruf pro Sekunde; mehr füllen es binnen Sekunden und verzögern dann alles. Jede Lampe bekommt ihre Änderungen auch nicht schneller, als sie sie annimmt: Ist sie noch mit einer beschäftigt, kommen die nächsten in größerem Abstand.

## Zeitabgleich
Lampen reagieren 100–200 ms nach einem Befehl, und die Soundbar verzögert den Ton ebenfalls. Kommen die Pulse zu spät, erhöhe **Früher senden** (in ms); kommen sie zu früh, verringere den Wert.

Zum Abstimmen mit Klicks nutze [Test und Diagnose](lights-diagnostics).
