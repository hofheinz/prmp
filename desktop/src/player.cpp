#include "player.h"

#include <KLocalizedString>

#include <QCryptographicHash>
#include <QJsonArray>
#include <QJsonDocument>
#include <QNetworkDiskCache>
#include <QSslCertificate>
#include <QSslConfiguration>
#include <QStandardPaths>
#include <QUrlQuery>
#include <QWebSocket>

using namespace Qt::StringLiterals;

namespace
{
/// Where the interface is.
constexpr auto Base = "/api/v2"_L1;
/// So long may an answer take: the TV may have to come on.
constexpr int Patience = 60'000;
/// So often is the connection for events tried out.
constexpr int Ping = 20'000;

QString fingerprintOf(const QSslCertificate &c)
{
    return c.isNull() ? QString() : QString::fromLatin1(c.digest(QCryptographicHash::Sha256).toHex());
}

/// No certificate is trusted for who signed it, so that each is compared
/// with the one pinned.
QSslConfiguration tls()
{
    auto c = QSslConfiguration::defaultConfiguration();
    c.setProtocol(QSsl::TlsV1_3OrLater);
    c.setCaCertificates({});
    c.setPeerVerifyMode(QSslSocket::VerifyPeer);
    return c;
}

QUrl address(const QString &scheme, const QString &host, int port, const QString &path)
{
    QUrl u;
    u.setScheme(scheme);
    // An IPv6 address may be in brackets; the URL puts them there itself.
    u.setHost(host.startsWith(u'[') ? host.sliced(1).chopped(1) : host);
    u.setPort(port);
    u.setPath(Base + path);
    return u;
}

/// Let `net` talk only with whom `accepts` says.
void pin(QNetworkAccessManager &net, std::function<bool(const QString &fingerprint)> accepts)
{
    net.setRedirectPolicy(QNetworkRequest::ManualRedirectPolicy);
    QObject::connect(&net, &QNetworkAccessManager::sslErrors, &net, [accepts](QNetworkReply *r, const QList<QSslError> &errors) {
        for (const auto &e : errors) {
            if (e.certificate().isNull() || !accepts(fingerprintOf(e.certificate()))) {
                r->setProperty("stranger", true);
                return;
            }
        }
        r->ignoreSslErrors();
    });
    // Before anything is sent. (Without trusted certificates there is always
    // an error to ignore; this is for the case that Qt sees that otherwise.)
    QObject::connect(&net, &QNetworkAccessManager::encrypted, &net, [accepts](QNetworkReply *r) {
        const auto c = r->sslConfiguration().peerCertificate();
        if (!c.isNull() && !accepts(fingerprintOf(c))) {
            r->setProperty("stranger", true);
            r->abort();
        }
    });
}

QNetworkRequest plain(const QUrl &url)
{
    QNetworkRequest r(url);
    r.setSslConfiguration(tls());
    r.setTransferTimeout(Patience);
    r.setHeader(QNetworkRequest::UserAgentHeader, QByteArrayLiteral("prmp-photos/" PROJECT_VERSION));
    r.setHeader(QNetworkRequest::ContentTypeHeader, "application/json"_ba);
    return r;
}
}

QString Answer::text() const
{
    if (side == Side::Own && status == 0) {
        return i18nc("@info", "The photo service of this computer does not answer. The program starts it again by itself.");
    }
    if (error == u"no_library") {
        return i18nc("@info", "Your photo library is not set up yet, or its folder is not there.");
    }
    if (side == Side::Own && error == u"disk_full") {
        return i18nc("@info", "The disk with your photo library is full.");
    }
    if (error == u"cannot_undo") {
        return i18nc("@info", "This cannot be undone here any more. If a part of a photo was cut off, the file as it was is in the trash.");
    }
    if (error == u"library_album") {
        return i18nc("@info", "This album belongs to someone’s own library. Only their own devices can change it.");
    }
    if (stranger) {
        return i18nc("@info", "Another player answers at this address. Pair again if it was set up anew.");
    }
    if (status == 0) {
        return i18nc("@info", "The player does not answer.");
    }
    if (error == u"no_route") {
        return i18nc("@info", "The player has an older version than this program. Update it to the same version.");
    }
    if (error == u"no_photos") {
        return i18nc("@info", "The player has no photo library. It is switched on in the player’s configuration, in the section [photos].");
    }
    if (error == u"no_photo_uploads") {
        return i18nc("@info", "The player takes no photos. That is switched on in its configuration ([photos] uploads).");
    }
    if (error == u"no_pairing") {
        return i18nc("@info", "The player is not waiting for a device. Run “prmpctl pair” on it.");
    }
    if (error == u"wrong_code") {
        return i18nc("@info", "Wrong pairing code.");
    }
    if (error == u"pairing_locked") {
        return i18nc("@info", "Too many wrong codes. Run “prmpctl pair” on the player again.");
    }
    if (error == u"disk_full") {
        return i18nc("@info", "The player’s disk for photos is full.");
    }
    if (status == 412) {
        return i18nc("@info", "The album was changed elsewhere meanwhile.");
    }
    return message.isEmpty() ? i18nc("@info", "The player refused this (%1).", status) : message;
}

