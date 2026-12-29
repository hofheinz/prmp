#include "files.h"

#include "cardfiles.h"

#include <KIO/CopyJob>
#include <KIO/FileUndoManager>
#include <KJobWidgets>
#include <KLocalizedString>
#include <KMessageBox>

#include <QCollator>
#include <QDir>
#include <QFileInfo>
#include <QUrl>

using namespace Qt::StringLiterals;

namespace
{
/// The folder in the library the service keeps the albums' files in.
constexpr auto AlbumFiles = "Albums"_L1;

/// The folders in a folder, but for hidden ones and that of the albums.
QStringList foldersIn(const QString &root, const QString &folder)
{
    auto all = QDir(folder.isEmpty() ? root : root + u'/' + folder).entryList(QDir::Dirs | QDir::NoDotAndDotDot);
    if (folder.isEmpty()) {
        all.removeOne(AlbumFiles);
    }
    return all;
}

QList<QUrl> urls(const QStringList &paths)
{
    QList<QUrl> all;
    for (const auto &p : paths) {
        all.append(QUrl::fromLocalFile(p));
    }
    return all;
}

QStringList below(const QString &root, const QStringList &folders)
{
    QStringList all;
    for (const auto &f : folders) {
        all.append(root + u'/' + f);
    }
    return all;
}

/// A photo and what belongs to it: for `Sea.jpg` that is `Sea.cr3`, `Sea.xmp`,
/// and as digiKam and darktable write notes, `Sea.jpg.xmp` and `Sea.cr3.xmp`.
QStringList family(const QString &path)
{
    const QFileInfo photo(path);
    const auto stem = photo.completeBaseName();
    const auto belongs = [&](const QFileInfo &f) {
        const auto base = f.completeBaseName();
        return CardFiles::isOther(f.fileName())
            && (base == stem || base == photo.fileName() || (CardFiles::isOther(base) && QFileInfo(base).completeBaseName() == stem));
    };
    QStringList all{path};
    // (Not by a pattern: any sign may be in the name.)
    const auto beside = photo.dir().entryInfoList(QDir::Files);
    for (const auto &f : beside) {
        if (belongs(f)) {
            all.append(f.filePath());
        }
    }
    return all;
}
}

namespace Files
{
QList<Folder> allFolders(const QString &root, const QString &folder, QList<Folder> known)
{
    auto more = foldersIn(root, folder);
    for (const auto &k : std::as_const(known)) {
        more.removeOne(k.name);
    }
    for (const auto &name : std::as_const(more)) {
        Folder f;
        f.path = folder.isEmpty() ? name : folder + u'/' + name;
        f.name = name;
        known.append(f);
    }
    for (auto &f : known) {
        f.folders = std::max<int>(f.folders, foldersIn(root, f.path).size());
    }
    if (!more.isEmpty()) {
        QCollator order;
        order.setNumericMode(true);
        order.setCaseSensitivity(Qt::CaseInsensitive);
        std::ranges::stable_sort(known, [&order](const Folder &a, const Folder &b) {
            return order.compare(a.name, b.name) < 0;
        });
    }
    return known;
}

QStringList together(const QString &root, const QStringList &files)
{
    QStringList all;
    for (const auto &f : files) {
        all.append(family(root + u'/' + f));
    }
    all.removeDuplicates();
    return all;
}

KJob *moveInto(const QString &root, const QString &folder, const QStringList &files, const QStringList &folders, QWidget *window)
{
    auto all = below(root, folders);
    all.append(together(root, files));
    const auto to = folder.isEmpty() ? root : root + u'/' + folder;
    // What is there already stays, without a question.
    all.removeIf([&to](const QString &f) {
        return QFileInfo(f).path() == to;
    });
    if (all.isEmpty()) {
        return nullptr;
    }
    auto *job = KIO::move(urls(all), QUrl::fromLocalFile(to));
    KJobWidgets::setWindow(job, window);
    KIO::FileUndoManager::self()->recordCopyJob(job);
    return job;
}

KJob *trash(const QString &root, const QStringList &files, const QStringList &folders, QWidget *window)
{
    QStringList what;
    if (!folders.isEmpty()) {
        what.append(i18np("a folder with all that is in it", "%1 folders with all that is in them", folders.size()));
    }
    if (!files.isEmpty()) {
        what.append(i18np("one photo", "%1 photos", files.size()));
    }
    const auto answer = KMessageBox::warningContinueCancel(window,
                                                           i18nc("@info %1: what, such as “3 photos”",
                                                                 "This moves %1 to the trash of this computer, and out of your library. The copy on the player follows. There, too, the files are kept in a trash for 30 days.",
                                                                 what.join(i18nc("between two things", " and "))),
                                                           i18nc("@title:window", "Move to the trash?"),
                                                           KGuiItem(i18nc("@action:button", "Move to Trash"), u"user-trash"_s),
                                                           KStandardGuiItem::cancel(),
                                                           u"MoveToTrash"_s);
    if (answer != KMessageBox::Continue) {
        return nullptr;
    }
    const auto all = urls(below(root, folders) + together(root, files));
    auto *job = KIO::trash(all);
    KJobWidgets::setWindow(job, window);
    KIO::FileUndoManager::self()->recordJob(KIO::FileUndoManager::Trash, all, QUrl(u"trash:/"_s), job);
    return job;
}

bool isName(const QString &name)
{
    // The player's disk may take fewer signs than this one.
    static constexpr auto Bad = "/\\:*?\"<>|"_L1;
    return !name.trimmed().isEmpty() && !name.startsWith(u'.') && !name.endsWith(u'.') && std::ranges::none_of(name, [](QChar c) {
        return Bad.contains(c) || c.unicode() < 32;
    });
}

Renamed names(const QString &root, const QStringList &files, const QString &name, QString *taken)
{
    Renamed all;
    QStringList from;
    const int digits = QString::number(files.size()).size();
    for (int n = 0; n < files.size(); ++n) {
        const auto stem = files.size() == 1 ? name : name + u' ' + QString::number(n + 1).rightJustified(digits, u'0');
        const auto one = family(root + u'/' + files[n]);
        const auto before = QFileInfo(files[n]).completeBaseName().size();
        for (const auto &f : one) {
            if (!from.contains(f)) {
                from.append(f);
                all.append({f, QFileInfo(f).path() + u'/' + stem + QFileInfo(f).fileName().sliced(before)});
            }
        }
    }
    QSet<QString> to;
    for (const auto &[f, t] : std::as_const(all)) {
        if (to.contains(t) || (QFileInfo::exists(t) && !from.contains(t))) {
            *taken = QFileInfo(t).fileName();
            return {};
        }
        to.insert(t);
    }
    return all;
}

QString rename(const Renamed &all)
{
    // By way of hidden names: “Sea 1” may be to become “Sea 2”, and that one
    // something else.
    const auto over = [](const QString &path) {
        return QFileInfo(path).path() + u"/.renamed-"_s + QFileInfo(path).fileName();
    };
    Renamed steps;
    for (const auto &[from, to] : all) {
        steps.append({from, over(from)});
    }
    for (const auto &[from, to] : all) {
        steps.append({over(from), to});
    }
    for (int n = 0; n < steps.size(); ++n) {
        QFile f(steps[n].first);
        if (!f.rename(steps[n].second)) {
            const auto why = f.errorString();
            // As if nothing had been.
            while (--n >= 0) {
                QFile::rename(steps[n].second, steps[n].first);
            }
            return why;
        }
    }
    return {};
}

Renamed back(const Renamed &all)
{
    Renamed out;
    for (const auto &[from, to] : all) {
        out.append({to, from});
    }
    return out;
}
}
