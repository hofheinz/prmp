#include "dragscroll.h"

#include <QAbstractItemView>
#include <QCoreApplication>
#include <QDragMoveEvent>
#include <QMimeData>
#include <QScrollBar>

#include <algorithm>
#include <cmath>

DragScroll::DragScroll(QAbstractItemView *view, int strip, double fastest)
    : QObject(view)
    , m_view(view)
    , m_strip(strip)
    , m_fastest(fastest)
{
    m_timer.setInterval(16);
    m_timer.setTimerType(Qt::PreciseTimer);
    connect(&m_timer, &QTimer::timeout, this, &DragScroll::step);
}

double DragScroll::speed(int y, int height, int strip)
{
    // In a low view, a part in the middle stays quiet.
    const double wide = std::min<double>(strip, height / 4.0);
    const double up = wide - y;
    const double down = y - (height - 1 - wide);
    const double in = std::max(up, down);
    if (wide <= 0 || in <= 0) {
        return 0;
    }
    const double near = std::min(in / wide, 1.0);
    // Slow at first, so that one can stop where one wants to.
    return (up > down ? -1 : 1) * (0.06 + 0.94 * near * near);
}

void DragScroll::over(const QDragMoveEvent *e)
{
    m_at = e->position().toPoint();
    m_actions = e->possibleActions();
    m_data = e->mimeData();
    m_buttons = e->buttons();
    m_modifiers = e->modifiers();
    if (speed(m_at.y(), m_view->viewport()->height(), m_strip) == 0) {
        stop();
    } else if (!m_timer.isActive()) {
        m_rest = 0;
        m_since.start();
        m_timer.start();
    }
}

void DragScroll::stop()
{
    m_timer.stop();
}

void DragScroll::step()
{
    const int height = m_view->viewport()->height();
    // (After a pause of the program, not all at once.)
    const double seconds = std::min<double>(m_since.restart() / 1000.0, 0.1);
    m_rest += speed(m_at.y(), height, m_strip) * m_fastest * height * seconds;
    const int by = int(std::trunc(m_rest));
    m_rest -= by;
    auto *bar = m_view->verticalScrollBar();
    const int before = bar->value();
    bar->setValue(before + by);
    if (bar->value() == before || !m_data) {
        return;
    }
    // Something else is below the pointer now, though it did not move.
    QDragMoveEvent e(DragPoint(m_at), m_actions, m_data, m_buttons, m_modifiers);
    QCoreApplication::sendEvent(m_view->viewport(), &e);
}
