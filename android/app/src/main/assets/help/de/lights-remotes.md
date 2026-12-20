# Fernbedienungen

Eine Fernbedienung in einem [Raum](lights-rooms) steuert dessen Lampen über den Player. prmp empfängt ihre Tasten und schaltet, dimmt und wechselt Szenen für den Raum. Du musst die Fernbedienung nicht mit jeder einzelnen Lampe koppeln.

- Wähle den Raum auf der Seite der Fernbedienung. Der Player verbindet die Fernbedienung dann mit sich (eine Zigbee-Bindung an seinen Stick).
- Batteriebetriebene Fernbedienungen schlafen meistens. Schlägt das Verbinden fehl, drücke eine beliebige Taste der Fernbedienung, um sie zu wecken. Tippe dann sofort auf **Erneut verbinden**. Ein Tastendruck löst auch von selbst einen neuen Versuch aus.
- **Test**: Drücke eine Taste. Die Seite zeigt, welche Taste angekommen ist.

## IKEA-Fernbedienungen
- **Ein** und **Aus** schalten die Lampen des Raums. Bei der runden Fernbedienung schaltet die Taste in der Mitte um.
- **Heller** und **Dunkler**: Ein Druck ändert die Helligkeit um einen Schritt. Gedrückt halten dimmt, bis du loslässt.
- Die **Pfeiltasten** schalten vorwärts und rückwärts durch die Szenen des Raums.
- Während eines [Lichtweckers](lights-routines) bringt **Ein** die Lampen sofort dahin, wo die Routine endet. Jede andere Taste beendet die Routine und tut, was sie immer tut.

Alles läuft über den Player. Er muss dafür also laufen. IKEA-Fernbedienungen kennen nur eine Bindung. Vor Version 0.6.10 hat der Player sie an die Gruppe des Raums gebunden, was oft fehlschlug. Fernbedienungen, die so eingerichtet sind, stellt der Player beim nächsten Tastendruck auf sich um.

Fernbedienungen anderer Hersteller funktionieren genauso, wenn sie die üblichen Befehle zum Schalten und Dimmen senden.
