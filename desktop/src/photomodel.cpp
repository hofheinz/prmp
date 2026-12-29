#include "photomodel.h"

#include <QJsonArray>
#include <QJsonDocument>
#include <QMimeData>

using namespace Qt::StringLiterals;

void PhotoModel::set(const Place &place, const QList<Folder> &folders, const QList<Photo> &photos, qint64 version)
{
    m_version = version;
    const auto same = [](const Folder &a, const Folder &b) {
        return a.path == b.path && a.photos == b.photos && a.cover == b.cover;
    };
    if (place == m_place && std::ranges::equal(folders, m_folders, same) && photos.size() == m_photos.size()
        && std::ranges::equal(photos, m_photos, {}, &Photo::file, &Photo::file)) {
        // Only how they are shown changed: the choice stays.
        if (photos != m_photos) {
            m_photos = photos;
            Q_EMIT dataChanged(index(0), index(rowCount() - 1));
        }
        return;
    }
    beginResetModel();
    m_place = place;
    m_folders = folders;
    m_photos = photos;
    m_onTv = -1;
    endResetModel();
}

const Folder *PhotoModel::folder(const QModelIndex &i) const
{
    return i.isValid() && i.row() < m_folders.size() ? &m_folders[i.row()] : nullptr;
}

int PhotoModel::photoAt(const QModelIndex &i) const
{
    const int n = i.isValid() ? i.row() - int(m_folders.size()) : -1;
    return n < m_photos.size() ? n : -1;
}

const Photo *PhotoModel::photo(const QModelIndex &i) const
{
    const int n = photoAt(i);
    return n >= 0 ? &m_photos[n] : nullptr;
}

QModelIndex PhotoModel::indexOf(int photo) const
{
    return photo >= 0 && photo < m_photos.size() ? index(m_folders.size() + photo) : QModelIndex();
}

QList<int> PhotoModel::photosIn(const QModelIndexList &rows) const
{
    QList<int> all;
    for (const auto &r : rows) {
        if (const int n = photoAt(r); n >= 0) {
            all.append(n);
        }
    }
    std::ranges::sort(all);
    return all;
}

QStringList PhotoModel::files(const QList<int> &photos) const
{
    QStringList all;
    for (const int n : photos) {
        // An album may have one twice, and one that is not there any more.
        if (m_photos[n].state != Photo::Missing && !all.contains(m_photos[n].file)) {
            all.append(m_photos[n].file);
        }
    }
    return all;
}

void PhotoModel::setOnTv(int photo)
{
    if (photo == m_onTv) {
        return;
    }
    const auto before = indexOf(m_onTv);
    m_onTv = photo;
    for (const auto &i : {before, indexOf(photo)}) {
        if (i.isValid()) {
            Q_EMIT dataChanged(i, i);
        }
    }
}

int PhotoModel::rowCount(const QModelIndex &parent) const
{
    return parent.isValid() ? 0 : m_folders.size() + m_photos.size();
}

QVariant PhotoModel::data(const QModelIndex &i, int role) const
{
    if (const auto *f = folder(i)) {
        return role == Qt::DisplayRole || role == Qt::ToolTipRole ? QVariant(f->name) : QVariant();
    }
    const auto *p = photo(i);
    if (!p) {
        return {};
    }
    switch (role) {
    case Qt::DisplayRole:
        return p->title();
    case Qt::ToolTipRole: {
        QStringList lines{p->file};
        if (!p->caption.isEmpty()) {
            lines.prepend(p->caption);
        }
        if (const auto d = dateText(p->taken); !d.isEmpty()) {
            lines.append(d);
        }
        if (p->width > 0) {
            lines.append(u"%1 × %2"_s.arg(p->width).arg(p->height));
        }
        return lines.join(u'\n');
    }
    default:
        return {};
    }
}

Qt::ItemFlags PhotoModel::flags(const QModelIndex &i) const
{
    if (!i.isValid()) {
        // Between the photos.
        return m_place.kind == Place::AnAlbum ? Qt::ItemIsDropEnabled : Qt::NoItemFlags;
    }
    const auto drop = m_place.own() && folder(i) ? Qt::ItemIsDropEnabled : Qt::NoItemFlags;
    return Qt::ItemIsEnabled | Qt::ItemIsSelectable | Qt::ItemIsDragEnabled | Qt::ItemNeverHasChildren | drop;
}

QStringList PhotoModel::mimeTypes() const
{
    return {Mime};
}

QMimeData *PhotoModel::mimeData(const QModelIndexList &rows) const
{
    const auto photos = photosIn(rows);
    QJsonObject o{{u"own"_s, m_place.own()}, {u"files"_s, QJsonArray::fromStringList(files(photos))}};
    if (m_place.kind == Place::AnAlbum) {
        QJsonArray at;
        for (const int n : photos) {
            at.append(n);
        }
        o[u"album"] = m_place.id;
        o[u"version"] = m_version;
        o[u"rows"] = at;
    }
    QJsonArray folders;
    for (const auto &r : rows) {
        if (const auto *f = folder(r)) {
            folders.append(f->path);
        }
    }
    o[u"folders"] = folders;
    auto *m = new QMimeData;
    m->setData(Mime, QJsonDocument(o).toJson(QJsonDocument::Compact));
    return m;
}

Qt::DropActions PhotoModel::supportedDragActions() const
{
    return Qt::CopyAction | Qt::MoveAction;
}

Qt::DropActions PhotoModel::supportedDropActions() const
{
    return Qt::CopyAction | Qt::MoveAction;
}

bool PhotoModel::canDropMimeData(const QMimeData *data, Qt::DropAction, int, int, const QModelIndex &parent) const
{
    if (!data->hasFormat(Mime) || QJsonDocument::fromJson(data->data(Mime))[u"own"].toBool() != m_place.own()) {
        return false;
    }
    return m_place.kind == Place::AnAlbum || (m_place.own() && folder(parent));
}

bool PhotoModel::dropMimeData(const QMimeData *data, Qt::DropAction, int row, int, const QModelIndex &parent)
{
    const auto o = QJsonDocument::fromJson(data->data(Mime)).object();
    if (const auto *f = folder(parent); f && m_place.own()) {
        const auto folders = o[u"folders"].toVariant().toStringList();
        // (Not into itself.)
        if (!folders.contains(f->path)) {
            Q_EMIT movedInto(f->path, o[u"files"].toVariant().toStringList(), folders);
        }
        return false;
    }
    if (m_place.kind != Place::AnAlbum || o.isEmpty()) {
        return false;
    }
    int to = row >= 0 ? row : parent.isValid() ? parent.row() : rowCount();
    to = std::clamp<int>(to - m_folders.size(), 0, m_photos.size());
    if (o[u"album"].toString() == m_place.id) {
        // As they were when the drag began.
        if (o[u"version"].toInteger() == m_version) {
            QList<int> photos;
            const auto rows = o[u"rows"].toArray();
            for (const auto &r : rows) {
                photos.append(r.toInt());
            }
            Q_EMIT moved(photos, to);
        }
    } else {
        Q_EMIT dropped(o[u"files"].toVariant().toStringList(), to);
    }
    // The player is asked, and says how it is then: nothing is moved or
    // removed here.
    return false;
}

QList<int> movedOrder(int count, const QList<int> &moved, int to)
{
    QList<int> order;
    order.reserve(count);
    for (int i = 0; i <= count; ++i) {
        if (i == to) {
            order.append(moved);
        }
        if (i < count && !moved.contains(i)) {
            order.append(i);
        }
    }
    return order;
}
