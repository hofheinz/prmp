// The library of whoever uses this computer: an ordinary folder that the photo
// service (prmp-photosd) looks after and copies to the player. It runs also
// while this program does not.

#pragma once

#include "player.h"

#include <QDateTime>
#include <QFileInfo>

/// How the copy on the player is doing.
struct CopyState {
    enum State {
        /// There is no library, no player, or it is not to be copied.
        Off,
        /// The player does not answer: not at home.
        Away,
        Comparing,
        Copying,
        /// Files come back from the copy.
        Fetching,
        /// Photos from phones come from the player into the library.
        Receiving,
        /// The user has to decide.
        Waiting,
        Failed,
        Done,
    };

    State state = Off;
    /// Still to be copied.
    int files = 0;
    qint64 bytes = 0;
    /// The one on its way.
    QString file;
    /// When the copy was last like the library.
    QDateTime last;
    /// Its folder in the player's library.
    QString folder;

    enum Question {
        None,
        /// Files are gone from the library: `gone` of `of`.
        Gone,
        /// The player has a library with this name from another computer.
        Taken,
    };
    Question question = None;
    int gone = 0;
    int of = 0;

    /// What went wrong, for a person.
    QString error;
    /// Files that were not copied, and why.
    QList<std::pair<QString, QString>> problems;
    /// Titles of albums that were changed here and in the app: the one here,
    /// and the new one with what the app made of it.
    QList<std::pair<QString, QString>> both;

    static CopyState from(const QJsonObject &o);
    bool operator==(const CopyState &) const = default;
};

class Own : public QObject
{
    Q_OBJECT

public:
    /// `player`: the one the library is copied to.
    explicit Own(Player *player, QObject *parent = nullptr);

    /// Start the service, if it does not run, and connect to it.
    void start();
    /// Its photos and albums, with the same interface as the player's.
    Player *photos()
    {
        return &m_photos;
    }

    /// Whether what is said here is known already.
    bool known() const
    {
        return m_known;
    }
    /// The user has a library here.
    bool isSetUp() const
    {
        return !m_path.isEmpty();
    }
    /// Its folder is there: the disk it is on is plugged in.
    bool isThere() const
    {
        return m_there;
    }
    QString path() const
    {
        return m_path;
    }
    /// A likely folder for one.
    QString suggested() const
    {
        return m_suggested;
    }
    /// What it is called on the player: as the user.
    QString name() const
    {
        return m_name;
    }
    /// Whether the player knows it, so that photos from phones can come into
    /// it from there.
    bool isOnPlayer() const
    {
        return m_copying && !m_copy.folder.isEmpty();
    }
    /// Whether it is to be copied to the player.
    bool copying() const
    {
        return m_copying;
    }
    /// The folders that are not copied, also those that are not there.
    QStringList allHereOnly() const
    {
        return m_hereOnly;
    }
    /// The folders that are not copied.
    QStringList hereOnly() const
    {
        // (Names of folders that may come are among them, such as that of the
        // screenshots.)
        QStringList there;
        for (const auto &f : m_hereOnly) {
            if (QFileInfo::exists(m_path + u'/' + f)) {
                there.append(f);
            }
        }
        return there;
    }
    /// The folders in a folder of the library: `known`, as the service has
    /// them, and those without photos, which it does not know.
    QList<Folder> foldersIn(const QString &folder, const QJsonArray &known) const;
    /// Whether there is such a folder, with photos or without.
    bool hasFolder(const QString &folder) const;
    /// Whether a folder is one of them, or in one.
    bool isHereOnly(const QString &folder) const;
    const CopyState &copy() const
    {
        return m_copy;
    }

    /// Change the library: `path`, `name`, `here_only`, `copying`.
    void set(const QJsonObject &change, QObject *who, Then then);
    void setHereOnly(const QString &folder, bool on, QObject *who, Then then);
    /// Take the photos of a device that sends them to the player into this
    /// library, or leave them to others.
    void setSender(const QString &sender, bool on, QObject *who, Then then);
    /// `now`, `remove`, `restore` or `take_over`.
    void order(const QString &what);
    /// Tell the service about the player this computer is paired with.
    void handOver();

Q_SIGNALS:
    /// The library itself.
    void changed();
    void copyChanged();
    /// A phone that sends photos to this computer said how it is getting on.
    void phonesChanged(const QJsonArray &phones);
    void failed(const QString &why);

private:
    void connectToService();
    void startService();
    void heard(const QJsonObject &event);
    void read(const QJsonObject &library);

    Player *m_player;
    Player m_photos{Side::Own};
    QTimer m_look;
    /// How often the service was looked for since it was started.
    int m_looked = 0;
    bool m_starting = false;
    /// It was begun anew for its version.
    bool m_renewed = false;

    bool m_known = false;
    QString m_path;
    bool m_there = false;
    QString m_suggested;
    QString m_name;
    bool m_copying = true;
    QStringList m_hereOnly;
    CopyState m_copy;
};
