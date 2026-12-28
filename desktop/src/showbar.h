// Controls the slideshow on the TV; seen only while there is one.

#pragma once

#include <QWidget>

class Player;
class QLabel;
class QToolButton;

class ShowBar : public QWidget
{
    Q_OBJECT

public:
    ShowBar(Player *player, QWidget *parent);

Q_SIGNALS:
    void failed(const QString &why);

private:
    void update();
    void send(const QJsonObject &change);

    Player *m_player;
    QLabel *m_title;
    QToolButton *m_pause;
    QToolButton *m_shuffle;
};
