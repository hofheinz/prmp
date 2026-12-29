#include "thumbs.h"

#include "player.h"

#include <QtConcurrentRun>

namespace
{
/// Asked for at the same time. The player reads two photos at a time.
constexpr int AtOnce = 6;
/// More than fit on a screen.
constexpr int MostWanted = 400;
/// The pictures kept in memory, in kilobytes.
constexpr int Memory = 300'000;

/// The size the player makes that fits.
int served(int size)
{
    for (const int s : Player::Sizes) {
        // A little smaller will do.
        if (s * 1.1 >= size) {
            return s;
        }
    }
    return std::end(Player::Sizes)[-1];
}
}

Thumbs::Thumbs(Player *player, Player *own, QObject *parent)
    : QObject(parent)
    , m_player(player)
    , m_own(own)
    , m_there(Memory)
{
    // What failed for want of a player is tried again.
    for (auto *p : {player, own}) {
        connect(p, &Player::stateChanged, this, [this] {
            m_failed.clear();
            Q_EMIT changed();
        });
    }
}

QPixmap Thumbs::get(const Photo &photo, int size)
{
    const int s = served(size);
    const QString key = QString::number(s) + u'|' + photo.key();
    if (const auto *p = m_there.object(key)) {
        return *p;
    }
    if (photo.state != Photo::Missing && !m_coming.contains(key) && !m_failed.contains(photo.key())) {
        // Asked for again: to the front.
        m_wanted.removeIf([&key](const Wanted &w) {
            return w.key == key;
        });
        m_wanted.prepend({key, photo, s});
        if (m_wanted.size() > MostWanted) {
            m_wanted.removeLast();
        }
        QMetaObject::invokeMethod(this, &Thumbs::next, Qt::QueuedConnection);
    }
    // Until then, one in another size.
    for (const int other : Player::Sizes) {
        if (const auto *p = other == s ? nullptr : m_there.object(QString::number(other) + u'|' + photo.key())) {
            return *p;
        }
    }
    return {};
}

bool Thumbs::ready(const Photo &photo, int size) const
{
    return m_there.contains(QString::number(served(size)) + u'|' + photo.key());
}

bool Thumbs::failed(const Photo &photo) const
{
    return m_failed.contains(photo.key());
}

void Thumbs::next()
{
    while (m_coming.size() < AtOnce && !m_wanted.isEmpty()) {
        const auto w = m_wanted.takeFirst();
        m_coming.insert(w.key);
        auto *reply = (w.photo.side == Side::Own ? m_own : m_player)->image(w.photo, w.size);
        connect(reply, &QNetworkReply::finished, this, [this, reply, w] {
            reply->deleteLater();
            const auto a = Player::answer(reply);
            const auto come = [this, w](const QImage &image) {
                m_coming.remove(w.key);
                if (image.isNull()) {
                    m_failed.insert(w.photo.key());
                } else {
                    const int cost = std::max<int>(image.sizeInBytes() / 1024, 1);
                    m_there.insert(w.key, new QPixmap(QPixmap::fromImage(image)), cost);
                }
                Q_EMIT changed();
                next();
            };
            if (!a.ok()) {
                come({});
                return;
            }
            QtConcurrent::run([data = a.data] {
                return QImage::fromData(data, "JPEG");
            }).then(this, come);
        });
    }
}
