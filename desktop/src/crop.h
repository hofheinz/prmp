// The frame around what is shown of a photo; as in the app
// (ui/photos/Crop.kt).

#pragma once

#include <QJsonArray>
#include <QString>
#include <Qt>

#include <optional>

/// What of a frame is dragged: on which side it is, from -1 (left, top) over
/// 0 to 1; 0 and 0: all of it.
struct Grip {
    int x = 0;
    int y = 0;

    bool operator==(const Grip &) const = default;
    Qt::CursorShape cursor() const;
};

/// The shapes a photo can be cropped to.
enum class Shape {
    Free,
    /// 16:9, as the TV.
    Wide,
    /// The photo's own.
    Original,
};

/// What is shown of a photo once it is turned: its edges as fractions of the
/// turned photo's width and height, from 0 (left, top) to 1.
struct Crop {
    double left = 0;
    double top = 0;
    double right = 1;
    double bottom = 1;

    /// The player's four numbers; anything else: all of the photo.
    static Crop of(const QJsonArray &numbers);
    QJsonArray numbers() const;
    /// The numbers with commas; empty: all of the photo.
    QString text() const;

    double width() const
    {
        return right - left;
    }
    double height() const
    {
        return bottom - top;
    }
    /// All of the photo, give or take what nobody sees.
    bool whole() const;
    /// The same part of the photo turned by 90° clockwise, or the other way.
    Crop turned(bool clockwise) const;
    /// This frame in another shape, `ratio` wide for each 1 high (in
    /// fractions, see ratioOf()): as wide as it is if that fits, around the
    /// same middle as far as the photo reaches.
    Crop shaped(double ratio) const;
    /// The frame after its `grip` was dragged by `dx` and `dy` (fractions of
    /// the photo), kept in the shape `ratio` if there is one. It stays on
    /// the photo and does not get smaller than the player allows.
    Crop dragged(Grip grip, double dx, double dy, std::optional<double> ratio) const;
    /// The grip at `x`, `y`: an edge within `reachX` or `reachY` of it, a
    /// corner where two meet; all in fractions of the photo. None outside.
    std::optional<Grip> gripAt(double x, double y, double reachX, double reachY) const;

    bool operator==(const Crop &) const = default;
};

/// How wide a photo, `aspect` wide for each 1 high in the library, is for
/// each 1 high once it is turned by `rotate`.
double turnedAspect(double aspect, int rotate);
/// A frame's shape in fractions of a photo that wide; none: any.
std::optional<double> ratioOf(Shape shape, double turnedAspect);
