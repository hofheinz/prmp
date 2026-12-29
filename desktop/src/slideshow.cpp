#include "slideshow.h"

#include "thumbs.h"

#include <KLocalizedString>

#include <QDBusConnection>
#include <QDBusMessage>
#include <QDBusPendingCallWatcher>
#include <QDBusPendingReply>
#include <QKeyEvent>
#include <QPainter>
#include <QRandomGenerator>
#include <QWheelEvent>

#include <numeric>

using namespace Qt::StringLiterals;

namespace
{
constexpr int Fade = 1000;
/// The pointer goes away after this long.
constexpr int Quiet = 2000;

QDBusMessage screenSaver(const QString &method)
{
    return QDBusMessage::createMethodCall(u"org.freedesktop.ScreenSaver"_s, u"/org/freedesktop/ScreenSaver"_s, u"org.freedesktop.ScreenSaver"_s, method);
}
}

Slideshow::Slideshow(const QString &title, const QList<Photo> &photos, int first, const ShowSettings &settings, Thumbs *thumbs, QWidget *parent)
    : QWidget(parent, Qt::Window)
    , m_title(title)
    , m_photos(photos)
    , m_order(photos.size())
    , m_settings(settings)
    , m_thumbs(thumbs)
{
    setAttribute(Qt::WA_DeleteOnClose);
    setAttribute(Qt::WA_OpaquePaintEvent);
    setWindowTitle(i18nc("@title:window", "Slideshow: %1", title));
    setMouseTracking(true);
    setCursor(Qt::BlankCursor);
    std::iota(m_order.begin(), m_order.end(), 0);
    m_now = std::clamp<int>(first, 0, photos.size() - 1);
    if (settings.shuffle) {
        std::shuffle(m_order.begin(), m_order.end(), *QRandomGenerator::global());
        m_order.swapItemsAt(0, m_order.indexOf(m_now));
        m_now = 0;
    }
    m_next = m_now;
    m_fade.setDuration(Fade);
    m_fade.setStartValue(0.0);
    m_fade.setEndValue(1.0);
    connect(&m_fade, &QVariantAnimation::valueChanged, this, qOverload<>(&QWidget::update));
    connect(&m_fade, &QVariantAnimation::finished, this, [this] {
        m_before = {};
    });
    m_turn.setSingleShot(true);
    connect(&m_turn, &QTimer::timeout, this, [this] {
        show(1);
    });
    m_quiet.setSingleShot(true);
    m_quiet.setInterval(Quiet);
    connect(&m_quiet, &QTimer::timeout, this, [this] {
        setCursor(Qt::BlankCursor);
    });
    m_hint.setSingleShot(true);
    m_hint.start(4000);
    connect(&m_hint, &QTimer::timeout, this, qOverload<>(&QWidget::update));
    connect(thumbs, &Thumbs::changed, this, &Slideshow::come);
    stayAwake(true);
    QMetaObject::invokeMethod(this, &Slideshow::come, Qt::QueuedConnection);
}

Slideshow::~Slideshow()
{
    stayAwake(false);
}

const Photo &Slideshow::photo(int step) const
{
    const int n = m_order.size();
    return m_photos[m_order[((m_now + step) % n + n) % n]];
}

int Slideshow::pixels() const
{
    return qRound(std::max(width(), height()) * devicePixelRatioF());
}

void Slideshow::show(int by)
{
    const int n = m_order.size();
    m_next = ((m_now + by) % n + n) % n;
    come();
}

void Slideshow::step(int by)
{
    m_turn.stop();
    m_fade.stop();
    m_before = {};
    show(by);
}

void Slideshow::come()
{
    if (m_next < 0) {
        // The one shown may come in the size of the window now.
        if (!m_whole && m_thumbs->ready(m_shown, pixels())) {
            m_picture = m_thumbs->get(m_shown, pixels());
            m_whole = true;
            update();
        }
        return;
    }
    const auto &p = m_photos[m_order[m_next]];
    const auto picture = p.state == Photo::Missing ? QPixmap() : m_thumbs->get(p, pixels());
    const bool none = p.state == Photo::Missing || m_thumbs->failed(p);
    if (!none && !m_thumbs->ready(p, pixels())) {
        // It comes.
        return;
    }
    if (none && m_photos.size() > 1) {
        const int by = m_next == m_now ? 1 : (m_next - m_now + int(m_order.size())) % m_order.size() <= m_order.size() / 2 ? 1 : -1;
        m_now = m_next;
        // (All of them, if none can be shown: one after the other, slowly.)
        QTimer::singleShot(50, this, [this, by] {
            show(by);
        });
        m_next = -1;
        return;
    }
    if (!m_picture.isNull() && m_settings.fade) {
        m_before = m_picture;
        m_beforePhoto = m_shown;
        m_fade.stop();
        m_fade.start();
    }
    m_now = m_next;
    m_next = -1;
    m_picture = picture;
    m_whole = true;
    m_shown = p;
    if (!m_paused) {
        m_turn.start(m_settings.seconds * 1000);
    }
    update();
    // The next one is there in time.
    if (m_photos.size() > 1) {
        m_thumbs->get(photo(1), pixels());
    }
}

