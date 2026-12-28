#include "sidebar.h"

#include "cards.h"
#include "photomodel.h"
#include "photoview.h"
#include "player.h"
#include "thumbs.h"

#include <KLocalizedString>

#include <QDragEnterEvent>
#include <QJsonArray>
#include <QJsonDocument>
#include <QMimeData>
#include <QPainter>
#include <QStyledItemDelegate>

using namespace Qt::StringLiterals;
using M = PlacesModel;

Q_DECLARE_METATYPE(Photo)

namespace
{
constexpr int Cover = 32;

QStandardItem *entry(int kind, const QString &text, const QString &icon = {})
{
    auto *i = new QStandardItem(text);
    i->setEditable(false);
    i->setData(kind, M::KindRole);
    if (!icon.isEmpty()) {
        i->setIcon(QIcon::fromTheme(icon));
    }
    if (kind == M::Heading) {
        i->setSelectable(false);
        i->setFlags(Qt::ItemIsEnabled);
    }
    return i;
}

int kind(const QModelIndex &i)
{
    return i.isValid() ? i.data(M::KindRole).toInt() : M::Heading;
}

/// Name at the left, number at the right, an album with its first photo.
class Rows : public QStyledItemDelegate
{
public:
    Rows(Thumbs *thumbs, QObject *parent)
        : QStyledItemDelegate(parent)
        , m_thumbs(thumbs)
    {
    }

    QSize sizeHint(const QStyleOptionViewItem &o, const QModelIndex &i) const override
    {
        auto s = QStyledItemDelegate::sizeHint(o, i);
        const int k = kind(i);
        s.setHeight(k == Place::AnAlbum ? Cover + 8 : k == M::Heading ? o.fontMetrics.height() + 16 : std::max(s.height(), o.fontMetrics.height() + 10));
        return s;
    }

    void paint(QPainter *p, const QStyleOptionViewItem &option, const QModelIndex &i) const override
    {
        QStyleOptionViewItem o(option);
        initStyleOption(&o, i);
        const auto *style = o.widget->style();
        if (kind(i) == M::Heading) {
            p->save();
            QFont f = o.font;
            f.setBold(true);
            p->setFont(f);
            QColor c = o.palette.color(QPalette::Text);
            c.setAlphaF(0.65);
            p->setPen(c);
            p->drawText(o.rect.adjusted(4, 6, -4, 0), Qt::AlignLeft | Qt::AlignVCenter, o.text);
            p->restore();
            return;
        }
        style->drawPrimitive(QStyle::PE_PanelItemViewItem, &o, p, o.widget);
        p->save();
        p->setRenderHints(QPainter::Antialiasing | QPainter::SmoothPixmapTransform);
        const auto text = textColour(o);
        QRect r = o.rect.adjusted(6, 0, -8, 0);

        const int size = kind(i) == Place::AnAlbum ? Cover : 22;
        QRect icon(r.left(), r.center().y() - size / 2 + 1, size, size);
        if (const auto cover = i.data(M::CoverRole); cover.canConvert<Photo>()) {
            drawPhoto(p, icon, cover.value<Photo>(), m_thumbs);
        } else {
            if (size > 22) {
                icon.adjust(4, 4, -4, -4);
            }
            o.icon.paint(p, icon);
        }
        r.setLeft(r.left() + size + 8);

        const auto count = i.data(M::CountRole);
        if (count.isValid() && count.toInt() > 0) {
            const auto t = QLocale().toString(count.toInt());
            QColor c = text;
            c.setAlphaF(0.6);
            p->setPen(c);
            p->drawText(r, Qt::AlignRight | Qt::AlignVCenter, t);
            r.setRight(r.right() - o.fontMetrics.horizontalAdvance(t) - 8);
        }
        if (const int fresh = i.data(M::FreshRole).toInt(); fresh > 0) {
            const auto t = i18ncp("photos in a folder that an album does not have", "%1 new", "%1 new", fresh);
            const int h = o.fontMetrics.height();
            const int w = o.fontMetrics.horizontalAdvance(t) + h * 2 / 3;
            const QRect b(r.right() - w, r.center().y() - h / 2, w, h);
            p->setPen(Qt::NoPen);
            p->setBrush(o.palette.color(QPalette::Highlight));
            p->drawRoundedRect(b, h / 2.0, h / 2.0);
            p->setPen(o.palette.color(QPalette::HighlightedText));
            p->drawText(b, Qt::AlignCenter, t);
            r.setRight(b.left() - 6);
        }
        p->setFont(o.font);
        p->setPen(text);
        p->drawText(r, Qt::AlignLeft | Qt::AlignVCenter, o.fontMetrics.elidedText(o.text, Qt::ElideRight, r.width()));
        p->restore();
    }

private:
    Thumbs *m_thumbs;
};
}

