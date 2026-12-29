#include "workflow.h"

#include "own.h"

#include <KLocalizedString>

#include <QDialogButtonBox>
#include <QEvent>
#include <QHBoxLayout>
#include <QIcon>
#include <QLabel>
#include <QPainter>
#include <QPainterPath>
#include <QScrollArea>
#include <QVBoxLayout>

using namespace Qt::StringLiterals;

// ---- the drawing ----

WayOfPhotos::WayOfPhotos(QWidget *parent)
    : QWidget(parent)
{
    setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Fixed);
    // For whoever cannot see it.
    setAccessibleName(i18nc("@info the drawing in words",
                            "You copy the photos of a memory card to your library on this computer. The player at home gets a copy of it by itself. From there, the TV and the app show them."));
}

QSize WayOfPhotos::sizeHint() const
{
    const int line = fontMetrics().height();
    return {line * 40, line * 13};
}

QSize WayOfPhotos::minimumSizeHint() const
{
    const int line = fontMetrics().height();
    return {line * 34, line * 13};
}

void WayOfPhotos::changeEvent(QEvent *e)
{
    if (e->type() == QEvent::PaletteChange || e->type() == QEvent::FontChange) {
        updateGeometry();
        update();
    }
    QWidget::changeEvent(e);
}

void WayOfPhotos::paintEvent(QPaintEvent *)
{
    QPainter p(this);
    p.setRenderHint(QPainter::Antialiasing);
    const auto &colours = palette();
    const QColor ink = colours.color(QPalette::WindowText);
    const QColor accent = colours.color(QPalette::Highlight);
    const int line = fontMetrics().height();
    // Four columns with arrows between them; the last has two boxes.
    const double gap = width() * 0.115;
    const double w = (width() - 3 * gap - 4) / 4;
    const double h = line * 9.2;
    const double top = line * 0.7;
    const auto column = [&](int n) {
        return 2 + n * (w + gap);
    };
    QFont bold(font());
    bold.setBold(true);
    const auto box = [&](const QRectF &r, const QStringList &icons, const QString &title, const QString &text, bool main) {
        QColor fill = main ? accent : ink;
        fill.setAlphaF(main ? 0.13 : 0.05);
        QColor edge = main ? accent : ink;
        edge.setAlphaF(main ? 1 : 0.3);
        p.setPen(QPen(edge, main ? 2 : 1));
        p.setBrush(fill);
        p.drawRoundedRect(r, 8, 8);
        p.setPen(ink);
        const bool flat = r.height() < h * 0.7;
        const int size = flat ? line * 2 : line * 3;
        QIcon icon;
        for (const auto &i : icons) {
            icon = icon.isNull() ? QIcon::fromTheme(i) : icon;
        }
        const QRectF at = flat ? QRectF(r.left() + line * 0.5, r.center().y() - size / 2.0, size, size) : QRectF(r.center().x() - size / 2.0, r.top() + line * 0.5, size, size);
        icon.paint(&p, at.toRect());
        const QRectF words = flat ? r.adjusted(line * 0.8 + size, 2, -4, -2) : r.adjusted(5, line * 0.7 + size, -5, -4);
        const auto how = flat ? int(Qt::AlignVCenter | Qt::AlignLeft) : int(Qt::AlignHCenter | Qt::AlignTop);
        p.setFont(bold);
        p.drawText(words, how | Qt::TextWordWrap, title);
        if (!text.isEmpty()) {
            const auto used = QFontMetricsF(bold).boundingRect(words, how | Qt::TextWordWrap, title);
            p.setFont(font());
            p.drawText(QRectF(words.left(), used.bottom() + 1, words.width(), words.bottom() - used.bottom()), how | Qt::TextWordWrap, text);
        }
    };
    const auto arrow = [&](QPointF from, QPointF to, const QString &text, bool byItself) {
        QColor c = byItself ? accent : ink;
        p.setPen(QPen(c, 2, byItself ? Qt::SolidLine : Qt::DashLine, Qt::RoundCap, Qt::RoundJoin));
        p.setBrush(Qt::NoBrush);
        from.rx() += 5;
        to.rx() -= 5;
        QPainterPath way(from);
        const double mid = (from.x() + to.x()) / 2;
        way.cubicTo({mid, from.y()}, {mid, to.y()}, to);
        p.drawPath(way);
        p.setPen(QPen(c, 2, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
        p.drawPolyline(QPolygonF{{to.x() - 6, to.y() - 5}, to, {to.x() - 6, to.y() + 5}});
        if (!text.isEmpty()) {
            p.setPen(ink);
            p.setFont(font());
            p.drawText(QRectF(from.x() - 4, from.y() - line * 3.4, to.x() - from.x() + 8, line * 3), Qt::AlignHCenter | Qt::AlignBottom | Qt::TextWordWrap, text);
        }
    };
    const double middle = top + h / 2;
    box({column(0), top, w, h}, {u"media-flash-sd-mmc"_s, u"media-flash"_s, u"camera-photo"_s}, i18nc("@info in a drawing", "Memory card"), i18nc("@info in a drawing", "or a drive"), false);
    box({column(1), top, w, h}, {u"computer-laptop"_s, u"computer"_s}, i18nc("@info in a drawing", "This computer"), i18nc("@info in a drawing", "your library: you keep and arrange it here"), true);
    box({column(2), top, w, h}, {u"network-server"_s, u"drive-harddisk"_s}, i18nc("@info in a drawing", "Player at home"), i18nc("@info in a drawing", "a copy of your library, for everyone"), false);
    const double half = (h - line * 0.8) / 2;
    box({column(3), top, w, half}, {u"video-television"_s}, i18nc("@info in a drawing", "TV"), {}, false);
    box({column(3), top + h - half, w, half}, {u"smartphone"_s, u"phone"_s}, i18nc("@info in a drawing", "App"), {}, false);
    arrow({column(0) + w, middle}, {column(1), middle}, i18nc("@info in a drawing, over an arrow", "you copy"), false);
    arrow({column(1) + w, middle}, {column(2), middle}, i18nc("@info in a drawing, over an arrow", "by itself, at home"), true);
    arrow({column(2) + w, middle}, {column(3), top + half / 2}, {}, true);
    arrow({column(2) + w, middle}, {column(3), top + h - half / 2}, {}, true);
    QColor quiet = ink;
    quiet.setAlphaF(0.75);
    p.setPen(quiet);
    p.setFont(font());
    p.drawText(QRectF(2, top + h + line * 0.6, width() - 4, line * 2.4), Qt::AlignHCenter | Qt::AlignTop | Qt::TextWordWrap,
               i18nc("@info below a drawing", "Everything to the right of this computer happens by itself. The TV and the app show your photos also while this computer is switched off."));
}

// ---- the words ----

namespace Workflow
{
QWidget *point(const QString &icon, const QString &html, QWidget *parent)
{
    auto *w = new QWidget(parent);
    auto *row = new QHBoxLayout(w);
    row->setContentsMargins(0, 4, 0, 4);
    row->setSpacing(14);
    auto *picture = new QLabel;
    picture->setPixmap(QIcon::fromTheme(icon).pixmap(32, 32));
    picture->setFixedWidth(34);
    row->addWidget(picture, 0, Qt::AlignTop);
    auto *text = new QLabel(html);
    text->setTextFormat(Qt::RichText);
    text->setWordWrap(true);
    text->setTextInteractionFlags(Qt::TextBrowserInteraction);
    row->addWidget(text, 1);
    return w;
}

QList<QWidget *> idea()
{
    return {
        point(u"folder-pictures"_s,
              i18nc("@info",
                    "<b>Your photos live on this computer</b>, in an ordinary folder. What you do with your photos, you do here: copy new ones from the camera, sort them into folders, put albums together.")),
        point(u"network-server"_s,
              i18nc("@info",
                    "<b>The player at home gets a copy, by itself.</b> Whenever this computer is at home, the copy is brought up to date: what you add, move or delete here is added, moved or deleted there. There is nothing to press and nothing to remember.")),
        point(u"video-television"_s,
              i18nc("@info",
                    "<b>Everyone at home can see the copy</b>, on the TV and in the prmp app, also while this computer is switched off. Folders you mark as “Only on This Computer” are never copied.")),
    };
}

QList<QWidget *> daily()
{
    return {
        point(u"media-flash-sd-mmc"_s,
              i18nc("@info",
                    "<b>New photos from a camera</b><ol><li>Put the memory card into this computer, or connect the camera or drive with USB.</li>"
                    "<li>Choose “Copy Photos with prmp Photos” in the popup of the desktop, or the card at the left of this program, under “Cards and drives”.</li>"
                    "<li>The photos your library does not have yet are ticked. Press “Copy”. They go into a folder for their month, such as 2026/2026-07, or into one you name.</li>"
                    "<li>When the program says that they are in the library, the card can be taken out and used again.</li></ol>")),
        point(u"folder-image"_s,
              i18nc("@info",
                    "<b>Arrange them, if you like</b><ul><li>Folders: drag photos onto a folder at the left, and they move there. A right click makes new folders, renames them, or moves them to the trash. You can do the same in the file manager or another photo program: prmp Photos notices.</li>"
                    "<li>Albums: drag photos onto “My albums” at the left. An album is a list of photos in the order you choose, with captions and crops. The photos stay in their folders, unchanged, and one photo can be in several albums.</li></ul>")),
        point(u"video-television"_s,
              i18nc("@info",
                    "<b>Show them</b><ul><li>On the TV: open an album or a folder and press “Show on the TV”. What the player does not have yet is copied first.</li>"
                    "<li>On this computer: press “Slideshow Here”. That needs no player, so it works on a trip, too.</li>"
                    "<li>With the phone: the tab Photos of the prmp app has all albums that are on the player.</li></ul>")),
    };
}

namespace
{
QList<QWidget *> more(const Own *own)
{
    return {
        point(u"smartphone"_s,
              i18nc("@info",
                    "<b>Photos from a phone</b><br>The prmp app sends them to the player, into the folder for uploads; at the left it is under “Photos on the player”. From there they do not come into your library by themselves yet. To have them in it, connect the phone with a USB cable and copy its photos in the file manager into a folder of your library.")),
        point(u"computer-laptop"_s,
              i18nc("@info",
                    "<b>On a trip</b><br>Copy, sort and put albums together as at home. The status bar says that the player is away and how many photos are waiting. Once you are back, they are copied by themselves.")),
        point(u"user-trash"_s,
              i18nc("@info",
                    "<b>When something was deleted by mistake</b><br>What you delete here is in the trash of this computer. On the player, too, it is kept for 30 days, in the hidden folder .trash beside the copy. When many photos are gone at once, for example because a disk is not plugged in, the program asks before it removes them from the player.")),
        point(u"computer"_s,
              i18nc("@info %1: the name of the library",
                    "<b>A new computer</b><br>Set up prmp Photos there with the same name (%1) and say that the library on the player is yours: all photos and albums come back. Still, the copy is no backup: what you delete here goes there, too. Keep one on a disk of its own.",
                    own->name().isEmpty() ? i18nc("instead of a name", "yours") : own->name().toHtmlEscaped())),
    };
}
}
}

WorkflowDialog::WorkflowDialog(const Own *own, QWidget *parent)
    : QDialog(parent)
{
    setAttribute(Qt::WA_DeleteOnClose);
    setWindowTitle(i18nc("@title:window", "How prmp Photos works"));
    auto *all = new QVBoxLayout(this);
    auto *scroll = new QScrollArea;
    scroll->setWidgetResizable(true);
    scroll->setFrameShape(QFrame::NoFrame);
    auto *page = new QWidget;
    auto *lines = new QVBoxLayout(page);
    const auto heading = [lines](const QString &text) {
        auto *l = new QLabel(text);
        QFont f = l->font();
        f.setPointSizeF(f.pointSizeF() * 1.25);
        l->setFont(f);
        l->setContentsMargins(0, 10, 0, 2);
        lines->addWidget(l);
    };
    lines->addWidget(new WayOfPhotos);
    const auto add = [lines](const QList<QWidget *> &points) {
        for (auto *w : points) {
            lines->addWidget(w);
        }
    };
    add(Workflow::idea());
    if (own->isSetUp()) {
        lines->addWidget(Workflow::point(u"document-open-folder"_s, i18nc("@info %1: a folder, %2: a name", "Your library is the folder %1. On the player it is called %2.", u"<b>"_s + own->path().toHtmlEscaped() + u"</b>"_s, u"<b>"_s + own->name().toHtmlEscaped() + u"</b>"_s)));
    }
    heading(i18nc("@title:group", "Day by day"));
    add(Workflow::daily());
    heading(i18nc("@title:group", "Good to know"));
    add(Workflow::more(own));
    lines->addStretch();
    scroll->setWidget(page);
    all->addWidget(scroll);
    auto *buttons = new QDialogButtonBox(QDialogButtonBox::Close);
    connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);
    all->addWidget(buttons);
    resize(780, 720);
}
