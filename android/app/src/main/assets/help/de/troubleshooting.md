# Fehlerbehebung

## Die App erreicht den Player nicht
- Ist dieses Gerät im selben Netzwerk wie der Player?
- Ist der Player eingeschaltet und läuft prmpd?
- prmp braucht die Berechtigung, das lokale Netzwerk zu verwenden („Geräte in der Nähe“); prüfe dies in den Android-Einstellungen der App.
- Wurde der Player neu eingerichtet, kopple erneut ([Koppeln](pairing)).

## Kein Ton
- Ist der Fernseher auf dem richtigen HDMI-Eingang, oder überhaupt eingeschaltet? Der Player sendet den Ton per HDMI.
- Prüfe die Lautstärke an Soundbar und Fernseher, nicht nur in der App.
- Nach dem Umschalten auf [5.1-Surround](surround) braucht die Soundbar manchmal einige Sekunden.

## Ein Titel oder Album fehlt
Prüfe, ob die Dateien im Musikordner liegen und ein unterstütztes Format haben ([Musik](music)), und tippe dann in den [Einstellungen](settings) auf **Neu einlesen**.

## Die Lampen reagieren nicht
Siehe [Licht](lights): Die Meldung oben zeigt, ob der Player mit dem Zigbee-Netz verbunden ist. Lampen weit weg vom Zigbee-Stick brauchen eventuell ein Gerät mit Netzstrom (eine weitere Lampe, eine Steckdose) dazwischen.

## Ein Sender zeigt kein Bild
Siehe [Fernsehen](tv): Multicast-Sender brauchen einen Router, der sie ins Netz des Players weiterleitet; Sender über HTTP brauchen ihren Port in der Konfiguration des Players. Das Protokoll des Players nennt den Sender, den er nicht empfangen konnte.
