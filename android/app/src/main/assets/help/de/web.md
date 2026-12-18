# Webseiten

Der Tab „Web“. Der Player öffnet Webseiten im Vollbild auf dem Fernseher, in seinem eigenen Browser (Chromium): für Seiten, die selbst live streamen, etwa Fußballspiele, die du abonniert hast. Anmelden und auswählen tust du mit diesem Gerät; die Seite läuft auf dem Fernseher, ihr Ton über die Tonausgabe des Players.

**Hinweis:** Den Tab gibt es nur, wenn die Konfiguration des Players Webseiten einschaltet (**[web] enabled = true**, mit Chromium und cage auf dem Player installiert; siehe die Installationsanleitung). Streams mit Kopierschutz (DRM, wie bei Netflix oder Disney+) laufen nicht.

## Seiten
Deine Seiten (Lesezeichen), auf dem Player gespeichert, sodass jedes gekoppelte Gerät dieselbe Liste sieht. Tippe auf eine Seite, um sie auf dem Fernseher zu öffnen. Ziehe am Griff, um die Reihenfolge zu ändern; das Menü ändert eine Seite, schiebt sie nach oben oder entfernt sie. **+** fügt eine Seite hinzu, die Link-Schaltfläche öffnet eine Adresse einmal, ohne sie zu behalten.

Für jede Seite wählst du:
- **Vollbild**: was passiert, sobald das Video läuft. **Automatisch** drückt die Vollbild-Schaltfläche der Seite (an ihrem Namen erkannt), sonst zeigt es das Video (oder den Rahmen, in dem es läuft) im Vollbild. **Video** zeigt immer das Video selbst im Vollbild, ohne die Bedienelemente der Seite. **Taste** drückt eine Taste (manche Seiten gehen mit **f** ins Vollbild). **Schaltfläche** klickt auf das Element mit dem CSS-Selektor, den du angibst – für Seiten, auf denen die automatische Art nichts findet. **Aus** lässt die Seite, wie sie ist.
- **Stream an mpv übergeben**: Der Browser findet nur den Stream der Seite (HLS oder DASH) und gibt ihn an mpv, das ihn wie einen Fernsehsender abspielt: flüssiger, mit den Videoeinstellungen der Filme (Bildmodus, HDR, Surround). Nutze das nur, wo die Seite es erlaubt; die Seite schließt sich, sobald mpv spielt.

## Die Seite auf diesem Gerät
**Seite auf diesem Gerät** (unter „Läuft gerade“ oder die Hand-Schaltfläche oben im Tab) zeigt die Seite, wie sie auf dem Fernseher aussieht, mehrmals pro Sekunde aufgefrischt:
- **Tippe** auf das Bild, um dort zu klicken (eine Anmelde-Schaltfläche, ein Spiel, ein Feld).
- **Wische** nach oben oder unten, um zu blättern.
- **Tippe** Text in das Feld darunter: Er geht in das Feld, auf das du auf der Seite getippt hast; **Eingabe** schickt das Formular ab.
- Die Schaltflächen darunter: zurück, neu laden, Eingabe, Zeichen löschen, die Pfeiltasten, Tab, Esc und Vollbild an oder aus.
- Die Link-Schaltfläche oben öffnet eine andere Adresse im selben Browser.

Anmeldungen und Cookies bleiben im Browser des Players, du meldest dich also meist nur einmal an.

## Während eine Seite offen ist
[Läuft gerade](now-playing) zeigt den Namen der Seite und was sie zeigt, mit:
- **Wiedergabe/Pause** des Videos der Seite, **Stopp** (schließt die Seite) und der Lautstärke.
- **Vollbild** an oder aus.

Die Fernbedienung des Fernsehers geht auch (HDMI-CEC): Die **Pfeile** und **OK** bewegen sich durch die Seite und drücken, was ausgewählt ist, **Zurück** oder **Exit** verlassen das Vollbild (oder gehen eine Seite zurück), **Wiedergabe**, **Pause** und **Stopp** wirken wie gewohnt, **CH+**/**CH−** blättern um eine Bildschirmseite.

Wie ein Film beendet eine Seite, was läuft: Musik pausiert, ein Film, Fernsehsender oder das Radio endet. Wird der Fernseher ausgeschaltet (oder zeigt er einen anderen Eingang), schließt sich die Seite; geht er wieder an, öffnet der Player die Seite wieder, wenn **Wenn der Fernseher wieder angeht** auf *Was lief* steht (oder auf Fernsehen, solange der Player kein Fernsehen hat; siehe [Einstellungen](settings)).
