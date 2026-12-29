#include "photopage.h"

#include "photoview.h"
#include "thumbs.h"

#include <KLocalizedString>

#include <QComboBox>
#include <QHBoxLayout>
#include <QKeyEvent>
#include <QLabel>
#include <QLineEdit>
#include <QPainter>
#include <QPainterPath>
#include <QPushButton>
#include <QToolButton>
#include <QVBoxLayout>
#include <QWheelEvent>

using namespace Qt::StringLiterals;

namespace
{
/// So near, in pixels, an edge of the frame is taken.
constexpr double Reach = 14;
/// Around the photo, also so that its frame can be taken at the edge.
constexpr int Around = 16;
}

// ---- the photo ----

PhotoCanvas::PhotoCanvas(Thumbs *thumbs, QWidget *parent)
    : QWidget(parent)
    , m_thumbs(thumbs)
{
    setFocusPolicy(Qt::StrongFocus);
    setMouseTracking(true);
    connect(thumbs, &Thumbs::changed, this, qOverload<>(&QWidget::update));
}

QSize PhotoCanvas::sizeHint() const
{
    return {800, 600};
}

void PhotoCanvas::show(const Photo &photo)
{
    m_photo = photo;
    update();
}

void PhotoCanvas::setCropping(const std::optional<int> &rotate, const Crop &frame, Shape shape)
{
    m_rotate = rotate;
    m_frame = frame;
    m_shape = shape;
    m_grip.reset();
    unsetCursor();
    update();
}

std::optional<double> PhotoCanvas::ratio() const
{
    return ratioOf(m_shape, turnedAspect(m_photo->aspect(), *m_rotate));
}

void PhotoCanvas::paintEvent(QPaintEvent *)
{
    QPainter p(this);
    p.setRenderHints(QPainter::Antialiasing | QPainter::SmoothPixmapTransform);
    // As in the dark, as on the TV.
    p.fillRect(rect(), QColor(24, 24, 24));
    if (!m_photo) {
        return;
    }
    Photo photo = *m_photo;
    if (m_rotate) {
        // All of it, with the frame around what is shown.
        photo.rotate = *m_rotate;
        photo.crop = {};
    }
    m_at = drawPhoto(&p, rect().adjusted(Around, Around, -Around, -Around), photo, m_thumbs, photo.state == Photo::Missing);
    if (m_photo->state == Photo::Missing || m_thumbs->failed(photo)) {
        p.setPen(QColor(220, 220, 220));
        const auto text = m_photo->state == Photo::Missing ? i18nc("@info", "This photo is not in the library any more. The slideshow skips it.") : i18nc("@info", "This photo cannot be shown.");
        p.drawText(rect().adjusted(40, 0, -40, -40), Qt::AlignHCenter | Qt::AlignBottom | Qt::TextWordWrap, text);
    }
    if (!m_rotate) {
        return;
    }
    const QRectF f(m_at.left() + m_frame.left * m_at.width(), m_at.top() + m_frame.top * m_at.height(), m_frame.width() * m_at.width(), m_frame.height() * m_at.height());
    QPainterPath outside;
    outside.addRect(m_at);
    outside.addRect(f);
    p.fillPath(outside, QColor(0, 0, 0, 150));
    // Thirds help to compose it.
    p.setPen(QPen(QColor(255, 255, 255, 70), 1));
    for (const double t : {1 / 3.0, 2 / 3.0}) {
        p.drawLine(QPointF(f.left() + t * f.width(), f.top()), QPointF(f.left() + t * f.width(), f.bottom()));
        p.drawLine(QPointF(f.left(), f.top() + t * f.height()), QPointF(f.right(), f.top() + t * f.height()));
    }
    p.setPen(QPen(Qt::white, 1.5));
    p.setBrush(Qt::NoBrush);
    p.drawRect(f);
    // The corners and edges to take.
    p.setPen(QPen(Qt::white, 5, Qt::SolidLine, Qt::FlatCap, Qt::MiterJoin));
    const double l = std::min({24.0, f.width() / 4, f.height() / 4});
    for (const int x : {-1, 1}) {
        for (const int y : {-1, 1}) {
            const QPointF c(x < 0 ? f.left() : f.right(), y < 0 ? f.top() : f.bottom());
            p.drawPolyline(QPolygonF({c - QPointF(x * l, 0), c, c - QPointF(0, y * l)}));
        }
        const QPointF side(x < 0 ? f.left() : f.right(), f.center().y());
        p.drawLine(side - QPointF(0, l / 2), side + QPointF(0, l / 2));
        const QPointF edge(f.center().x(), x < 0 ? f.top() : f.bottom());
        p.drawLine(edge - QPointF(l / 2, 0), edge + QPointF(l / 2, 0));
    }
}

