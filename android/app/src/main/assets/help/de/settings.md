# Einstellungen
Die Einstellungen haben vier Reiter: **App** für dieses Gerät, **Musik & Klang**, **TV & Video** und **Player** für den Player selbst. **TV & Video** gibt es nur, wenn beim Player dafür etwas einzustellen ist.

## App
Wie die App aussieht und sich bedienen lässt. Diese Einstellungen gelten nur für dieses Gerät.

**Darstellung**
- **Hell oder dunkel**: *Hell*, *Dunkel* oder *Wie in Android eingestellt*.
- **Farben**: *Passend zum Hintergrundbild* (ab Android 12) oder eine von mehreren festen Farbpaletten.
- **Schwarzer Hintergrund**: Schwarz statt Dunkelgrau im dunklen Modus. Das spart bei OLED-Bildschirmen Strom.
- **Animationen**: *Normal* folgt der Animationsgeschwindigkeit von Android. Sind Animationen in den Bedienungshilfen oder Entwickleroptionen von Android entfernt, bewegt sich auch hier nichts. *Weniger* wechselt Ansichten mit kurzem Überblenden, auch beim Zurückgehen, und Listeneinträge gleiten nicht mehr an ihren Platz. *Aus* wechselt Ansichten sofort.
- **Größe der Oberfläche**: *Automatisch* wählt eine Größe passend zu diesem Bildschirm. Du kannst auch eine feste Größe in Prozent wählen.

**Ansichten**
- **Ansicht „Läuft gerade“**: die Schaltflächen der Ansicht [Läuft gerade](now-playing), ihre Reihen und Reihenfolge sowie die Details.
- **Alben anzeigen als** und **Filme & Serien anzeigen als**: *Kacheln* mit großen Bildern oder eine *Liste* mit einem Eintrag je Zeile, sodass mehr auf den Bildschirm passt.
- **Warteschlange neben anderen Ansichten**: Auf breiten Bildschirmen, etwa einem Tablet im Querformat, bleibt die [Warteschlange](queue) neben den anderen Ansichten stehen.

**Bedienung**
- **Tippen auf einen Titel**, **Langes Drücken auf Titel oder Album** sowie langes Drücken und Wischen in Warteschlange und Playlists: was diese Gesten jeweils bewirken, z. B. das Album ab diesem Titel abspielen oder das Menü zeigen.
- **Lautstärketasten**: worauf die Lautstärketasten dieses Geräts wirken. *Ausgabegerät* (die Voreinstellung) wirkt wie die Lautstärke-Schaltflächen in Läuft gerade. *Eigene Lautstärke des Players* ändert stattdessen die Lautstärke des Players. *Dieses Gerät* überlässt die Tasten diesem Gerät. Mit **Auch außerhalb der App** wirken sie auch bei gesperrtem Bildschirm oder wenn eine andere App im Vordergrund ist, solange etwas spielt.

**Über**: die Version und die Lizenz der App sowie ein Link zum **Quellcode**.

## Musik & Klang
**Klang**: auf dem Player gespeichert, für alle Geräte.
- **5.1-Surround**: Der Player rechnet Stereo für die Soundbar auf 5.1 hoch. **Raumklang** wählt eine Voreinstellung und passt sie fein an (siehe [Raumklang](surround)).
- **Licht zur Musik**: Zigbee-Lampen, die der Musik folgen (siehe [Licht zur Musik](lights-music)).
- **Lautstärkeangleichung** (ReplayGain): *Automatisch* gleicht pro Album an, bei Zufallswiedergabe pro Titel. Weitere Möglichkeiten sind *Album*, *Titel* und *Aus*.

**Intelligente Zufallswiedergabe**: nur für dieses Gerät.
- **Vorlieben und Hörverlauf** öffnet die [intelligente Zufallswiedergabe](smart-shuffle). Der Eintrag zeigt, wie viele Wiedergaben dieses Gerät aufgezeichnet hat.

**Liedtexte und MusicBrainz**: nur für dieses Gerät. Dieses Gerät holt sie, nicht der Player.
- **Liedtexte von LRCLIB**: sucht fehlende [Liedtexte](lyrics) auf lrclib.net, wenn du sie öffnest. Die Anfrage stellt dieses Gerät, nicht der Player.
- **Geholte Liedtexte vergessen**: entfernt die online gesuchten Liedtexte vom Player.
- **MusicBrainz in der App**: zeigt Seiten von [MusicBrainz](musicbrainz) in der App. Dieses Gerät holt sie.

## TV & Video
Diese Einstellungen liegen auf dem Player und gelten für alle Geräte.

