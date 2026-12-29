// Scrolling while something is dragged.

#include "dragscroll.h"

#include <QDragMoveEvent>
#include <QListView>
#include <QMimeData>
#include <QScrollBar>
#include <QStringListModel>
#include <QTest>

class DragScrollTest : public QObject
{
    Q_OBJECT

private Q_SLOTS:
    void speed()
    {
        const auto at = [](int y) {
            return DragScroll::speed(y, 600, 60);
        };
        QCOMPARE(at(300), 0.0);
        QCOMPARE(at(60), 0.0);
        QCOMPARE(at(539), 0.0);
        QCOMPARE(at(0), -1.0);
        QCOMPARE(at(599), 1.0);
        QVERIFY(at(50) < 0 && at(50) > -0.15);
        QVERIFY(at(20) < at(40));
        QVERIFY(at(580) > at(560) && at(560) > 0);
        // A low view keeps a quiet part.
        QCOMPARE(DragScroll::speed(30, 60, 60), 0.0);
        QVERIFY(DragScroll::speed(5, 60, 60) < 0);
        QCOMPARE(DragScroll::speed(0, 0, 60), 0.0);
    }

    void scrolls()
    {
        QStringList lines;
        for (int n = 0; n < 300; ++n) {
            lines.append(QString::number(n));
        }
        QStringListModel model(lines);
        QListView view;
        view.setModel(&model);
        view.setVerticalScrollMode(QAbstractItemView::ScrollPerPixel);
        view.resize(200, 400);
        view.show();
        QVERIFY(QTest::qWaitForWindowExposed(&view));
        auto *bar = view.verticalScrollBar();
        DragScroll scroll(&view, 60, 1.8);
        QMimeData data;
        const auto over = [&](int y) {
            QDragMoveEvent e(DragPoint(50, y), Qt::MoveAction, &data, Qt::LeftButton, Qt::NoModifier);
            scroll.over(&e);
        };
        const int height = view.viewport()->height();
        over(height / 2);
        QTest::qWait(60);
        QCOMPARE(bar->value(), 0);
        // It goes on by itself, with the pointer where it is.
        over(height - 3);
        QTRY_VERIFY(bar->value() > 200);
        over(3);
        QTRY_COMPARE(bar->value(), 0);
        over(height - 3);
        QTRY_VERIFY(bar->value() > 20);
        scroll.stop();
        const int now = bar->value();
        QTest::qWait(60);
        QCOMPARE(bar->value(), now);
    }
};

QTEST_MAIN(DragScrollTest)
#include "dragscrolltest.moc"
