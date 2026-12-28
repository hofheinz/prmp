#include "crop.h"

#include <QStringList>

#include <algorithm>
#include <cmath>

namespace
{
/// The least width and height of a frame.
constexpr double Least = 0.05;
/// Less than this, nobody sees.
constexpr double Nothing = 0.001;

/// A frame of `w` × `h` at `x`, `y`, moved as little as needed to be on the
/// photo.
Crop at(double x, double y, double w, double h)
{
    const double l = std::clamp(x, 0.0, std::max(1 - w, 0.0));
    const double t = std::clamp(y, 0.0, std::max(1 - h, 0.0));
    return {l, t, std::min(l + w, 1.0), std::min(t + h, 1.0)};
}

double rounded(double v)
{
    return std::round(v * 100000) / 100000;
}
}

Qt::CursorShape Grip::cursor() const
{
    if (x == 0 && y == 0) {
        return Qt::SizeAllCursor;
    }
    if (y == 0) {
        return Qt::SizeHorCursor;
    }
    if (x == 0) {
        return Qt::SizeVerCursor;
    }
    return x == y ? Qt::SizeFDiagCursor : Qt::SizeBDiagCursor;
}

Crop Crop::of(const QJsonArray &n)
{
    return n.size() == 4 ? Crop{n[0].toDouble(), n[1].toDouble(), n[2].toDouble(), n[3].toDouble()} : Crop{};
}

QJsonArray Crop::numbers() const
{
    const Crop c = whole() ? Crop{} : *this;
    return {rounded(c.left), rounded(c.top), rounded(c.right), rounded(c.bottom)};
}

QString Crop::text() const
{
    if (whole()) {
        return {};
    }
    QStringList all;
    for (const double v : {left, top, right, bottom}) {
        all.append(QString::number(rounded(v)));
    }
    return all.join(u',');
}

bool Crop::whole() const
{
    return left < Nothing && top < Nothing && right > 1 - Nothing && bottom > 1 - Nothing;
}

Crop Crop::turned(bool clockwise) const
{
    return clockwise ? Crop{1 - bottom, left, 1 - top, right} : Crop{top, 1 - right, bottom, 1 - left};
}

Crop Crop::shaped(double ratio) const
{
    double w = width();
    double h = w / ratio;
    if (h > 1) {
        w = ratio;
        h = 1;
    }
    return at((left + right - w) / 2, (top + bottom - h) / 2, w, h);
}

Crop Crop::dragged(Grip g, double dx, double dy, std::optional<double> shape) const
{
    if (g == Grip{}) {
        return at(left + dx, top + dy, width(), height());
    }
    if (!shape) {
        Crop c = *this;
        if (g.x < 0) {
            c.left = std::clamp(left + dx, 0.0, std::max(right - Least, 0.0));
        } else if (g.x > 0) {
            c.right = std::clamp(right + dx, std::min(left + Least, 1.0), 1.0);
        }
        if (g.y < 0) {
            c.top = std::clamp(top + dy, 0.0, std::max(bottom - Least, 0.0));
        } else if (g.y > 0) {
            c.bottom = std::clamp(bottom + dy, std::min(top + Least, 1.0), 1.0);
        }
        return c;
    }
    const double ratio = *shape;
    // As wide as the drag wants it by either direction, and as there is room for.
    const double byX = g.x == 0 ? 0 : width() + g.x * dx;
    const double byY = g.y == 0 ? 0 : (height() + g.y * dy) * ratio;
    const auto room = [](int side, double low, double high) {
        return side > 0 ? 1 - low : side < 0 ? high : 1.0;
    };
    const double most = std::min(room(g.x, left, right), room(g.y, top, bottom) * ratio);
    const double w = std::clamp(std::max(byX, byY), std::min(Least * std::max(ratio, 1.0), most), most);
    const double h = w / ratio;
    // The corner or edge across from the grip stays; an edge alone keeps the middle.
    const auto place = [](int side, double low, double high, double length) {
        return side > 0 ? low : side < 0 ? high - length : (low + high - length) / 2;
    };
    return at(place(g.x, left, right, w), place(g.y, top, bottom, h), w, h);
}

std::optional<Grip> Crop::gripAt(double x, double y, double reachX, double reachY) const
{
    if (x < left - reachX || x > right + reachX || y < top - reachY || y > bottom + reachY) {
        return std::nullopt;
    }
    // In a small frame, both edges are near: the nearer one, and the middle third moves it.
    const auto side = [](double at, double low, double high, double reach) {
        const double within = std::min(reach, (high - low) / 3);
        const double toLow = at - low;
        const double toHigh = high - at;
        return toLow < within && toLow <= toHigh ? -1 : toHigh < within ? 1 : 0;
    };
    return Grip{side(x, left, right, reachX), side(y, top, bottom, reachY)};
}

double turnedAspect(double aspect, int rotate)
{
    return rotate % 180 == 0 ? aspect : 1 / aspect;
}

std::optional<double> ratioOf(Shape shape, double aspect)
{
    switch (shape) {
    case Shape::Free:
        return std::nullopt;
    case Shape::Wide:
        return 16.0 / 9 / aspect;
    case Shape::Original:
        return 1.0;
    }
    return std::nullopt;
}
