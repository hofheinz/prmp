#include "sidebar.h"

#include "cards.h"
#include "dragscroll.h"
#include "own.h"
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

Place placeOf(const QModelIndex &i)
{
    return {Place::Kind(kind(i)), i.data(M::IdRole).toString(), i.data(M::OwnRole).toBool() ? Side::Own : Side::Player};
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
        if (i.data(M::HereOnlyRole).toBool()) {
            constexpr int Mark = 16;
            QIcon::fromTheme(u"network-disconnect"_s).paint(p, QRect(r.right() - Mark, r.center().y() - Mark / 2 + 1, Mark, Mark));
            r.setRight(r.right() - Mark - 6);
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

PlacesModel::PlacesModel(Player *player, Own *own, QObject *parent)
    : QStandardItemModel(parent)
    , m_player(player)
    , m_own(own)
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
    const bool own = folder->data(OwnRole).toBool();
    (own ? m_own->photos() : m_player)->get(u"/photos/folder"_s, {{u"folder"_s, path}}, this, [this, at, own](const Answer &a) {
        auto *folder = at.isValid() ? itemFromIndex(at) : nullptr;
        if (!folder) {
            return;
        }
        // (A folder without photos is not known to the service.)
        if (!a.ok() && !(own && a.status == 404 && m_own->hasFolder(folder->data(IdRole).toString()))) {
            // Opened again, it is tried again.
            folder->setData(false, FetchedRole);
            return;
        }
        const auto known = a.json[u"folders"].toArray();
        const auto all = own ? m_own->foldersIn(folder->data(IdRole).toString(), known) : Folder::all(known, Side::Player);
        QHash<QString, QStandardItem *> there;
        for (int n = folder->rowCount() - 1; n >= 0; --n) {
            there.insert(folder->child(n)->data(IdRole).toString(), folder->child(n));
        }
        // Those that stay keep what is open in them.
        for (int n = 0; n < all.size(); ++n) {
            const auto &f = all[n];
            auto *i = there.take(f.path);
            if (!i) {
                i = entry(Place::AFolder, f.name, u"folder-pictures"_s);
                i->setData(f.path, IdRole);
                i->setData(own, OwnRole);
                folder->insertRow(n, i);
            } else if (i->row() != n) {
                folder->insertRow(n, folder->takeRow(i->row()));
            }
            i->setData(f.photos, CountRole);
            i->setData(f.folders, FoldersRole);
            i->setData(own && m_own->isHereOnly(f.path), HereOnlyRole);
            if (i->data(FetchedRole).toBool()) {
                refresh(i);
            }
        }
        for (auto *gone : std::as_const(there)) {
            folder->removeRow(gone->row());
        }
        Q_EMIT filled();
    });
}

// ---- the tree ----

Sidebar::Part Sidebar::part(Player *of)
{
    const bool own = of->side() == Side::Own;
    Part p{of, entry(M::Heading, {}), entry(M::Heading, {}), entry(Place::New, i18nc("@item photos of the last weeks", "New"), u"document-open-recent"_s), entry(Place::Loose, i18nc("@item photos", "In no album"), u"view-list-icons"_s), entry(Place::AFolder, i18nc("@item of the photo library", "Folders"), u"folder-pictures"_s)};
    p.folders->setData(QString(), M::IdRole);
    for (auto *i : {p.albums, p.photos}) {
        m_model->appendRow(i);
    }
    p.fresh->setToolTip(i18nc("@info:tooltip", "The photos of the last 30 days, wherever they are in the library: from cards, drives and phones"));
    for (auto *i : {p.fresh, p.loose, p.folders}) {
        p.photos->appendRow(i);
    }
    for (auto *i : {p.albums, p.photos, p.fresh, p.loose, p.folders}) {
        i->setData(own, M::OwnRole);
    }
    return p;
}

Sidebar::Sidebar(Player *player, Own *own, Thumbs *thumbs, Cards *cards, QWidget *parent)
    : QTreeView(parent)
    , m_player(player)
    , m_own(own)
    , m_cards(cards)
    , m_model(new PlacesModel(player, own, this))
    , m_dragScroll(new DragScroll(this, 36, 0.9))
    , m_mine(part(own->photos()))
    , m_setUp(entry(M::SetUp, i18nc("@item", "Set Up Your Library…"), u"folder-new"_s))
    , m_theirs(part(player))
    , m_drives(entry(M::Heading, i18nc("@title:group", "Cards, drives and phones")))
    , m_phone(entry(M::Phone, i18nc("@item", "From a Phone…"), u"smartphone"_s))
{
    m_phone->setToolTip(i18nc("@info:tooltip", "Photos from a phone that is in the same Wi-Fi as this computer, at home or on a trip"));
    m_drives->appendRow(m_phone);
    m_mine.photos->appendRow(m_setUp);
    m_setUp->setToolTip(i18nc("@info:tooltip", "For your own photos on this computer, which the player at home gets a copy of"));
    m_model->appendRow(m_drives);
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
    for (auto *i : {m_mine.albums, m_mine.photos, m_theirs.albums, m_theirs.photos, m_drives}) {
        expand(i->index());
    }

    for (const auto *p : {&m_mine, &m_theirs}) {
        connect(p->of, &Player::albumsChanged, this, [this, p] {
            fillAlbums(*p);
        });
        connect(p->of, &Player::overviewChanged, this, [this, p] {
            fillNumbers(*p);
        });
        connect(p->of, &Player::libraryChanged, this, [this, p] {
            m_model->refresh(p->folders);
            // The first folders are seen at once.
            expand(p->folders->index());
        });
        fillNumbers(*p);
    }
    connect(m_model, &PlacesModel::filled, this, [this] {
        if (m_deeper) {
            mark();
        }
    });
    connect(player, &Player::stateChanged, this, &Sidebar::arrange);
    connect(own, &Own::changed, this, [this] {
        arrange();
        // Which of the player's albums are the copies of one's own.
        fillAlbums(m_theirs);
        markHereOnly(m_mine.folders);
    });
    connect(cards, &Cards::changed, this, &Sidebar::fillCards);
    connect(thumbs, &Thumbs::changed, viewport(), qOverload<>(&QWidget::update));
    // A card can be chosen again, too.
    connect(this, &QTreeView::clicked, this, [this](const QModelIndex &i) {
        if (kind(i) == M::Card) {
            Q_EMIT cardChosen(i.data(M::IdRole).toString());
            mark();
        } else if (kind(i) == M::SetUp) {
            Q_EMIT setUpWanted();
            mark();
        } else if (kind(i) == M::Phone) {
            Q_EMIT phoneWanted();
            mark();
        }
    });
    connect(this, &QWidget::customContextMenuRequested, this, [this](const QPoint &at) {
        const auto i = indexAt(at);
        const int k = kind(i);
        const auto to = viewport()->mapToGlobal(at);
        if (k > Place::None) {
            Q_EMIT menuWanted(placeOf(i), to);
        } else if (i == m_mine.albums->index() || i == m_theirs.albums->index()) {
            Q_EMIT menuWanted({Place::Albums, {}, placeOf(i).side}, to);
        } else if (!i.isValid()) {
            Q_EMIT menuWanted({Place::Albums, {}, m_own->isSetUp() ? Side::Own : Side::Player}, to);
        } else if (k == M::Card) {
            Q_EMIT cardMenuWanted(i.data(M::IdRole).toString(), to);
            mark();
        }
    });
    arrange();
    fillAlbums(m_mine);
    fillAlbums(m_theirs);
    fillCards();
}

void Sidebar::arrange()
{
    const bool mine = m_own->isSetUp();
    const bool theirs = m_player->pairing().valid();
    const auto hide = [this](const QStandardItem *i, bool on) {
        setRowHidden(i->row(), i->parent() ? i->parent()->index() : QModelIndex(), on);
    };
    m_mine.albums->setText(i18nc("@title:group", "My albums"));
    m_mine.photos->setText(i18nc("@title:group", "My photos"));
    m_theirs.albums->setText(mine ? i18nc("@title:group", "Albums on the player") : i18nc("@title:group", "Albums"));
    if (m_player->state() == Player::Away) {
        // What was there last stays in sight.
        m_theirs.photos->setText(i18nc("@title:group", "Player (not reachable)"));
    } else {
        m_theirs.photos->setText(mine ? i18nc("@title:group", "Photos on the player") : i18nc("@title:group", "Photo library"));
    }
    hide(m_mine.albums, !mine);
    hide(m_mine.fresh, !mine);
    // Of the player: with the folder of everyone's phone in it, it would
    // have them all.
    hide(m_theirs.fresh, true);
    hide(m_mine.loose, !mine);
    hide(m_mine.folders, !mine);
    hide(m_setUp, mine);
    hide(m_mine.photos, !m_own->known());
    hide(m_theirs.albums, !theirs);
    hide(m_theirs.photos, !theirs);
    hide(m_phone, !mine);
    hide(m_drives, !mine && m_drives->rowCount() == 1);
}

void Sidebar::fillAlbums(const Part &part)
{
    m_filling = true;
    auto all = part.of->albums();
    if (part.of == m_player && m_own->isSetUp()) {
        // One's own are above, as they are here.
        all.removeIf([this](const Album &a) {
            return a.library == m_own->name();
        });
    }
    part.albums->setRowCount(all.size());
    for (int n = 0; n < all.size(); ++n) {
        auto *i = part.albums->child(n);
        if (!i) {
            i = entry(Place::AnAlbum, {}, u"folder-image"_s);
            part.albums->setChild(n, i);
        }
        const auto &a = all[n];
        i->setText(a.fullTitle());
        i->setData(a.id, M::IdRole);
        i->setData(part.of->side() == Side::Own, M::OwnRole);
        i->setData(a.photos, M::CountRole);
        i->setData(a.fresh, M::FreshRole);
        i->setData(a.cover ? QVariant::fromValue(*a.cover) : QVariant(), M::CoverRole);
        i->setToolTip(a.library.isEmpty() ? a.title : i18nc("@info:tooltip %1: an album, %2: a person", "%1, an album of %2", a.title, a.library));
    }
    expand(part.albums->index());
    m_filling = false;
    mark();
}

void Sidebar::fillNumbers(const Part &part)
{
    part.fresh->setData(part.of->fresh(), M::CountRole);
    part.loose->setData(part.of->loose(), M::CountRole);
    part.folders->setData(part.of->photos(), M::CountRole);
    // Whether it has folders is seen when they come.
    part.folders->setData(1, M::FoldersRole);
}

void Sidebar::markHereOnly(QStandardItem *folder)
{
    for (int n = 0; n < folder->rowCount(); ++n) {
        auto *i = folder->child(n);
        const bool on = m_own->isHereOnly(i->data(M::IdRole).toString());
        i->setData(on, M::HereOnlyRole);
        i->setToolTip(on ? i18nc("@info:tooltip a folder", "Only on this computer") : QString());
        markHereOnly(i);
    }
}

void Sidebar::fillCards()
{
    m_filling = true;
    // (The entry for phones stays, at the end.)
    m_drives->removeRows(0, m_drives->rowCount() - 1);
    const auto all = m_cards->all();
    for (const auto &c : all) {
        auto *i = entry(M::Card, c.name, c.icon);
        i->setIcon(QIcon::fromTheme(c.icon, QIcon::fromTheme(u"drive-removable-media"_s)));
        i->setData(c.udi, M::IdRole);
        i->setToolTip(i18nc("@info:tooltip", "Copy photos from here into the library"));
        m_drives->insertRow(m_drives->rowCount() - 1, i);
    }
    setRowHidden(m_drives->row(), {}, all.isEmpty() && !m_own->isSetUp());
    expand(m_drives->index());
    m_filling = false;
    mark();
}

QRect Sidebar::rectOf(const QString &what)
{
    const auto &part = m_own->isSetUp() ? m_mine : m_theirs;
    const QHash<QString, QStandardItem *> all{
        {u"albums"_s, part.albums},
        {u"theirs"_s, m_theirs.albums},
        {u"new"_s, m_mine.fresh},
        {u"folders"_s, part.folders},
        {u"cards"_s, m_drives},
        {u"phone"_s, m_phone},
    };
    const auto *item = all.value(what);
    if (!item || isRowHidden(item->row(), item->parent() ? item->parent()->index() : QModelIndex())) {
        return {};
    }
    const auto i = item->index();
    scrollTo(i);
    auto r = visualRect(i);
    if (item != m_mine.fresh && item != m_phone) {
        // With what is in it, as far as that is seen.
        for (int n = 0; isExpanded(i) && n < item->rowCount(); ++n) {
            if (const auto of = visualRect(item->child(n)->index()); of.isValid()) {
                r |= of;
            }
        }
        r.setLeft(0);
        r &= viewport()->rect();
    }
    return r;
}

void Sidebar::show(const Place &place)
{
    m_seek = m_seek || place != m_place;
    m_place = place;
    mark();
}

void Sidebar::mark()
{
    m_filling = true;
    m_deeper = false;
    QModelIndex at;
    const auto &place = m_place;
    const auto &part = partOf(place.side);
    if (place.kind == Place::Loose) {
        at = part.loose->index();
    } else if (place.kind == Place::New) {
        at = part.fresh->index();
    } else if (place.kind == Place::AnAlbum) {
        for (int n = 0; n < part.albums->rowCount(); ++n) {
            if (part.albums->child(n)->data(M::IdRole).toString() == place.id) {
                at = part.albums->child(n)->index();
            }
        }
    } else if (place.kind == Place::AFolder) {
        // As far down as the folders are known here.
        auto *i = part.folders;
        for (int n = 0; i && n < i->rowCount(); ++n) {
            const auto id = i->child(n)->data(M::IdRole).toString();
            if (place.id == id || place.id.startsWith(id + u'/')) {
                i = i->child(n);
                n = -1;
            }
        }
        at = i->index();
        m_deeper = i->data(M::IdRole).toString() != place.id && m_model->canFetchMore(at);
        if (m_deeper) {
            m_model->fetchMore(at);
        }
    }
    if (at.isValid()) {
        // The view scrolls to a new current entry by itself.
        const bool before = hasAutoScroll();
        setAutoScroll(m_seek);
        setCurrentIndex(at);
        setAutoScroll(before);
        if (m_seek) {
            scrollTo(at);
            m_seek = m_deeper;
        }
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
        const auto p = placeOf(now);
        if (p != m_place) {
            m_place = p;
            Q_EMIT chosen(p);
        }
    }
}

// ---- dropping ----

std::optional<Place> Sidebar::target(const QPoint &at) const
{
    const auto i = indexAt(at);
    auto to = placeOf(i);
    const bool own = m_dragged == Side::Own;
    if (i == m_mine.albums->index() || i == m_theirs.albums->index()) {
        to.kind = Place::Albums;
    }
    switch (to.kind) {
    case Place::AnAlbum: {
        // Someone's own album is theirs to change.
        const auto *a = partOf(to.side).of->album(to.id);
        if (!a || !a->library.isEmpty()) {
            return {};
        }
        [[fallthrough]];
    }
    case Place::Albums:
        // One's own photos may go into an album on the player, too: as they
        // are there. Not the other way round.
        return own || !to.own() ? std::optional(to) : std::nullopt;
    case Place::AFolder:
        // Into it, on this computer.
        return own && to.own() ? std::optional(to) : std::nullopt;
    default:
        return {};
    }
}

void Sidebar::dragEnterEvent(QDragEnterEvent *e)
{
    if (e->mimeData()->hasFormat(PhotoModel::Mime)) {
        const bool own = QJsonDocument::fromJson(e->mimeData()->data(PhotoModel::Mime))[u"own"].toBool();
        m_dragged = own ? Side::Own : Side::Player;
        e->acceptProposedAction();
    } else {
        // Files are for the window.
        e->ignore();
    }
}

void Sidebar::dragMoveEvent(QDragMoveEvent *e)
{
    // (Qt's own scrolling near an edge would be in the way.)
    const bool before = hasAutoScroll();
    setAutoScroll(false);
    QTreeView::dragMoveEvent(e);
    setAutoScroll(before);
    const auto t = target(e->position().toPoint());
    m_over = t ? indexAt(e->position().toPoint()) : QModelIndex();
    if (t) {
        e->setDropAction(Qt::CopyAction);
        e->accept();
    } else {
        e->ignore();
    }
    viewport()->update();
    m_dragScroll->over(e);
}

void Sidebar::dragLeaveEvent(QDragLeaveEvent *e)
{
    m_dragScroll->stop();
    m_over = QModelIndex();
    viewport()->update();
    QTreeView::dragLeaveEvent(e);
}

void Sidebar::dropEvent(QDropEvent *e)
{
    m_dragScroll->stop();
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
    Q_EMIT dropped(*t, m_dragged, o[u"files"].toVariant().toStringList(), o[u"folders"].toVariant().toStringList());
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