// ---- the folders ----

PlacesModel::PlacesModel(Player *player, QObject *parent)
    : QStandardItemModel(parent)
    , m_player(player)
{
}

bool PlacesModel::hasChildren(const QModelIndex &parent) const
{
    return kind(parent) == Place::AFolder ? parent.data(FoldersRole).toInt() > 0 : QStandardItemModel::hasChildren(parent);
}

bool PlacesModel::canFetchMore(const QModelIndex &parent) const
{
    return kind(parent) == Place::AFolder && hasChildren(parent) && !parent.data(FetchedRole).toBool();
}

void PlacesModel::fetchMore(const QModelIndex &parent)
{
    if (auto *i = itemFromIndex(parent)) {
        refresh(i);
    }
}

void PlacesModel::refresh(QStandardItem *folder)
{
    folder->setData(true, FetchedRole);
    const QPersistentModelIndex at = folder->index();
    const QString path = folder->data(IdRole).toString();
    m_player->get(u"/photos/folder"_s, {{u"folder"_s, path}}, this, [this, at](const Answer &a) {
        auto *folder = at.isValid() ? itemFromIndex(at) : nullptr;
        if (!folder) {
            return;
        }
        if (!a.ok()) {
            // Opened again, it is tried again.
            folder->setData(false, FetchedRole);
            return;
        }
        const auto all = a.json[u"folders"].toArray();
        QHash<QString, QStandardItem *> there;
        for (int n = folder->rowCount() - 1; n >= 0; --n) {
            there.insert(folder->child(n)->data(IdRole).toString(), folder->child(n));
        }
        // Those that stay keep what is open in them.
        for (int n = 0; n < all.size(); ++n) {
            const auto f = Folder::of(all[n].toObject());
            auto *i = there.take(f.path);
            if (!i) {
                i = entry(Place::AFolder, f.name, u"folder-pictures"_s);
                i->setData(f.path, IdRole);
                folder->insertRow(n, i);
            } else if (i->row() != n) {
                folder->insertRow(n, folder->takeRow(i->row()));
            }
            i->setData(f.photos, CountRole);
            i->setData(f.folders, FoldersRole);
            if (i->data(FetchedRole).toBool()) {
                refresh(i);
            }
        }
        for (auto *gone : std::as_const(there)) {
            folder->removeRow(gone->row());
        }
    });
}

// ---- the tree ----

