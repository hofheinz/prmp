# Webseiten

Im Reiter Web öffnet der Player Webseiten auf dem Fernseher, in seinem eigenen Browser (Chromium). Gedacht ist das für Seiten, die selbst live streamen, etwa Fußballspiele, die du abonniert hast. Du meldest dich auf diesem Gerät an und wählst dort das Video aus. Das Video läuft dann im Vollbild auf dem Fernseher, der Ton über die Tonausgabe des Players.

**Hinweis:** Der Reiter erscheint nur, wenn Webseiten in der Konfiguration des Players eingeschaltet sind (**[web] enabled = true**). Dazu müssen Chromium und cage auf dem Player installiert sein, siehe die Installationsanleitung. Streams mit Kopierschutz (DRM), wie bei Netflix oder Disney+, lassen sich nicht wiedergeben.

## So funktioniert es
- Tippe in der Liste auf eine Seite. Sie öffnet sich auf dem Fernseher, und auf diesem Gerät öffnet sich das **Touchpad**.
- Melde dich an und suche das Video. Mit diesem Gerät bewegst du den Zeiger auf dem Fernseher, klickst, blätterst und gibst Text ein (siehe unten). Videos, die die Seite von selbst abspielt, etwa Vorschauen, bleiben unberührt.
- Starte das gewünschte Video oder klicke es an. Tippe dann auf **Auf dem Fernseher ansehen**. Du kannst auch **▶** auf der TV-Fernbedienung drücken.
- Der Player übernimmt. Er zeigt das gewählte Video im Vollbild. Ist für die Seite **Außerhalb des Browsers abspielen** gewählt, spielt er das Video stattdessen wie einen Fernsehsender ab.

Auch die Mediatheken der Sender (ARD, ZDF und andere) lassen sich als Seiten öffnen. Schneller durchsuchst du sie unter [Online-Videos](online) → **Mediatheken**, wo ihre Sendungen sofort laufen.

Als gewählt gilt das Video, das du zuletzt gestartet oder angeklickt hast. Gibt es keines, ist es das größte Video der Seite. Verlässt du das Vollbild, bist du wieder bei der Auswahl und kannst ein anderes Video wählen.

## Seiten
Deine Seiten sind auf dem Player gespeichert. Daher sieht jedes gekoppelte Gerät dieselbe Liste.
- Tippe auf eine Seite, um sie auf dem Fernseher zu öffnen.
- Ziehe am Griff, um die Reihenfolge zu ändern. Das Menü einer Seite enthält **Bearbeiten**, **An den Anfang verschieben**, **Ans Ende verschieben** und **Löschen**.
- **+** fügt eine Seite hinzu. Die Link-Schaltfläche (**Adresse öffnen**) öffnet eine Adresse einmalig, ohne sie zu speichern.
- Die Lupe oben filtert die Liste nach Name und Adresse. Solange sie gefiltert ist, lässt sich die Reihenfolge nicht ändern.

Für jede Seite legst du fest:
- **Vollbild** legt fest, was beim Start der Wiedergabe geschieht. *Automatisch* betätigt die Vollbild-Schaltfläche der Seite, die der Player an ihrer Bezeichnung erkennt. Findet er keine, zeigt er das Video oder den Rahmen, in dem es läuft, im Vollbild an. *Video* zeigt immer das Video selbst im Vollbild, ohne die Bedienelemente der Seite. *Taste* drückt eine Taste, denn manche Seiten wechseln mit **f** ins Vollbild. *Schaltfläche* klickt auf das Element mit dem angegebenen CSS-Selektor. Das ist für Seiten gedacht, auf denen die automatische Erkennung nichts findet. *Aus* lässt die Seite unverändert.
- **Außerhalb des Browsers abspielen**: Der Browser ermittelt nur den Stream (HLS oder DASH) des gewählten Videos, und der Player spielt ihn wie einen Fernsehsender ab. Das läuft flüssiger und nutzt die Videoeinstellungen für Filme, also Anzeigemodus, HDR und Raumklang. Verwende das nur, wenn der Anbieter es erlaubt. Die Seite wird geschlossen, sobald der Stream läuft.
- **Automatisch starten**: Der Player übernimmt, sobald irgendein Video läuft, ohne **Auf dem Fernseher ansehen**. Das eignet sich für Seiten, die nur das gewünschte Video zeigen und keine Vorschauen.

Spielt der Player ein Video außerhalb des Browsers ab, wählt er von den Qualitätsstufen des Streams die beste, die er flüssig abspielen kann. Bei HEVC, das der Pi in Hardware dekodiert, ist das jede Größe. Bei anderen Formaten wie H.264 ist es höchstens 1080p. Die Konfiguration des Players kann eine andere Grenze setzen (**[web] stream_limit**). Steht der **Anzeigemodus** auf *Auto* ([Einstellungen](settings) → TV & Video), schaltet der Fernseher auf Auflösung und Bildrate dieser Stufe. Ein 1080p-Stream mit 60 Bildern pro Sekunde läuft dann zum Beispiel in 1080p mit 60 Hz, und der Fernseher skaliert ihn hoch statt des Players.

