# Licht zur Musik

Während Musik läuft, nehmen die gewählten Lampen die Farben des Albumcovers an. Endet die Musik oder startet ein [Video](videos), kehren die Lampen in ihren vorherigen Zustand zurück.

Du öffnest diese Ansicht über das Menü des Reiters [Licht](lights) oder unter [Einstellungen](settings) → Musik & Klang. **Der Musik folgen** schaltet das Licht zur Musik ein.

## Effekte
- **Coverfarben**: ruhig. Die Farben des Covers ändern sich sanft mit jedem Titel.
- **Stimmung**: ruhig. Alle paar Sekunden gleiten die Lampen zu den Coverfarben. Bei mehr Bass sind sie wärmer getönt, bei mehr Höhen kühler, in lauten Passagen heller. Ändert sich die Musik stark, etwa bei einem lauten Refrain, folgen die Lampen innerhalb von ein bis zwei Sekunden. Der Effekt braucht nur wenige Befehle pro Minute und passt zu jedem Zigbee-Netz. Er ist die beste Wahl, wenn die anderen Effekte stocken.
- **Atmen**: die Coverfarben, heller, wenn die Musik lauter ist.
- **Takt**: ein Impuls auf jedem zweiten Schlag (hell auf dem einen, abklingend über den nächsten) und alle paar Takte neue Farben. Höchstens 2,5 Blitze pro Sekunde. Verzichte auf diesen Effekt, wenn blinkendes Licht jemanden im Raum stört.

**Intensität** bestimmt, wie stark der Effekt ist.

## Welche Lampen
Wähle einen [Raum](lights-rooms). Dann folgen alle seine Lampen der Musik. Oder wähle **Einzeln gewählte Lampen** und hake sie an. Die Schaltfläche mit der Lampe lässt eine Lampe blinken.

Änderungen zur Musik gehen an jede Lampe einzeln, nie an eine Gruppe. Mit einer **Zigbee-Gruppe** gehen nur die seltenen Änderungen, die für alle ihre Lampen gleich sind, als eine einzige Nachricht hinaus. Ein Gruppenbefehl ist ein Rundruf durch das ganze Zigbee-Netz, und das Netz verkraftet nur etwa einen Rundruf pro Sekunde. Mehr Rundrufe füllen es binnen Sekunden und verzögern dann alles. Außerdem bekommt jede Lampe ihre Änderungen nicht schneller, als sie sie annimmt. Ist sie noch mit einer Änderung beschäftigt, kommen die nächsten in größerem Abstand.

## Zeitabgleich
Lampen reagieren 100–200 ms nach einem Befehl, und die Soundbar verzögert den Ton ebenfalls. Kommen die Impulse zu spät, erhöhe den Wert **… ms früher senden**. Kommen sie zu früh, verringere ihn.

Zum Abstimmen mit Klicks nutze [Licht: Test und Diagnose](lights-diagnostics).
