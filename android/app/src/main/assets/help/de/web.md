# Webseiten

Der Tab „Web“. Der Player öffnet Webseiten auf dem Fernseher, in seinem eigenen Browser (Chromium). Gedacht ist das für Seiten, die selbst live streamen, etwa Fußballspiele, die du abonniert hast. Anmeldung und Auswahl des Videos erfolgen auf diesem Gerät. Das Video läuft dann im Vollbild auf dem Fernseher, der Ton über die Tonausgabe des Players.

**Hinweis:** Der Tab erscheint nur, wenn Webseiten in der Konfiguration des Players eingeschaltet sind (**[web] enabled = true**, mit Chromium und cage auf dem Player installiert; siehe die Installationsanleitung). Streams mit Kopierschutz (DRM, wie bei Netflix oder Disney+) lassen sich nicht wiedergeben.

## Ablauf
1. Tippe in der Liste auf eine Seite. Sie öffnet sich auf dem Fernseher, und hier öffnet sich das **Touchpad**.
2. Melde dich an und suche das Video: Zeiger bewegen, Klicken, Blättern und Texteingabe erfolgen mit diesem Gerät (siehe unten). Videos, die die Seite von selbst abspielt, etwa Vorschauen, bleiben unberührt.
3. Starte das gewünschte Video oder klicke es nur an und tippe dann auf **Auf dem Fernseher ansehen**. Alternativ drückst du **▶** auf der Fernbedienung des Fernsehers.
4. Der Player übernimmt: Er zeigt das gewählte Video im Vollbild oder gibt, wenn **Stream an mpv übergeben** eingestellt ist, dessen Stream mit mpv wieder.

Als gewählt gilt das Video, das du zuletzt gestartet oder angeklickt hast, andernfalls das größte Video der Seite. Wird das Vollbild verlassen, geht es mit Schritt 2 weiter, sodass du ein anderes Video wählen kannst.

## Seiten
Deine Seiten (Lesezeichen) sind auf dem Player gespeichert, daher sieht jedes gekoppelte Gerät dieselbe Liste. Tippe auf eine Seite, um sie auf dem Fernseher zu öffnen. Mit dem Griff änderst du die Reihenfolge. Über das Menü lässt sich eine Seite ändern, nach oben verschieben oder entfernen. **+** fügt eine Seite hinzu; die Link-Schaltfläche öffnet eine Adresse einmalig, ohne sie zu speichern.

Für jede Seite legst du fest:
- **Vollbild**: was beim Start der Wiedergabe geschieht. **Automatisch** betätigt die Vollbild-Schaltfläche der Seite (an ihrer Bezeichnung erkannt) oder zeigt andernfalls das Video (oder den Rahmen, in dem es läuft) im Vollbild an. **Video** zeigt immer das Video selbst im Vollbild an, ohne die Bedienelemente der Seite. **Taste** drückt eine Taste (manche Seiten wechseln mit **f** ins Vollbild). **Schaltfläche** klickt auf das Element mit dem angegebenen CSS-Selektor, für Seiten, auf denen die automatische Erkennung nichts findet. **Aus** lässt die Seite unverändert.
- **Stream an mpv übergeben**: Der Browser ermittelt nur den Stream (HLS oder DASH) des gewählten Videos und übergibt ihn an mpv, das ihn wie einen Fernsehsender wiedergibt: flüssiger und mit den Videoeinstellungen für Filme (Bildmodus, HDR, Surround). Nur verwenden, wenn der Anbieter dies erlaubt. Die Seite wird geschlossen, sobald mpv die Wiedergabe übernimmt. Von den Qualitätsstufen des Streams wählt der Player die beste, die er flüssig wiedergeben kann: jede Größe bei HEVC, das der Pi in Hardware dekodiert, und bis 1080p bei anderen Formaten wie H.264 (die Konfiguration des Players kann eine andere Grenze setzen: **[web] stream_limit**). Bei der Bildmodus-Einstellung **Automatisch** schaltet der Fernseher dann auf Auflösung und Bildrate dieser Stufe: Ein 1080p-Stream mit 60 Bildern pro Sekunde läuft in 1080p mit 60 Hz, und der Fernseher skaliert ihn hoch statt des Players.
- **Automatisch starten**: Der Player übernimmt, sobald irgendein Video läuft, ohne **Auf dem Fernseher ansehen**. Geeignet für Seiten, die nur das gewünschte Video zeigen und keine Vorschauen.