std::optional<Grip> PhotoCanvas::gripAt(const QPointF &at) const
{
    if (!m_rotate || m_at.isEmpty()) {
        return std::nullopt;
    }
    return m_frame.gripAt((at.x() - m_at.left()) / m_at.width(), (at.y() - m_at.top()) / m_at.height(), Reach / m_at.width(), Reach / m_at.height());
}

void PhotoCanvas::mousePressEvent(QMouseEvent *e)
{
    if (e->button() == Qt::LeftButton && (m_grip = gripAt(e->position()))) {
        m_from = e->position();
        m_before = m_frame;
    }
}

void PhotoCanvas::mouseMoveEvent(QMouseEvent *e)
{
    if (!m_rotate) {
        return;
    }
    if (m_grip && e->buttons() & Qt::LeftButton) {
        const auto d = e->position() - m_from;
        m_frame = m_before.dragged(*m_grip, d.x() / m_at.width(), d.y() / m_at.height(), ratio());
        update();
        Q_EMIT frameChanged();
    } else if (const auto g = gripAt(e->position())) {
        setCursor(g->cursor());
    } else {
        unsetCursor();
    }
}

void PhotoCanvas::mouseReleaseEvent(QMouseEvent *)
{
    m_grip.reset();
}

void PhotoCanvas::mouseDoubleClickEvent(QMouseEvent *e)
{
    if (e->button() == Qt::LeftButton && !m_rotate) {
        Q_EMIT left();
    }
}

void PhotoCanvas::wheelEvent(QWheelEvent *e)
{
    // One notch, one photo.
    if (!m_rotate && std::abs(e->angleDelta().y()) >= 120) {
        Q_EMIT stepped(e->angleDelta().y() > 0 ? -1 : 1);
    }
    e->accept();
}

void PhotoCanvas::keyPressEvent(QKeyEvent *e)
{
    if (!m_rotate) {
        switch (e->key()) {
        case Qt::Key_Left:
        case Qt::Key_PageUp:
        case Qt::Key_Up:
        case Qt::Key_Backspace:
            Q_EMIT stepped(-1);
            return;
        case Qt::Key_Right:
        case Qt::Key_PageDown:
        case Qt::Key_Down:
        case Qt::Key_Space:
            Q_EMIT stepped(1);
            return;
        default:
            break;
        }
    } else if (const int x = (e->key() == Qt::Key_Right) - (e->key() == Qt::Key_Left), y = (e->key() == Qt::Key_Down) - (e->key() == Qt::Key_Up); x || y) {
        // The frame by a hundredth, for those who do not use the mouse.
        const Grip g = e->modifiers() & Qt::ShiftModifier ? Grip{x ? 1 : 0, y ? 1 : 0} : Grip{};
        m_frame = m_frame.dragged(g, x * 0.01, y * 0.01, ratio());
        update();
        Q_EMIT frameChanged();
        return;
    }
    QWidget::keyPressEvent(e);
}

// ---- the page ----