Sidebar::Sidebar(Player *player, Thumbs *thumbs, Cards *cards, QWidget *parent)
    : QTreeView(parent)
    , m_player(player)
    , m_cards(cards)
    , m_model(new PlacesModel(player, this))
    , m_albums(entry(M::Heading, i18nc("@title:group", "Albums")))
    , m_loose(entry(Place::Loose, i18nc("@item photos", "In no album"), u"view-list-icons"_s))
    , m_library(entry(Place::AFolder, i18nc("@item", "Photo library"), u"folder-pictures"_s))
    , m_drives(entry(M::Heading, i18nc("@title:group", "Cards and drives")))
{
    auto *library = entry(M::Heading, i18nc("@title:group", "Photo library"));
    m_library->setText(i18nc("@item of the photo library", "Folders"));
    m_library->setData(QString(), M::IdRole);
    for (auto *i : {m_albums, library, m_drives}) {
        m_model->appendRow(i);
    }
    library->appendRow(m_loose);
    library->appendRow(m_library);
    setModel(m_model);
    setItemDelegate(new Rows(thumbs, this));
    setHeaderHidden(true);
    setIndentation(18);
    setRootIsDecorated(false);
    setAnimated(true);
    setExpandsOnDoubleClick(true);
    setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
    setAcceptDrops(true);
    setContextMenuPolicy(Qt::CustomContextMenu);
    setFrameShape(NoFrame);
    setMouseTracking(true);
    for (auto *i : {m_albums, library, m_drives}) {
        expand(i->index());
    }

    connect(player, &Player::albumsChanged, this, &Sidebar::fillAlbums);
    connect(player, &Player::overviewChanged, this, &Sidebar::fillNumbers);
    connect(player, &Player::libraryChanged, this, [this] {
        m_model->refresh(m_library);
        // The first folders are seen at once.
        expand(m_library->index());
    });
    connect(cards, &Cards::changed, this, &Sidebar::fillCards);
    connect(thumbs, &Thumbs::changed, viewport(), qOverload<>(&QWidget::update));
    // A card can be chosen again, too.
    connect(this, &QTreeView::clicked, this, [this](const QModelIndex &i) {
        if (kind(i) == M::Card) {
            Q_EMIT cardChosen(i.data(M::IdRole).toString());
            show(m_place);
        }
    });
    connect(this, &QWidget::customContextMenuRequested, this, [this](const QPoint &at) {
        const auto i = indexAt(at);
        const int k = kind(i);
        if (k > Place::None) {
            Q_EMIT menuWanted({Place::Kind(k), i.data(M::IdRole).toString()}, viewport()->mapToGlobal(at));
        } else if (k == M::Heading && (!i.isValid() || i == m_albums->index())) {
            Q_EMIT menuWanted({Place::Albums, {}}, viewport()->mapToGlobal(at));
        } else if (k == M::Card) {
            Q_EMIT cardMenuWanted(i.data(M::IdRole).toString(), viewport()->mapToGlobal(at));
            show(m_place);
        }
    });
    fillAlbums();
    fillNumbers();
    fillCards();
}

void Sidebar::fillAlbums()
{
    m_filling = true;
    const auto &all = m_player->albums();
    m_albums->setRowCount(all.size());
    for (int n = 0; n < all.size(); ++n) {
        auto *i = m_albums->child(n);
        if (!i) {
            i = entry(Place::AnAlbum, {}, u"folder-image"_s);
            m_albums->setChild(n, i);
        }
        const auto &a = all[n];
        i->setText(a.title);
        i->setData(a.id, M::IdRole);
        i->setData(a.photos, M::CountRole);
        i->setData(a.fresh, M::FreshRole);
        i->setData(a.cover ? QVariant::fromValue(*a.cover) : QVariant(), M::CoverRole);
        i->setToolTip(a.title);
    }
    expand(m_albums->index());
    m_filling = false;
    show(m_place);
}

void Sidebar::fillNumbers()
{
    m_loose->setData(m_player->loose(), M::CountRole);
    m_library->setData(m_player->photos(), M::CountRole);
    // Whether it has folders is seen when they come.
    m_library->setData(1, M::FoldersRole);
}

void Sidebar::fillCards()
{
    m_filling = true;
    m_drives->setRowCount(0);
    const auto all = m_cards->all();
    for (const auto &c : all) {
        auto *i = entry(M::Card, c.name, c.icon);
        i->setIcon(QIcon::fromTheme(c.icon, QIcon::fromTheme(u"drive-removable-media"_s)));
        i->setData(c.udi, M::IdRole);
        i->setToolTip(i18nc("@info:tooltip", "Copy photos from here into the library"));
        m_drives->appendRow(i);
    }
    setRowHidden(m_drives->row(), {}, all.isEmpty());
    expand(m_drives->index());
    m_filling = false;
    show(m_place);
}