// ---- before pairing ----

Stranger::Stranger(const QString &host, int port, QObject *parent)
    : QObject(parent)
    , m_host(host)
    , m_port(port)
{
    pin(m_net, [this](const QString &fp) {
        m_seen = fp;
        return !m_expected.isEmpty() && fp == m_expected;
    });
}

void Stranger::look(std::function<void(const QString &, const Answer &)> then)
{
    // Whatever it answers: the certificate comes before, and none is
    // accepted yet.
    auto *r = m_net.get(plain(address(u"https"_s, m_host, m_port, u"/status"_s)));
    connect(r, &QNetworkReply::finished, this, [this, r, then] {
        r->deleteLater();
        auto a = Player::answer(r);
        a.stranger = false;
        then(m_seen, a);
    });
}

void Stranger::pair(const QString &fingerprint, const QString &code, const QString &name, Then then)
{
    m_expected = fingerprint;
    const QJsonObject body{{u"code"_s, code}, {u"device_name"_s, name}};
    auto *r = m_net.post(plain(address(u"https"_s, m_host, m_port, u"/pair"_s)), QJsonDocument(body).toJson());
    connect(r, &QNetworkReply::finished, this, [r, then] {
        r->deleteLater();
        then(Player::answer(r));
    });
}

// ---- requests ----

Player::Player(Side side, QObject *parent)
    : QObject(parent)
    , m_side(side)
{
    const auto accepts = [this](const QString &fp) {
        return !m_pairing.fingerprint.isEmpty() && fp == m_pairing.fingerprint;
    };
    pin(m_net, accepts);
    pin(m_files, accepts);
    // The photo service keeps its own pictures on this very disk.
    if (side == Side::Player) {
        auto *cache = new QNetworkDiskCache(this);
        cache->setCacheDirectory(QStandardPaths::writableLocation(QStandardPaths::CacheLocation) + u"/pictures");
        cache->setMaximumCacheSize(500'000'000);
        m_net.setCache(cache);
    }

    m_again.setSingleShot(true);
    connect(&m_again, &QTimer::timeout, this, &Player::listen);
    m_ping.setInterval(Ping);
    connect(&m_ping, &QTimer::timeout, this, [this] {
        if (!m_heard && m_events) {
            // Nothing came since the last one.
            m_events->abort();
        } else if (m_events) {
            m_heard = false;
            m_events->ping();
        }
    });
    // Several events often come at a time.
    m_albumsSoon.setSingleShot(true);
    m_albumsSoon.setInterval(60);
    connect(&m_albumsSoon, &QTimer::timeout, this, &Player::refreshAlbums);
    m_overviewSoon.setSingleShot(true);
    m_overviewSoon.setInterval(60);
    connect(&m_overviewSoon, &QTimer::timeout, this, &Player::refreshOverview);
}

Player::~Player()
{
    if (m_events) {
        m_events->disconnect(this);
    }
}

Answer Player::answer(QNetworkReply *r)
{
    Answer a;
    a.side = r->url().scheme() == u"http" ? Side::Own : Side::Player;
    a.stranger = r->property("stranger").toBool();
    if (a.stranger) {
        return a;
    }
    a.status = r->attribute(QNetworkRequest::HttpStatusCodeAttribute).toInt();
    a.data = r->readAll();
    // An answer that broke off is none.
    if (a.ok() && r->error() != QNetworkReply::NoError) {
        a.status = 0;
    }
    if (r->header(QNetworkRequest::ContentTypeHeader).toString().startsWith("application/json"_L1)) {
        a.json = QJsonDocument::fromJson(a.data).object();
    }
    a.error = a.json[u"error"].toString();
    a.message = a.json[u"message"].toString();
    return a;
}

QNetworkRequest Player::request(const QString &path, const Query &query) const
{
    QUrl u = address(m_pairing.local ? u"http"_s : u"https"_s, m_pairing.host, m_pairing.port, {});
    // An ID in the path is encoded already.
    u.setPath(Base + path, QUrl::TolerantMode);
    if (!query.isEmpty()) {
        QUrlQuery q;
        for (const auto &[k, v] : query) {
            // Any sign may be in it, also `+` and `&`.
            q.addQueryItem(k, QString::fromLatin1(QUrl::toPercentEncoding(v)));
        }
        u.setQuery(q);
    }
    auto r = plain(u);
    r.setRawHeader("Authorization", "Bearer " + m_pairing.token.toLatin1());
    return r;
}

