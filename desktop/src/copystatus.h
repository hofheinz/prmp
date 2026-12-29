// In the status bar: how the copy of the user's library on the player is
// doing. A click explains it.

#pragma once

#include <QToolButton>

class Own;
class Player;

class CopyStatus : public QToolButton
{
    Q_OBJECT

public:
    CopyStatus(Own *own, Player *player, QWidget *parent = nullptr);

Q_SIGNALS:
    void explanationWanted();
    void pairWanted();

private:
    void update();
    void open();
    /// All that is to be said now, as paragraphs.
    QString about() const;

    Own *m_own;
    Player *m_player;
};
