#include "tutorials.h"

#include "settings.h"

#include <KLocalizedString>

#include <QCommandLinkButton>
#include <QIcon>
#include <QLabel>
#include <QPainter>
#include <QProgressBar>
#include <QPushButton>
#include <QScrollArea>
#include <QStackedWidget>
#include <QStyle>
#include <QToolButton>
#include <QVBoxLayout>
#include <QVariantAnimation>

#include <cmath>
#include <numbers>

using namespace Qt::StringLiterals;

// ---- the words ----

QList<Tutorial> Tutorial::all()
{
    return {
        {u"window"_s,
         u"view-list-details"_s,
         i18nc("@title a tutorial", "Finding your way around"),
         i18nc("@info a tutorial", "What is where in this window"),
         {
             {i18nc("@title a step", "Your photos"),
              i18nc("@info a step",
                    "Under “My photos” at the left are all photos of your library. “New” has those of the last 30 days. “Folders” has all of them, in the same folders in which they are on this computer."),
              u"folders"_s,
              {}},
             {i18nc("@title a step", "Your albums"),
              i18nc("@info a step",
                    "Under “My albums” are your albums. An album is a list of photos in the order you like, for a slideshow for example. The photos stay in their folders, and one photo can be in several albums."),
              u"albums"_s,
              {}},
             {i18nc("@title a step", "Where new photos come from"),
              i18nc("@info a step",
                    "Under “Cards, drives and phones” you find the ways into your library. A memory card or a drive appears here as soon as it is connected. “From a Phone…” takes photos from a phone in the same Wi-Fi."),
              u"cards"_s,
              {}},
             {i18nc("@title a step", "Looking at a photo"),
              i18nc("@info a step", "Open “New” or a folder at the left. Then double click a photo to see it large. The arrow keys go to the next one and the one before, and Esc goes back to the overview."),
              u"photos"_s,
              u"photo"_s},
             {i18nc("@title a step", "Choosing several photos"),
              i18nc("@info a step",
                    "Click a photo, hold down Ctrl and click others. Or draw a frame around them with the mouse. For a long row, click the first one, hold down Shift and click the last one. What you do then is done with all of them. A right click shows what that can be."),
              u"photos"_s,
              u"several"_s},
             {i18nc("@title a step", "The copy on the player"),
              i18nc("@info a step",
                    "The player at home keeps a copy of your library, for the TV and the app. At the bottom right you see how it is doing. It is kept up to date by itself. Click there for more about it."),
              u"status"_s,
              {}},
             {i18nc("@title a step", "The menu"),
              i18nc("@info a step", "All that can be done is in the menu at the top right, with the keys for it. The settings and these tutorials are there, too."),
              u"menu"_s,
              {}},
         }},
        {u"card"_s,
         u"media-flash-sd-mmc"_s,
         i18nc("@title a tutorial", "Photos from a camera"),
         i18nc("@info a tutorial", "From a memory card or a drive into your library"),
         {
             {i18nc("@title a step", "Connect the card"),
              i18nc("@info a step",
                    "Put the memory card into this computer. A card reader, a camera or a drive can be connected with USB. After a few seconds it appears at the left, under “Cards, drives and phones”.<br><br>If the desktop shows a popup, you can choose “Copy Photos with prmp Photos” there: that is the next step already."),
              u"cards"_s,
              u"card"_s},
             {i18nc("@title a step", "Open it"),
              i18nc("@info a step", "Click the card at the left. A window opens and compares the photos on the card with your library. That can take a moment."),
              u"cards"_s,
              u"import"_s},
             {i18nc("@title a step", "Copy"),
              i18nc("@info a step",
                    "The photos your library does not have yet are ticked. You can take the tick from those you do not want.<br><br>All else can stay as it is: each photo goes into the folder of its month. If you prefer one folder for all of them, choose “This one:” and give it a name. You can also put them into an album at once.<br><br>Then press “Copy”. Nothing on the card is changed or deleted."),
              {},
              u"copied"_s},
             {i18nc("@title a step", "Take out the card"),
              i18nc("@info a step",
                    "When the window says that the files are in the library, press “Safely Remove” there. The card can be taken out then. When you use it again, the photos you have already are left out."),
              {},
              {}},
             {i18nc("@title a step", "See what came"),
              i18nc("@info a step", "Click “New” at the left: the photos that came last are at the top."),
              u"new"_s,
              u"new"_s},
             {i18nc("@title a step", "That is all"),
              i18nc("@info a step",
                    "The player at home gets the photos by itself. On a trip that waits until you are back.<br><br>How to sort the photos and make an album of them is in other tutorials. You can do that whenever you like, or leave them as they are."),
              u"status"_s,
              {}},
         }},
        {u"phone"_s,
         u"smartphone"_s,
         i18nc("@title a tutorial", "Photos from a phone, at home"),
         i18nc("@info a tutorial", "Set up once; from then on they come by themselves"),
         {
             {i18nc("@title a step", "What you need"),
              i18nc("@info a step",
                    "The phone needs the prmp app, paired with the player at home. This computer needs to be paired with it, too; the status bar at the bottom says whether it is.<br><br>For either, the command “prmpctl pair” on the player shows a code."),
              u"status"_s,
              {}},
             {i18nc("@title a step", "Switch it on in the app"),
              i18nc("@info a step",
                    "On the phone, open the prmp app and there the tab Photos. In the menu (⋮) choose “Upload from this device” and switch on “Upload new photos”. Android asks whether the app may see the photos: allow all of them.<br><br>Under “From when on” you choose whether older photos are to come, too."),
              {},
              {}},
             {i18nc("@title a step", "Say that they are yours"),
              i18nc("@info a step",
                    "Several people send photos to the player. So that yours come to you, choose your name on the phone, under “Into whose library”.<br><br>You can also wait: this program asks you about photos that wait on the player and have no owner yet. In the settings you can change it at any time."),
              {},
              {}},
             {i18nc("@title a step", "What happens by itself"),
              i18nc("@info a step",
                    "The phone sends each new photo to the player when it is in the Wi-Fi at home. The TV can show it at once. As soon as this computer is on and at home, it fetches the photo into your library, into the folder of its month.<br><br>What you delete here does not come back. What you delete on the phone stays in the library."),
              u"status"_s,
              {}},
             {i18nc("@title a step", "Find them"),
              i18nc("@info a step", "Click “New” at the left. New photos of the phone are there within a few minutes."),
              u"new"_s,
              u"new"_s},
         }},
        {u"trip"_s,
         u"network-wireless"_s,
         i18nc("@title a tutorial", "Photos from a phone, on a trip"),
         i18nc("@info a tutorial", "Straight from the phone into this computer, without the player"),
         {
             {i18nc("@title a step", "The same Wi-Fi"),
              i18nc("@info a step",
                    "The phone and this computer have to be in the same Wi-Fi. If there is none, switch on the hotspot of the phone and connect this computer to it. That also helps in hotels, where devices often cannot reach each other.<br><br>The phone needs the prmp app. It does not have to be paired."),
              {},
              {}},
             {i18nc("@title a step", "Open the window with the code"),
              i18nc("@info a step", "Click “From a Phone…” at the left. If the window says something about the firewall, press “Let Phones In” there. That is needed only once."),
              u"phone"_s,
              u"code"_s},
             {i18nc("@title a step", "Read the code with the phone"),
              i18nc("@info a step",
                    "Point the camera of the phone at the code and open the link it offers. Or, in the prmp app: Settings, tab App, “Send to a computer”.<br><br>The phone then says how many of its photos your library does not have yet."),
              {},
              {}},
             {i18nc("@title a step", "Send"),
              i18nc("@info a step", "Choose on the phone from which day on, and press “Send”. The window here shows how far it is. If something interrupts it, read the code again: it goes on where it was."),
              {},
              u"came"_s},
             {i18nc("@title a step", "Go on as at home"),
              i18nc("@info a step",
                    "You find the photos at the left under “New”. You can sort them, make albums and start a slideshow on this computer, all without the player. Back at home, it gets everything by itself. Photos that the phone sends to it as well do not come twice."),
              u"new"_s,
              u"new"_s},
         }},
        {u"folders"_s,
         u"folder-pictures"_s,
         i18nc("@title a tutorial", "Sorting photos into folders"),
         i18nc("@info a tutorial", "For an event, a trip or a person, if you like"),
         {
             {i18nc("@title a step", "What is there already"),
              i18nc("@info a step",
                    "New photos go into the folder of their month, such as 2026/2026-07. You can leave them there: nothing has to be sorted. A folder of its own is good for photos you will look for together, such as those of a trip."),
              u"folders"_s,
              {}},
             {i18nc("@title a step", "Make a folder"),
              i18nc("@info a step", "Right click the folder at the left in which the new one is to be, or “Folders” itself. Choose “New Folder in It…” and give it a name, such as “2026-07 Baltic Sea”."),
              u"folders"_s,
              u"folder"_s},
             {i18nc("@title a step", "Choose the photos"),
              i18nc("@info a step", "Open “New” or the folder that has them, and choose some: draw a frame around them, or click them while you hold down Ctrl."),
              u"new"_s,
              u"chosen"_s},
             {i18nc("@title a step", "Drag them onto the folder"),
              i18nc("@info a step",
                    "Drag the photos with the mouse onto the new folder at the left. They move there, on this computer and in the copy on the player. If they are in an album, they stay in it."),
              u"folders"_s,
              u"moved"_s},
             {i18nc("@title a step", "If something went wrong"),
              i18nc("@info a step", "Ctrl+Z takes the last change back. Photos you do not want at all you choose and move to the trash with the Delete key; there you can get them back, too."),
              {},
              {}},
             {i18nc("@title a step", "Only for you"),
              i18nc("@info a step", "If a folder is not to be seen on the TV and in the app, right click it at the left and choose “Only on This Computer”. It is never copied to the player then."),
              u"folders"_s,
              {}},
             {i18nc("@title a step", "With other programs"),
              i18nc("@info a step", "The library is an ordinary folder. You can also sort it with the file manager or another photo program; prmp Photos notices what has changed."),
              {},
              {}},
         }},
        {u"album"_s,
         u"folder-image"_s,
         i18nc("@title a tutorial", "Making an album"),
         i18nc("@info a tutorial", "Your best photos in the order you like, with captions"),
         {
             {i18nc("@title a step", "Choose photos"),
              i18nc("@info a step", "Open a folder or “New”, and choose the photos for the album: draw a frame around them, or click them while you hold down Ctrl. You can add more later."),
              u"photos"_s,
              u"chosen"_s},
             {i18nc("@title a step", "Make the album"),
              i18nc("@info a step", "Drag the photos onto “My albums” at the left, and give the album a name. The photos themselves stay where they are."),
              u"albums"_s,
              u"album"_s},
             {i18nc("@title a step", "Add more"),
              i18nc("@info a step", "Open another folder, choose photos and drag them onto the album at the left. The button “Add to Album” does the same."),
              u"albums"_s,
              u"added"_s},
             {i18nc("@title a step", "Put them in order"),
              i18nc("@info a step", "Click the album at the left. Drag a photo to its new place between the others. The menu “Album” can also sort all of them by date or by name. The Delete key takes a photo out of the album, not out of the library."),
              u"photos"_s,
              u"arranged"_s},
             {i18nc("@title a step", "Turn, crop, write captions"),
              i18nc("@info a step", "Double click a photo of the album. At the top are buttons to turn and to crop it, and below the photo you can write a caption. This is for the album only: the photo in the library stays as it is.<br><br>How to turn or crop the photo itself, for good, is in the tutorial “Turning and cropping photos”."),
              u"photos"_s,
              u"edited"_s},
             {i18nc("@title a step", "Rename or delete it"),
              i18nc("@info a step", "Right click the album at the left. Deleting an album deletes no photos."),
              u"albums"_s,
              {}},
             {i18nc("@title a step", "An album for everyone"),
              i18nc("@info a step",
                    "Your albums can be seen by everyone at home, but only you can change them: here, and in the app on your own phone. For an album with photos of several people, drag photos onto “Albums on the player” instead. Everyone can change those."),
              u"theirs"_s,
              {}},
         }},
        {u"edit"_s,
         u"transform-crop"_s,
         i18nc("@title a tutorial", "Turning and cropping photos"),
         i18nc("@info a tutorial", "For one album only, or for good"),
         {
             {i18nc("@title a step", "Two ways"),
              i18nc("@info a step",
                    "In <b>an album</b>, only that album shows a photo turned or cropped. The photo itself stays as it is, and another album can show it differently.<br><br>In <b>a folder</b>, the photo’s file itself is changed, once and for all: on this computer, on the player and in every album. This is right for a photo that lies on its side."),
              {},
              {}},
             {i18nc("@title a step", "Turn photos for good"),
              i18nc("@info a step",
                    "Open the folder with the photo, or “New”, and choose it. You can also choose several. Press “Turn Left” or “Turn Right” at the top. The first time, the program explains what happens and asks whether you want it.<br><br>Turning loses nothing: turned back, it is the same photo."),
              u"action:photo_turn_right"_s,
              u"changed"_s},
             {i18nc("@title a step", "Crop a photo for good"),
              i18nc("@info a step",
                    "Choose one photo in the folder and press “Crop”. Draw the frame smaller at its corners and edges, and press “Apply”. The photo can also be turned while you do this.<br><br>What is outside the frame is cut off. The file as it was goes to the trash of this computer."),
              u"action:photo_crop"_s,
              u"changed"_s},
             {i18nc("@title a step", "If it was a mistake"),
              i18nc("@info a step",
                    "Ctrl+Z takes the last change back. Later, you find the file as it was in the trash of this computer, and the player keeps it for 30 days in its own."),
              {},
              {}},
             {i18nc("@title a step", "Everywhere the same"),
              i18nc("@info a step",
                    "The player gets the changed photo by itself. Albums that have the photo go with it. If an album had turned it already, it still looks the same there."),
              u"status"_s,
              {}},
             {i18nc("@title a step", "Only one of the two"),
              i18nc("@info a step", "If you want to change photos only in albums, or only in folders, switch the other one off in the settings, in the menu at the top right."),
              u"menu"_s,
              {}},
         }},
        {u"show"_s,
         u"view-presentation"_s,
         i18nc("@title a tutorial", "A slideshow"),
         i18nc("@info a tutorial", "On the TV at home, or on this computer anywhere"),
         {
             {i18nc("@title a step", "Open what you want to show"),
              i18nc("@info a step", "Click an album or a folder at the left. A slideshow of a folder has the photos of the folders in it, too."),
              u"albums"_s,
              u"place"_s},
             {i18nc("@title a step", "On this computer"),
              i18nc("@info a step", "Press “Slideshow Here” or F11. The arrow keys go forward and back, the space bar pauses, and Esc ends it. When you move the pointer, there are buttons for this, too. This works anywhere, also without the player."),
              u"action:slideshow"_s,
              u"slideshow"_s},
             {i18nc("@title a step", "On the TV"),
              i18nc("@info a step", "At home, press “Show on the TV” or F5. The player switches the TV on if needed. If photos are not on the player yet, they are copied first, and the slideshow begins by itself."),
              u"action:show"_s,
              u"tv"_s},
             {i18nc("@title a step", "While it runs"),
              i18nc("@info a step", "At the bottom of this window you can pause the slideshow, go forward and back, mix the photos and close it. The remote control of the TV and the app can do the same."),
              {},
              {}},
             {i18nc("@title a step", "How long each photo is shown"),
              i18nc("@info a step", "That is in the settings, in the menu at the top right, with the fade between photos and the captions. It is the same for every device."),
              u"menu"_s,
              {}},
             {i18nc("@title a step", "With the phone"),
              i18nc("@info a step", "In the prmp app, the tab Photos has all albums and folders that are on the player. It can show them on the TV also while this computer is switched off."),
              {},
              {}},
         }},
    };
}

