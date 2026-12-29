// Changes of the files in the user's own library: moving, renaming, the trash.
// What belongs together stays so: a photo's raw file and the film beside it go
// with it.

#pragma once

#include "types.h"

#include <QStringList>

class KJob;
class QWidget;

namespace Files
{
/// The folders in `folder` of the library at `root`: `known`, as the service
/// has them, and those without photos, which it does not know.
QList<Folder> allFolders(const QString &root, const QString &folder, QList<Folder> known);

/// `files` of the library at `root` with those that belong to them: raw files,
/// films and notes of the same name, but for its end. Their whole paths, each
/// once.
QStringList together(const QString &root, const QStringList &files);

/// Move files and folders into a folder of the library, by their paths within
/// it. The job has begun, and can be undone.
KJob *moveInto(const QString &root, const QString &folder, const QStringList &files, const QStringList &folders, QWidget *window);

/// Move them to the trash, if the user agrees; null: they do not.
KJob *trash(const QString &root, const QStringList &files, const QStringList &folders, QWidget *window);

/// A file or folder with another name: from and to, whole paths.
using Renamed = QList<std::pair<QString, QString>>;
/// New names for `files`: `name`, with a number if there are several, in their
/// order. Empty: a file with such a name is there already (`taken`).
Renamed names(const QString &root, const QStringList &files, const QString &name, QString *taken);
/// Give them, all or none; the reason if it did not work.
QString rename(const Renamed &all);
Renamed back(const Renamed &all);

/// Whether a file or folder can have this name.
bool isName(const QString &name);
}
