# Fehlerbehebung

## Die App erreicht den Player nicht
Bis der Player einmal geantwortet hat, zeigt die App nur „Läuft gerade“ (dort steht, dass keine Verbindung besteht) und die Einstellungen; die anderen Bereiche erscheinen, sobald er antwortet. Reißt die Verbindung später kurz ab, bleiben sie (oben gibt es dann „Erneut versuchen“).

- Ist dieses Gerät im selben Netzwerk wie der Player?
- Ist der Player eingeschaltet und läuft prmpd?
- prmp braucht die Berechtigung, das lokale Netzwerk zu verwenden („Geräte in der Nähe“); prüfe dies in den Android-Einstellungen der App.
- Wurde der Player neu eingerichtet, kopple erneut ([Koppeln](pairing)).

## Kein Ton
- Ist der Fernseher auf dem richtigen HDMI-Eingang, oder überhaupt eingeschaltet? Der Player sendet den Ton per HDMI.
- Prüfe die Lautstärke an Soundbar und Fernseher, nicht nur in der App.
- Nach dem Umschalten auf [5.1-Surround](surround) braucht die Soundbar manchmal einige Sekunden.

## Der Fernseher schaltet sich nicht ein, oder die Lautstärketasten tun nichts
Der Player schaltet den Fernseher über HDMI-CEC ein und auf seinen Eingang, und schickt die Lautstärke an Fernseher oder Soundbar. Dazu muss es in den Einstellungen des Fernsehers eingeschaltet sein: Anynet+ (Samsung), SimpLink (LG), BRAVIA Sync (Sony), EasyLink (Philips), VIERA Link (Panasonic). Ohne spielt der Player trotzdem: Schalte den Fernseher selbst ein und auf den Eingang des Players, und regle die Lautstärke mit der Fernbedienung des Fernsehers (oder lass die Lautstärketasten des Handys die eigene Lautstärke des Players ändern, unter [Einstellungen](settings) → Bedienung). Lautstärkebefehle gehen zuerst an den Fernseher; nimmt er sie nicht, an die Soundbar.

## Ein Titel oder Album fehlt
Prüfe, ob die Dateien im Musikordner liegen und ein unterstütztes Format haben ([Musik](music)), und tippe dann in den [Einstellungen](settings) auf **Neu einlesen**.

## Die Lampen reagieren nicht
Siehe [Licht](lights): Die Meldung oben zeigt, ob der Player mit dem Zigbee-Netz verbunden ist. Lampen weit weg vom Zigbee-Stick brauchen eventuell ein Gerät mit Netzstrom (eine weitere Lampe, eine Steckdose) dazwischen.

## Ein Radiosender spielt nicht
Die Suche braucht **[downloads] enabled = true** in der Konfiguration des Players, und der Player muss radio-browser.info erreichen. Ein Sender, der nicht spielt, ist vielleicht umgezogen: Suche ihn neu, oder schau auf seiner Webseite nach seiner aktuellen Stream-Adresse. Streams auf ungewöhnlichen Ports brauchen den Port in **[radio] tcp_ports** (die Sandbox des Players lässt ihn nur zu den dort genannten Ports verbinden). Das Protokoll des Players nennt den Sender und den Grund. Siehe [Internetradio](radio).

## Ein Fernsehsender zeigt kein Bild
Siehe [Fernsehen](tv): Multicast-Sender brauchen einen Router, der sie ins Netz des Players weiterleitet; Sender über HTTP brauchen ihren Port in der Konfiguration des Players. Das Protokoll des Players nennt den Sender, den er nicht empfangen konnte.