// ---- the panel ----

namespace
{
void enlarge(QWidget *w, double by, bool bold = false)
{
    QFont f = w->font();
    f.setPointSizeF(f.pointSizeF() * by);
    f.setBold(bold);
    w->setFont(f);
}
}

Tutorials::Tutorials(std::function<bool(const QString &)> holds, QWidget *parent)
    : QWidget(parent)
    , m_holds(std::move(holds))
    , m_all(Tutorial::all())
{
    auto *all = new QVBoxLayout(this);
    auto *top = new QHBoxLayout;
    auto *title = new QLabel(i18nc("@title", "Tutorials"));
    enlarge(title, 1.2);
    top->addWidget(title, 1);
    auto *close = new QToolButton;
    close->setAutoRaise(true);
    close->setIcon(QIcon::fromTheme(u"dialog-close"_s));
    close->setToolTip(i18nc("@info:tooltip", "Close the tutorials; they are in the menu"));
    close->setAccessibleName(i18nc("@action", "Close the tutorials"));
    connect(close, &QToolButton::clicked, this, &Tutorials::closed);
    top->addWidget(close);
    all->addLayout(top);
    m_pages = new QStackedWidget;
    all->addWidget(m_pages, 1);

    const auto scrolled = [this](QWidget *w) {
        auto *s = new QScrollArea;
        s->setWidgetResizable(true);
        s->setFrameShape(QFrame::NoFrame);
        s->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
        s->setWidget(w);
        return s;
    };
    auto *list = new QWidget;
    m_list = new QVBoxLayout(list);
    m_list->setContentsMargins(0, 0, 0, 0);
    m_pages->addWidget(scrolled(list));

    auto *page = new QWidget;
    auto *rows = new QVBoxLayout(page);
    rows->setContentsMargins(0, 0, 0, 0);
    auto *others = new QPushButton(QIcon::fromTheme(u"go-previous"_s), i18nc("@action:button", "All Tutorials"));
    others->setFlat(true);
    connect(others, &QPushButton::clicked, this, &Tutorials::showList);
    rows->addWidget(others, 0, Qt::AlignLeft);
    m_name = new QLabel;
    m_name->setTextFormat(Qt::PlainText);
    m_name->setWordWrap(true);
    rows->addWidget(m_name);
    m_progress = new QProgressBar;
    m_progress->setTextVisible(false);
    m_progress->setFixedHeight(6);
    rows->addWidget(m_progress);
    m_count = new QLabel;
    m_count->setForegroundRole(QPalette::PlaceholderText);
    rows->addWidget(m_count);

    auto *step = new QWidget;
    auto *lines = new QVBoxLayout(step);
    lines->setContentsMargins(0, 8, 0, 0);
    lines->setSpacing(12);
    m_title = new QLabel;
    m_title->setTextFormat(Qt::PlainText);
    m_title->setWordWrap(true);
    enlarge(m_title, 1.15, true);
    lines->addWidget(m_title);
    m_text = new QLabel;
    m_text->setTextFormat(Qt::RichText);
    m_text->setWordWrap(true);
    lines->addWidget(m_text);
    m_point = new QPushButton(QIcon::fromTheme(u"search"_s, QIcon::fromTheme(u"edit-find"_s)), i18nc("@action:button where something is", "Show Me"));
    connect(m_point, &QPushButton::clicked, this, [this] {
        Q_EMIT pointWanted(m_now->steps[m_step].show);
    });
    lines->addWidget(m_point, 0, Qt::AlignLeft);
    m_done = new QWidget;
    auto *done = new QHBoxLayout(m_done);
    done->setContentsMargins(0, 0, 0, 0);
    auto *tick = new QLabel;
    tick->setPixmap(QIcon::fromTheme(u"dialog-ok-apply"_s).pixmap(22, 22));
    done->addWidget(tick);
    done->addWidget(new QLabel(i18nc("@info a step of a tutorial", "You have done this.")), 1);
    lines->addWidget(m_done);
    lines->addStretch();
    rows->addWidget(scrolled(step), 1);

    auto *buttons = new QHBoxLayout;
    m_back = new QPushButton(QIcon::fromTheme(u"go-previous"_s), i18nc("@action:button", "Back"));
    connect(m_back, &QPushButton::clicked, this, [this] {
        showStep(m_step - 1);
    });
    buttons->addWidget(m_back);
    buttons->addStretch();
    m_next = new QPushButton;
    connect(m_next, &QPushButton::clicked, this, [this] {
        if (m_step + 1 < m_now->steps.size()) {
            showStep(m_step + 1);
        } else {
            Settings::setTutorialDone(m_now->id);
            showList();
        }
    });
    buttons->addWidget(m_next);
    rows->addLayout(buttons);
    m_pages->addWidget(page);
    showList();
}

