#include "crop.h"

#include <QJsonArray>
#include <QTest>

namespace
{
constexpr Crop Whole;
constexpr double Least = 0.05;

bool near(double a, double b)
{
    return std::abs(a - b) < 0.0001;
}

bool same(const Crop &a, const Crop &b)
{
    return near(a.left, b.left) && near(a.top, b.top) && near(a.right, b.right) && near(a.bottom, b.bottom);
}

bool inside(const Crop &c)
{
    return c.left >= 0 && c.top >= 0 && c.right <= 1 && c.bottom <= 1 && c.width() > 0 && c.height() > 0;
}
}

class CropTest : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void turnsWithThePhoto()
    {
        // The upper left corner of a photo is its upper right one after a
        // turn clockwise.
        const Crop corner{0, 0, 0.25, 0.5};
        QVERIFY(same(corner.turned(true), {0.5, 0, 1, 0.25}));
        QVERIFY(same(corner.turned(false), {0, 0.75, 0.5, 1}));
        const Crop c{0.1, 0.2, 0.7, 0.5};
        QVERIFY(same(c.turned(true).turned(false), c));
        QVERIFY(same(c.turned(true).turned(true).turned(true).turned(true), c));
    }

    void takesAShapeWithinThePhoto()
    {
        // A photo in landscape, 3:2, for the TV: all of its width.
        QVERIFY(same(Whole.shaped(*ratioOf(Shape::Wide, 1.5)), {0, 0.078125, 1, 0.921875}));
        // One in portrait, 2:3: a strip across it.
        const auto tall = Whole.shaped(*ratioOf(Shape::Wide, 2 / 3.0));
        QVERIFY(near(tall.width() * 2 / (tall.height() * 3), 16 / 9.0));
        // Near an edge it moves inwards.
        const auto low = Crop{0, 0.9, 1, 1}.shaped(*ratioOf(Shape::Wide, 1.5));
        QVERIFY(inside(low) && near(low.bottom, 1));
        QVERIFY(near(turnedAspect(1.5, 270), 2 / 3.0));
        QCOMPARE(turnedAspect(1.5, 180), 1.5);
        QVERIFY(!ratioOf(Shape::Free, 1.5));
    }

    void followsThePointer()
    {
        const Crop c{0.2, 0.2, 0.8, 0.8};
        QVERIFY(same(c.dragged({-1, 0}, 0.1, 0.4, {}), {0.3, 0.2, 0.8, 0.8}));
        QVERIFY(same(c.dragged({1, -1}, 0.1, -0.1, {}), {0.2, 0.1, 0.9, 0.8}));
        // It moves as a whole, to the edge and no further.
        QVERIFY(same(c.dragged({}, 0.7, -0.5, {}), {0.4, 0, 1, 0.6}));
        // An edge does not pass the one across.
        QVERIFY(near(c.dragged({-1, 0}, 0.9, 0, {}).width(), Least));
        QVERIFY(same(c.dragged({1, 1}, 5, 5, {}), {0.2, 0.2, 1, 1}));
    }

    void followsThePointerInItsShape()
    {
        const double r = 1.185;
        const auto start = Whole.shaped(r);
        for (const int x : {-1, 0, 1}) {
            for (const int y : {-1, 0, 1}) {
                for (const double dx : {-2.0, -0.3, 0.0, 0.3, 2.0}) {
                    for (const double dy : {-2.0, -0.2, 0.0, 0.2, 2.0}) {
                        const auto c = start.dragged({x, y}, dx, dy, r);
                        QVERIFY(inside(c));
                        QVERIFY(std::abs(c.width() / c.height() - r) < 0.01);
                    }
                }
            }
        }
        // The corner across stays.
        const Crop c{0.2, 0.2, 0.6, 0.6};
        QVERIFY(same(c.dragged({1, 1}, 0.1, 0, 1.0), {0.2, 0.2, 0.7, 0.7}));
        QVERIFY(same(c.dragged({-1, -1}, -0.1, 0, 1.0), {0.1, 0.1, 0.6, 0.6}));
    }

    void knowsWhatIsTaken()
    {
        const auto grip = [](const Crop &c, double x, double y, double reach) {
            return c.gripAt(x, y, reach, reach);
        };
        const Crop c{0.2, 0.2, 0.8, 0.8};
        QVERIFY(grip(c, 0.5, 0.5, 0.05) == Grip{});
        QVERIFY((grip(c, 0.18, 0.22, 0.05) == Grip{-1, -1}));
        QVERIFY((grip(c, 0.78, 0.5, 0.05) == Grip{1, 0}));
        QVERIFY((grip(c, 0.5, 0.84, 0.05) == Grip{0, 1}));
        QVERIFY(!grip(c, 0.05, 0.5, 0.05));
        // A small frame is still moved in its middle.
        const Crop small{0.4, 0.4, 0.5, 0.5};
        QVERIFY(grip(small, 0.45, 0.45, 0.2) == Grip{});
        QVERIFY((grip(small, 0.41, 0.41, 0.2) == Grip{-1, -1}));
    }

    void saysAllOfItPlainly()
    {
        QCOMPARE(Crop({0.0004, 0, 1, 0.9996}).numbers(), QJsonArray({0, 0, 1, 1}));
        QVERIFY(same(Crop::of(Crop{0.1, 0.2, 0.7, 0.5}.numbers()), {0.1, 0.2, 0.7, 0.5}));
        QVERIFY(Crop::of({}).whole());
        QVERIFY(Crop::of({1, 2}).whole());
    }
};

QTEST_APPLESS_MAIN(CropTest)

#include "croptest.moc"
