// A slideshow on this computer's screen.

#pragma once

#include "types.h"

#include <QElapsedTimer>
#include <QPixmap>
#include <QTimer>
#include <QVariantAnimation>
#include <QWidget>

class QToolButton;
class Player;
class Thumbs;

class Slideshow : public QWidget
{
    Q_OBJECT

public:
    /// `first`: the place among `photos` to begin with.
    Slideshow(const QString &title, const QList<Photo> &photos, int first, const ShowSettings &settings, Thumbs *thumbs, QWidget *parent);
    ~Slideshow() override;

protected:
    void paintEvent(QPaintEvent *e) override;
    void keyPressEvent(QKeyEvent *e) override;
    void mousePressEvent(QMouseEvent *e) override;
    void mouseMoveEvent(QMouseEvent *e) override;
    void wheelEvent(QWheelEvent *e) override;
    void resizeEvent(QResizeEvent *e) override;

private:
    const Photo &photo(int step = 0) const;
    /// So large are the pictures: as the window, in its own pixels.
    int pixels() const;
    void step(int by);
    void show(int by);
    /// Go on to the photo wanted, as soon as it is there.
    void come();
    void pause();
    /// In random order, or as they are in the album; from the one shown on.
    void shuffle(bool on);
    /// The pointer and the buttons, for a while.
    void showControls();
    void placeControls();
    void draw(QPainter &p, const Photo &photo, const QPixmap &picture, double opacity);
    void stayAwake(bool on);

    QString m_title;
    QList<Photo> m_photos;
    /// The order they are shown in.
    QList<int> m_order;
    ShowSettings m_settings;
    Thumbs *m_thumbs;
    int m_now = 0;
    /// The one that is to come; -1: none.
    int m_next = -1;
    QPixmap m_picture;
    /// It is as large as the window needs it.
    bool m_whole = false;
    Photo m_shown;
    QPixmap m_before;
    Photo m_beforePhoto;
    QVariantAnimation m_fade;
    QTimer m_turn;
    QTimer m_quiet;
    QTimer m_hint;
    QWidget *m_controls;
    QToolButton *m_pause;
    bool m_paused = false;
    uint m_awake = 0;
};
