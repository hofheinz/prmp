// One photo, large; also to turn and crop it, and in an album to caption it.

#pragma once

#include "types.h"

#include <QWidget>

class QComboBox;
class QLabel;
class QLineEdit;
class QToolButton;
class Thumbs;

/// Shows a photo, and the frame while it is being cropped.
class PhotoCanvas : public QWidget
{
    Q_OBJECT

public:
    PhotoCanvas(Thumbs *thumbs, QWidget *parent);

    void show(const Photo &photo);
    /// Crop the photo as it is turned by `rotate`; none: only show it.
    void setCropping(const std::optional<int> &rotate, const Crop &frame = {}, Shape shape = Shape::Free);
    const Crop &frame() const
    {
        return m_frame;
    }
    QSize sizeHint() const override;

Q_SIGNALS:
    void frameChanged();
    /// The wheel or a click at a side: the photo before (-1) or after (1).
    void stepped(int by);
    void left();

protected:
    void paintEvent(QPaintEvent *e) override;
    void mousePressEvent(QMouseEvent *e) override;
    void mouseMoveEvent(QMouseEvent *e) override;
    void mouseReleaseEvent(QMouseEvent *e) override;
    void mouseDoubleClickEvent(QMouseEvent *e) override;
    void wheelEvent(QWheelEvent *e) override;
    void keyPressEvent(QKeyEvent *e) override;

private:
    std::optional<double> ratio() const;
    std::optional<Grip> gripAt(const QPointF &at) const;

    Thumbs *m_thumbs;
    std::optional<Photo> m_photo;
    std::optional<int> m_rotate;
    Crop m_frame;
    Shape m_shape = Shape::Free;
    /// Where the photo is drawn.
    QRect m_at;
    std::optional<Grip> m_grip;
    QPointF m_from;
    Crop m_before;
};

/// What becomes of changes to a photo.
enum class Changes {
    /// It cannot be changed.
    None,
    /// They are the album's.
    InAlbum,
    /// They are for good: its file is changed.
    InFile,
};

class PhotoPage : public QWidget
{
    Q_OBJECT

public:
    PhotoPage(Thumbs *thumbs, QWidget *parent);

    /// Show a photo, the `n`th of `count`.
    void show(const Photo &photo, int n, int count, Changes changes);
    bool cropping() const
    {
        return m_rotate.has_value();
    }
    void setCropping(bool on);
    /// Turn it while it is being cropped.
    void turn(bool clockwise);
    /// What was typed is kept before another photo is shown.
    void saveCaption();
    void editCaption();

Q_SIGNALS:
    void stepped(int by);
    void left();
    /// To be kept: how it is turned and cropped, or its caption.
    void viewChanged(int rotate, const Crop &crop);
    void captionChanged(const QString &caption);
    /// Cropping began or ended.
    void croppingChanged(bool on);

private:
    void reframe();
    void drawn();

    PhotoCanvas *m_canvas;
    QLabel *m_about;
    QLabel *m_hint;
    QLineEdit *m_caption;
    QWidget *m_captionRow;
    QWidget *m_cropRow;
    QComboBox *m_shape;
    QToolButton *m_back;
    QToolButton *m_next;
    Photo m_photo;
    Changes m_changes = Changes::None;
    /// While cropping: how it is turned.
    std::optional<int> m_rotate;
    /// The frame as it was last drawn, and how the photo was turned then:
    /// turning it on and back changes nothing.
    Crop m_drawn;
    int m_drawnAt = 0;
};
