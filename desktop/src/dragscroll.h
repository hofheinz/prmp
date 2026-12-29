// Scrolling while something is dragged.

#pragma once

#include <QElapsedTimer>
#include <QPointF>
#include <QPointer>
#include <QTimer>

class QAbstractItemView;
class QDragMoveEvent;
class QMimeData;

/// Where a drag is, as its event takes it.
#if QT_VERSION >= QT_VERSION_CHECK(6, 12, 0)
using DragPoint = QPointF;
#else
using DragPoint = QPoint;
#endif

/// Scrolls a view while something is dragged near its upper or lower edge: the
/// nearer, the faster. Qt does so only within a few pixels of it, and slowly
/// anew each time the pointer moves.
class DragScroll : public QObject
{
    Q_OBJECT

public:
    /// `strip`: so near an edge, in pixels, it begins. `fastest`: at the edge,
    /// so many heights of the view a second.
    DragScroll(QAbstractItemView *view, int strip, double fastest);

    /// Something is dragged over the view, to here; the view has dealt with it.
    void over(const QDragMoveEvent *e);
    /// It was dropped, or is somewhere else.
    void stop();

    /// How fast it scrolls with the pointer at `y` of a view of this height, as
    /// a part of the fastest: from -1 (up) to 1 (down).
    static double speed(int y, int height, int strip);

private:
    void step();

    QAbstractItemView *m_view;
    const int m_strip;
    const double m_fastest;
    QTimer m_timer;
    QElapsedTimer m_since;
    /// What is left of a pixel.
    double m_rest = 0;
    // The last that came, to look again at what is below the pointer once
    // something else is there.
    QPoint m_at;
    Qt::DropActions m_actions;
    QPointer<const QMimeData> m_data;
    Qt::MouseButtons m_buttons;
    Qt::KeyboardModifiers m_modifiers;
};
