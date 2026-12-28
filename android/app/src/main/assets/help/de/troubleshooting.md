# Fehlerbehebung

## Die App erreicht den Player nicht
Bis der Player zum ersten Mal geantwortet hat, zeigt die App nur [Läuft gerade](now-playing) und die [Einstellungen](settings). Läuft gerade zeigt dann an, dass keine Verbindung besteht. Die anderen Reiter erscheinen, sobald der Player antwortet. Reißt die Verbindung später kurz ab, bleiben sie erhalten. Oben erscheint dann ein Hinweis, der einen neuen Versuch anbietet.

- Ist dieses Gerät im selben Netzwerk wie der Player?
- Ist der Player eingeschaltet, und läuft prmpd?
- prmp braucht die Berechtigung, das lokale Netzwerk zu verwenden („Geräte in der Nähe“). Prüfe das in den Android-Einstellungen der App.
- Wurde der Player neu eingerichtet, kopple dieses Gerät erneut (siehe [Geräte koppeln und Rollen](pairing)).

## Kein Ton
- Ist der Fernseher eingeschaltet und auf den richtigen HDMI-Eingang gestellt? Der Player sendet den Ton per HDMI.
- Prüfe die Lautstärke an Soundbar und Fernseher, nicht nur in der App.
- Ist die Stumm-Schaltfläche in der App hervorgehoben, ist der Player selbst stumm. Drücke darauf oder auf Lauter.
- Schaltest du den [Raumklang](surround) ein oder aus, braucht die Soundbar manchmal einige Sekunden.
- Eine Soundbar kann sich selbst ausschalten, wenn einige Minuten nichts zu hören ist, zum Beispiel während einer Diashow. Mit HDMI-CEC schaltet der Player sie wieder ein, sobald Ton beginnt; das dauert einige Sekunden. Bleibt sie stumm, schalte die Soundbar ein oder den Fernseher aus und wieder an.

## Der Fernseher schaltet sich nicht ein, oder die Lautstärke ändert sich nicht
Der Player nutzt HDMI-CEC, um den Fernseher einzuschalten und auf seinen Eingang zu stellen. Über HDMI-CEC sendet er auch die Lautstärke an den Fernseher oder die Soundbar. Dazu muss HDMI-CEC in den Einstellungen des Fernsehers eingeschaltet sein. Je nach Hersteller heißt es Anynet+ (Samsung), SimpLink (LG), BRAVIA Sync (Sony), EasyLink (Philips) oder VIERA Link (Panasonic).

Ohne HDMI-CEC spielt der Player trotzdem. Schalte den Fernseher dann selbst ein und auf den Eingang des Players. Lautstärkebefehle gehen zuerst an den Fernseher. Nimmt er sie nicht an, gehen sie an die Soundbar. Bei einem Fernseher von Panasonic gehen sie zuerst an die Soundbar: Solche Fernseher nehmen Lautstärkebefehle eines Players an, ohne etwas zu tun. Nimmt keiner von beiden sie an (HDMI-CEC aus oder ein Computermonitor), ändern die Lautstärke-Schaltflächen stattdessen die eigene Lautstärke des Players, bis Fernseher oder Soundbar wieder antworten. Du kannst auch die Lautstärketasten dieses Geräts die eigene Lautstärke des Players ändern lassen ([Einstellungen](settings) → App → **Lautstärketasten**).

## Der Fernseher zeigt „Kein Signal“, statt sich auszuschalten
Nach 10 Minuten ohne Wiedergabe schaltet der Player den Fernseher über HDMI-CEC aus, wenn der Fernseher den Player zeigt, und hält danach das Bild an. Scheint der Fernseher ein anderes Gerät zu zeigen (eine Konsole, den eigenen Tuner oder seine Apps), lässt der Player ihn an und hält nur das Bild an. Der Fernseher zeigt dann „Kein Signal“ oder schaltet sich von selbst ab. Was der Player entschieden hat, steht in seinem Protokoll in einer Zeile, die mit „idle: CEC“ beginnt. Dazu muss HDMI-CEC in den Einstellungen des Fernsehers eingeschaltet sein (siehe oben).

## Kein Bild oder ein schlechtes Bild an einem anderen Fernseher oder Monitor
- Bleibt das Bild dunkel oder skaliert der Fernseher es schlecht, wähle einen festen Modus unter [Einstellungen](settings) → TV & Video → **Anzeigemodus**.
- 4K mit 50 oder 60 Hz und HDR brauchen den erweiterten Modus des Fernsehers für den HDMI-Eingang des Players: Input Signal Plus (Samsung), HDMI Ultra HD Deep Colour (LG), HDMI-Signalformat: Erweitertes Format (Sony). Andere Hersteller haben eine ähnliche Einstellung.
- Sind zwei Bildschirme angeschlossen, nennt die Konfiguration des Players den Anschluss des Fernsehers (**[display] connector**). Ist der Name falsch, listet das Protokoll des Players die richtigen auf.
- Mehr steht in der Installationsanleitung auf dem Player (INSTALL.md, „Other TVs, monitors and sound systems“).