void Slideshow::draw(QPainter &p, const Photo &photo, const QPixmap &picture, double opacity)
{
    if (picture.isNull()) {
        return;
    }
    p.setOpacity(opacity);
    const QSizeF s = QSizeF(picture.size()).scaled(QSizeF(rect().size()), Qt::KeepAspectRatio);
    // A small photo is not blown up beyond twice its size.
    const double most = 2.0 / devicePixelRatioF();
    const QSizeF at = s.width() > picture.width() * most ? QSizeF(picture.size()) * most : s;
    p.drawPixmap(QRectF((width() - at.width()) / 2, (height() - at.height()) / 2, at.width(), at.height()), picture, picture.rect());
    if (m_settings.captions && !photo.caption.isEmpty()) {
        QFont f = font();
        f.setPixelSize(std::max(height() / 32, 16));
        p.setFont(f);
        const QFontMetrics m(f);
        const auto r = m.boundingRect(QRect(0, 0, width() * 4 / 5, height() / 3), Qt::AlignHCenter | Qt::TextWordWrap, photo.caption);
        QRect box(0, 0, r.width() + m.height(), r.height() + m.height() / 2);
        box.moveCenter({width() / 2, 0});
        box.moveBottom(height() - m.height());
        p.setPen(Qt::NoPen);
        p.setBrush(QColor(0, 0, 0, 140));
        p.drawRoundedRect(box, 8, 8);
        p.setPen(Qt::white);
        p.drawText(box, Qt::AlignCenter | Qt::TextWordWrap, photo.caption);
    }
    p.setOpacity(1);
}

void Slideshow::paintEvent(QPaintEvent *)
{
    QPainter p(this);
    p.setRenderHints(QPainter::Antialiasing | QPainter::SmoothPixmapTransform);
    p.fillRect(rect(), Qt::black);
    if (m_fade.state() == QAbstractAnimation::Running && !m_before.isNull()) {
        const double t = m_fade.currentValue().toDouble();
        // Two of another shape would leave the one before standing beside it.
        draw(p, m_beforePhoto, m_before, 1 - t);
        draw(p, m_shown, m_picture, t);
    } else {
        draw(p, m_shown, m_picture, 1);
    }
    QStringList text;
    if (m_hint.isActive()) {
        text.append(i18nc("@info over a slideshow", "Left and right arrow: photo before and after · Space: pause · Esc: end"));
    }
    if (m_paused) {
        text.append(i18nc("@info over a slideshow: paused, photo %1 of %2", "Paused: %1 of %2", m_now + 1, m_order.size()));
    }
    if (!text.isEmpty()) {
        QFont f = font();
        f.setPixelSize(std::max(height() / 50, 13));
        p.setFont(f);
        const auto all = text.join(u'\n');
        const auto r = QFontMetrics(f).boundingRect(rect(), Qt::AlignHCenter, all);
        QRect box(0, 0, r.width() + 32, r.height() + 16);
        box.moveCenter({width() / 2, 0});
        box.moveTop(24);
        p.setPen(Qt::NoPen);
        p.setBrush(QColor(0, 0, 0, 160));
        p.drawRoundedRect(box, 8, 8);
        p.setPen(Qt::white);
        p.drawText(box, Qt::AlignCenter, all);
    }
}

void Slideshow::pause()
{
    m_paused = !m_paused;
    if (m_paused) {
        m_turn.stop();
    } else {
        m_turn.start(1000);
    }
    stayAwake(!m_paused);
    update();
}

void Slideshow::keyPressEvent(QKeyEvent *e)
{
    switch (e->key()) {
    case Qt::Key_Escape:
    case Qt::Key_Q:
    case Qt::Key_F11:
        close();
        break;
    case Qt::Key_Space:
    case Qt::Key_P:
        pause();
        break;
    case Qt::Key_Right:
    case Qt::Key_Down:
    case Qt::Key_PageDown:
    case Qt::Key_Return:
        step(1);
        break;
    case Qt::Key_Left:
    case Qt::Key_Up:
    case Qt::Key_PageUp:
    case Qt::Key_Backspace:
        step(-1);
        break;
    default:
        QWidget::keyPressEvent(e);
    }
}

void Slideshow::mousePressEvent(QMouseEvent *e)
{
    if (e->button() == Qt::LeftButton || e->button() == Qt::ForwardButton) {
        step(1);
    } else if (e->button() == Qt::RightButton || e->button() == Qt::BackButton) {
        step(-1);
    }
}

void Slideshow::mouseMoveEvent(QMouseEvent *)
{
    setCursor(Qt::ArrowCursor);
    m_quiet.start();
}

void Slideshow::wheelEvent(QWheelEvent *e)
{
    if (const int by = e->angleDelta().y(); by != 0) {
        step(by < 0 ? 1 : -1);
    }
}

void Slideshow::resizeEvent(QResizeEvent *e)
{
    QWidget::resizeEvent(e);
    m_whole = false;
    if (!m_picture.isNull()) {
        m_thumbs->get(m_shown, pixels());
    }
    come();
}

/// While it runs, the screen stays on.
void Slideshow::stayAwake(bool on)
{
    auto bus = QDBusConnection::sessionBus();
    if (on && m_awake == 0) {
        auto m = screenSaver(u"Inhibit"_s);
        m << u"prmp-photos"_s << i18nc("why the screen stays on", "Slideshow");
        auto *w = new QDBusPendingCallWatcher(bus.asyncCall(m), this);
        connect(w, &QDBusPendingCallWatcher::finished, this, [this, w] {
            const QDBusPendingReply<uint> r = *w;
            m_awake = r.isValid() ? r.value() : 0;
            w->deleteLater();
        });
    } else if (!on && m_awake != 0) {
        auto m = screenSaver(u"UnInhibit"_s);
        m << std::exchange(m_awake, 0u);
        bus.asyncCall(m);
    }
}