void Player::call(const QByteArray &verb, QNetworkRequest r, const QByteArray &body, QObject *who, Then then)
{
    auto *reply = m_net.sendCustomRequest(r, verb, body);
    connect(reply, &QNetworkReply::finished, reply, &QObject::deleteLater);
    connect(reply, &QNetworkReply::finished, who, [this, reply, then] {
        const auto a = answer(reply);
        if (a.status == 401) {
            set(Rejected);
        }
        then(a);
    });
}

void Player::get(const QString &path, const Query &query, QObject *who, Then then)
{
    call("GET", request(path, query), {}, who, std::move(then));
}

void Player::post(const QString &path, const QJsonObject &body, QObject *who, Then then, int minutes)
{
    auto r = request(path);
    r.setTransferTimeout(minutes * Patience);
    call("POST", r, QJsonDocument(body).toJson(QJsonDocument::Compact), who, std::move(then));
}

namespace
{
QNetworkRequest withVersion(QNetworkRequest r, qint64 version)
{
    if (version >= 0) {
        r.setRawHeader("If-Match", '"' + QByteArray::number(version) + '"');
    }
    return r;
}
}

void Player::put(const QString &path, const QJsonObject &body, QObject *who, Then then, qint64 version)
{
    call("PUT", withVersion(request(path), version), QJsonDocument(body).toJson(QJsonDocument::Compact), who, std::move(then));
}

void Player::remove(const QString &path, QObject *who, Then then, qint64 version)
{
    call("DELETE", withVersion(request(path), version), {}, who, std::move(then));
}

QString Player::albumPath(const QString &id, const QString &rest)
{
    return u"/photos/albums/"_s + QString::fromLatin1(QUrl::toPercentEncoding(id)) + rest;
}

namespace
{
/// Which photo, turned and cropped as it is to be shown.
Query asShown(const Photo &p)
{
    Query q{{u"file"_s, p.file}};
    if (p.rotate != 0) {
        q.append({u"rotate"_s, QString::number(p.rotate)});
    }
    if (!p.crop.whole()) {
        q.append({u"crop"_s, p.crop.text()});
    }
    return q;
}
}

QNetworkReply *Player::file(const Photo &p)
{
    auto r = request(u"/photos/file"_s, asShown(p));
    // A large HEIC photo can take ten seconds.
    r.setTransferTimeout(2 * Patience);
    return m_files.get(r);
}

QNetworkReply *Player::image(const Photo &p, int size)
{
    auto q = asShown(p);
    q.append({u"size"_s, QString::number(size)});
    if (!p.version.isEmpty()) {
        q.append({u"version"_s, p.version});
    }
    auto r = request(u"/photos/image"_s, q);
    // The address changes with the photo.
    r.setAttribute(QNetworkRequest::CacheLoadControlAttribute, QNetworkRequest::PreferCache);
    return m_net.get(r);
}

QNetworkReply *Player::upload(const QString &sha256, const Query &about, QIODevice *file)
{
    auto r = request(u"/photos/uploads/"_s + sha256, about);
    r.setHeader(QNetworkRequest::ContentTypeHeader, "application/octet-stream"_ba);
    r.setHeader(QNetworkRequest::ContentLengthHeader, file->size());
    // One file after the other: no need to share a connection.
    r.setAttribute(QNetworkRequest::Http2AllowedAttribute, false);
    // Writing a long film to the disk may take a while at its end.
    r.setTransferTimeout(10 * Patience);
    return m_files.put(r, file);
}

const Album *Player::album(const QString &id) const
{
    const auto it = std::ranges::find(m_albums, id, &Album::id);
    return it == m_albums.end() ? nullptr : &*it;
}

// ---- following it ----

void Player::set(State state)
{
    if (state != m_state) {
        m_state = state;
        Q_EMIT stateChanged();
    }
}

void Player::start(const Pairing &pairing)
{
    m_pairing = pairing;
    m_wait = 1;
    m_again.stop();
    if (m_events) {
        m_events->disconnect(this);
        m_events->abort();
        m_events->deleteLater();
        m_events = nullptr;
    }
    m_net.clearConnectionCache();
    m_albums.clear();
    m_show.reset();
    m_photos = m_loose = m_fresh = 0;
    m_senders.clear();
    m_parts.clear();
    Q_EMIT albumsChanged();
    Q_EMIT overviewChanged();
    Q_EMIT sendersChanged();
    Q_EMIT showChanged();
    if (!m_pairing.valid()) {
        set(Unpaired);
        return;
    }
    set(Connecting);
    listen();
}