PhotoPage::PhotoPage(Thumbs *thumbs, QWidget *parent)
    : QWidget(parent)
{
    auto *all = new QVBoxLayout(this);
    all->setContentsMargins(0, 0, 0, 0);
    all->setSpacing(0);
    m_canvas = new PhotoCanvas(thumbs, this);
    m_canvas->setAccessibleName(i18nc("@info", "The photo"));
    all->addWidget(m_canvas, 1);

    // The caption, and what is known about the photo.
    m_captionRow = new QWidget;
    auto *row = new QHBoxLayout(m_captionRow);
    const auto button = [this](const QString &icon, const QString &text, int by) {
        auto *b = new QToolButton;
        b->setIcon(QIcon::fromTheme(icon));
        b->setToolTip(text);
        b->setAccessibleName(text);
        b->setAutoRaise(true);
        connect(b, &QToolButton::clicked, this, [this, by] {
            Q_EMIT stepped(by);
        });
        return b;
    };
    m_back = button(u"go-previous"_s, i18nc("@info:tooltip photo", "Previous"), -1);
    m_next = button(u"go-next"_s, i18nc("@info:tooltip photo", "Next"), 1);
    m_about = new QLabel;
    m_about->setTextFormat(Qt::PlainText);
    m_caption = new QLineEdit;
    m_caption->setPlaceholderText(i18nc("@info:placeholder", "Caption"));
    m_caption->setMaxLength(500);
    m_caption->setClearButtonEnabled(true);
    row->addWidget(m_back);
    row->addWidget(m_next);
    row->addWidget(m_caption, 1);
    row->addWidget(m_about);
    all->addWidget(m_captionRow);

    m_cropRow = new QWidget;
    auto *crop = new QHBoxLayout(m_cropRow);
    m_shape = new QComboBox;
    m_shape->addItem(i18nc("@item:inlistbox shape of the frame", "Any shape"));
    m_shape->addItem(i18nc("@item:inlistbox shape of the frame", "16:9 (TV)"));
    m_shape->addItem(i18nc("@item:inlistbox shape of the frame", "As the photo"));
    m_shape->setAccessibleName(i18nc("@label:listbox", "Shape of the frame"));
    auto *reset = new QPushButton(QIcon::fromTheme(u"edit-reset"_s), i18nc("@action:button", "Whole Photo"));
    m_hint = new QLabel;
    m_hint->setWordWrap(true);
    auto *apply = new QPushButton(QIcon::fromTheme(u"dialog-ok-apply"_s), i18nc("@action:button", "Apply"));
    auto *cancel = new QPushButton(QIcon::fromTheme(u"dialog-cancel"_s), i18nc("@action:button", "Cancel"));
    crop->addWidget(m_shape);
    crop->addWidget(reset);
    crop->addWidget(m_hint, 1);
    crop->addWidget(apply);
    crop->addWidget(cancel);
    m_cropRow->hide();
    all->addWidget(m_cropRow);

    connect(m_canvas, &PhotoCanvas::stepped, this, &PhotoPage::stepped);
    connect(m_canvas, &PhotoCanvas::left, this, &PhotoPage::left);
    connect(m_caption, &QLineEdit::editingFinished, this, &PhotoPage::saveCaption);
    connect(m_caption, &QLineEdit::returnPressed, m_canvas, qOverload<>(&QWidget::setFocus));
    connect(m_shape, &QComboBox::currentIndexChanged, this, &PhotoPage::reframe);
    connect(reset, &QPushButton::clicked, this, [this] {
        m_shape->setCurrentIndex(0);
        m_canvas->setCropping(m_rotate, {}, Shape::Free);
        drawn();
    });
    connect(m_canvas, &PhotoCanvas::frameChanged, this, &PhotoPage::drawn);
    connect(apply, &QPushButton::clicked, this, [this] {
        const int rotate = *m_rotate;
        const auto frame = m_canvas->frame();
        if (rotate == m_photo.rotate && frame == m_photo.crop) {
            setCropping(false);
            return;
        }
        // Until the player says so, it is shown as it will be.
        m_photo.rotate = rotate;
        m_photo.crop = frame;
        m_canvas->show(m_photo);
        setCropping(false);
        Q_EMIT viewChanged(rotate, frame);
    });
    connect(cancel, &QPushButton::clicked, this, [this] {
        setCropping(false);
    });
}

