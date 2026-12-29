// The tiles of the overview: the folders and photos of a place.

#pragma once

#include "types.h"

#include <QAbstractListModel>

class PhotoModel : public QAbstractListModel
{
    Q_OBJECT

public:
    /// Photos being dragged: whose they are (`own`), where they are from
    /// (`album`, its `version` and their `rows`) and which (`files`), as JSON.
    static constexpr auto Mime = QLatin1StringView("application/x-prmp-photos");

    using QAbstractListModel::QAbstractListModel;

    /// Show these in place of what was there. `version`: of the album.
    void set(const Place &place, const QList<Folder> &folders, const QList<Photo> &photos, qint64 version = -1);

    const Place &place() const
    {
        return m_place;
    }
    qint64 version() const
    {
        return m_version;
    }
    const QList<Photo> &photos() const
    {
        return m_photos;
    }
    /// The folder of a row; null: it is a photo.
    const Folder *folder(const QModelIndex &i) const;
    /// The place of a row among the photos; -1: it is a folder.
    int photoAt(const QModelIndex &i) const;
    const Photo *photo(const QModelIndex &i) const;
    QModelIndex indexOf(int photo) const;
    /// The places of those among the photos, in order.
    QList<int> photosIn(const QModelIndexList &rows) const;
    QStringList files(const QList<int> &photos) const;

    /// The photo that is on the TV; -1: none of these.
    int onTv() const
    {
        return m_onTv;
    }
    void setOnTv(int photo);

    int rowCount(const QModelIndex &parent = {}) const override;
    QVariant data(const QModelIndex &i, int role) const override;
    Qt::ItemFlags flags(const QModelIndex &i) const override;
    QStringList mimeTypes() const override;
    QMimeData *mimeData(const QModelIndexList &rows) const override;
    Qt::DropActions supportedDragActions() const override;
    Qt::DropActions supportedDropActions() const override;
    bool canDropMimeData(const QMimeData *data, Qt::DropAction action, int row, int column, const QModelIndex &parent) const override;
    bool dropMimeData(const QMimeData *data, Qt::DropAction action, int row, int column, const QModelIndex &parent) override;

Q_SIGNALS:
    /// Photos of the album were dragged to another place in it: before the
    /// one that was at `to`.
    void moved(const QList<int> &photos, int to);
    /// Photos from elsewhere were dropped into the album.
    void dropped(const QStringList &files, int to);
    /// Photos and folders were dropped on a folder: they move into it.
    void movedInto(const QString &folder, const QStringList &files, const QStringList &folders);

private:
    Place m_place;
    qint64 m_version = -1;
    QList<Folder> m_folders;
    QList<Photo> m_photos;
    int m_onTv = -1;
};

/// The places of `count` photos after some were moved before the one that is
/// at `to` now.
QList<int> movedOrder(int count, const QList<int> &moved, int to);