## Das Touchpad
Die Seite erscheint nur auf dem Fernseher, mit einem Mauszeiger. **Touchpad** macht dieses Gerät zum Touchpad dafür. Du findest es in „Läuft gerade“ und als Maus-Schaltfläche oben im Reiter Web.
- **Ein Finger** bewegt den Zeiger. Schnelle Bewegungen tragen ihn weiter. Der Zeiger verschwindet nach einigen Sekunden und erscheint wieder, sobald du das Touchpad berührst.
- **Antippen** klickt an der Stelle des Zeigers, etwa auf eine Anmelde-Schaltfläche, ein Spiel oder ein Feld. Landet der Klick in einem Textfeld, öffnet sich die Tastatur. In einem Passwortfeld bleibt der Text verborgen.
- **Zwei Finger** blättern den Teil der Seite unter dem Zeiger, nach oben und unten oder seitwärts, etwa durch eine Reihe von Spielen. Nach einem schnellen Wischen läuft die Seite weiter und wird langsamer. Eine Berührung des Touchpads hält sie an.
- **Langes Drücken**, bis das Gerät vibriert, und dann Bewegen hält die Maustaste gedrückt. So ziehst du einen Regler oder eine Zeitleiste.
- **Text** gibst du im Feld unter dem Touchpad ein. Er geht in das Feld, das du auf der Seite angeklickt hast. **Eingabe** sendet das Formular ab.
- Die Schaltflächen unter dem Touchpad: **Zurück**, **Vorwärts**, **Neu laden**, die Größe der Seite (**−**, **+** und die Prozentangabe, die zur Standardgröße zurückkehrt), **Eingabe**, **Zeichen löschen**, die Pfeiltasten, **Tab**, **Esc** sowie **Vollbild** und **Vollbild verlassen**.
- Oben: **Ansehen**, bis der Player übernommen hat, und die Link-Schaltfläche. Sie öffnet eine andere Adresse im selben Browser.
- Unter dem Titel: die Adresse der angezeigten Seite. Tippe darauf, um sie zu ändern und zu öffnen, oder kopiere sie mit der Schaltfläche daneben.
- **Zurück** geht zur vorigen Seite, aber nicht hinter die zuerst geöffnete Seite zurück; danach schließt sich ein Fenster, das die Seite geöffnet hat. **Vorwärts** kehrt dorthin zurück, wo du zurückgegangen bist.

Anmeldungen und Cookies bleiben im Browser des Players gespeichert. Meist musst du dich daher nur einmal anmelden. Jedes gekoppelte Gerät nutzt diese Anmeldungen dann ebenfalls. Kopple also nur Geräte von Personen, die deine Konten nutzen dürfen. Der Browser bietet weder an, Seiten zu übersetzen, noch Passwörter und Adressen zu speichern. Seiten können auch keine Benachrichtigungen anfordern, keine Kamera und kein Mikrofon nutzen und keine Dateien herunterladen. Solche Rückfragen würden außerhalb der Seite erscheinen, wo der Zeiger sie nicht erreicht.

## Die Größe der Seite
Auf einem Fernseher wirken Seiten, die wie auf einem Computerbildschirm dargestellt werden, vom Sofa aus klein. Der Player zeigt sie daher von vornherein größer an: 125 % in 1080p und 250 % in 4K. **[web] zoom** in der Konfiguration des Players legt eine andere Standardgröße fest. **+** und **−** ändern die Größe wie das Zoomen in einem Browser auf dem Computer. Die Seite ordnet sich neu an, und der Browser merkt sich die Größe für jede Website.

## Während eine Seite geöffnet ist
[Läuft gerade](now-playing) zeigt den Namen der Seite und ihren Zustand. Während der Auswahl bietet die Ansicht **Auf dem Fernseher ansehen** und das **Touchpad**. Hat der Player übernommen, gibt es das **Touchpad** und:
- **Abspielen/Pause** für das Video, **Stopp** (schließt die Seite), **Fernseher aus** und die Lautstärke,
- **Vollbild** und **Vollbild verlassen**.

Auch die TV-Fernbedienung funktioniert (HDMI-CEC):
- Die **Pfeiltasten** und **OK** bewegen sich durch die Seite und betätigen das ausgewählte Element.
- **Zurück** oder **Exit** verlässt das Vollbild oder geht eine Seite zurück.
- **▶** startet während der Auswahl die Wiedergabe auf dem Fernseher. Sonst wirken die Tasten für Wiedergabe, Pause und Stopp wie gewohnt.
- **CH+** und **CH−** blättern um eine Bildschirmseite.

Wie bei einem Film beendet das Öffnen einer Seite, was gerade läuft: Musik pausiert, und ein Film, ein Fernsehsender oder ein Radiosender stoppt. Schaltest du den Fernseher aus oder zeigt er einen anderen Eingang, wird die Seite geschlossen. Geht er wieder an, öffnet der Player die Seite erneut, wenn [Einstellungen](settings) → TV & Video → **Wenn der Fernseher wieder angeht** auf *Was lief* steht. Dasselbe gilt für *Fernsehen auf dem letzten Sender*, solange der Player kein Fernsehen hat.