void Tutorials::fillList()
{
    while (auto *i = m_list->takeAt(0)) {
        delete i->widget();
        delete i;
    }
    auto *about = new QLabel(i18nc("@info", "Each goes through one thing step by step, while you do it with your own photos. A finished one has a tick."));
    about->setWordWrap(true);
    about->setForegroundRole(QPalette::PlaceholderText);
    m_list->addWidget(about);
    const auto done = Settings::tutorialsDone();
    for (const auto &t : std::as_const(m_all)) {
        auto *b = new QCommandLinkButton(t.title, t.about);
        b->setIcon(QIcon::fromTheme(done.contains(t.id) ? u"dialog-ok-apply"_s : t.icon));
        b->setIconSize({24, 24});
        connect(b, &QPushButton::clicked, this, [this, id = t.id] {
            // Not while it is being clicked: the list goes.
            QMetaObject::invokeMethod(this, [this, id] {
                begin(id);
            }, Qt::QueuedConnection);
        });
        m_list->addWidget(b);
    }
    m_list->addStretch();
    // Wide enough for the longest title, in every language.
    m_list->activate();
    setMinimumWidth(std::max(260, m_list->minimumSize().width() + style()->pixelMetric(QStyle::PM_ScrollBarExtent) + 4));
}

void Tutorials::showList()
{
    m_now = nullptr;
    fillList();
    m_pages->setCurrentIndex(0);
}

