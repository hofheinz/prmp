# Webseiten

Der Tab „Web“. Der Player öffnet Webseiten auf dem Fernseher, in seinem eigenen Browser (Chromium). Gedacht ist das für Seiten, die selbst live streamen, etwa Fußballspiele, die du abonniert hast. Anmeldung und Auswahl des Videos erfolgen auf diesem Gerät. Das Video läuft dann im Vollbild auf dem Fernseher, der Ton über die Tonausgabe des Players.

**Hinweis:** Der Tab erscheint nur, wenn Webseiten in der Konfiguration des Players eingeschaltet sind (**[web] enabled = true**, mit Chromium und cage auf dem Player installiert; siehe die Installationsanleitung). Streams mit Kopierschutz (DRM, wie bei Netflix oder Disney+) lassen sich nicht wiedergeben.

## Ablauf
1. Tippe in der Liste auf eine Seite. Sie öffnet sich auf dem Fernseher, und hier öffnet sich **Seite auf diesem Gerät**.
2. Melde dich an und suche das Video: Tippen, Blättern und Texteingabe erfolgen auf diesem Gerät (siehe unten). Videos, die die Seite von selbst abspielt, etwa Vorschauen, bleiben unberührt.
3. Starte das gewünschte Video oder tippe es nur an und tippe dann auf **Auf dem Fernseher ansehen**. Alternativ drückst du **▶** auf der Fernbedienung des Fernsehers.
4. Der Player übernimmt: Er zeigt das gewählte Video im Vollbild oder gibt, wenn **Stream an mpv übergeben** eingestellt ist, dessen Stream mit mpv wieder.

Als gewählt gilt das Video, das du zuletzt gestartet oder angetippt hast, andernfalls das größte Video der Seite. Wird das Vollbild verlassen, geht es mit Schritt 2 weiter, sodass du ein anderes Video wählen kannst.

## Seiten
Deine Seiten (Lesezeichen) sind auf dem Player gespeichert, daher sieht jedes gekoppelte Gerät dieselbe Liste. Tippe auf eine Seite, um sie auf dem Fernseher zu öffnen. Mit dem Griff änderst du die Reihenfolge. Über das Menü lässt sich eine Seite ändern, nach oben verschieben oder entfernen. **+** fügt eine Seite hinzu; die Link-Schaltfläche öffnet eine Adresse einmalig, ohne sie zu speichern.

Für jede Seite legst du fest:
- **Vollbild**: was beim Start der Wiedergabe geschieht. **Automatisch** betätigt die Vollbild-Schaltfläche der Seite (an ihrer Bezeichnung erkannt) oder zeigt andernfalls das Video (oder den Rahmen, in dem es läuft) im Vollbild an. **Video** zeigt immer das Video selbst im Vollbild an, ohne die Bedienelemente der Seite. **Taste** drückt eine Taste (manche Seiten wechseln mit **f** ins Vollbild). **Schaltfläche** klickt auf das Element mit dem angegebenen CSS-Selektor, für Seiten, auf denen die automatische Erkennung nichts findet. **Aus** lässt die Seite unverändert.
- **Stream an mpv übergeben**: Der Browser ermittelt nur den Stream (HLS oder DASH) des gewählten Videos und übergibt ihn an mpv, das ihn wie einen Fernsehsender wiedergibt: flüssiger und mit den Videoeinstellungen für Filme (Bildmodus, HDR, Surround). Nur verwenden, wenn der Anbieter dies erlaubt. Die Seite wird geschlossen, sobald mpv die Wiedergabe übernimmt.
- **Automatisch starten**: Der Player übernimmt, sobald irgendein Video läuft, ohne **Auf dem Fernseher ansehen**. Geeignet für Seiten, die nur das gewünschte Video zeigen und keine Vorschauen.

## Die Seite auf diesem Gerät
**Seite auf diesem Gerät** (unter „Läuft gerade“ oder über die Hand-Schaltfläche oben im Tab) zeigt die Seite so, wie sie auf dem Fernseher erscheint, und wird mehrmals pro Sekunde aktualisiert:
- **Tippen** auf das Bild klickt an dieser Stelle (etwa auf eine Anmelde-Schaltfläche, ein Spiel oder ein Feld). Beim Antippen eines Textfelds öffnet sich die Tastatur; bei einem Passwortfeld wird der Text verborgen.
- **Wischen** nach oben oder unten blättert.
- **Text** gibst du im Feld unter dem Bild ein. Er wird in das Feld übertragen, das du auf der Seite angetippt hast; **Eingabe** sendet das Formular ab.
- Die Schaltflächen darunter: zurück, neu laden, Eingabe, Zeichen löschen, die Pfeiltasten, Tab, Esc sowie Vollbild ein und aus.
- Oben: **Ansehen** (bis der Player übernommen hat) und die Link-Schaltfläche, die eine andere Adresse im selben Browser öffnet.

Anmeldungen und Cookies bleiben im Browser des Players gespeichert; in der Regel ist die Anmeldung daher nur einmal nötig.

## Während eine Seite geöffnet ist
[Läuft gerade](now-playing) zeigt den Namen der Seite und ihren Zustand. Während der Auswahl stehen **Seite auf diesem Gerät** und **Auf dem Fernseher ansehen** zur Verfügung. Hat der Player übernommen, gibt es:
- **Wiedergabe/Pause** des Videos, **Stopp** (schließt die Seite) und die Lautstärke.
- **Vollbild** ein und aus.

Auch die Fernbedienung des Fernsehers lässt sich verwenden (HDMI-CEC). Die **Pfeiltasten** und **OK** bewegen sich durch die Seite und betätigen das ausgewählte Element. **Zurück** oder **Exit** verlassen das Vollbild (oder gehen eine Seite zurück). **▶** startet während der Auswahl die Wiedergabe auf dem Fernseher; ansonsten wirken **Wiedergabe**, **Pause** und **Stopp** wie gewohnt. **CH+**/**CH−** blättern um eine Bildschirmseite.

Wie bei einem Film wird beim Öffnen einer Seite beendet, was gerade läuft: Musik pausiert, ein Film, Fernsehsender oder Radiosender stoppt. Wird der Fernseher ausgeschaltet (oder zeigt er einen anderen Eingang), wird die Seite geschlossen. Wird er wieder eingeschaltet, öffnet der Player die Seite erneut, wenn **Wenn der Fernseher wieder angeht** auf *Was lief* steht (oder auf Fernsehen, solange der Player kein Fernsehen hat; siehe [Einstellungen](settings)).
