#include "copyjob.h"

#include "player.h"

#include <KLocalizedString>

#include <QFile>
#include <QtConcurrentRun>

using namespace Qt::StringLiterals;

namespace
{
/// Side by side, so that small files do not wait for the answers to the ones
/// before.
constexpr int AtOnce = 3;
}

CopyJob::CopyJob(Player *player, const QList<CardFile> &files, const QString &folder, bool monthly, const QString &from, QObject *parent)
    : KJob(parent)
    , m_player(player)
    , m_files(files)
    , m_folder(folder)
    , m_monthly(monthly)
    , m_from(from)
{
    setCapabilities(Killable);
    setProgressUnit(Bytes);
}

qint64 CopyJob::bytes(const QList<CardFile> &files)
{
    qint64 n = 0;
    for (const auto &f : files) {
        n += f.bytes;
    }
    return n;
}

void CopyJob::start()
{
    setTotalAmount(Bytes, bytes(m_files));
    setTotalAmount(Files, m_files.size());
    Q_EMIT description(this, i18nc("@title job", "Copying photos into the library"), {i18nc("@label source of the files", "From"), m_from}, {i18nc("@label destination of the files", "To"), m_player->side() == Side::Own ? i18nc("@item", "My photos") : m_player->name()});
    QMetaObject::invokeMethod(this, &CopyJob::next, Qt::QueuedConnection);
}

void CopyJob::next()
{
    if (m_over) {
        return;
    }
    if (m_done == m_files.size()) {
        m_over = true;
        emitResult();
        return;
    }
    while (m_now.size() < AtOnce && m_next < m_files.size()) {
        const int n = m_next++;
        m_now.insert(n, {});
        QtConcurrent::run(&CardFiles::sha256, m_files[n].path).then(this, [this, n](const QString &sha256) {
            send(n, sha256);
        });
    }
}

void CopyJob::send(int n, const QString &sha256)
{
    if (m_over) {
        return;
    }
    const auto &f = m_files[n];
    auto *file = new QFile(f.path);
    if (sha256.isEmpty() || !file->open(QFile::ReadOnly)) {
        const auto why = file->errorString();
        delete file;
        failed(n, sha256.isEmpty() ? i18nc("@info", "The file cannot be read.") : why);
        return;
    }
    Query about{{u"name"_s, f.name()}, {u"taken"_s, f.taken}};
    if (!m_folder.isEmpty()) {
        about.append({u"folder"_s, m_folder});
    }
    if (m_monthly) {
        about.append({u"monthly"_s, u"true"_s});
    }
    if (f.known == CardFile::Gone) {
        about.append({u"again"_s, u"true"_s});
    }
    auto *r = m_player->upload(sha256, about, file);
    file->setParent(r);
    m_now[n].reply = r;
    connect(r, &QNetworkReply::uploadProgress, this, [this, n](qint64 sent, qint64) {
        if (const auto it = m_now.find(n); it != m_now.end() && sent > 0) {
            it->bytes = std::min(sent, m_files[n].bytes);
            progress();
        }
    });
    connect(r, &QNetworkReply::finished, this, [this, n, r] {
        r->deleteLater();
        if (!m_over) {
            came(n, Player::answer(r));
        }
    });
}

void CopyJob::came(int n, const Answer &a)
{
    if (!a.ok()) {
        // Without the player, without a pairing or with a full disk the
        // others will not get there, either.
        if (a.stranger || a.status == 0 || a.status == 401 || a.error == u"disk_full" || a.error == u"no_photo_uploads") {
            stop();
            setError(UserDefinedError);
            setErrorText(a.text());
            emitResult();
        } else {
            failed(n, a.text());
        }
        return;
    }
    if (a.json[u"stored"].toBool()) {
        ++m_copied;
    }
    m_there.insert(m_files[n].path);
    if (m_files[n].photo) {
        m_photos.insert(n, a.json[u"file"].toString());
    }
    finish(n);
}

void CopyJob::failed(int n, const QString &why)
{
    m_failures.append({m_files[n].path, why});
    finish(n);
}

void CopyJob::finish(int n)
{
    m_now.remove(n);
    ++m_done;
    m_doneBytes += m_files[n].bytes;
    progress();
    next();
}

void CopyJob::progress()
{
    qint64 bytes = m_doneBytes;
    for (const auto &s : std::as_const(m_now)) {
        bytes += s.bytes;
    }
    setProcessedAmount(Files, m_done);
    setProcessedAmount(Bytes, bytes);
}

void CopyJob::stop()
{
    m_over = true;
    for (const auto &s : std::as_const(m_now)) {
        if (s.reply) {
            s.reply->abort();
        }
    }
}

bool CopyJob::doKill()
{
    stop();
    return true;
}
