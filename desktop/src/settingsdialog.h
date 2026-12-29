// The own library, the slideshow's settings, and the pairing.

#pragma once

#include <KPageDialog>

class Own;
class Player;

class SettingsDialog : public KPageDialog
{
    Q_OBJECT

public:
    SettingsDialog(Player *player, Own *own, QWidget *parent);

Q_SIGNALS:
    void pairWanted();
    void setUpWanted();

private:
    Player *m_player;
    Own *m_own;
};