void Tutorials::begin(const QString &id)
{
    const auto it = std::ranges::find(m_all, id, &Tutorial::id);
    if (it == m_all.end()) {
        return;
    }
    m_now = &*it;
    m_name->setText(it->title);
    m_progress->setRange(0, it->steps.size());
    m_pages->setCurrentIndex(1);
    showStep(0);
}

void Tutorials::showStep(int step)
{
    m_step = step;
    const auto &s = m_now->steps[step];
    const int count = m_now->steps.size();
    m_count->setText(i18nc("@info", "Step %1 of %2", step + 1, count));
    m_progress->setValue(step + 1);
    m_title->setText(s.title);
    m_text->setText(s.html);
    m_point->setVisible(!s.show.isEmpty());
    m_done->setVisible(!s.does.isEmpty() && m_holds(s.does));
    m_back->setEnabled(step > 0);
    const bool last = step + 1 == count;
    m_next->setText(last ? i18nc("@action:button end of a tutorial", "Finish") : i18nc("@action:button next step", "Next"));
    m_next->setIcon(QIcon::fromTheme(last ? u"dialog-ok-apply"_s : u"go-next"_s));
    m_next->setFocus();
}

void Tutorials::did(const QString &what)
{
    if (m_now && m_now->steps[m_step].does == what) {
        m_done->show();
    }
}

