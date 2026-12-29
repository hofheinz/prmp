// The small pictures, as the player and the photo service make them.

#pragma once

#include "types.h"

#include <QCache>
#include <QObject>
#include <QPixmap>
#include <QSet>

class Player;

class Thumbs : public QObject
{
    Q_OBJECT

public:
    Thumbs(Player *player, Player *own, QObject *parent);

    /// The picture of a photo as it is shown, at least `size` pixels along
    /// its longer edge as far as the player makes such; null: not there yet.
    /// Then it is fetched, and changed() tells when it is there.
    QPixmap get(const Photo &photo, int size);
    /// Whether it is there in the size it is wanted in, not in another.
    bool ready(const Photo &photo, int size) const;
    /// Whether the player cannot make a picture of it.
    bool failed(const Photo &photo) const;

Q_SIGNALS:
    void changed();

private:
    struct Wanted {
        QString key;
        Photo photo;
        int size;
    };

    void next();

    Player *m_player;
    Player *m_own;
    QCache<QString, QPixmap> m_there;
    /// The latest asked for comes first: it is what is seen now.
    QList<Wanted> m_wanted;
    QSet<QString> m_coming;
    QSet<QString> m_failed;
};