void Player::listen()
{
    if (m_events) {
        m_events->disconnect(this);
        m_events->deleteLater();
    }
    m_events = new QWebSocket(QString(), QWebSocketProtocol::VersionLatest, this);
    m_events->setSslConfiguration(tls());
    connect(m_events, &QWebSocket::sslErrors, this, [this](const QList<QSslError> &errors) {
        const bool known = std::ranges::all_of(errors, [this](const QSslError &e) {
            return fingerprintOf(e.certificate()) == m_pairing.fingerprint;
        });
        if (known) {
            m_events->ignoreSslErrors();
        }
    });
    connect(m_events, &QWebSocket::connected, this, [this] {
        m_wait = 1;
        m_heard = true;
        m_ping.start();
    });
    connect(m_events, &QWebSocket::pong, this, [this] {
        m_heard = true;
    });
    connect(m_events, &QWebSocket::textMessageReceived, this, [this](const QString &text) {
        m_heard = true;
        heard(QJsonDocument::fromJson(text.toUtf8()).object());
    });
    // Also when it did not come about.
    connect(m_events, &QWebSocket::disconnected, this, &Player::lost);
    QNetworkRequest r(address(m_pairing.local ? u"ws"_s : u"wss"_s, m_pairing.host, m_pairing.port, u"/events"_s));
    r.setRawHeader("Authorization", "Bearer " + m_pairing.token.toLatin1());
    m_events->open(r);
    // Some failures are told only as an error.
    connect(m_events, &QWebSocket::errorOccurred, this, [this, ws = m_events] {
        if (ws == m_events && ws->state() == QAbstractSocket::UnconnectedState) {
            lost();
        }
    });
}

void Player::lost()
{
    m_ping.stop();
    if (m_again.isActive()) {
        return;
    }
    m_again.start(m_wait * 1000);
    // (The photo service may only be beginning anew.)
    m_wait = m_pairing.local ? 1 : std::min(m_wait * 2, 15);
    // Why: the events do not say it.
    get(u"/status"_s, {}, this, [this](const Answer &a) {
        if (a.stranger) {
            set(Replaced);
        } else if (a.status == 0) {
            set(Away);
        }
    });
}

void Player::heard(const QJsonObject &e)
{
    Q_EMIT said(e);
    const auto type = e[u"type"].toString();
    if (type == u"status") {
        const auto server = e[u"server"].toObject();
        if (!server.isEmpty()) {
            m_name = server[u"name"].toString();
            m_parts = server[u"capabilities"].toVariant().toStringList();
            // It begins anew, maybe after a while: everything may have changed.
            refreshAlbums();
            refreshOverview();
            set(Ready);
            Q_EMIT libraryChanged();
        }
        const auto overlay = e[u"overlay"].toObject();
        const auto show = overlay[u"kind"].toString() == u"photos" ? std::optional(Show::of(overlay)) : std::nullopt;
        if (show || m_show) {
            m_show = show;
            Q_EMIT showChanged();
        }
    } else if (type == u"photos") {
        const auto what = e[u"what"].toString();
        if (what == u"library") {
            m_albumsSoon.start();
            m_overviewSoon.start();
            Q_EMIT libraryChanged();
        } else if (what == u"albums") {
            m_albumsSoon.start();
            m_overviewSoon.start();
            Q_EMIT albumChanged(e[u"album"].toString());
        } else if (what == u"settings" || what == u"senders") {
            m_overviewSoon.start();
        } else if (what == u"scan") {
            Q_EMIT scanning(e[u"scanning"].toBool() ? e[u"seen"].toInt() : -1);
        }
    }
}

void Player::refreshAlbums()
{
    get(u"/photos/albums"_s, {}, this, [this](const Answer &a) {
        if (!a.ok()) {
            return;
        }
        m_albums.clear();
        const auto all = a.json[u"albums"].toArray();
        for (const auto &o : all) {
            m_albums.append(Album::of(o.toObject(), m_side));
        }
        Q_EMIT albumsChanged();
    });
}

void Player::refreshOverview()
{
    get(u"/photos"_s, {}, this, [this](const Answer &a) {
        if (!a.ok()) {
            return;
        }
        m_photos = a.json[u"photos"].toInt();
        m_loose = a.json[u"loose"].toInt();
        m_fresh = a.json[u"new"].toInt();
        m_uploads = a.json[u"uploads"].toString();
        m_settings = ShowSettings::of(a.json[u"settings"].toObject());
        Q_EMIT overviewChanged();
    });
    if (m_side == Side::Player) {
        refreshSenders();
    }
}

void Player::refreshSenders()
{
    get(u"/photos/uploads/senders"_s, {}, this, [this](const Answer &a) {
        // (A player from before 1.4 does not know them.)
        if (a.ok()) {
            if (const auto now = Sender::all(a.json[u"senders"].toArray()); now != m_senders) {
                m_senders = now;
                Q_EMIT sendersChanged();
            }
        }
    });
}