## Das Touchpad
Die Seite erscheint nur auf dem Fernseher, mit einem Mauszeiger. **Touchpad** (unter „Läuft gerade“ oder über die Maus-Schaltfläche oben im Tab) macht dieses Gerät zum Touchpad dafür:
- **Ein Finger** bewegt den Zeiger; schnelle Bewegungen tragen ihn weiter. Der Zeiger verschwindet nach einigen Sekunden und erscheint wieder, sobald du das Touchpad berührst.
- **Antippen** klickt an der Stelle des Zeigers (etwa auf eine Anmelde-Schaltfläche, ein Spiel oder ein Feld). Landet der Klick in einem Textfeld, öffnet sich die Tastatur; bei einem Passwortfeld wird der Text verborgen.
- **Zwei Finger** blättern den Teil der Seite unter dem Zeiger, nach oben und unten oder seitwärts (etwa eine Reihe von Spielen). Nach einem schnellen Wischen läuft die Seite weiter und wird langsamer; eine Berührung des Touchpads hält sie an.
- **Langes Drücken**, bis das Gerät vibriert, und dann Bewegen hält die Maustaste gedrückt, etwa um einen Regler oder eine Zeitleiste zu ziehen.
- **Text** gibst du im Feld unter dem Touchpad ein. Er wird in das Feld übertragen, das du auf der Seite angeklickt hast; **Eingabe** sendet das Formular ab.
- Die Schaltflächen darunter: zurück, neu laden, die Größe der Seite (**−**, **+** und die Prozentangabe, die zur Standardgröße zurückkehrt), Eingabe, Zeichen löschen, die Pfeiltasten, Tab, Esc sowie Vollbild ein und aus.
- **Die Größe der Seite**: Auf einem Fernseher wirken Seiten, die wie auf einem Computerbildschirm dargestellt werden, vom Sofa aus klein. Der Player zeigt sie daher von vornherein größer an (125 % in 1080p, 250 % in 4K; **[web] zoom** in der Konfiguration legt eine andere Standardgröße fest). **+** und **−** ändern die Größe wie das Zoomen in einem Desktop-Browser: Die Seite ordnet sich neu an, und der Browser merkt sich die Größe für jede Website.
- Oben: **Ansehen** (bis der Player übernommen hat) und die Link-Schaltfläche, die eine andere Adresse im selben Browser öffnet.

Anmeldungen und Cookies bleiben im Browser des Players gespeichert; in der Regel ist die Anmeldung daher nur einmal nötig. Der Browser bietet weder das Übersetzen von Seiten noch das Speichern von Passwörtern und Adressen an, und Seiten können keine Benachrichtigungen anfordern: Solche Rückfragen erschienen außerhalb der Seite, wo der Zeiger sie nicht erreicht.

## Während eine Seite geöffnet ist
[Läuft gerade](now-playing) zeigt den Namen der Seite und ihren Zustand. Während der Auswahl stehen **Auf dem Fernseher ansehen** und das **Touchpad** zur Verfügung. Hat der Player übernommen, gibt es das **Touchpad** und:
- **Wiedergabe/Pause** des Videos, **Stopp** (schließt die Seite) und die Lautstärke.
- **Vollbild** ein und aus.

Auch die Fernbedienung des Fernsehers lässt sich verwenden (HDMI-CEC). Die **Pfeiltasten** und **OK** bewegen sich durch die Seite und betätigen das ausgewählte Element. **Zurück** oder **Exit** verlassen das Vollbild (oder gehen eine Seite zurück). **▶** startet während der Auswahl die Wiedergabe auf dem Fernseher; ansonsten wirken **Wiedergabe**, **Pause** und **Stopp** wie gewohnt. **CH+**/**CH−** blättern um eine Bildschirmseite.

Wie bei einem Film wird beim Öffnen einer Seite beendet, was gerade läuft: Musik pausiert, ein Film, Fernsehsender oder Radiosender stoppt. Wird der Fernseher ausgeschaltet (oder zeigt er einen anderen Eingang), wird die Seite geschlossen. Wird er wieder eingeschaltet, öffnet der Player die Seite erneut, wenn **Wenn der Fernseher wieder angeht** auf *Was lief* steht (oder auf Fernsehen, solange der Player kein Fernsehen hat; siehe [Einstellungen](settings)).