**Video**
- **Untertitel beim Start**: ob Filme mit Untertiteln beginnen. *Aus*, *Nur erzwungene* (die Voreinstellung) oder *An*. *Nur erzwungene* zeigt nur die Stellen in einer anderen Sprache, wenn der Film eine solche Spur hat. Welche Spur der Player wählt, bestimmt seine Liste bevorzugter Sprachen. Im Untertitel-Menü eines laufenden Films kannst du die Untertitel jederzeit ändern.
- **Anzeigemodus**: der HDMI-Modus, auf den der Player den Fernseher für Videos stellt. *Auto* (die Voreinstellung) stellt den Fernseher vor jedem Film auf dessen Bildrate: eine Blu-ray auf 23,98 oder 24 Hz (ohne Ruckeln), eine PAL-DVD oder europäisches Fernsehen auf 50 Hz, eine NTSC-DVD auf 59,94 Hz. Die Auflösung ist 1080p, bei einem 4K-Film 4K. Kleinere Bilder (DVDs, 720p) skaliert der Player selbst. Das sieht meist besser aus als die Skalierung des Fernsehers. Bei Online-Videos ist die Bildrate schon vor dem Start bekannt: Ein Video mit 25 Bildern pro Sekunde läuft mit 50 Hz, eines mit 30 mit 60 Hz. Fernsehsender nutzen den Modus, den der Player beim letzten Abspielen erkannt hat. Ein fester Modus (einer der Modi, die der Fernseher anbietet) gilt für jedes Video. Beim Wechsel des Modus wird das Bild des Fernsehers kurz dunkel. Der Player wechselt den Modus deshalb, solange der Bildschirm noch schwarz ist.
- **Schwarze Balken**: Filme auf DVD haben oft schwarze Balken im Bild, oben und unten oder an den Seiten. Auf einem breiten Fernseher wirkt das Bild dann klein. Der Player erkennt die Balken nach etwa zehn Sekunden und schneidet sie weg: *Bei DVDs entfernen* (die Voreinstellung), *Wann immer möglich entfernen* oder *Behalten*. Das geht nur bei Bildern, die der Player in Software dekodiert: bei allen DVDs und den meisten Fernsehsendern, aber nicht bei HEVC. In [Läuft gerade](now-playing) tut der Zoom (*Schwarze Balken entfernt*) dasselbe auf Wunsch.
- **Online-Playlists automatisch weiter**: Eine Playlist mit [Online-Videos](online) geht von selbst zum nächsten Video weiter. Suchergebnisse, Favoriten und der Verlauf halten nach jedem Video an.

**Fernseher und Fernbedienung**
- **Tasten der TV-Fernbedienung**: Die Pfeiltasten, OK, Zurück, die Lautstärketasten und die Farbtasten der TV-Fernbedienung können tun, was eine Schaltfläche in [Läuft gerade](now-playing) tut. Zum Beispiel können **Nach oben** und **Nach unten** um 1 min zurück- und vorspringen oder den Zoom umschalten, und **OK** kann die Position zeigen. Tasten auf *Wie üblich* tun, was sie immer tun. Die Pfeiltasten springen um 10 s, und die Lautstärketasten ändern die Lautstärke. OK schaltet zwischen Abspielen und Pause um. Während ein Sender läuft, öffnet OK stattdessen das Programm auf dem Fernseher (siehe [Fernsehen](tv)), und Zurück führt zum letzten Sender. Die Farbtasten zeigen den [Videotext](teletext), während ein Sender läuft. Viele Fernseher behalten die Lautstärketasten für sich und geben sie nicht an den Player weiter. Eine Bluetooth-Fernbedienung am Player selbst bringt ihre Tasten Ein/Aus, Home, Einstellungen, Info und Untertitel sowie bis zu vier App-Tasten mit. Die Ein/Aus-Taste schaltet den Fernseher ein und aus (*Fernseher ein- oder ausschalten*). Sind [Infoseiten](info-pages) eingerichtet, kann eine Taste jede von ihnen zeigen. Wie du eine Bluetooth-Fernbedienung einrichtest, steht in den Installationshinweisen des Players (INSTALL.md).
- **Lautstärke auf dem Fernseher anzeigen**: Ändert sich die Lautstärke, zeigt der Fernseher sie zwei Sekunden lang an, über Filmen, Fernsehen, Online-Videos und Webseiten. Bei Musik und Radio gibt es kein Bild, auf dem sie erscheinen könnte. Schalte das aus, wenn dein Fernseher die Lautstärke selbst anzeigt. Mit HDMI-CEC fragt der Player den Fernseher oder die Soundbar nach der Lautstärke. Viele antworten nicht; dann zeigt der Fernseher nur *Lauter*, *Leiser* oder *Stumm an oder aus*.
- **Wenn der Fernseher ausgeht, während ein Film oder Musik läuft**: Das gilt auch, wenn der Fernseher zu einem anderen Eingang oder einer App wechselt. *Pausieren* (die Voreinstellung) oder *Stoppen*. Mit *Nach automatischem Standby wieder einschalten* schaltet der Player den Fernseher wieder ein, wenn dieser nach Stunden ohne Tastendruck von selbst in den Standby gegangen ist. Die Wiedergabe läuft dann weiter. Hast du den Fernseher selbst ausgeschaltet, pausiert die Wiedergabe. Fernsehen, Radio und Webseiten stoppen immer.
- **Wenn der Fernseher wieder angeht**: *Fernsehen auf dem letzten Sender* (die Voreinstellung) startet das Fernsehen. Ein Film behält dabei seine Position. *Was lief* startet Fernsehen, Radio oder eine [Webseite](web) neu, und ein Film oder Musik wartet pausiert an der bisherigen Stelle. *Ein leerer Bildschirm* startet nichts, und ein pausierter Film oder pausierte Musik stoppt. Die Stelle bleibt dabei erhalten.
- **Wenn der Fernseher angeht und vorher nichts lief**: *Nichts* (die Voreinstellung) lässt den Bildschirm schwarz. *Fernsehen auf dem letzten Sender* startet das Fernsehen mit dem zuletzt gesehenen Sender oder, wenn noch keiner gesehen wurde, mit dem ersten. *Radio mit dem letzten Sender* startet das [Radio](radio). Zeigte der Fernseher vorher ein anderes Gerät, startet es erst, wenn er den Player zeigt. Startet der Player neu, während der Fernseher schon an ist, beginnt nichts von selbst. Beide Einstellungen gelten auch für **Fernseher an** auf [Läuft gerade](now-playing).

