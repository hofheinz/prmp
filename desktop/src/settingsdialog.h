// The own library, the slideshow's settings, and the pairing.

#pragma once

#include <QDialog>

class Own;
class Player;

class SettingsDialog : public QDialog
{
    Q_OBJECT

public:
    SettingsDialog(Player *player, Own *own, QWidget *parent);

Q_SIGNALS:
    void pairWanted();
    void setUpWanted();
    void failed(const QString &why);

private:
    Player *m_player;
    Own *m_own;
};
