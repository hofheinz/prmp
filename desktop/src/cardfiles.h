// What is on a memory card or in any folder. Nothing here changes it.
//
// What the player has is asked by fingerprint: that takes the start of a
// file, not all of it, and finds a photo wherever in the library it is,
// however it came there.

#pragma once

#include <QList>
#include <QString>
#include <QStringList>

#include <functional>

struct CardFile {
    enum Known {
        New,
        /// It is in the library.
        There,
        /// It was in the library, and is not any more.
        Gone,
    };

    QString path;
    qint64 bytes = 0;
    /// Else a film or a camera's raw file: the library keeps it, but does
    /// not show it.
    bool photo = true;
    /// `2026-07-12T12:39:10`: by the camera's clock, or else the date in
    /// its name or that of the file.
    QString taken;
    QString fingerprint;
    Known known = New;

    QString name() const;
    /// Its path without the end: the same for a photo and its raw file.
    QString stem() const;
};

namespace CardFiles
{
/// Whether a file is a photo by its name, of a kind the player reads.
bool isPhoto(const QString &name);
/// Whether it is a film or raw file, by its name.
bool isOther(const QString &name);
/// The date many cameras and messengers put into a name, `20260712_123910`
/// or `IMG-20260712-WA0001`; empty: none.
QString dateIn(const QString &name);
/// The size of a file, a hyphen, and the first 32 digits of the SHA-256 of
/// its first 64 KiB; empty: it cannot be read.
QString fingerprint(const QString &path);
/// The SHA-256 of a file, in hex; empty: it cannot be read.
QString sha256(const QString &path);

/// The photos, films and raw files among `paths` and in the folders there,
/// the oldest first. `seen` hears how many there are so far; true: stop.
QList<CardFile> read(const QStringList &paths, const std::function<bool(int)> &seen);

/// Those to be copied: the `chosen` photos, and with `others` also films and
/// raw files that are not in the library. A raw file goes with its photo.
QList<CardFile> toCopy(const QList<CardFile> &all, const QStringList &chosen, bool others);
}
