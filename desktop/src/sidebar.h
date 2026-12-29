// The places at the left: albums and folders of the user's own library and of
// the player's, memory cards.

#pragma once

#include "types.h"

#include <QStandardItemModel>
#include <QTreeView>

class Cards;
class DragScroll;
class Own;
class Player;
class Thumbs;

/// The tree's items; a folder's folders are fetched when it is opened.
class PlacesModel : public QStandardItemModel
{
    Q_OBJECT

public:
    enum Role {
        /// A Place::Kind, or one of those below.
        KindRole = Qt::UserRole + 1,
        IdRole,
        CountRole,
        /// How many photos are new in its folder.
        FreshRole,
        CoverRole,
        FoldersRole,
        FetchedRole,
        /// Whether it is in the user's own library.
        OwnRole,
        /// The folder is not copied to the player.
        HereOnlyRole,
    };
    static constexpr int Card = -1;
    static constexpr int Heading = -2;
    /// Where the user's own library is set up.
    static constexpr int SetUp = -3;
    /// Photos from a phone in the same network.
    static constexpr int Phone = -4;

    PlacesModel(Player *player, Own *own, QObject *parent);

    bool hasChildren(const QModelIndex &parent = {}) const override;
    bool canFetchMore(const QModelIndex &parent) const override;
    void fetchMore(const QModelIndex &parent) override;
    /// Fetch a folder's folders again, and those in them that are there.
    void refresh(QStandardItem *folder);

Q_SIGNALS:
    /// The folders in a folder came.
    void filled();

private:
    Player *m_player;
    Own *m_own;
};

class Sidebar : public QTreeView
{
    Q_OBJECT

public:
    Sidebar(Player *player, Own *own, Thumbs *thumbs, Cards *cards, QWidget *parent = nullptr);

    /// Mark a place as the one shown.
    void show(const Place &place);
    /// Where something is, for a tutorial, scrolled to: `albums`, `new`,
    /// `folders`, `cards` or `phone`; else nothing.
    QRect rectOf(const QString &what);

Q_SIGNALS:
    void chosen(const Place &place);
    void cardChosen(const QString &udi);
    void cardMenuWanted(const QString &udi, const QPoint &at);
    void setUpWanted();
    void phoneWanted();
    /// Photos were dropped on an album, or on Place::Albums for a new one, or
    /// on a folder of the user's own library. `from`: whose they are.
    void dropped(const Place &to, Side from, const QStringList &files, const QStringList &folders);
    void menuWanted(const Place &place, const QPoint &at);

protected:
    void dragEnterEvent(QDragEnterEvent *e) override;
    void dragMoveEvent(QDragMoveEvent *e) override;
    void dragLeaveEvent(QDragLeaveEvent *e) override;
    void dropEvent(QDropEvent *e) override;
    void drawRow(QPainter *p, const QStyleOptionViewItem &o, const QModelIndex &i) const override;
    void currentChanged(const QModelIndex &now, const QModelIndex &before) override;

private:
    /// The albums and the folders of one library.
    struct Part {
        Player *of;
        QStandardItem *albums;
        QStandardItem *photos;
        QStandardItem *fresh;
        QStandardItem *loose;
        QStandardItem *folders;
    };
    Part part(Player *of);
    const Part &partOf(Side side) const
    {
        return side == Side::Own ? m_mine : m_theirs;
    }
    /// Mark the place shown again, after the entries changed.
    void mark();
    void fillAlbums(const Part &part);
    void fillNumbers(const Part &part);
    void fillCards();
    /// Which parts there are, and what they are called.
    void arrange();
    void markHereOnly(QStandardItem *folder);
    /// Where photos can be dropped at `at`.
    std::optional<Place> target(const QPoint &at) const;

    Player *m_player;
    Own *m_own;
    Cards *m_cards;
    PlacesModel *m_model;
    DragScroll *m_dragScroll;
    Part m_mine;
    QStandardItem *m_setUp;
    Part m_theirs;
    QStandardItem *m_drives;
    QStandardItem *m_phone;
    Place m_place;
    /// The place shown is still to be scrolled to: once, as people scroll too.
    bool m_seek = false;
    /// The folder shown is further down than is known here yet.
    bool m_deeper = false;
    /// Filled by the program: no choice of the user.
    bool m_filling = false;
    QPersistentModelIndex m_over;
    /// Whose photos are being dragged.
    Side m_dragged = Side::Player;
};