void Sidebar::show(const Place &place)
{
    m_place = place;
    m_filling = true;
    QModelIndex at;
    if (place.kind == Place::Loose) {
        at = m_loose->index();
    } else if (place.kind == Place::AnAlbum) {
        for (int n = 0; n < m_albums->rowCount(); ++n) {
            if (m_albums->child(n)->data(M::IdRole).toString() == place.id) {
                at = m_albums->child(n)->index();
            }
        }
    } else if (place.kind == Place::AFolder) {
        // As far down as the folders are known here.
        auto *i = m_library;
        for (int n = 0; i && n < i->rowCount(); ++n) {
            const auto id = i->child(n)->data(M::IdRole).toString();
            if (place.id == id || place.id.startsWith(id + u'/')) {
                i = i->child(n);
                n = -1;
            }
        }
        at = i->index();
    }
    if (at.isValid()) {
        setCurrentIndex(at);
        scrollTo(at);
    } else {
        clearSelection();
    }
    m_filling = false;
}

void Sidebar::currentChanged(const QModelIndex &now, const QModelIndex &before)
{
    QTreeView::currentChanged(now, before);
    const int k = kind(now);
    if (!m_filling && k > Place::None) {
        const Place p{Place::Kind(k), now.data(M::IdRole).toString()};
        if (p != m_place) {
            m_place = p;
            Q_EMIT chosen(p);
        }
    }
}

// ---- dropping ----

std::optional<QString> Sidebar::target(const QPoint &at) const
{
    const auto i = indexAt(at);
    if (kind(i) == Place::AnAlbum) {
        return i.data(M::IdRole).toString();
    }
    return i == m_albums->index() ? std::optional(QString()) : std::nullopt;
}

void Sidebar::dragEnterEvent(QDragEnterEvent *e)
{
    if (e->mimeData()->hasFormat(PhotoModel::Mime)) {
        e->acceptProposedAction();
    } else {
        // Files are for the window.
        e->ignore();
    }
}

void Sidebar::dragMoveEvent(QDragMoveEvent *e)
{
    // Near an edge, it scrolls.
    QTreeView::dragMoveEvent(e);
    const auto t = target(e->position().toPoint());
    m_over = t ? indexAt(e->position().toPoint()) : QModelIndex();
    if (t) {
        e->setDropAction(Qt::CopyAction);
        e->accept();
    } else {
        e->ignore();
    }
    viewport()->update();
}

void Sidebar::dragLeaveEvent(QDragLeaveEvent *e)
{
    m_over = QModelIndex();
    viewport()->update();
    QTreeView::dragLeaveEvent(e);
}

void Sidebar::dropEvent(QDropEvent *e)
{
    m_over = QModelIndex();
    viewport()->update();
    setState(NoState);
    const auto t = target(e->position().toPoint());
    const auto o = QJsonDocument::fromJson(e->mimeData()->data(PhotoModel::Mime)).object();
    if (!t || o.isEmpty()) {
        e->ignore();
        return;
    }
    // Copied, so that nothing is taken away where they come from.
    e->setDropAction(Qt::CopyAction);
    e->accept();
    Q_EMIT dropped(*t, o[u"files"].toVariant().toStringList(), o[u"folders"].toVariant().toStringList());
}

void Sidebar::drawRow(QPainter *p, const QStyleOptionViewItem &o, const QModelIndex &i) const
{
    QTreeView::drawRow(p, o, i);
    if (m_over == i && m_over.isValid()) {
        p->save();
        p->setRenderHint(QPainter::Antialiasing);
        p->setPen(QPen(palette().color(QPalette::Highlight), 2));
        p->setBrush(Qt::NoBrush);
        p->drawRoundedRect(visualRect(i).adjusted(1, 1, -2, -2), 5, 5);
        p->restore();
    }
}