## Die Wiedergabe hat von selbst gestoppt
Das Protokoll des Players sagt, wer sie gestoppt hat: ein gekoppeltes Gerät mit seinem Namen, eine Taste der Fernbedienung oder der Fernseher, als er ausgeschaltet wurde. War es niemand davon, steht dort, wie die Wiedergabe geendet hat.

## Ein Film bleibt stumm, oder es gibt kein 5.1
- Eine Soundbar, die über den Fernseher angeschlossen ist (ARC), nimmt oft weniger Formate an, als der Fernseher meldet. Bleibt ein Film stumm, lass den Player den Ton selbst decodieren: **[mpv] audio_passthrough = "ac3,eac3"** in der Konfiguration des Players.
- [Raumklang](surround) mit 5.1 für Musik braucht eARC oder einen Receiver zwischen Player und Fernseher. Über ARC spielt der Player Stereo.

## Ein Titel oder Album fehlt
Prüfe, ob die Dateien im Musikordner liegen und ein unterstütztes Format haben (siehe [Musik](music)). Tippe dann unter [Einstellungen](settings) → Player auf **Neu einlesen**.

## Die Lampen reagieren nicht
Siehe [Licht](lights). Die Meldung oben im Reiter Licht zeigt, ob der Player mit dem Zigbee-Netz verbunden ist. Lampen weit weg vom Zigbee-Stick brauchen eventuell ein Gerät mit Netzstrom dazwischen, z. B. eine weitere Lampe oder eine Steckdose.

## Ein Radiosender spielt nicht
Die Suche braucht **[downloads] enabled = true** in der Konfiguration des Players, und der Player muss radio-browser.info erreichen. Ein Sender, der nicht spielt, ist vielleicht umgezogen. Suche ihn neu, oder sieh auf seiner Webseite nach seiner aktuellen Stream-Adresse. Streams auf ungewöhnlichen Ports brauchen den Port in **[radio] tcp_ports**, denn die Sandbox des Players lässt ihn nur zu den dort genannten Ports verbinden. Das Protokoll des Players nennt den Sender und den Grund. Siehe [Internetradio](radio).

## Online-Videos laufen nicht mehr
Seiten wie YouTube ändern sich oft. Das Programm, das sie auf dem Player liest, yt-dlp, muss mithalten. Funktioniert das Suchen oder Abspielen plötzlich nicht mehr, aktualisiere es auf dem Player: unter Alpine mit **apk upgrade yt-dlp** oder mit der neuesten Version vom yt-dlp-Projekt. Die Suche in den Mediatheken und ihre Sendungen brauchen es nicht.

Manchmal verlangt YouTube vom Player, sich anzumelden, um zu bestätigen, dass er **kein Bot** ist („Sign in to confirm you're not a bot“), meist wegen vieler Anfragen von einem Internetanschluss. Dann läuft kein YouTube-Video, und die App sagt das; der Player springt nicht durch die Liste. Das legt sich meist nach einigen Stunden.

Wer den Player einrichtet, kann yt-dlp auch eine Cookie-Datei aus einem bei YouTube angemeldeten Browser geben (**cookies** im Abschnitt **[online_video]** der Konfiguration des Players). Am besten eignet sich ein eigenes Google-Konto, da YouTube Konten sperren kann, die es für Downloader hält. Der Player verwendet die Datei nur, wo YouTube eine Anmeldung verlangt. Siehe [Online-Videos](online).

Sagt die App, dass YouTube die Cookie-Datei nicht mehr annimmt, exportiere sie neu. Am längsten hält sie aus einer Sitzung, die danach nicht mehr benutzt wird:
- Öffne in einem Browser auf deinem Computer ein privates Fenster und melde dich bei YouTube an.
- Öffne im selben Tab youtube.com/robots.txt. Es sollte kein anderer privater Tab offen sein.
- Exportiere die Cookies für youtube.com mit einer Browser-Erweiterung für „cookies.txt“. Sie muss in privaten Fenstern erlaubt sein.
- Schließe das Fenster, ohne dich abzumelden.
- Kopiere die Datei auf dem Player über die alte. Der Player muss nicht neu gestartet werden.

## Eine Webseite öffnet sich nicht, oder ihr Video läuft nicht
Die Seite öffnet sich in einem Browser auf dem Player. Dafür müssen Chromium und cage installiert sein. Streams mit Kopierschutz (DRM) laufen nicht. Bleibt das Video klein oder erscheint das falsche im Vollbild, bearbeite die Seite und wähle unter **Vollbild** eine andere Art. Siehe [Webseiten](web).

## Ein Fernsehsender zeigt kein Bild
Siehe [Fernsehen](tv). Multicast-Sender brauchen einen Router, der sie ins Netz des Players weiterleitet. Sender über HTTP brauchen ihren Port in der Konfiguration des Players. Das Protokoll des Players nennt den Sender, den er nicht empfangen konnte.
