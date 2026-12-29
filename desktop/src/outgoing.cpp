#include "outgoing.h"

#include "player.h"

#include <KLocalizedString>
#include <KSystemClipboard>
#include <KUrlMimeData>

#include <QDateTime>
#include <QDir>
#include <QFile>
#include <QImage>
#include <QMimeData>
#include <QStandardPaths>

using namespace Qt::StringLiterals;

Outgoing::Outgoing(Player *from, const QString &library, const QList<Photo> &photos, const QStringList &folders, QObject *parent)
    : QObject(parent)
    , m_from(from)
    , m_library(library)
    , m_photos(photos)
{
    for (const auto &f : folders) {
        m_urls.append(QUrl::fromLocalFile(library + u'/' + f));
    }
    m_soon.setSingleShot(true);
    m_soon.callOnTimeout([this] {
        m_slow = true;
        Q_EMIT progress(m_done, m_photos.size());
    });
    m_soon.start(500);
    QMetaObject::invokeMethod(this, &Outgoing::next, Qt::QueuedConnection);
}

Outgoing::~Outgoing()
{
    if (m_reply) {
        m_reply->disconnect(this);
        m_reply->abort();
        m_reply->deleteLater();
    }
}

QString Outgoing::nameFor(const QString &photo, const QString &type, QSet<QString> *taken)
{
    const auto ends = type == u"image/png" ? QStringList{u"png"_s}
        : type == u"image/webp"            ? QStringList{u"webp"_s}
        : type == u"image/avif"            ? QStringList{u"avif"_s}
        : type == u"image/heic"            ? QStringList{u"heic"_s, u"heif"_s}
                                           : QStringList{u"jpg"_s, u"jpeg"_s};
    const QFileInfo f(photo);
    const auto end = ends.contains(f.suffix().toLower()) ? f.suffix() : ends.first();
    QString name = f.completeBaseName() + u'.' + end;
    for (int n = 2; taken->contains(name.toLower()); ++n) {
        name = u"%1 (%2).%3"_s.arg(f.completeBaseName()).arg(n).arg(end);
    }
    taken->insert(name.toLower());
    return name;
}

void Outgoing::next()
{
    // The library's own files need no copy.
    while (m_done < m_photos.size()) {
        const auto &p = m_photos[m_done];
        if (m_library.isEmpty() || p.rotate != 0 || !p.crop.whole()) {
            fetch(p);
            return;
        }
        m_urls.append(QUrl::fromLocalFile(m_library + u'/' + p.file));
        ++m_done;
    }
    if (m_urls.size() == 1 && m_photos.size() == 1) {
        picture(m_photos.first());
    } else {
        copy();
    }
}

bool Outgoing::makeFolder()
{
    if (!m_folder.isEmpty()) {
        return true;
    }
    const QDir all(QStandardPaths::writableLocation(QStandardPaths::CacheLocation) + u"/copied"_s);
    // What was copied a day ago has been pasted by now.
    const auto now = QDateTime::currentDateTime();
    for (const auto &old : all.entryInfoList(QDir::Dirs | QDir::NoDotAndDotDot)) {
        if (old.lastModified().daysTo(now) > 1) {
            QDir(old.filePath()).removeRecursively();
        }
    }
    m_folder = all.filePath(QString::number(now.toMSecsSinceEpoch()));
    return QDir().mkpath(m_folder);
}

void Outgoing::fetch(const Photo &photo)
{
    m_reply = m_from->file(photo);
    connect(m_reply, &QNetworkReply::finished, this, [this, name = photo.name()] {
        m_reply->deleteLater();
        const auto a = Player::answer(m_reply);
        if (!a.ok()) {
            end(a.text());
            return;
        }
        const auto type = m_reply->header(QNetworkRequest::ContentTypeHeader).toString();
        QFile f;
        if (makeFolder()) {
            f.setFileName(m_folder + u'/' + nameFor(name, type, &m_names));
        }
        if (f.fileName().isEmpty() || !f.open(QFile::WriteOnly) || f.write(a.data) != a.data.size() || !f.flush()) {
            end(i18nc("@info %1: why", "The photo could not be stored on this computer: %1", f.errorString()));
            return;
        }
        m_urls.append(QUrl::fromLocalFile(f.fileName()));
        ++m_done;
        if (m_slow) {
            Q_EMIT progress(m_done, m_photos.size());
        }
        next();
    });
}

void Outgoing::picture(const Photo &photo)
{
    m_reply = m_from->image(photo, 3840);
    connect(m_reply, &QNetworkReply::finished, this, [this] {
        m_reply->deleteLater();
        const auto a = Player::answer(m_reply);
        // Without a picture there still is the file.
        copy(a.ok() ? a.data : QByteArray());
    });
}

void Outgoing::copy(const QByteArray &jpeg)
{
    auto *data = new QMimeData;
    data->setUrls(m_urls);
    // For programs that see only what they are given (Flatpak).
    KUrlMimeData::exportUrlsToPortal(data);
    if (const auto picture = QImage::fromData(jpeg); !picture.isNull()) {
        // For the programs that take one as it is, and all others.
        data->setData(u"image/jpeg"_s, jpeg);
        data->setImageData(picture);
    }
    // (Also if another window has come to the front by now.)
    KSystemClipboard::instance()->setMimeData(data, QClipboard::Clipboard);
    end();
}

void Outgoing::end(const QString &error)
{
    m_soon.stop();
    deleteLater();
    Q_EMIT finished(error);
}
