# Fernbedienungen

Eine Fernbedienung in einem [Raum](lights-rooms) steuert dessen Lampen über den Player: prmp empfängt ihre Tasten und schaltet, dimmt und wechselt Szenen für den Raum. Du musst nichts mit jeder einzelnen Lampe koppeln.

- Wähle den Raum auf der Seite der Fernbedienung. Der Player verbindet die Fernbedienung dann mit sich (eine Zigbee-Bindung an seinen Stick).
- Batteriebetriebene Fernbedienungen schlafen meistens. Schlägt das Verbinden fehl, drücke eine beliebige Taste, um sie zu wecken, und tippe sofort auf **Erneut verbinden**. Ein Tastendruck versucht es auch von selbst noch einmal.
- **Test**: Drücke eine Taste; die Seite zeigt, welche Taste angekommen ist.

## IKEA-Fernbedienungen
- **Ein/Aus** (oder die runde Taste: umschalten) schaltet die Lampen des Raums.
- **Heller/dunkler**: Ein Druck ändert die Helligkeit in einem Schritt, Halten dimmt, bis du loslässt.
- Die **Pfeiltasten** schalten vorwärts und rückwärts durch die Szenen des Raums.

Alles läuft über den Player, er muss also laufen. IKEA-Fernbedienungen kennen nur eine Bindung: Vor 0.6.10 hat der Player sie an die Gruppe des Raums gebunden, was oft nicht klappte. So eingerichtete Fernbedienungen werden beim nächsten Tastendruck auf den Player umgestellt.

Fernbedienungen anderer Hersteller funktionieren genauso, wenn sie die üblichen Befehle zum Schalten und Dimmen senden.
