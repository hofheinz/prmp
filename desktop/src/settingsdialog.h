// The slideshow's settings, and the pairing.

#pragma once

#include <QDialog>

class Player;

class SettingsDialog : public QDialog
{
    Q_OBJECT

public:
    SettingsDialog(Player *player, QWidget *parent);

Q_SIGNALS:
    void pairWanted();
    void failed(const QString &why);

private:
    Player *m_player;
};
