// The overview: folders and photos as tiles, each photo whole.

#pragma once

#include "photomodel.h"

#include <QListView>
#include <QStyledItemDelegate>

class DragScroll;
class Thumbs;

/// Draws a picture whole and as large as fits into `r`, or a place for it.
/// Gives back where it is.
QRect drawPhoto(QPainter *p, const QRect &r, const Photo &photo, Thumbs *thumbs, bool dimmed = false);

/// The colour of the text of an entry, chosen or not.
QColor textColour(const QStyleOptionViewItem &o);

class PhotoView : public QListView
{
    Q_OBJECT

public:
    PhotoView(PhotoModel *model, Thumbs *thumbs, QWidget *parent = nullptr);

    int tileSize() const
    {
        return m_size;
    }
    void setTileSize(int size);
    static constexpr int Least = 96;
    static constexpr int Most = 420;

    /// The photos chosen, by their places among the photos.
    QList<int> chosen() const;
    /// What it says while there is nothing to show.
    void setEmptyText(const QString &title, const QString &text = {});

Q_SIGNALS:
    void chosenChanged();
    /// Ctrl and the wheel: larger (1) or smaller (-1).
    void zoomed(int step);

protected:
    void startDrag(Qt::DropActions actions) override;
    void dragMoveEvent(QDragMoveEvent *e) override;
    void dragLeaveEvent(QDragLeaveEvent *e) override;
    void dropEvent(QDropEvent *e) override;
    void resizeEvent(QResizeEvent *e) override;
    void paintEvent(QPaintEvent *e) override;
    void wheelEvent(QWheelEvent *e) override;
    void selectionChanged(const QItemSelection &selected, const QItemSelection &deselected) override;

private:
    void arrange();

    PhotoModel *m_model;
    Thumbs *m_thumbs;
    DragScroll *m_dragScroll;
    int m_size = 170;
    QString m_emptyTitle;
    QString m_emptyText;
    /// Over a change of the photos: what was chosen, and where it was.
    Place m_place;
    QStringList m_chosen;
    QString m_current;
    int m_scroll = 0;
};
