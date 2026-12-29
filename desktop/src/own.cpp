#include "own.h"

#include "files.h"

#include <KLocalizedString>

#include <QCoreApplication>
#include <QFile>
#include <QJsonArray>
#include <QJsonDocument>
#include <QProcess>
#include <QStandardPaths>
#include <QThread>
#include <QUrl>

#include <csignal>

using namespace Qt::StringLiterals;

namespace
{
constexpr auto Unit = "prmp-photosd.service"_L1;
/// So long may the service take to come up, in quarters of a second.
constexpr int Patience = 60;

/// How the running service is reached, as it says itself; and its version.
std::pair<Pairing, qint64> door()
{
    QFile f(QStandardPaths::writableLocation(QStandardPaths::RuntimeLocation) + u"/prmp-photos/service.json"_s);
    if (!f.open(QFile::ReadOnly)) {
        return {};
    }
    const auto o = QJsonDocument::fromJson(f.readAll()).object();
    return {{u"127.0.0.1"_s, o[u"port"].toInt(), {}, o[u"token"].toString(), true}, o[u"pid"].toInteger()};
}

/// The service's program: beside this one, or wherever programs are.
QString program()
{
    const auto beside = QStandardPaths::findExecutable(u"prmp-photosd"_s, {QCoreApplication::applicationDirPath()});
    return beside.isEmpty() ? QStandardPaths::findExecutable(u"prmp-photosd"_s) : beside;
}

/// What went wrong, for a person. What is not here the service says itself, in
/// English.
QString faultText(const QJsonObject &e)
{
    const auto code = e[u"code"].toString();
    if (code == u"library_missing") {
        return i18nc("@info", "The folder of your photo library is not there, or cannot be read. If it is on another disk: is that plugged in? Until then nothing is copied or removed.");
    }
    if (code == u"disk_full") {
        return i18nc("@info", "The player’s disk for photos is full.");
    }
    if (code == u"disk_full_here") {
        return i18nc("@info", "The disk with your photo library is full.");
    }
    if (code == u"no_route") {
        return i18nc("@info", "The player has an older version than this program. Update it to the same version.");
    }
    if (code == u"no_photos" || code == u"no_photo_libraries") {
        return i18nc("@info", "The player takes no copies of photo libraries. That is switched on in its configuration, in the section [photos] (path and libraries).");
    }
    if (code == u"stranger" || code == u"unauthorized") {
        return i18nc("@info", "This computer is not paired with the player any more. Pair it again.");
    }
    return e[u"message"].toString();
}
}

CopyState CopyState::from(const QJsonObject &o)
{
    CopyState c;
    static const QHash<QString, State> states{
        {u"off"_s, Off},
        {u"away"_s, Away},
        {u"comparing"_s, Comparing},
        {u"copying"_s, Copying},
        {u"fetching"_s, Fetching},
        {u"receiving"_s, Receiving},
        {u"waiting"_s, Waiting},
        {u"failed"_s, Failed},
        {u"done"_s, Done},
    };
    c.state = states.value(o[u"state"].toString(), Off);
    c.files = o[u"files"].toInt();
    c.bytes = o[u"bytes"].toInteger();
    c.file = o[u"file"].toString();
    c.folder = o[u"folder"].toString();
    if (const auto last = o[u"last"].toInteger(); last > 0) {
        c.last = QDateTime::fromSecsSinceEpoch(last);
    }
    const auto q = o[u"question"].toObject();
    const auto kind = q[u"kind"].toString();
    c.question = kind == u"gone" ? Gone : kind == u"taken" ? Taken : None;
    c.gone = q[u"files"].toInt();
    c.of = q[u"of"].toInt();
    if (const auto e = o[u"error"].toObject(); !e.isEmpty()) {
        c.error = faultText(e);
    }
    const auto problems = o[u"problems"].toArray();
    for (const auto &p : problems) {
        c.problems.append({p[u"file"].toString(), p[u"why"].toString()});
    }
    const auto both = o[u"both"].toArray();
    for (const auto &b : both) {
        c.both.append({b[u"title"].toString(), b[u"other"].toString()});
    }
    return c;
}

Own::Own(Player *player, QObject *parent)
    : QObject(parent)
    , m_player(player)
{
    m_look.setInterval(250);
    connect(&m_look, &QTimer::timeout, this, &Own::connectToService);
    connect(&m_photos, &Player::said, this, &Own::heard);
    connect(&m_photos, &Player::stateChanged, this, [this] {
        if (m_photos.state() == Player::Away || m_photos.state() == Player::Rejected) {
            // It ended, or another one began. (Not while it begins anew by
            // itself, which it does within a second.)
            QTimer::singleShot(2000, this, [this] {
                if (m_photos.state() == Player::Away || m_photos.state() == Player::Rejected) {
                    startService();
                }
            });
        }
    });
    // The service looks for the player once a minute; here it is known at
    // once.
    connect(player, &Player::stateChanged, this, [this] {
        if (m_player->state() == Player::Ready && m_copy.state == CopyState::Away) {
            order(u"now"_s);
        }
    });
    // So it is with one's albums that were changed in the app.
    connect(player, &Player::said, this, [this](const QJsonObject &e) {
        if (e[u"what"].toString() == u"albums" && !m_name.isEmpty() && e[u"album"].toString().startsWith(m_name + u':')) {
            order(u"now"_s);
        }
    });
}

void Own::start()
{
    if (const auto [at, pid] = door(); at.valid()) {
        m_photos.start(at);
    } else {
        startService();
    }
}

