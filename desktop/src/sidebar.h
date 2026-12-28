// The places at the left: albums, folders of the library, memory cards.

#pragma once

#include "types.h"

#include <QStandardItemModel>
#include <QTreeView>

class Cards;
class Player;
class Thumbs;

/// The tree's items; a folder's folders are fetched when it is opened.
class PlacesModel : public QStandardItemModel
{
    Q_OBJECT

public:
    enum Role {
        /// A Place::Kind; -1: a memory card, -2: a heading.
        KindRole = Qt::UserRole + 1,
        IdRole,
        CountRole,
        /// How many photos are new in its folder.
        FreshRole,
        CoverRole,
        FoldersRole,
        FetchedRole,
    };
    static constexpr int Card = -1;
    static constexpr int Heading = -2;

    PlacesModel(Player *player, QObject *parent);

    bool hasChildren(const QModelIndex &parent = {}) const override;
    bool canFetchMore(const QModelIndex &parent) const override;
    void fetchMore(const QModelIndex &parent) override;
    /// Fetch a folder's folders again, and those in them that are there.
    void refresh(QStandardItem *folder);

private:
    Player *m_player;
};

class Sidebar : public QTreeView
{
    Q_OBJECT

public:
    Sidebar(Player *player, Thumbs *thumbs, Cards *cards, QWidget *parent = nullptr);

    /// Mark a place as the one shown.
    void show(const Place &place);

Q_SIGNALS:
    void chosen(const Place &place);
    void cardChosen(const QString &udi);
    void cardMenuWanted(const QString &udi, const QPoint &at);
    /// Photos were dropped on an album, or (empty) where a new one is wanted.
    void dropped(const QString &album, const QStringList &files, const QStringList &folders);
    void menuWanted(const Place &place, const QPoint &at);

protected:
    void dragEnterEvent(QDragEnterEvent *e) override;
    void dragMoveEvent(QDragMoveEvent *e) override;
    void dragLeaveEvent(QDragLeaveEvent *e) override;
    void dropEvent(QDropEvent *e) override;
    void drawRow(QPainter *p, const QStyleOptionViewItem &o, const QModelIndex &i) const override;
    void currentChanged(const QModelIndex &now, const QModelIndex &before) override;

private:
    void fillAlbums();
    void fillCards();
    void fillNumbers();
    /// The item photos can be dropped on at `at`: an album, or a heading or
    /// empty place for a new one.
    std::optional<QString> target(const QPoint &at) const;

    Player *m_player;
    Cards *m_cards;
    PlacesModel *m_model;
    QStandardItem *m_albums;
    QStandardItem *m_loose;
    QStandardItem *m_library;
    QStandardItem *m_drives;
    Place m_place;
    /// Filled by the program: no choice of the user.
    bool m_filling = false;
    QPersistentModelIndex m_over;
};
