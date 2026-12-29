// How all this is meant to be used, for people who have not done it like this
// before: a drawing of where the photos go, and what to do when.

#pragma once

#include <QDialog>

class Own;

/// The way of the photos: memory card, this computer, the player, the TV and
/// the app.
class WayOfPhotos : public QWidget
{
    Q_OBJECT

public:
    explicit WayOfPhotos(QWidget *parent = nullptr);

    QSize sizeHint() const override;
    QSize minimumSizeHint() const override;

protected:
    void paintEvent(QPaintEvent *e) override;
    void changeEvent(QEvent *e) override;
};

namespace Workflow
{
/// A line of an explanation: a picture and text beside it, which may have
/// headings and lists.
QWidget *point(const QString &icon, const QString &html, QWidget *parent = nullptr);
/// The idea, in three points.
QList<QWidget *> idea();
/// What to do with new photos, each day.
QList<QWidget *> daily();
}

/// “How prmp Photos Works”, from the menu.
class WorkflowDialog : public QDialog
{
    Q_OBJECT

public:
    WorkflowDialog(const Own *own, QWidget *parent);

Q_SIGNALS:
    void tutorialsWanted();
};