void Own::startService()
{
    if (m_starting) {
        return;
    }
    m_starting = true;
    m_looked = 0;
    // As a part of the user's session, so that it goes on without this
    // program. Without systemd: just so.
    auto *p = new QProcess(this);
    const auto alone = [this] {
        const auto exe = program();
        if (const auto pid = door().second; m_renewed && pid > 0) {
            ::kill(pid, SIGTERM);
            // (A second one would leave at once.)
            QThread::msleep(300);
        }
        if (exe.isEmpty() || !QProcess::startDetached(exe, {})) {
            Q_EMIT failed(i18nc("@info", "The photo service prmp-photosd cannot be started. Is prmp Photos installed completely?"));
        }
    };
    connect(p, &QProcess::finished, this, [p, alone](int code, QProcess::ExitStatus status) {
        p->deleteLater();
        if (code != 0 || status != QProcess::NormalExit) {
            alone();
        }
    });
    connect(p, &QProcess::errorOccurred, this, [p, alone](QProcess::ProcessError e) {
        if (e == QProcess::FailedToStart) {
            p->deleteLater();
            alone();
        }
    });
    p->start(u"systemctl"_s, {u"--user"_s, u"--quiet"_s, m_renewed ? u"restart"_s : u"start"_s, Unit});
    m_look.start();
}

/// Once the service has said how it is reached.
void Own::connectToService()
{
    if (m_photos.state() == Player::Ready) {
        m_look.stop();
        m_starting = false;
        return;
    }
    const auto [at, pid] = door();
    if (at.valid() && (at != m_photos.pairing() || m_looked % 8 == 4)) {
        m_photos.start(at);
    }
    if (++m_looked > Patience) {
        m_look.stop();
        m_starting = false;
        Q_EMIT failed(i18nc("@info", "The photo service of this computer does not start. Its messages: journalctl --user -u prmp-photosd"));
    }
}

void Own::heard(const QJsonObject &e)
{
    const auto type = e[u"type"].toString();
    if (type == u"status") {
        const auto version = e[u"server"][u"version"].toString();
        if (version != QStringLiteral(PROJECT_VERSION) && !m_renewed) {
            // The one from before an update still runs.
            m_renewed = true;
            m_starting = false;
            startService();
            return;
        }
        read(e[u"library"].toObject());
        handOver();
    } else if (type == u"library") {
        m_photos.get(u"/library"_s, {}, this, [this](const Answer &a) {
            if (a.ok()) {
                read(a.json);
            }
        });
    } else if (type == u"copy") {
        if (const auto c = CopyState::from(e); c != m_copy) {
            m_copy = c;
            Q_EMIT copyChanged();
        }
    } else if (type == u"receive") {
        Q_EMIT phonesChanged(e[u"phones"].toArray());
    }
}

void Own::read(const QJsonObject &o)
{
    m_known = true;
    m_path = o[u"path"].toString();
    m_there = o[u"there"].toBool();
    m_suggested = o[u"suggested"].toString();
    m_name = o[u"name"].toString();
    m_copying = o[u"copying"].toBool();
    m_hereOnly = o[u"here_only"].toVariant().toStringList();
    m_copy = CopyState::from(o[u"copy"].toObject());
    Q_EMIT changed();
    Q_EMIT copyChanged();
}

bool Own::hasFolder(const QString &folder) const
{
    return m_there && QFileInfo(m_path + u'/' + folder).isDir();
}

QList<Folder> Own::foldersIn(const QString &folder, const QJsonArray &known) const
{
    return Files::allFolders(m_path, folder, Folder::all(known, Side::Own));
}

bool Own::isHereOnly(const QString &folder) const
{
    return std::ranges::any_of(m_hereOnly, [&folder](const QString &f) {
        return folder == f || folder.startsWith(f + u'/');
    });
}

void Own::set(const QJsonObject &change, QObject *who, Then then)
{
    m_photos.put(u"/library"_s, change, who, [this, then](const Answer &a) {
        if (a.ok()) {
            read(a.json);
            // From now on with each session.
            QProcess::startDetached(u"systemctl"_s, {u"--user"_s, u"--quiet"_s, u"enable"_s, Unit});
        }
        then(a);
    });
}

void Own::setHereOnly(const QString &folder, bool on, QObject *who, Then then)
{
    auto all = m_hereOnly;
    all.removeAll(folder);
    if (on) {
        all.append(folder);
    }
    set({{u"here_only"_s, QJsonArray::fromStringList(all)}}, who, std::move(then));
}

void Own::setSender(const QString &sender, bool on, QObject *who, Then then)
{
    const auto path = u"/photos/uploads/senders/"_s + QString::fromLatin1(QUrl::toPercentEncoding(sender));
    m_player->put(path, {{u"library"_s, on ? QJsonValue(m_name) : QJsonValue()}}, who, [this, on, then](const Answer &a) {
        if (a.ok() && on) {
            // What waits there comes at once.
            order(u"now"_s);
        }
        then(a);
    });
}

void Own::order(const QString &what)
{
    m_photos.post(u"/library/copy"_s, {{u"do"_s, what}}, this, [this](const Answer &a) {
        if (!a.ok()) {
            Q_EMIT failed(a.text());
        }
    });
}

void Own::handOver()
{
    if (m_photos.state() != Player::Ready && !m_known) {
        return;
    }
    const auto p = m_player->pairing();
    const auto then = [this](const Answer &a) {
        if (!a.ok()) {
            Q_EMIT failed(a.text());
        }
    };
    if (p.valid()) {
        m_photos.put(u"/library/player"_s, {{u"host"_s, p.host}, {u"port"_s, p.port}, {u"fingerprint"_s, p.fingerprint}, {u"token"_s, p.token}}, this, then);
    } else {
        m_photos.remove(u"/library/player"_s, this, then);
    }
}
