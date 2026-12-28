#include "cardfiles.h"

#include <KFileMetaData/ExtractorCollection>
#include <KFileMetaData/SimpleExtractionResult>

#include <QCryptographicHash>
#include <QDateTime>
#include <QDir>
#include <QFile>
#include <QMimeDatabase>
#include <QRegularExpression>
#include <QSet>

using namespace Qt::StringLiterals;

namespace
{
// The same as in player/crates/prmp-photos/src/head.rs.
const QSet<QString> Photos{u"jpg"_s, u"jpeg"_s, u"jpe"_s, u"png"_s, u"webp"_s, u"heic"_s, u"heif"_s, u"hif"_s, u"avif"_s};
const QSet<QString> Others{
    u"3fr"_s, u"arw"_s, u"cr2"_s, u"cr3"_s, u"crw"_s,  u"dng"_s, u"erf"_s, u"gpr"_s,  u"iiq"_s, u"kdc"_s,  u"mef"_s, u"mos"_s, u"mrw"_s,
    u"nef"_s, u"nrw"_s, u"orf"_s, u"pef"_s, u"raf"_s,  u"raw"_s, u"rw2"_s, u"rwl"_s,  u"sr2"_s, u"srf"_s,  u"srw"_s, u"x3f"_s, u"3gp"_s,
    u"avi"_s, u"insv"_s, u"m2ts"_s, u"m4v"_s, u"mkv"_s, u"mov"_s, u"mp4"_s, u"mpg"_s, u"mts"_s, u"webm"_s, u"wmv"_s, u"xmp"_s,
};

/// Folders within folders, at most.
constexpr int Deep = 12;
/// So much of a file, from its start, is its fingerprint.
constexpr qint64 Start = 64 * 1024;

QString suffix(const QString &name)
{
    const auto dot = name.lastIndexOf(u'.');
    return dot < 0 ? QString() : name.sliced(dot + 1).toLower();
}

void find(const QFileInfo &at, int deep, QFileInfoList &out)
{
    if (at.isDir()) {
        if (deep > Deep) {
            return;
        }
        // Hidden ones are not listed; links could lead anywhere.
        const auto all = QDir(at.filePath()).entryInfoList(QDir::Files | QDir::Dirs | QDir::NoDotAndDotDot | QDir::NoSymLinks, QDir::Name);
        for (const auto &e : all) {
            find(e, deep + 1, out);
        }
    } else if (CardFiles::isPhoto(at.fileName()) || CardFiles::isOther(at.fileName())) {
        out.append(at);
    }
}

/// When a photo or raw file says it was taken.
QString dateOf(const QString &path, const QMimeDatabase &kinds, const KFileMetaData::ExtractorCollection &readers)
{
    const auto kind = kinds.mimeTypeForFile(path, QMimeDatabase::MatchExtension).name();
    if (!kind.startsWith("image/"_L1)) {
        return {};
    }
    const auto all = readers.fetchExtractors(kind);
    for (auto *r : all) {
        KFileMetaData::SimpleExtractionResult out(path, kind, KFileMetaData::ExtractionResult::ExtractMetaData);
        r->extract(&out);
        const auto properties = out.properties();
        for (const auto p : {KFileMetaData::Property::PhotoDateTimeOriginal, KFileMetaData::Property::ImageDateTime}) {
            // By the camera's clock, wherever it was.
            if (const auto t = properties.value(p).toDateTime(); t.isValid() && t.date().year() > 1970) {
                return QDateTime(t.date(), t.time()).toString(u"yyyy-MM-ddTHH:mm:ss");
            }
        }
    }
    return {};
}
}

QString CardFile::name() const
{
    return path.section(u'/', -1);
}

QString CardFile::stem() const
{
    const auto dot = path.lastIndexOf(u'.');
    return dot > path.lastIndexOf(u'/') ? path.first(dot).toLower() : path.toLower();
}

namespace CardFiles
{
bool isPhoto(const QString &name)
{
    return Photos.contains(suffix(name));
}

bool isOther(const QString &name)
{
    return Others.contains(suffix(name));
}

QString dateIn(const QString &name)
{
    static const QRegularExpression pattern(
        u"(?<!\\d)((?:19|20)\\d\\d)[-_.]?(0[1-9]|1[0-2])[-_.]?(0[1-9]|[12]\\d|3[01])(?:[-_ T]([01]\\d|2[0-3])[-.:]?([0-5]\\d)[-.:]?([0-5]\\d)|(?!\\d))"_s);
    const auto m = pattern.match(name);
    if (!m.hasMatch() || !QDate(m.captured(1).toInt(), m.captured(2).toInt(), m.captured(3).toInt()).isValid()) {
        return {};
    }
    const auto part = [&m](int n) {
        return m.captured(n).isEmpty() ? u"00"_s : m.captured(n);
    };
    return u"%1-%2-%3T%4:%5:%6"_s.arg(m.captured(1), m.captured(2), m.captured(3), part(4), part(5), part(6));
}

QString fingerprint(const QString &path)
{
    QFile f(path);
    if (!f.open(QFile::ReadOnly)) {
        return {};
    }
    const auto start = f.read(Start);
    if (f.error() != QFile::NoError) {
        return {};
    }
    const auto hash = QCryptographicHash::hash(start, QCryptographicHash::Sha256).toHex().first(32);
    return QString::number(f.size()) + u'-' + QString::fromLatin1(hash);
}

QString sha256(const QString &path)
{
    QFile f(path);
    QCryptographicHash hash(QCryptographicHash::Sha256);
    return f.open(QFile::ReadOnly) && hash.addData(&f) ? QString::fromLatin1(hash.result().toHex()) : QString();
}

QList<CardFile> read(const QStringList &paths, const std::function<bool(int)> &seen)
{
    QFileInfoList files;
    for (const auto &p : paths) {
        find(QFileInfo(p), 0, files);
    }
    const QMimeDatabase kinds;
    const KFileMetaData::ExtractorCollection readers;
    QList<CardFile> all;
    for (const auto &f : std::as_const(files)) {
        if (seen(all.size() + 1)) {
            break;
        }
        CardFile c;
        c.path = f.filePath();
        c.bytes = f.size();
        c.photo = isPhoto(f.fileName());
        c.fingerprint = fingerprint(c.path);
        c.taken = dateOf(c.path, kinds, readers);
        if (c.taken.isEmpty()) {
            c.taken = dateIn(f.fileName());
        }
        if (c.taken.isEmpty()) {
            c.taken = f.lastModified().toString(u"yyyy-MM-ddTHH:mm:ss");
        }
        all.append(c);
    }
    std::ranges::stable_sort(all, {}, &CardFile::taken);
    return all;
}

QList<CardFile> toCopy(const QList<CardFile> &all, const QStringList &chosen, bool others)
{
    const QSet<QString> wanted(chosen.begin(), chosen.end());
    // Photos that could be copied and are not to be: their raw files stay, too.
    QSet<QString> left;
    for (const auto &f : all) {
        if (f.photo && f.known != CardFile::There && !wanted.contains(f.path)) {
            left.insert(f.stem());
        }
    }
    QList<CardFile> out;
    for (const auto &f : all) {
        if (f.photo ? wanted.contains(f.path) : others && f.known == CardFile::New && !left.contains(f.stem())) {
            out.append(f);
        }
    }
    return out;
}
}