void PhotoPage::show(const Photo &photo, int n, int count, Changes changes)
{
    const bool inAlbum = changes == Changes::InAlbum;
    const bool same = photo.file == m_photo.file;
    if (!same && cropping()) {
        setCropping(false);
    }
    m_changes = changes;
    m_hint->setText(inAlbum ? i18nc("@info", "This applies to this album only. The photo itself is not changed.")
                            : i18nc("@info", "This changes the photo’s file: what is outside the frame is cut off everywhere, in all albums, too. The file as it was goes to the trash."));
    // What is being typed is not overwritten.
    if (!same || !m_caption->hasFocus()) {
        m_caption->setText(photo.caption);
    }
    m_photo = photo;
    m_caption->setVisible(inAlbum);
    m_canvas->show(photo);
    m_back->setEnabled(n > 0);
    m_next->setEnabled(n + 1 < count);
    QStringList about{i18nc("@info photo %1 of %2", "%1 of %2", n + 1, count)};
    if (!inAlbum || !photo.caption.isEmpty()) {
        about.append(photo.name());
    }
    if (const auto d = dateText(photo.taken); !d.isEmpty()) {
        about.append(d);
    }
    if (photo.width > 0) {
        about.append(u"%1 × %2"_s.arg(photo.width).arg(photo.height));
    }
    m_about->setText(about.join(u"  ·  "_s));
    m_about->setToolTip(photo.file);
    if (!m_caption->hasFocus()) {
        m_canvas->setFocus();
    }
}

void PhotoPage::setCropping(bool on)
{
    if (on == cropping() || (on && (m_changes == Changes::None || m_photo.state == Photo::Missing))) {
        Q_EMIT croppingChanged(cropping());
        return;
    }
    if (on) {
        m_rotate = m_photo.rotate;
        const QSignalBlocker quiet(m_shape);
        m_shape->setCurrentIndex(0);
        m_canvas->setCropping(m_rotate, m_photo.crop, Shape::Free);
        drawn();
    } else {
        m_rotate.reset();
        m_canvas->setCropping(std::nullopt);
    }
    m_cropRow->setVisible(on);
    m_captionRow->setVisible(!on);
    m_canvas->setFocus();
    Q_EMIT croppingChanged(on);
}

/// The frame in the shape chosen.
void PhotoPage::reframe()
{
    if (!m_rotate) {
        return;
    }
    const auto shape = Shape(m_shape->currentIndex());
    const auto ratio = ratioOf(shape, turnedAspect(m_photo.aspect(), *m_rotate));
    m_canvas->setCropping(m_rotate, ratio ? m_canvas->frame().shaped(*ratio) : m_canvas->frame(), shape);
    drawn();
}

void PhotoPage::drawn()
{
    m_drawn = m_canvas->frame();
    m_drawnAt = *m_rotate;
}

void PhotoPage::turn(bool clockwise)
{
    if (!m_rotate) {
        return;
    }
    m_rotate = (*m_rotate + (clockwise ? 90 : 270)) % 360;
    const int turns = (*m_rotate - m_drawnAt + 360) / 90 % 4;
    auto frame = m_drawn;
    for (int n = 0; n < turns; ++n) {
        frame = frame.turned(true);
    }
    const auto shape = Shape(m_shape->currentIndex());
    if (const auto ratio = ratioOf(shape, turnedAspect(m_photo.aspect(), *m_rotate)); ratio && turns % 2) {
        frame = frame.shaped(*ratio);
    }
    m_canvas->setCropping(m_rotate, frame, shape);
}

void PhotoPage::saveCaption()
{
    const auto text = m_caption->text().simplified();
    if (m_changes == Changes::InAlbum && !m_photo.file.isEmpty() && text != m_photo.caption) {
        m_photo.caption = text;
        Q_EMIT captionChanged(text);
    }
}

void PhotoPage::editCaption()
{
    m_caption->setFocus();
    m_caption->selectAll();
}
