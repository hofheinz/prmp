# Routinen

Eine Routine ändert die Lampen eines oder mehrerer Räume zu einer festen Zeit, an den Tagen, die du wählst, oder nur, wenn du sie startest. Routinen laufen auf dem Player. Sie funktionieren also auch, wenn dein Handy aus oder unterwegs ist.

## Arten
- **Lichtwecker**: Die Lampen gehen sehr schwach und warm an und werden langsam heller, wie ein Sonnenaufgang. Zur eingestellten Zeit erreichen sie die Helligkeit und das Weiß, die du gewählt hast. Mit 20 Minuten Überblenden und 07:00 beginnen sie um 06:40.
- **Einschlafen**: Ab der eingestellten Zeit werden die Lampen, die an sind, langsam dunkler und gehen dann aus. Lampen, die aus sind, bleiben aus.
- **Szene**: ruft eine Szene eines Raums ab.
- **Atmosphäre**: startet eine [Atmosphäre](lights-atmospheres) in den Räumen.
- **Ausschalten**: schaltet die Räume aus.

## Eine Routine anlegen
Das Menü des Reiters Licht führt zu **Routinen**. **+** fragt nach der Art und füllt passende Werte ein, die du ändern kannst. **Speichern** oben behält die Routine. Gehst du mit Änderungen zurück, die nicht gespeichert sind, fragt die App nach.
- **Name** und **Räume** (eine Szene gehört zu einem Raum).
- Beim Lichtwecker: wie lange das Überblenden dauert (bis zu 2 Stunden), Helligkeit und Weiß am Ende und die Helligkeit am Anfang. Die meisten Lampen sind bei 1 sehr schwach. Bleiben deine am Anfang noch dunkel oder springen sie beim Einschalten, erhöhe die Helligkeit am Anfang etwas.
- **Wann**: an Wochentagen (hake die Tage an), **einmal** an einem Datum oder **nur von Hand**.
- **Nur wenn die Lampen aus sind**: Ist zu der Zeit eine Lampe in den Räumen an, läuft die Routine an diesem Tag nicht. Beim Lichtwecker ist das eingeschaltet, damit er nicht übernimmt, wenn du schon auf bist.
- **Danach ausschalten**: Die Räume gehen eine Weile nach dem Ende der Routine aus (5 Minuten bis 4 Stunden), außer du änderst die Lampen vorher. Praktisch für einen Lichtwecker an einem Tag, an dem du nicht da bist.

## Von Hand starten
Jede Routine lässt sich jederzeit starten: mit **Jetzt starten** beim Bearbeiten oder im Menü der Routine oder mit einer Schaltfläche im [Widget](lights) (ein Tippen startet sie, ein weiteres beendet sie). Eine Routine **nur von Hand** läuft nur so. Von Hand gestartet beginnt das Überblenden jetzt und dauert so lange wie eingestellt, und die Routine läuft auch, wenn die Lampen an sind.

**Ausprobieren** zeigt die Routine in Kurzform: Überblenden dauert 30 Sekunden, eine Szene, Atmosphäre oder das Ausschalten 10 Sekunden. Danach sind die Lampen wieder wie vorher.

In der Ansicht zum Bearbeiten werden deine Änderungen dabei zuerst gespeichert. Die Schaltflächen heißen dann **Speichern und ausprobieren** und **Speichern und jetzt starten**.

## Während eine Routine läuft
Die Seite des Raums und die Liste der Routinen zeigen sie an, mit ihrem Fortschritt und **Beenden**. Beenden lässt die Lampen, wie sie sind (beim Ausprobieren werden sie wiederhergestellt).

Du behältst immer die Kontrolle: Änderst du die Lampen ihrer Räume, endet eine Routine. Das gilt für die App, das Widget, eine Szene, eine Atmosphäre und eine [Fernbedienung](lights-remotes). Beim Lichtwecker bringt die Taste **Ein** der Fernbedienung die Lampen sofort ans Ende; **Aus** schaltet sie aus und beendet die Routine. Ein Lichtwecker oder Einschlafen beendet eine Atmosphäre in seinen Räumen. Folgen die Lampen eines Raums gerade der Musik, wartet die Routine auf sie.

## Auslassen und ausschalten
- **Nächstes Mal auslassen** im Menü einer Routine lässt nur den nächsten Lauf aus (für den Urlaub). Die Liste zeigt den ausgelassenen Lauf und den danach. **Nächstes Mal doch ausführen** nimmt das zurück.
- Der Schalter neben einer Routine schaltet sie aus und an. Eine Routine **einmal** schaltet sich nach ihrem Lauf selbst aus.

## Gut zu wissen
- Die Zeiten sind die Ortszeit des Players, mit Sommer- und Winterzeit. Auch in der Nacht der Zeitumstellung endet der Lichtwecker zur eingestellten Zeit.
- War der Player zur Zeit aus oder startete neu, wird die Routine nicht nachgeholt. Ein Überblenden, das beim Neustart lief, geht weiter.
- Der Player braucht die richtige Uhrzeit. Wird seine Uhr nicht über das Netz gestellt, zeigt die App eine Warnung.
- Auf dem Player listet **prmpctl lights routines** die Routinen mit ihrem nächsten Lauf auf, und **prmpctl lights routines start|try|stop|skip NAME** tut dasselbe wie die App.
- Lampen, die nur dimmbar sind, blenden die Helligkeit über. Lampen mit Weiß oder Farbe wechseln zusätzlich von warm zum gewählten Weiß. Bevor der Lichtwecker eine Lampe einschaltet, stellt er zuerst die Farbe ein. So blitzen die meisten Lampen nicht in ihrer letzten Farbe auf.
