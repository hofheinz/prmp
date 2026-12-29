// What the player says about photos and albums (docs/API.md, "Photos").

#pragma once

#include "crop.h"

#include <QJsonArray>
#include <QJsonObject>
#include <QList>
#include <QString>

#include <optional>

/// Whose library something is in: that of the player, or the user's own on
/// this computer.
enum class Side { Player, Own };

/// A photo of the library, or of an album.
struct Photo {
    enum State {
        Ok,
        /// It has another size than when it was turned or cropped.
        Changed,
        /// It is not in the library.
        Missing,
    };

    /// Its path within the library.
    QString file;
    /// Upright, as it is in the library; 0: not known.
    int width = 0;
    int height = 0;
    /// `2026-07-12T12:39:10`, by the camera's clock.
    QString taken;
    /// Changes with the file.
    QString version;
    /// Clockwise: 0, 90, 180 or 270.
    int rotate = 0;
    Crop crop;
    QString caption;
    State state = Ok;
    Side side = Side::Player;

    static Photo of(const QJsonObject &o, Side side);

    QString name() const;
    QString folder() const;
    /// Its caption, else the file's name.
    QString title() const;
    /// The photo as it is in the library.
    Photo plain() const;
    /// How wide it is for each 1 high, as it is in the library.
    double aspect() const;
    /// Marks its picture as shown here, for a cache.
    QString key() const;

    bool operator==(const Photo &) const = default;
};

struct Album {
    QString id;
    /// Whose it is, for one of a library copied to the player; empty: it is
    /// everybody's.
    QString library;
    QString title;
    /// A change holds only for the version it was made for.
    qint64 version = 0;
    int photos = 0;
    int missing = 0;
    int changed = 0;
    /// The folder it was made from.
    std::optional<QString> folder;
    /// Photos in that folder it does not know.
    int fresh = 0;
    std::optional<Photo> cover;

    /// With its owner: “anna: Summer”.
    QString fullTitle() const
    {
        return library.isEmpty() ? title : library + QLatin1StringView(": ") + title;
    }
    static Album of(const QJsonObject &o, Side side = Side::Player);
};

struct Folder {
    QString path;
    QString name;
    /// With those of the folders in it.
    int photos = 0;
    /// Folders right in it.
    int folders = 0;
    std::optional<Photo> cover;

    static Folder of(const QJsonObject &o, Side side);
    static QList<Folder> all(const QJsonArray &a, Side side);
};

/// How slideshows go, for every device.
struct ShowSettings {
    int seconds = 8;
    bool fade = true;
    bool captions = true;
    bool shuffle = false;
    /// `taken`, `name` or `modified`.
    QString order;

    static ShowSettings of(const QJsonObject &o);
};

/// The slideshow on the TV.
struct Show {
    QString title;
    std::optional<QString> album;
    std::optional<QString> folder;
    int index = 0;
    int count = 0;
    bool paused = false;
    bool shuffle = false;
    std::optional<Photo> photo;

    static Show of(const QJsonObject &o);
};

/// A device that sends photos to the player.
struct Sender {
    QString name;
    /// So many of its photos wait on the player.
    int photos = 0;
    /// The library they come into; empty: that was not said yet.
    QString library;

    static QList<Sender> all(const QJsonArray &a);
    bool operator==(const Sender &) const = default;
};

/// What the window shows, and the TV can show.
struct Place {
    enum Kind {
        None,
        Albums,
        AnAlbum,
        Loose,
        /// The photos of the last weeks, wherever they are.
        New,
        AFolder,
    };

    Kind kind = None;
    /// The album's ID or the folder's path; empty: all of the library.
    QString id;
    Side side = Side::Player;

    bool operator==(const Place &) const = default;
    /// Whether a slideshow of it can be shown.
    bool shows() const
    {
        return kind == AnAlbum || kind == AFolder;
    }
    bool own() const
    {
        return side == Side::Own;
    }
};

QList<Photo> photosOf(const QJsonValue &v, Side side);
/// "12 July 2026, 12:39", as the session's language has it; empty if not known.
QString dateText(const QString &taken);