// ---- the frame ----

Pointer::Pointer(QWidget *window)
    : QWidget(window)
    , m_beat(new QVariantAnimation(this))
{
    setAttribute(Qt::WA_TransparentForMouseEvents);
    setFocusPolicy(Qt::NoFocus);
    hide();
    m_beat->setStartValue(0.0);
    m_beat->setEndValue(1.0);
    m_beat->setDuration(4000);
    connect(m_beat, &QVariantAnimation::valueChanged, this, qOverload<>(&QWidget::update));
    connect(m_beat, &QVariantAnimation::finished, this, &QWidget::hide);
}

void Pointer::point(const QRect &at)
{
    m_beat->stop();
    m_at = at;
    setGeometry(parentWidget()->rect());
    raise();
    show();
    m_beat->start();
}

void Pointer::paintEvent(QPaintEvent *)
{
    const double t = m_beat->currentValue().toDouble();
    // Three times wider and narrow again, and gone at the end.
    const double wide = (1 - std::cos(t * 3 * 2 * std::numbers::pi)) / 2;
    const double out = 2 + 5 * wide;
    QPainter p(this);
    p.setRenderHint(QPainter::Antialiasing);
    p.setOpacity(t > 0.85 ? (1 - t) / 0.15 : 1);
    QColor c = palette().color(QPalette::Highlight);
    p.setPen(QPen(c, 3));
    c.setAlphaF(0.14);
    p.setBrush(c);
    p.drawRoundedRect(QRectF(m_at).adjusted(-out, -out, out, out).intersected(QRectF(rect()).adjusted(2, 2, -2, -2)), 8, 8);
}
