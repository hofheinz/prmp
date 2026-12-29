#include "photoview.h"

#include "dragscroll.h"
#include "thumbs.h"

#include <KLocalizedString>

#include <QDrag>
#include <QIcon>
#include <QMimeData>
#include <QPainter>
#include <QPainterPath>
#include <QScrollBar>
#include <QWheelEvent>

using namespace Qt::StringLiterals;

namespace
{
constexpr int Margin = 8;

QString elided(const QStyleOptionViewItem &o, const QString &text, int width)
{
    return o.fontMetrics.elidedText(text, Qt::ElideMiddle, width);
}

/// A word on a photo, at the right upper corner of `r`.
void drawBadge(QPainter *p, const QStyleOptionViewItem &o, const QRect &r, const QString &text, const QColor &colour)
{
    const int h = o.fontMetrics.height() + 2;
    const int w = o.fontMetrics.horizontalAdvance(text) + h * 2 / 3;
    const QRect b(r.right() - w - 5, r.top() + 6, w, h);
    p->setPen(Qt::NoPen);
    p->setBrush(colour);
    p->drawRoundedRect(b, h / 2.0, h / 2.0);
    p->setPen(Qt::white);
    p->drawText(b, Qt::AlignCenter, text);
}

class Tiles : public QStyledItemDelegate
{
public:
    Tiles(PhotoModel *model, Thumbs *thumbs, PhotoView *view)
        : QStyledItemDelegate(view)
        , m_model(model)
        , m_thumbs(thumbs)
        , m_view(view)
    {
    }

    QSize sizeHint(const QStyleOptionViewItem &, const QModelIndex &) const override
    {
        return m_view->gridSize();
    }

    void paint(QPainter *p, const QStyleOptionViewItem &option, const QModelIndex &i) const override
    {
        QStyleOptionViewItem o(option);
        o.rect = o.rect.adjusted(2, 2, -2, -2);
        const auto *style = m_view->style();
        style->drawPrimitive(QStyle::PE_PanelItemViewItem, &o, p, m_view);
        p->save();
        p->setRenderHints(QPainter::Antialiasing | QPainter::SmoothPixmapTransform);
        p->setFont(o.font);
        const QRect in = o.rect.adjusted(Margin - 2, Margin - 2, 2 - Margin, 2 - Margin);
        const int line = o.fontMetrics.height();
        const auto text = textColour(o);
        QColor soft = text;
        soft.setAlphaF(o.state & QStyle::State_Selected ? 0.85 : 0.65);

        if (const auto *f = m_model->folder(i)) {
            const QRect picture = in.adjusted(0, 0, 0, -2 * line - 4);
            const auto icon = QIcon::fromTheme(u"folder"_s);
            if (f->cover) {
                const QRect at = drawPhoto(p, picture.adjusted(4, 4, -4, -4), *f->cover, m_thumbs);
                const int s = std::max(picture.height() / 4, 22);
                icon.paint(p, at.left() - 4, at.bottom() + 5 - s, s, s);
            } else {
                const int s = picture.height() / 2;
                icon.paint(p, picture.center().x() - s / 2, picture.center().y() - s / 2, s, s);
            }
            p->setPen(text);
            const QRect name(in.left(), picture.bottom() + 5, in.width(), line);
            p->drawText(name, Qt::AlignCenter, elided(o, f->name, name.width()));
            p->setPen(soft);
            p->drawText(name.translated(0, line), Qt::AlignCenter, f->photos == 0 ? i18nc("@info a folder", "empty") : i18np("%1 photo", "%1 photos", f->photos));
        } else if (const auto *ph = m_model->photo(i)) {
            const QRect picture = in.adjusted(0, 0, 0, -line - 4);
            const QRect at = drawPhoto(p, picture, *ph, m_thumbs, ph->state == Photo::Missing);
            if (ph->state == Photo::Missing) {
                drawBadge(p, o, at, i18nc("@info a photo", "Missing"), QColor(191, 57, 43));
            } else if (ph->state == Photo::Changed) {
                drawBadge(p, o, at, i18nc("@info a photo", "Changed"), QColor(176, 98, 0));
            }
            if (m_model->photoAt(i) == m_model->onTv()) {
                p->setPen(QPen(o.palette.color(QPalette::Highlight), 3));
                p->setBrush(Qt::NoBrush);
                p->drawRoundedRect(at.adjusted(1, 1, -1, -1), 4, 4);
                drawBadge(p, o, at, i18nc("@info a photo", "On the TV"), o.palette.color(QPalette::Highlight));
            }
            p->setPen(ph->caption.isEmpty() ? soft : text);
            const QRect name(in.left(), picture.bottom() + 5, in.width(), line);
            p->drawText(name, Qt::AlignCenter, elided(o, ph->title(), name.width()));
        }
        p->restore();
    }

private:
    PhotoModel *m_model;
    Thumbs *m_thumbs;
    PhotoView *m_view;
};
}

