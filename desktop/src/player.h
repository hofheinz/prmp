// The player's interface (docs/API.md): HTTPS with the certificate that was
// pinned at pairing, as the app does it. The photo service of this computer has
// the same routes for photos and albums: the class is used for both.

#pragma once

#include "settings.h"
#include "types.h"

#include <QNetworkAccessManager>
#include <QNetworkReply>
#include <QObject>
#include <QTimer>

#include <functional>

class QWebSocket;

/// What came of a request.
struct Answer {
    /// Of HTTP; 0: no answer came.
    int status = 0;
    QJsonObject json;
    QByteArray data;
    /// The player's word for what went wrong (`tv_in_use`, …).
    QString error;
    /// Something answers, with another certificate than at pairing.
    bool stranger = false;
    /// It is from the photo service of this computer.
    Side side = Side::Player;

    bool ok() const
    {
        return status >= 200 && status < 300;
    }
    /// What went wrong, for a person.
    QString text() const;
    /// There was nothing to do.
    static Answer good()
    {
        Answer a;
        a.status = 200;
        return a;
    }

    QString message;
};

using Then = std::function<void(const Answer &)>;
/// What a request asks for, in the address.
using Query = QList<std::pair<QString, QString>>;

/// Whoever answers at an address, before this computer is paired with it.
class Stranger : public QObject
{
    Q_OBJECT

public:
    Stranger(const QString &host, int port, QObject *parent);

    /// Ask for the fingerprint of its certificate; empty: none came.
    void look(std::function<void(const QString &fingerprint, const Answer &)> then);
    /// Pair with the one that has this fingerprint: its token, which it says
    /// only once.
    void pair(const QString &fingerprint, const QString &code, const QString &name, Then then);

private:
    QNetworkAccessManager m_net;
    QString m_host;
    int m_port;
    QString m_expected;
    QString m_seen;
};

/// The player this computer is paired with, or its own photo service.
class Player : public QObject
{
    Q_OBJECT

public:
    enum State {
        /// Not paired.
        Unpaired,
        Connecting,
        Ready,
        /// It does not answer; tried again by itself.
        Away,
        /// Another one answers at its address.
        Replaced,
        /// It does not know this computer any more.
        Rejected,
    };
    Q_ENUM(State)

    explicit Player(Side side = Side::Player, QObject *parent = nullptr);
    ~Player() override;

    /// Connect to it; to none, if the pairing is not valid.
    void start(const Pairing &pairing);
    const Pairing &pairing() const
    {
        return m_pairing;
    }
    Side side() const
    {
        return m_side;
    }
    State state() const
    {
        return m_state;
    }
    QString name() const
    {
        return m_name;
    }
    /// Whether it has a part (`photos`, `photo_uploads`).
    bool has(const QString &part) const
    {
        return m_parts.contains(part);
    }

    // ---- what it said last ----

    const QList<Album> &albums() const
    {
        return m_albums;
    }
    const Album *album(const QString &id) const;
    int photos() const
    {
        return m_photos;
    }
    int loose() const
    {
        return m_loose;
    }
    /// Photos that came in the last weeks.
    int fresh() const
    {
        return m_fresh;
    }
    /// The devices that send photos to it.
    const QList<Sender> &senders() const
    {
        return m_senders;
    }
    /// The folder for uploads.
    QString uploads() const
    {
        return m_uploads;
    }
    const ShowSettings &settings() const
    {
        return m_settings;
    }
    /// The slideshow on the TV.
    const std::optional<Show> &show() const
    {
        return m_show;
    }

    // ---- requests ----
    // `then` is called unless `who` is gone by then.

    void get(const QString &path, const Query &query, QObject *who, Then then);
    /// `minutes`: so long it may take.
    void post(const QString &path, const QJsonObject &body, QObject *who, Then then, int minutes = 1);
    /// `version`: of the album that is changed.
    void put(const QString &path, const QJsonObject &body, QObject *who, Then then, qint64 version = -1);
    void remove(const QString &path, QObject *who, Then then, qint64 version = -1);
    static QString albumPath(const QString &id, const QString &rest = {});

    /// A photo as it is to be shown, `size` pixels along its longer edge
    /// (one of Sizes): a JPEG.
    QNetworkReply *image(const Photo &photo, int size);
    static constexpr int Sizes[] = {240, 480, 1080, 2160, 3840};

    /// A photo as it is to be shown, as a file in full size.
    QNetworkReply *file(const Photo &photo);

    /// Send a file, named by its SHA-256.
    QNetworkReply *upload(const QString &sha256, const Query &about, QIODevice *file);
    /// What came with a finished request.
    static Answer answer(QNetworkReply *reply);

Q_SIGNALS:
    void stateChanged();
    void albumsChanged();
    /// The settings and the numbers.
    void overviewChanged();
    void sendersChanged();
    /// Photos came, changed or went.
    void libraryChanged();
    /// An album changed; empty: any of them.
    void albumChanged(const QString &id);
    void showChanged();
    /// The library is looked through, so many files so far; -1: no more.
    void scanning(int seen);
    /// Anything it says, as it is.
    void said(const QJsonObject &event);

private:
    QNetworkRequest request(const QString &path, const Query &query = {}) const;
    void call(const QByteArray &verb, QNetworkRequest r, const QByteArray &body, QObject *who, Then then);
    void set(State state);
    void listen();
    void lost();
    void heard(const QJsonObject &event);
    void refreshAlbums();
    void refreshOverview();
    void refreshSenders();

    const Side m_side;
    QNetworkAccessManager m_net;
    /// For files: beside the other requests, not among them.
    QNetworkAccessManager m_files;
    Pairing m_pairing;
    State m_state = Unpaired;
    QWebSocket *m_events = nullptr;
    QTimer m_again;
    QTimer m_ping;
    QTimer m_albumsSoon;
    QTimer m_overviewSoon;
    int m_wait = 1;
    bool m_heard = false;

    QString m_name;
    QStringList m_parts;
    QList<Album> m_albums;
    int m_photos = 0;
    int m_loose = 0;
    int m_fresh = 0;
    QList<Sender> m_senders;
    QString m_uploads;
    ShowSettings m_settings;
    std::optional<Show> m_show;
};