**Infoseiten** öffnet die [Infoseiten](info-pages): Wetter, Fußball, Spritpreise und Autobahnen für den Fernseher. Der Stift oben öffnet ihre Einrichtung.

**TV-Programm**: die Adresse, von der der Player das TV-Programm holt, wie oft, und welche Details er ergänzt (siehe [Fernsehen](tv)). Er holt es nur auf Anfrage oder nach diesem Zeitplan.

## Player
**Player**
- Alle Player, mit denen dieses Gerät gekoppelt ist, mit Namen (ihrem Hostnamen oder dem Namen, den du ihnen gegeben hast) und Adresse. Die App bedient jeweils einen. Der Punkt markiert ihn, mit seiner Version (prmpd …) und ob dieses Gerät mit ihm verbunden ist.
- Tippe auf einen anderen Player, um zu ihm zu wechseln. Die App zeigt dann „Läuft gerade“, die Bibliothek, das Licht und die Einstellungen dieses Players (siehe [Mehrere Player](pairing)).
- Das Menü (⋮) eines Players: **Umbenennen** gibt ihm einen Namen, nur auf diesem Gerät. **Dieses Gerät entkoppeln**: Dieser Player vergisst dieses Gerät. Um ihn wieder zu verwenden, kopple es erneut mit **prmpctl pair**. Sind weitere Player gekoppelt, bedient die App danach den ersten von ihnen.
- **Mit einem weiteren Player koppeln** öffnet das Koppeln. Koppelst du einen Player erneut (etwa nachdem er neu eingerichtet wurde), ersetzt das seine Kopplung.
- **Fingerabdruck des Zertifikats**: der Fingerabdruck des Zertifikats des bedienten Players. Dieses Gerät hat ihn beim Koppeln geprüft.
- **Rolle dieses Geräts**: auf dem bedienten Player, **Administrator** oder **Steuerung** (siehe [Geräte koppeln und Rollen](pairing)).

**Bibliothek**
- Die Zahl der Interpreten, Alben und Titel. **Neu einlesen** durchsucht den Musikordner erneut. Filme liest du mit der Schaltfläche **Neu einlesen** (dem kreisförmigen Pfeil) oben im Reiter Filme neu ein.
- **Alle fehlenden Details jetzt holen**: holt einmal für die ganze Bibliothek, was fehlt. Der Player lädt Details und Plakate von [Filmen](videos) und Serien mit IMDb-ID herunter, außerdem Bilder von Interpreten, die noch keins haben. Ist **Liedtexte von LRCLIB** eingeschaltet, holt dieses Gerät auch die Liedtexte aller Titel. Alles wird auf dem Player gespeichert und gilt für alle Geräte.
- **Metadaten-Dateien exportieren**: schreibt für jedes Video eine Datei mit seinen Details und Folgen in den Metadaten-Ordner des Players (siehe [Serien auf Disc](videos-series)).

**Gekoppelte Geräte**: Diesen Abschnitt sehen nur Administrator-Geräte. Er zeigt alle Geräte, die den Player verwenden dürfen, mit ihren [Rollen](pairing) und wann sie zuletzt gesehen wurden. Tippe auf ein Gerät, um seine Rolle zu ändern. Der Papierkorb entfernt ein Gerät.

Siehe auch: [Fehlerbehebung](troubleshooting).