QColor textColour(const QStyleOptionViewItem &o)
{
    const auto group = o.state & QStyle::State_Active ? QPalette::Active : QPalette::Inactive;
    return o.palette.color(group, o.state & QStyle::State_Selected ? QPalette::HighlightedText : QPalette::Text);
}

QRect drawPhoto(QPainter *p, const QRect &r, const Photo &photo, Thumbs *thumbs, bool dimmed)
{
    const qreal scale = p->device()->devicePixelRatioF();
    const auto picture = thumbs->get(photo, qRound(std::max(r.width(), r.height()) * scale));
    // Its shape is known before it is there.
    QSizeF size(turnedAspect(photo.aspect(), photo.rotate) * photo.crop.width() / photo.crop.height(), 1);
    if (!picture.isNull()) {
        size = picture.size();
    }
    QRect at({}, size.scaled(r.size(), Qt::KeepAspectRatio).toSize());
    at.moveCenter(r.center());
    if (picture.isNull()) {
        QColor c = QPalette().color(QPalette::Text);
        c.setAlphaF(0.08);
        p->fillRect(at, c);
        if (dimmed || thumbs->failed(photo)) {
            const int s = std::min({at.width(), at.height(), 48});
            QRect i(0, 0, s, s);
            i.moveCenter(at.center());
            QIcon::fromTheme(u"image-missing"_s).paint(p, i);
        }
    } else {
        p->setOpacity(dimmed ? 0.4 : 1);
        p->drawPixmap(at, picture);
        p->setOpacity(1);
    }
    return at;
}

PhotoView::PhotoView(PhotoModel *model, Thumbs *thumbs, QWidget *parent)
    : QListView(parent)
    , m_model(model)
    , m_thumbs(thumbs)
    , m_dragScroll(new DragScroll(this, 64, 1.8))
{
    // As a list that goes on in the next line, photos can be dropped between
    // others; as "icons" they could not.
    setViewMode(ListMode);
    setFlow(LeftToRight);
    setWrapping(true);
    setResizeMode(Adjust);
    setUniformItemSizes(true);
    setSelectionMode(ExtendedSelection);
    setSelectionRectVisible(true);
    setVerticalScrollMode(ScrollPerPixel);
    setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
    setVerticalScrollBarPolicy(Qt::ScrollBarAlwaysOn);
    setDragEnabled(true);
    setAcceptDrops(true);
    setDropIndicatorShown(true);
    setDragDropMode(DragDrop);
    setDefaultDropAction(Qt::MoveAction);
    setMouseTracking(true);
    setContextMenuPolicy(Qt::CustomContextMenu);
    setFrameShape(NoFrame);
    setItemDelegate(new Tiles(model, thumbs, this));
    setModel(model);

    connect(model, &QAbstractItemModel::modelAboutToBeReset, this, [this] {
        m_place = m_model->place();
        m_chosen = m_model->files(chosen());
        const auto *p = m_model->photo(currentIndex());
        m_current = p ? p->file : QString();
        m_scroll = verticalScrollBar()->value();
    });
    connect(model, &QAbstractItemModel::modelReset, this, [this] {
        if (m_model->place() != m_place) {
            scrollToTop();
            Q_EMIT chosenChanged();
            return;
        }
        QItemSelection s;
        const auto &photos = m_model->photos();
        for (int n = 0; n < photos.size(); ++n) {
            const auto i = m_model->indexOf(n);
            if (m_chosen.contains(photos[n].file)) {
                s.select(i, i);
            }
            if (photos[n].file == m_current) {
                selectionModel()->setCurrentIndex(i, QItemSelectionModel::NoUpdate);
            }
        }
        selectionModel()->select(s, QItemSelectionModel::ClearAndSelect);
        doItemsLayout();
        verticalScrollBar()->setValue(m_scroll);
        Q_EMIT chosenChanged();
    });
    connect(thumbs, &Thumbs::changed, viewport(), qOverload<>(&QWidget::update));
}

void PhotoView::setTileSize(int size)
{
    m_size = std::clamp(size, Least, Most);
    arrange();
}

QList<int> PhotoView::chosen() const
{
    return m_model->photosIn(selectionModel()->selectedIndexes());
}

void PhotoView::setEmptyText(const QString &title, const QString &text)
{
    m_emptyTitle = title;
    m_emptyText = text;
    viewport()->update();
}

/// As many tiles side by side as fit, over the whole width.
void PhotoView::arrange()
{
    const int width = viewport()->width() - 1;
    const int across = std::max(width / (m_size + 2 * Margin), 1);
    const QSize cell(width / across, m_size + 2 * Margin + 2 * fontMetrics().height() + 4);
    if (cell != gridSize()) {
        setGridSize(cell);
    }
}

void PhotoView::resizeEvent(QResizeEvent *e)
{
    arrange();
    QListView::resizeEvent(e);
}

void PhotoView::paintEvent(QPaintEvent *e)
{
    QListView::paintEvent(e);
    if (m_model->rowCount() > 0 || m_emptyTitle.isEmpty()) {
        return;
    }
    QPainter p(viewport());
    const QRect r = viewport()->rect().adjusted(40, 0, -40, 0);
    QFont large = font();
    large.setPointSizeF(large.pointSizeF() * 1.3);
    const int line = QFontMetrics(large).height();
    QColor c = palette().color(QPalette::Text);
    c.setAlphaF(0.7);
    p.setPen(c);
    p.setFont(large);
    p.drawText(QRect(r.left(), r.center().y() - 2 * line, r.width(), 2 * line), Qt::AlignHCenter | Qt::AlignBottom | Qt::TextWordWrap, m_emptyTitle);
    p.setFont(font());
    p.drawText(QRect(r.left(), r.center().y() + 8, r.width(), 6 * line), Qt::AlignHCenter | Qt::AlignTop | Qt::TextWordWrap, m_emptyText);
}

void PhotoView::wheelEvent(QWheelEvent *e)
{
    if (e->modifiers() & Qt::ControlModifier) {
        if (const int d = e->angleDelta().y(); d != 0) {
            Q_EMIT zoomed(d > 0 ? 1 : -1);
        }
        e->accept();
        return;
    }
    QListView::wheelEvent(e);
}

void PhotoView::selectionChanged(const QItemSelection &selected, const QItemSelection &deselected)
{
    QListView::selectionChanged(selected, deselected);
    Q_EMIT chosenChanged();
}

/// The first of the photos, with how many there are, beside the pointer.
void PhotoView::startDrag(Qt::DropActions actions)
{
    const auto rows = selectionModel()->selectedIndexes();
    if (rows.isEmpty()) {
        return;
    }
    const qreal scale = devicePixelRatioF();
    QPixmap image(QSize(112, 112) * scale);
    image.setDevicePixelRatio(scale);
    image.fill(Qt::transparent);
    {
        QPainter p(&image);
        p.setRenderHints(QPainter::Antialiasing | QPainter::SmoothPixmapTransform);
        const auto *f = m_model->folder(rows.first());
        const auto *photo = f ? (f->cover ? &*f->cover : nullptr) : m_model->photo(rows.first());
        QRect at(6, 6, 100, 100);
        if (photo) {
            if (rows.size() > 1) {
                p.fillRect(at.adjusted(6, 6, 0, 0), QColor(128, 128, 128, 110));
            }
            p.setOpacity(0.9);
            at = drawPhoto(&p, at, *photo, m_thumbs);
            p.setOpacity(1);
        }
        const auto n = QString::number(rows.size());
        const int h = fontMetrics().height() + 4;
        const QRect b(at.right() - std::max(h, fontMetrics().horizontalAdvance(n) + 10), at.top() + 4, std::max(h, fontMetrics().horizontalAdvance(n) + 10), h);
        p.setPen(Qt::NoPen);
        p.setBrush(palette().color(QPalette::Highlight));
        p.drawRoundedRect(b, h / 2.0, h / 2.0);
        p.setPen(palette().color(QPalette::HighlightedText));
        p.drawText(b, Qt::AlignCenter, n);
    }
    auto *drag = new QDrag(this);
    drag->setMimeData(m_model->mimeData(rows));
    drag->setPixmap(image);
    drag->setHotSpot({-8, -8});
    drag->exec(actions, defaultDropAction());
}

void PhotoView::dragMoveEvent(QDragMoveEvent *e)
{
    // (Qt's own scrolling would be in the way.)
    setAutoScroll(false);
    QListView::dragMoveEvent(e);
    setAutoScroll(true);
    m_dragScroll->over(e);
}

void PhotoView::dragLeaveEvent(QDragLeaveEvent *e)
{
    m_dragScroll->stop();
    QListView::dragLeaveEvent(e);
}

void PhotoView::dropEvent(QDropEvent *e)
{
    m_dragScroll->stop();
    QListView::dropEvent(e);
}
