#include "window.h"

#include "cards.h"
#include "copystatus.h"
#include "importdialog.h"
#include "own.h"
#include "phonedialog.h"
#include "photomodel.h"
#include "photopage.h"
#include "photoview.h"
#include "player.h"
#include "settings.h"
#include "showbar.h"
#include "sidebar.h"
#include "thumbs.h"
#include "tutorials.h"

#include <KActionCollection>
#include <KActionMenu>
#include <KConfigGroup>
#include <KHamburgerMenu>
#include <KLocalizedString>
#include <KMessageBox>
#include <KMessageWidget>
#include <KSharedConfig>
#include <KStandardAction>
#include <KToggleAction>

#include <QCollator>
#include <QDragEnterEvent>
#include <QFileDialog>
#include <QInputDialog>
#include <QJsonArray>
#include <QLabel>
#include <QMenu>
#include <QMenuBar>
#include <QMimeData>
#include <QSlider>
#include <QSplitter>
#include <QStackedWidget>
#include <QStatusBar>
#include <QVBoxLayout>

#include <algorithm>
#include <numeric>

using namespace Qt::StringLiterals;

namespace
{
/// The names of files and folders, without the paths.
QString nameOf(const QString &path)
{
    return path.section(u'/', -1);
}

/// The album is not any more as it was.
const Answer Changed = [] {
    Answer a;
    a.status = 412;
    return a;
}();

/// A name in the text of a menu or button, where `&` marks a key.
QString inMenu(QString name)
{
    return name.replace(u'&', "&&"_L1);
}
}

Window::Window(Player *player, Own *own, Cards *cards)
    : m_player(player)
    , m_own(own)
    , m_cards(cards)
    , m_thumbs(new Thumbs(player, own->photos(), this))
    , m_model(new PhotoModel(this))
{
    setAcceptDrops(true);
    auto *split = new QSplitter;
    split->setChildrenCollapsible(false);
    m_sidebar = new Sidebar(player, own, m_thumbs, cards);
    m_sidebar->setMinimumWidth(180);
    split->addWidget(m_sidebar);
    auto *right = new QWidget;
    auto *all = new QVBoxLayout(right);
    all->setContentsMargins(0, 0, 0, 0);
    all->setSpacing(0);
    const auto message = [this, all](KMessageWidget::MessageType type) {
        auto *m = new KMessageWidget;
        m->setPosition(KMessageWidget::Header);
        m->setTextFormat(Qt::PlainText);
        m->setMessageType(type);
        m->setWordWrap(true);
        m->setTextFormat(Qt::PlainText);
        m->hide();
        all->addWidget(m);
        return m;
    };
    m_connection = message(KMessageWidget::Warning);
    m_connection->setCloseButtonVisible(false);
    m_question = message(KMessageWidget::Warning);
    m_question->setCloseButtonVisible(false);
    m_whose = message(KMessageWidget::Information);
    m_whose->setCloseButtonVisible(false);
    m_both = message(KMessageWidget::Information);
    m_message = message(KMessageWidget::Information);
    m_fresh = message(KMessageWidget::Information);
    m_fresh->setCloseButtonVisible(false);
    m_hint = message(KMessageWidget::Warning);
    m_view = new PhotoView(m_model, m_thumbs);
    m_page = new PhotoPage(m_thumbs, nullptr);
    m_pages = new QStackedWidget;
    m_pages->addWidget(m_view);
    m_pages->addWidget(m_page);
    all->addWidget(m_pages, 1);
    auto *bar = new ShowBar(player, nullptr);
    all->addWidget(bar);
    split->addWidget(right);
    m_tutorials = new Tutorials([this](const QString &what) {
        if (what == u"card") {
            return !m_cards->all().isEmpty();
        }
        if (what == u"new") {
            return m_place.kind == Place::New;
        }
        if (what == u"place") {
            return m_place.shows();
        }
        return (what == u"chosen" && !m_view->chosen().isEmpty()) || (what == u"code" && m_phone);
    });
    m_tutorials->hide();
    split->addWidget(m_tutorials);
    split->setStretchFactor(1, 1);
    split->setSizes({260, 900, 300});
    setCentralWidget(split);
    m_pointer = new Pointer(this);
    connect(m_tutorials, &Tutorials::pointWanted, this, &Window::pointAt);
    connect(m_tutorials, &Tutorials::closed, m_tutorials, &QWidget::hide);
    connect(cards, &Cards::changed, this, [this] {
        if (!m_cards->all().isEmpty()) {
            m_tutorials->did(u"card"_s);
        }
    });

    m_status = new QLabel;
    statusBar()->addWidget(m_status, 1);
    m_zoom = new QSlider(Qt::Horizontal);
    m_zoom->setRange(PhotoView::Least, PhotoView::Most);
    m_zoom->setPageStep(40);
    m_zoom->setFixedWidth(150);
    m_zoom->setToolTip(i18nc("@info:tooltip", "Size of the pictures"));
    m_zoom->setAccessibleName(m_zoom->toolTip());
    auto *copy = new CopyStatus(own, player);
    m_copyStatus = copy;
    connect(copy, &CopyStatus::explanationWanted, this, &Window::explain);
    connect(copy, &CopyStatus::pairWanted, this, &Window::pair);
    statusBar()->addPermanentWidget(copy);
    statusBar()->addPermanentWidget(m_zoom);
    connect(m_zoom, &QSlider::valueChanged, this, [this](int size) {
        m_view->setTileSize(size);
        Settings::setTileSize(size);
    });
    m_zoom->setValue(Settings::tileSize());
    m_view->setTileSize(m_zoom->value());

    makeActions();

    m_messageOver.setSingleShot(true);
    m_messageOver.setInterval(12'000);
    connect(&m_messageOver, &QTimer::timeout, m_message, &KMessageWidget::animatedHide);
    m_reloadSoon.setSingleShot(true);
    m_reloadSoon.setInterval(80);
    connect(&m_reloadSoon, &QTimer::timeout, this, [this] {
        // A change under way does so at its end.
        if (!m_changing) {
            reload();
        }
    });

    for (auto *p : {player, own->photos()}) {
        const auto side = p->side();
        connect(p, &Player::stateChanged, this, &Window::updateConnection);
        connect(p, &Player::libraryChanged, this, [this, side] {
            if (m_place.side == side) {
                m_reloadSoon.start();
            }
        });
        connect(p, &Player::albumChanged, this, [this, side](const QString &id) {
            if (m_place.side == side && (m_place.kind == Place::Loose || m_place.kind == Place::New || (m_place.kind == Place::AnAlbum && (id.isEmpty() || id == m_place.id)))) {
                m_reloadSoon.start();
            }
        });
        connect(p, &Player::albumsChanged, this, [this] {
            updateActions();
            updateNotices();
            updateStatus();
            updateBoth();
        });
        connect(p, &Player::overviewChanged, this, [this] {
            updateConnection();
            updateStatus();
        });
        connect(p, &Player::scanning, this, [this](int seen) {
            if (seen >= 0) {
                statusBar()->showMessage(i18np("Reading the photo library (%1 file)", "Reading the photo library (%1 files)", seen));
            } else {
                statusBar()->clearMessage();
            }
        });
    }
    connect(player, &Player::showChanged, this, &Window::updateOnTv);
    connect(own, &Own::changed, this, &Window::begin);
    connect(own, &Own::copyChanged, this, [this] {
        updateQuestion();
        updateSenders();
        updateBoth();
    });
    connect(player, &Player::sendersChanged, this, &Window::updateSenders);
    connect(own, &Own::failed, this, [this](const QString &why) {
        say(why);
        // Without it, there still is the player.
        m_alone = true;
        begin();
    });
    connect(bar, &ShowBar::failed, this, [this](const QString &why) {
        say(why);
    });

    connect(m_sidebar, &Sidebar::chosen, this, [this](const Place &p) {
        open(p);
    });
    connect(m_sidebar, &Sidebar::cardChosen, this, &Window::openCard);
    connect(m_sidebar, &Sidebar::cardMenuWanted, this, &Window::cardMenu);
    connect(m_sidebar, &Sidebar::menuWanted, this, &Window::placeMenu);
    connect(m_sidebar, &Sidebar::setUpWanted, this, &Window::setUp);
    connect(m_sidebar, &Sidebar::phoneWanted, this, &Window::fromPhone);
    connect(m_sidebar, &Sidebar::dropped, this, &Window::dropOn);

    connect(m_view, &PhotoView::chosenChanged, this, [this] {
        if (const int chosen = m_view->chosen().size(); chosen > 0) {
            m_tutorials->did(u"chosen"_s);
            if (chosen > 1) {
                m_tutorials->did(u"several"_s);
            }
        }
        updateActions();
        updateStatus();
    });
    connect(m_view, &PhotoView::zoomed, this, [this](int step) {
        m_zoom->setValue(m_zoom->value() + 24 * step);
    });
    // Whatever a click does in the desktop's settings: to choose photos, one
    // click must not open them.
    connect(m_view, &QAbstractItemView::doubleClicked, m_open, &QAction::trigger);
    connect(m_view, &QWidget::customContextMenuRequested, this, [this](const QPoint &at) {
        QMenu menu;
        if (m_view->indexAt(at).isValid()) {
            menu.addAction(m_open);
            menu.addAction(m_showFrom);
            menu.addAction(m_slideshow);
            menu.addAction(m_folderOf);
            menu.addAction(m_inFiles);
            menu.addSeparator();
            menu.addAction(m_copyOut);
            menu.addAction(m_addTo);
            if (editable()) {
                menu.addAction(m_left);
                menu.addAction(m_right);
                menu.addAction(m_crop);
                menu.addAction(m_caption);
                menu.addSeparator();
                menu.addAction(m_remove);
            } else if (ownFiles()) {
                menu.addAction(m_left);
                menu.addAction(m_right);
                menu.addAction(m_crop);
                menu.addAction(m_caption);
                menu.addSeparator();
                menu.addAction(m_remove);
            }
        } else {
            menu.addAction(m_show);
            menu.addAction(m_showShuffled);
            menu.addAction(m_slideshow);
            menu.addSeparator();
            if (editable()) {
                menu.addAction(m_byDate);
                menu.addAction(m_byName);
                menu.addSeparator();
            } else if (ownFiles() && m_place.kind == Place::AFolder) {
                menu.addAction(m_newFolder);
                menu.addAction(m_inFiles);
                menu.addSeparator();
            }
            menu.addAction(actionCollection()->action(KStandardAction::name(KStandardAction::SelectAll)));
        }
        menu.exec(m_view->viewport()->mapToGlobal(at));
    });
    connect(m_model, &PhotoModel::moved, this, &Window::move);
    connect(m_model, &PhotoModel::dropped, this, [this](const QStringList &files, int to) {
        addTo(m_place, files, {}, to);
    });
    connect(m_model, &PhotoModel::movedInto, this, &Window::moveInto);

    connect(m_page, &PhotoPage::left, this, &Window::leavePhoto);
    connect(m_page, &PhotoPage::stepped, this, [this](int by) {
        const int n = m_photo + by;
        if (n >= 0 && n < m_model->photos().size()) {
            showPhoto(n);
        }
    });
    connect(m_page, &PhotoPage::croppingChanged, this, &Window::updateActions);
    connect(m_page, &PhotoPage::viewChanged, this, [this](int rotate, const Crop &crop) {
        if (ownFiles()) {
            change([this, file = m_photoFile, rotate, crop](const Then &done) {
                changeFiles({file}, rotate, crop, done);
            });
            return;
        }
        const auto e = entries({m_photo});
        change([this, e, rotate, crop](const Then &done) {
            const auto at = places(e);
            edit(at.value(0, -1), {{u"rotate"_s, rotate}, {u"crop"_s, crop.numbers()}}, done);
        });
    });
    connect(m_page, &PhotoPage::captionChanged, this, [this](const QString &caption) {
        const auto e = entries({m_photo});
        change([this, e, caption](const Then &done) {
            const auto at = places(e);
            edit(at.value(0, -1), {{u"caption"_s, caption}}, done);
        });
    });

    setupGUI(QSize(1180, 780), ToolBar | Keys | StatusBar | Save | Create, u"prmp-photosui.rc"_s);
    // As in KDE's newer programs: everything is in the menu of the toolbar.
    if (!autoSaveConfigGroup().hasKey("MenuBar")) {
        menuBar()->hide();
    }
    // In place of a handbook, which there is not: KDE would look for one.
    if (auto *help = actionCollection()->action(KStandardAction::name(KStandardAction::HelpContents))) {
        disconnect(help, &QAction::triggered, nullptr, nullptr);
        connect(help, &QAction::triggered, this, &Window::explain);
        help->setText(i18nc("@action", "How prmp Photos Works"));
        help->setIcon(QIcon::fromTheme(u"help-about"_s));
    }
    updateConnection();
    updateActions();
}

void Window::begin()
{
    if (!m_own->known() && !m_alone) {
        return;
    }
    if (!std::exchange(m_begun, true) || (m_place.own() && !m_own->isSetUp())) {
        open(home());
        if (m_own->known() && !m_own->isSetUp() && !Settings::introduced()) {
            QMetaObject::invokeMethod(this, &Window::setUp, Qt::QueuedConnection);
            return;
        }
        if (m_own->isSetUp() && !Settings::tutorialsOffered()) {
            // Once, by themselves.
            teach();
        }
        copyFrom(std::exchange(m_toCopy, {}));
    }
    updateConnection();
    updateQuestion();
    updateStatus();
}

// ---- actions ----

void Window::makeActions()
{
    auto *all = actionCollection();
    const auto add = [this, all](const QString &name, const QString &icon, const QString &text, const QList<QKeySequence> &keys, auto &&does) {
        auto *a = all->addAction(name, this, std::forward<decltype(does)>(does));
        a->setIcon(QIcon::fromTheme(icon));
        a->setText(text);
        if (!keys.isEmpty()) {
            all->setDefaultShortcuts(a, keys);
        }
        return a;
    };
    m_new = add(u"album_new"_s, u"folder-image"_s, i18nc("@action", "New Album…"), {Qt::CTRL | Qt::Key_N}, [this] {
        newAlbum(m_place.side, onPhoto() || m_place.kind != Place::AnAlbum ? m_model->files(meant()) : QStringList());
    });
    m_copy = add(u"copy_from"_s, u"document-import"_s, i18nc("@action", "Copy Photos from a Folder…"), {Qt::CTRL | Qt::Key_I}, [this] {
        const auto dir = QFileDialog::getExistingDirectory(this, i18nc("@title:window", "Copy photos from"));
        if (!dir.isEmpty()) {
            copyFrom({dir});
        }
    });
    m_fromPhone = add(u"from_phone"_s, u"smartphone"_s, i18nc("@action", "Photos from a Phone…"), {Qt::CTRL | Qt::SHIFT | Qt::Key_I}, [this] {
        fromPhone();
    });
    add(u"tutorials"_s, u"help-hint"_s, i18nc("@action", "Tutorials"), {}, [this] {
        teach();
    });
    m_open = add(u"photo_open"_s, u"document-preview"_s, i18nc("@action", "Open"), {Qt::Key_Return, Qt::Key_Enter}, [this] {
        const auto i = m_view->currentIndex();
        if (const auto *f = m_model->folder(i)) {
            open({Place::AFolder, f->path, m_place.side});
        } else if (const int n = m_model->photoAt(i); n >= 0) {
            showPhoto(n);
        }
    });
    m_back = add(u"photo_leave"_s, u"go-previous"_s, i18nc("@action", "Back to the Overview"), {Qt::Key_Escape}, [this] {
        if (m_page->cropping()) {
            m_page->setCropping(false);
        } else {
            leavePhoto();
        }
    });
    m_left = add(u"photo_turn_left"_s, u"object-rotate-left"_s, i18nc("@action", "Turn Left"), {Qt::CTRL | Qt::Key_L}, [this] {
        turn(false);
    });
    m_right = add(u"photo_turn_right"_s, u"object-rotate-right"_s, i18nc("@action", "Turn Right"), {Qt::CTRL | Qt::Key_R}, [this] {
        turn(true);
    });
    m_crop = add(u"photo_crop"_s, u"transform-crop"_s, i18nc("@action", "Crop"), {Qt::SHIFT | Qt::Key_C}, [this](bool on) {
        if (on && !mayChangeFiles()) {
            updateActions();
            return;
        }
        if (!onPhoto()) {
            const auto chosen = m_view->chosen();
            if (chosen.isEmpty()) {
                return;
            }
            showPhoto(chosen.first());
        }
        m_page->setCropping(on);
    });
    m_crop->setCheckable(true);
    m_caption = add(u"photo_caption"_s, u"edit-rename"_s, i18nc("@action", "Caption"), {Qt::Key_F2}, [this] {
        const auto chosen = meant();
        if (ownFiles()) {
            if (const auto folders = chosenFolders(); folders.size() == 1 && chosen.isEmpty()) {
                renameFolder(folders.first());
            } else {
                renameFiles(m_model->files(chosen));
            }
            return;
        }
        if (!onPhoto() && !chosen.isEmpty()) {
            showPhoto(chosen.first());
        }
        m_page->editCaption();
    });
    m_remove = add(u"photo_remove"_s, u"list-remove"_s, i18nc("@action", "Remove from the Album"), {Qt::Key_Delete}, [this] {
        if (ownFiles()) {
            trash(m_model->files(meant()), chosenFolders());
        } else {
            removeChosen();
        }
    });
    m_folderOf = add(u"photo_folder"_s, u"document-open-folder"_s, i18nc("@action", "Open Its Folder"), {}, [this] {
        if (const auto chosen = meant(); !chosen.isEmpty()) {
            const auto p = m_model->photos()[chosen.first()];
            open({Place::AFolder, p.folder(), m_place.side}, p.file);
        }
    });
    m_newFolder = add(u"folder_new"_s, u"folder-new"_s, i18nc("@action", "New Folder…"), {Qt::CTRL | Qt::SHIFT | Qt::Key_N}, [this] {
        newFolder(m_place.kind == Place::AFolder ? m_place.id : QString());
    });
    m_inFiles = add(u"in_file_manager"_s, u"system-file-manager"_s, i18nc("@action", "Show in the File Manager"), {}, [this] {
        showInFiles(m_model->files(meant()) + chosenFolders());
    });
    m_addTo = new KActionMenu(QIcon::fromTheme(u"list-add"_s), i18nc("@action", "Add to Album"), this);
    m_addTo->setPopupMode(QToolButton::InstantPopup);
    all->addAction(u"photo_add_to"_s, m_addTo);
    connect(m_addTo->menu(), &QMenu::aboutToShow, this, [this] {
        auto *menu = m_addTo->menu();
        menu->clear();
        menu->addAction(QIcon::fromTheme(u"folder-image"_s), i18nc("@action", "New Album…"), this, [this] {
            newAlbum(m_place.side, m_model->files(meant()));
        });
        // One's own; and those on the player that are everybody's.
        for (const auto side : {Side::Own, Side::Player}) {
            if (side == Side::Own && !m_place.own()) {
                continue;
            }
            bool first = true;
            for (const auto &a : of(side)->albums()) {
                const Place to{Place::AnAlbum, a.id, side};
                if (!a.library.isEmpty() || m_place == to) {
                    continue;
                }
                if (std::exchange(first, false)) {
                    if (side == Side::Player && m_place.own()) {
                        menu->addSection(i18nc("@title:menu albums", "On the player, for everyone"));
                    } else {
                        menu->addSeparator();
                    }
                }
                menu->addAction(inMenu(a.title), this, [this, to] {
                    dropOn(to, m_place.side, m_model->files(meant()), {});
                });
            }
        }
    });
    m_rename = add(u"album_rename"_s, u"edit-rename"_s, i18nc("@action", "Rename Album…"), {}, [this] {
        renameAlbum(m_place);
    });
    m_delete = add(u"album_delete"_s, u"edit-delete"_s, i18nc("@action", "Delete Album…"), {}, [this] {
        deleteAlbum(m_place);
    });
    m_byDate = add(u"album_by_date"_s, u"view-sort-ascending"_s, i18nc("@action", "Sort by Date Taken"), {}, [this] {
        sortBy(true);
    });
    m_byName = add(u"album_by_name"_s, u"view-sort-ascending"_s, i18nc("@action", "Sort by Name"), {}, [this] {
        sortBy(false);
    });
    m_show = add(u"show"_s, u"video-television"_s, i18nc("@action", "Show on the TV"), {Qt::Key_F5}, [this] {
        showOnTv(wish(m_place, onPhoto() ? m_photo : 0));
    });
    m_show->setPriority(QAction::HighPriority);
    m_showShuffled = add(u"show_shuffled"_s, u"media-playlist-shuffle"_s, i18nc("@action", "Show on the TV in Random Order"), {}, [this] {
        showOnTv(wish(m_place, 0, true));
    });
    m_showFrom = add(u"show_here"_s, u"video-television"_s, i18nc("@action", "Show on the TV from Here On"), {Qt::SHIFT | Qt::Key_F5}, [this] {
        if (const auto chosen = meant(); !chosen.isEmpty()) {
            showOnTv(wish(m_place, chosen.first()));
        }
    });
    m_slideshow = add(u"slideshow"_s, u"view-presentation"_s, i18nc("@action", "Slideshow on This Computer"), {Qt::Key_F11}, [this] {
        const auto chosen = meant();
        showHere(m_place, chosen.isEmpty() ? QString() : m_model->photos()[chosen.first()].file);
    });
    m_rescan = add(u"rescan"_s, u"view-refresh"_s, i18nc("@action", "Look for New Photos"), {}, [this] {
        rescan(m_place.side);
    });

    // In the toolbar: shorter, or only the picture.
    m_back->setIconText(i18nc("@action:intoolbar to the overview", "Back"));
    m_slideshow->setIconText(i18nc("@action:intoolbar on this computer", "Slideshow Here"));
    m_copy->setIconText(i18nc("@action:intoolbar photos of a memory card or folder", "Copy Photos"));
    for (auto *a : {m_remove, m_left, m_right, m_crop}) {
        a->setPriority(QAction::LowPriority);
    }

    KStandardAction::quit(this, &QWidget::close, all);
    KStandardAction::preferences(this, &Window::settings, all);
    m_undo = KStandardAction::undo(this, &Window::undo, all);
    m_copyOut = KStandardAction::copy(this, &Window::copyOut, all);
    KStandardAction::selectAll(this, [this] {
        if (!onPhoto()) {
            m_view->selectAll();
        }
    }, all);
    KStandardAction::deselect(this, [this] {
        m_view->clearSelection();
    }, all);
    KStandardAction::zoomIn(this, [this] {
        m_zoom->setValue(m_zoom->value() + 24);
    }, all);
    KStandardAction::zoomOut(this, [this] {
        m_zoom->setValue(m_zoom->value() - 24);
    }, all);
    auto *bar = KStandardAction::showMenubar(this, [this](bool on) {
        menuBar()->setVisible(on);
    }, all);
    auto *burger = KStandardAction::hamburgerMenu(nullptr, nullptr, all);
    burger->setMenuBar(menuBar());
    burger->setShowMenuBarAction(bar);
}

void Window::updateActions()
{
    const auto chosen = meant();
    const auto folders = chosenFolders();
    const bool some = !chosen.isEmpty();
    const bool ready = of(m_place)->state() == Player::Ready;
    const bool album = ready && editable();
    const bool files = ready && ownFiles();
    const bool cropping = onPhoto() && m_page->cropping();
    const bool there = some && m_model->photos()[chosen.first()].state != Photo::Missing;
    m_new->setEnabled(ready);
    m_open->setEnabled(!onPhoto() && m_view->currentIndex().isValid() && m_view->selectionModel()->hasSelection());
    m_back->setEnabled(onPhoto());
    m_addTo->setEnabled(ready && some && !cropping && !m_model->files(chosen).isEmpty());
    const bool edits = ready && canEdit();
    m_left->setEnabled(edits && some);
    m_right->setEnabled(edits && some);
    m_crop->setEnabled(edits && chosen.size() == 1 && there);
    for (auto *a : {m_left, m_right, m_crop}) {
        // (Empty: its name.)
        a->setToolTip(canEdit() || !(album || ownFiles()) ? QString() : i18nc("@info:tooltip", "%1: switched off in the settings, under “Turning and Cropping”", KLocalizedString::removeAcceleratorMarker(a->text())));
    }
    m_crop->setChecked(cropping);
    // The keys are those one knows for files, and for an album's photos.
    m_caption->setText(files ? i18nc("@action files", "Rename…") : i18nc("@action", "Caption"));
    m_caption->setEnabled(files ? some || folders.size() == 1 : album && chosen.size() == 1 && !cropping);
    m_remove->setText(files ? i18nc("@action files", "Move to Trash…") : i18nc("@action", "Remove from the Album"));
    m_remove->setIcon(QIcon::fromTheme(files ? u"user-trash"_s : u"list-remove"_s));
    m_remove->setEnabled(files ? some || !folders.isEmpty() : album && some && !cropping);
    m_undo->setEnabled(ready && !cropping && !m_changing && !m_undos.isEmpty());
    m_copyOut->setEnabled(ready && !cropping && (some || (files && !folders.isEmpty())));
    m_folderOf->setEnabled(there && chosen.size() == 1 && m_place.kind != Place::AFolder);
    m_folderOf->setVisible(m_place.kind != Place::AFolder);
    m_fromPhone->setVisible(m_own->isSetUp());
    m_newFolder->setVisible(m_own->isSetUp());
    m_newFolder->setEnabled(files);
    m_inFiles->setVisible(m_own->isSetUp());
    m_inFiles->setEnabled(ready && m_place.own());
    m_rename->setEnabled(album);
    m_delete->setEnabled(album);
    m_byDate->setEnabled(album && m_model->photos().size() > 1);
    m_byName->setEnabled(m_byDate->isEnabled());
    const bool any = ready && m_model->rowCount() > 0;
    // Of the own library also while the player is away: it is said then what
    // can be done instead.
    const bool shows = any && m_place.shows() && m_player->pairing().valid();
    m_show->setEnabled(shows);
    m_showShuffled->setEnabled(shows);
    // The TV shows the photos of a folder's folders, too; from where on,
    // only an album says plainly.
    m_showFrom->setEnabled(shows && some && m_place.kind == Place::AnAlbum);
    m_showFrom->setVisible(m_place.kind == Place::AnAlbum);
    m_slideshow->setEnabled(any && !cropping);
    m_rescan->setEnabled(ready);
    if (auto *a = actionCollection()->action(KStandardAction::name(KStandardAction::Preferences))) {
        a->setEnabled(true);
    }
}

// ---- messages ----

void Window::say(const QString &text, bool good)
{
    for (auto *a : m_message->actions()) {
        m_message->removeAction(a);
    }
    m_message->setMessageType(good ? KMessageWidget::Information : KMessageWidget::Error);
    m_message->setText(text);
    m_message->animatedShow();
    // What went wrong stays until it was read.
    if (good) {
        m_messageOver.start();
    } else {
        m_messageOver.stop();
    }
}

void Window::check(const Answer &a)
{
    if (!a.ok()) {
        say(a.text());
    }
}

void Window::updateConnection()
{
    for (auto *a : m_connection->actions()) {
        m_connection->removeAction(a);
    }
    QString text;
    bool pairing = false;
    bool settingUp = false;
    if (m_place.own()) {
        if (m_own->isSetUp() && !m_own->isThere()) {
            text = i18nc("@info %1: a folder", "The folder of your library, %1, is not there. If it is on a disk of its own: is that plugged in? The library comes back by itself as soon as the folder is there.", m_own->path());
            settingUp = true;
        }
    } else if (!m_begun) {
        // It is not known yet what there is.
    } else {
        switch (m_player->state()) {
        case Player::Unpaired:
            text = m_own->isSetUp() ? QString() : i18nc("@info", "There are no photos to see yet. Set up your own library on this computer, or pair with a player to see those it has.");
            settingUp = true;
            pairing = true;
            break;
        case Player::Rejected:
            text = i18nc("@info", "This computer is not paired with the player any more.");
            pairing = true;
            break;
        case Player::Replaced:
            text = i18nc("@info", "Another player answers at this address. Pair again if it was set up anew.");
            pairing = true;
            break;
        case Player::Away:
            text = i18nc("@info", "The player does not answer. The program tries again by itself.");
            break;
        case Player::Ready:
            if (!m_player->has(u"photos"_s)) {
                text = i18nc("@info", "The player has no photo library. It is switched on in the player’s configuration, in the section [photos].");
            }
            break;
        case Player::Connecting:
            break;
        }
    }
    const auto offer = [this](const QString &icon, const QString &text, void (Window::*does)()) {
        auto *a = new QAction(QIcon::fromTheme(icon), text, m_connection);
        connect(a, &QAction::triggered, this, does);
        m_connection->addAction(a);
    };
    if (settingUp && !m_own->isSetUp()) {
        offer(u"folder-pictures"_s, i18nc("@action:button", "Set Up Your Library…"), &Window::setUp);
    } else if (settingUp && m_place.own()) {
        offer(u"document-open-folder"_s, i18nc("@action:button", "It Is Elsewhere Now…"), &Window::setUp);
    }
    if (pairing) {
        offer(u"network-connect"_s, i18nc("@action:button", "Pair…"), &Window::pair);
    }
    if (text.isEmpty()) {
        m_connection->animatedHide();
    } else {
        m_connection->setText(text);
        m_connection->animatedShow();
    }
    updateActions();
}

void Window::updateNotices()
{
    const auto *a = m_place.kind == Place::AnAlbum && !onPhoto() ? of(m_place)->album(m_place.id) : nullptr;
    for (auto *old : m_fresh->actions()) {
        m_fresh->removeAction(old);
        old->deleteLater();
    }
    if (a && a->fresh > 0 && a->folder && editable()) {
        const auto folder = a->folder->isEmpty() ? i18nc("@item", "Photo library") : nameOf(*a->folder);
        m_fresh->setText(i18np("%1 new photo in “%2”", "%1 new photos in “%2”", a->fresh, folder));
        const auto answer = [this](const QString &icon, const QString &text, std::function<void(const Then &)> does) {
            auto *act = new QAction(QIcon::fromTheme(icon), text, m_fresh);
            connect(act, &QAction::triggered, this, [this, does] {
                change(does);
            });
            m_fresh->addAction(act);
        };
        answer(u"list-add"_s, i18nc("@action:button new photos", "Add"), [this](const Then &done) {
            of(m_place)->post(Player::albumPath(m_place.id, u"/photos"_s), {{u"new"_s, true}}, this, done);
        });
        answer(u"dialog-cancel"_s, i18nc("@action:button new photos", "Not Wanted"), [this](const Then &done) {
            of(m_place)->put(Player::albumPath(m_place.id), {{u"skip_new"_s, true}}, this, done);
        });
        m_fresh->animatedShow();
    } else {
        m_fresh->animatedHide();
    }

    QStringList hints;
    if (a && a->missing > 0) {
        hints.append(i18np("%1 photo is not in the library any more. The slideshow skips it.", "%1 photos are not in the library any more. The slideshow skips them.", a->missing));
    }
    if (a && a->changed > 0) {
        hints.append(i18np("%1 photo has another size than when it was turned or cropped here. It is shown as it is until you edit it again.",
                           "%1 photos have another size than when they were turned or cropped here. They are shown as they are until you edit them again.",
                           a->changed));
    }
    const auto text = hints.join(u'\n');
    if (text.isEmpty()) {
        m_hint->hide();
        m_hint->setText({});
    } else if (text != m_hint->text()) {
        // Closed, it stays so until there is something else.
        m_hint->setText(text);
        m_hint->animatedShow();
    }
}

void Window::updateStatus()
{
    const int photos = m_model->photos().size();
    const int chosen = m_view->chosen().size();
    QStringList text;
    if (onPhoto()) {
        text.append(m_photoFile);
    } else if (m_place.kind != Place::None && of(m_place)->state() != Player::Unpaired) {
        const int folders = m_model->rowCount() - photos;
        if (folders > 0) {
            text.append(i18np("%1 folder", "%1 folders", folders));
        }
        if (photos > 0 || folders == 0) {
            text.append(i18np("%1 photo", "%1 photos", photos));
        }
        if (chosen > 0) {
            text.append(i18ncp("photos", "%1 chosen", "%1 chosen", chosen));
        }
    }
    m_status->setText(text.join(u", "_s));
    const auto title = titleOf(m_place);
    setCaption(title);
}

// ---- what is shown ----

void Window::open(const Place &place, const QString &photo)
{
    m_wantedPhoto = photo;
    if (onPhoto()) {
        leavePhoto();
    }
    if (place != m_place) {
        m_place = place;
        m_changes.clear();
        m_hint->hide();
        m_hint->setText({});
        m_view->setEmptyText({});
        m_model->set(place, {}, {});
        m_sidebar->show(place);
    }
    if (place.kind == Place::New) {
        m_tutorials->did(u"new"_s);
    } else if (place.shows()) {
        m_tutorials->did(u"place"_s);
    }
    updateNotices();
    updateActions();
    updateStatus();
    reload();
}

void Window::reload(const std::function<void()> &then)
{
    m_reloadSoon.stop();
    const auto over = [then] {
        if (then) {
            then();
        }
    };
    if (of(m_place)->state() == Player::Unpaired || m_place.kind == Place::None) {
        over();
        return;
    }
    const int asked = ++m_asked;
    const auto came = [this, asked, over, place = m_place](const Answer &a) {
        if (asked != m_asked) {
            over();
            return;
        }
        // (A folder without photos is not known to the service.)
        const bool empty = a.status == 404 && place.own() && place.kind == Place::AFolder && m_own->hasFolder(place.id);
        if (!a.ok() && !empty) {
            if (a.status == 404 && a.error == u"not_found"_s && (place.kind == Place::AnAlbum || !place.id.isEmpty())) {
                // It is gone, or has another name.
                open({Place::AFolder, {}, place.side});
            } else if (m_model->rowCount() == 0 && of(place)->state() == Player::Ready) {
                m_view->setEmptyText(i18nc("@info", "This could not be loaded"), a.text());
            }
            over();
            return;
        }
        const auto known = a.json[u"folders"].toArray();
        const auto folders = place.own() && place.kind == Place::AFolder ? m_own->foldersIn(place.id, known) : Folder::all(known, place.side);
        if (place.kind == Place::AnAlbum) {
            m_view->setEmptyText(i18nc("@info", "No photos in this album yet"), i18nc("@info", "Open a folder, choose photos and drag them onto the album at the left."));
        } else if (place.kind == Place::Loose) {
            m_view->setEmptyText(i18nc("@info", "Every photo is in an album"));
        } else if (place.kind == Place::New) {
            m_view->setEmptyText(i18nc("@info", "Nothing new in the last 30 days"), i18nc("@info", "Photos you copy from a card or a drive are here first, and those from phones. They also are in a folder of the library, as always."));
        } else if (place.own() && place.id.isEmpty()) {
            m_view->setEmptyText(i18nc("@info", "Your library has no photos yet"),
                                 i18nc("@info", "Put a memory card into this computer, or connect a camera or drive, and choose it at the left. Photos that are on this computer already you can drag here from the file manager."));
        } else if (place.own()) {
            m_view->setEmptyText(i18nc("@info", "This folder is empty"), i18nc("@info", "Drag photos from another folder onto this one at the left, and they move here."));
        } else {
            m_view->setEmptyText(i18nc("@info", "No photos here"), place.id.isEmpty() ? i18nc("@info", "The player shows the photos in the folder set in its configuration.") : QString());
        }
        m_model->set(place, folders, photosOf(a.json[u"photos"], place.side), place.kind == Place::AnAlbum ? a.json[u"album"][u"version"].toInteger() : -1);
        if (onPhoto()) {
            // The same photo, wherever it is now; else the one in its place.
            const auto &photos = m_model->photos();
            const auto same = std::ranges::find(photos, m_photoFile, &Photo::file);
            if (photos.isEmpty()) {
                leavePhoto();
            } else if (m_photo < photos.size() && photos[m_photo].file == m_photoFile) {
                showPhoto(m_photo);
            } else {
                showPhoto(same != photos.end() ? int(same - photos.begin()) : std::min<int>(m_photo, photos.size() - 1));
            }
        }
        if (!m_wantedPhoto.isEmpty()) {
            const auto &photos = m_model->photos();
            const auto it = std::ranges::find(photos, m_wantedPhoto, &Photo::file);
            m_wantedPhoto.clear();
            if (it != photos.end()) {
                const auto i = m_model->indexOf(it - photos.begin());
                m_view->setCurrentIndex(i);
                m_view->scrollTo(i, QAbstractItemView::PositionAtCenter);
            }
        }
        updateOnTv();
        updateActions();
        updateStatus();
        over();
    };
    auto *from = of(m_place);
    switch (m_place.kind) {
    case Place::AnAlbum:
        from->get(Player::albumPath(m_place.id), {}, this, came);
        break;
    case Place::New:
        from->get(u"/photos/new"_s, {}, this, came);
        break;
    case Place::Loose:
        from->get(u"/photos/loose"_s, {{u"limit"_s, u"5000"_s}}, this, came);
        break;
    default:
        from->get(u"/photos/folder"_s, {{u"folder"_s, m_place.id}}, this, came);
        break;
    }
}

bool Window::onPhoto() const
{
    return m_pages->currentWidget() == m_page;
}

void Window::showPhoto(int photo)
{
    const auto &photos = m_model->photos();
    if (photo < 0 || photo >= photos.size()) {
        return;
    }
    if (onPhoto() && photo != m_photo) {
        m_page->saveCaption();
    }
    m_tutorials->did(u"photo"_s);
    m_photo = photo;
    m_photoFile = photos[photo].file;
    m_page->show(photos[photo], photo, photos.size(), editable() ? Changes::InAlbum : ownFiles() ? Changes::InFile : Changes::None);
    m_pages->setCurrentWidget(m_page);
    // The next ones are there when they are wanted.
    const int size = qRound(std::max(m_page->width(), m_page->height()) * devicePixelRatioF());
    for (const int n : {photo + 1, photo - 1}) {
        if (n >= 0 && n < photos.size()) {
            m_thumbs->get(photos[n], size);
        }
    }
    updateNotices();
    updateActions();
    updateStatus();
}

void Window::leavePhoto()
{
    if (!onPhoto()) {
        return;
    }
    m_page->saveCaption();
    m_page->setCropping(false);
    m_pages->setCurrentWidget(m_view);
    const auto i = m_model->indexOf(m_photo);
    if (i.isValid()) {
        m_view->setCurrentIndex(i);
        m_view->scrollTo(i);
    }
    m_view->setFocus();
    updateNotices();
    updateActions();
    updateStatus();
}

void Window::updateOnTv()
{
    const auto &s = m_player->show();
    int at = -1;
    // What the player calls the album or a photo.
    const auto there = [this](const QString &name, const QString &before) {
        return m_place.own() ? before + name : name;
    };
    if (s && m_place.kind == Place::AnAlbum && s->album == there(m_place.id, m_own->name() + u':')) {
        at = s->index;
    } else if (s && s->photo && s->folder && m_place.kind == Place::AFolder) {
        const auto &photos = m_model->photos();
        const auto it = std::ranges::find_if(photos, [&](const Photo &p) {
            return there(p.file, m_own->copy().folder + u'/') == s->photo->file;
        });
        at = it == photos.end() ? -1 : int(it - photos.begin());
    }
    m_model->setOnTv(at);
}

QList<int> Window::meant() const
{
    if (!onPhoto()) {
        return m_view->chosen();
    }
    return m_photo >= 0 && m_photo < m_model->photos().size() ? QList<int>{m_photo} : QList<int>{};
}

QList<Window::Entry> Window::entries(const QList<int> &photos) const
{
    const auto &all = m_model->photos();
    QList<Entry> out;
    for (const int n : photos) {
        if (n >= 0 && n < all.size()) {
            const int before = std::count_if(all.begin(), all.begin() + n, [&](const Photo &p) {
                return p.file == all[n].file;
            });
            out.append({all[n].file, before});
        }
    }
    return out;
}

QList<int> Window::places(const QList<Entry> &entries) const
{
    QHash<QString, int> seen;
    const auto &all = m_model->photos();
    QList<int> out;
    for (int n = 0; n < all.size(); ++n) {
        if (entries.contains(Entry{all[n].file, seen[all[n].file]++})) {
            out.append(n);
        }
    }
    return out;
}

// ---- changing the album shown ----

void Window::change(const Does &does, bool more)
{
    m_changes.enqueue({does, more});
    nextChange();
}

void Window::nextChange()
{
    if (m_changing || m_changes.isEmpty()) {
        updateActions();
        return;
    }
    m_changing = true;
    const auto [does, more] = m_changes.dequeue();
    if (!more) {
        m_undos.clear();
        if (m_message->actions().contains(m_undo)) {
            m_message->animatedHide();
        }
    }
    updateActions();
    does([this](const Answer &a) {
        check(a);
        if (!a.ok()) {
            // What was to come after it may make no sense any more.
            m_changes.clear();
        }
        reload([this] {
            m_changing = false;
            nextChange();
        });
    });
}

void Window::canUndo(const Does &does)
{
    m_undos.append(does);
    m_undoIn = m_place;
}

void Window::undo()
{
    if (m_changing || m_undos.isEmpty()) {
        return;
    }
    const auto undos = std::exchange(m_undos, {});
    if (m_place != m_undoIn) {
        // It is seen what comes back.
        open(m_undoIn);
        change([](const Then &done) {
            done(Answer::good());
        });
    }
    for (auto it = undos.rbegin(); it != undos.rend(); ++it) {
        change(*it, it != undos.rbegin());
    }
}

void Window::put(const QList<int> &order, const Then &done)
{
    QJsonArray o;
    for (const int n : order) {
        o.append(n);
    }
    of(m_place)->put(Player::albumPath(m_place.id, u"/photos"_s), {{u"order"_s, o}}, this, done, m_model->version());
}

void Window::arrange(const QList<int> &order, const Then &done)
{
    if (std::ranges::is_sorted(order)) {
        done(Answer::good());
        return;
    }
    const auto files = [](const QList<Photo> &photos) {
        QStringList out;
        for (const auto &p : photos) {
            out.append(p.file);
        }
        return out;
    };
    const auto were = files(m_model->photos());
    QList<int> back(order.size());
    QStringList are;
    for (int n = 0; n < order.size(); ++n) {
        back[order[n]] = n;
        are.append(were[order[n]]);
    }
    put(order, [this, files, back, are, done](const Answer &a) {
        if (a.ok()) {
            m_tutorials->did(u"arranged"_s);
            canUndo([this, files, back, are](const Then &done) {
                // An order of what was there would drop what came since.
                if (files(m_model->photos()) == are) {
                    put(back, done);
                } else {
                    done(Changed);
                }
            });
        }
        done(a);
    });
}

void Window::edit(int photo, const QJsonObject &change, const Then &done)
{
    if (photo < 0) {
        done(Answer::good());
        return;
    }
    const auto &p = m_model->photos()[photo];
    const QJsonObject all{{u"rotate"_s, p.rotate}, {u"crop"_s, p.crop.numbers()}, {u"caption"_s, p.caption}};
    QJsonObject was;
    for (const auto &key : change.keys()) {
        was[key] = all[key];
    }
    const auto send = [this](int photo, const QJsonObject &change, const Then &done) {
        of(m_place)->put(Player::albumPath(m_place.id, u"/photos/"_s + QString::number(photo)), change, this, done, m_model->version());
    };
    send(photo, change, [this, send, e = entries({photo}), was, done](const Answer &a) {
        if (a.ok()) {
            m_tutorials->did(u"edited"_s);
            canUndo([this, send, e, was](const Then &done) {
                if (const auto at = places(e); !at.isEmpty()) {
                    send(at.first(), was, done);
                } else {
                    done(Changed);
                }
            });
        }
        done(a);
    });
}

void Window::turn(bool clockwise)
{
    if (onPhoto() && m_page->cropping()) {
        m_page->turn(clockwise);
        return;
    }
    if (ownFiles()) {
        if (!mayChangeFiles()) {
            return;
        }
        // Many in parts, so that it is seen how it goes on.
        constexpr int Part = 50;
        const auto files = m_model->files(meant());
        for (int n = 0; n < files.size(); n += Part) {
            change([this, part = files.mid(n, Part), clockwise](const Then &done) {
                changeFiles(part, clockwise ? 90 : 270, {}, done);
            }, n > 0);
        }
        return;
    }
    // Each on its own, one after the other.
    const auto all = entries(meant());
    for (int n = 0; n < all.size(); ++n) {
        change([this, e = all[n], clockwise](const Then &done) {
            const int at = places({e}).value(0, -1);
            if (at < 0) {
                done(Answer::good());
                return;
            }
            const auto &p = m_model->photos()[at];
            edit(at, {{u"rotate"_s, (p.rotate + (clockwise ? 90 : 270)) % 360}, {u"crop"_s, p.crop.turned(clockwise).numbers()}}, done);
        }, n > 0);
    }
}

void Window::move(const QList<int> &photos, int to)
{
    const auto moved = entries(photos);
    const auto &all = m_model->photos();
    const auto before = to < all.size() ? entries({to}) : QList<Entry>();
    change([this, moved, before](const Then &done) {
        const int count = m_model->photos().size();
        arrange(movedOrder(count, places(moved), before.isEmpty() ? count : places(before).value(0, count)), done);
    });
}

void Window::sortBy(bool taken)
{
    change([this, taken](const Then &done) {
        const auto &all = m_model->photos();
        QList<int> order(all.size());
        std::iota(order.begin(), order.end(), 0);
        QCollator names;
        names.setNumericMode(true);
        std::ranges::stable_sort(order, [&](int a, int b) {
            return taken ? all[a].taken < all[b].taken : names.compare(all[a].name(), all[b].name()) < 0;
        });
        // An order made by hand may be gone now.
        arrange(order, [this, taken, done](const Answer &a) {
            if (a.ok() && !m_undos.isEmpty()) {
                say(taken ? i18nc("@info", "Sorted by date taken") : i18nc("@info", "Sorted by name"), true);
                m_message->addAction(m_undo);
            }
            done(a);
        });
    });
}

void Window::removeChosen()
{
    const auto out = entries(meant());
    if (out.isEmpty()) {
        return;
    }
    change([this, out](const Then &done) {
        const auto at = places(out);
        const auto &all = m_model->photos();
        QList<int> order;
        QList<std::pair<int, Photo>> gone;
        for (int n = 0; n < all.size(); ++n) {
            if (!at.contains(n)) {
                order.append(n);
            } else if (all[n].state != Photo::Missing) {
                gone.append({n, all[n]});
            }
        }
        put(order, [this, done, gone, count = at.size()](const Answer &a) {
            if (a.ok()) {
                say(i18np("%1 photo removed from the album", "%1 photos removed from the album", count), true);
                if (!gone.isEmpty()) {
                    canUndo([this, gone](const Then &done) {
                        putBack(m_place.id, gone, done);
                    });
                    m_message->addAction(m_undo);
                }
            }
            done(a);
        });
    });
}

void Window::putBack(const QString &album, QList<std::pair<int, Photo>> photos, const Then &done)
{
    if (photos.isEmpty()) {
        done(Answer::good());
        return;
    }
    const auto [at, photo] = photos.takeFirst();
    of(photo.side)->post(Player::albumPath(album, u"/photos"_s), {{u"files"_s, QJsonArray{photo.file}}, {u"index"_s, at}}, this, [=, this](const Answer &a) {
        QJsonObject was;
        if (photo.rotate != 0 || !photo.crop.whole()) {
            was[u"rotate"] = photo.rotate;
            was[u"crop"] = photo.crop.numbers();
        }
        if (!photo.caption.isEmpty()) {
            was[u"caption"] = photo.caption;
        }
        if (!a.ok()) {
            done(a);
        } else if (was.isEmpty()) {
            putBack(album, photos, done);
        } else {
            of(photo.side)->put(Player::albumPath(album, u"/photos/"_s + QString::number(at)), was, this, [=, this](const Answer &a) {
                if (a.ok()) {
                    putBack(album, photos, done);
                } else {
                    done(a);
                }
            }, Album::of(a.json).version);
        }
    });
}

// ---- albums ----

void Window::newAlbum(Side side, const QStringList &files, const QString &folder, const QString &title)
{
    bool ok = false;
    const auto label = files.isEmpty() ? i18nc("@label:textbox of an album", "Name:") : i18np("Name of the album with %1 photo:", "Name of the album with %1 photos:", files.size());
    const auto name = QInputDialog::getText(this, i18nc("@title:window", "New album"), label, QLineEdit::Normal, title, &ok).trimmed();
    if (!ok || name.isEmpty()) {
        return;
    }
    QJsonObject body{{u"title"_s, name}, {u"files"_s, QJsonArray::fromStringList(files)}};
    if (!folder.isEmpty()) {
        body[u"folder"] = folder;
    }
    of(side)->post(u"/photos/albums"_s, body, this, [this, side, stays = !files.isEmpty()](const Answer &a) {
        if (!a.ok()) {
            check(a);
            return;
        }
        const auto album = Album::of(a.json);
        m_tutorials->did(u"album"_s);
        if (stays) {
            // Whoever collects photos goes on choosing.
            say(i18np("%1 photo added to “%2”", "%1 photos added to “%2”", album.photos, album.title), true);
        } else {
            open({Place::AnAlbum, album.id, side});
        }
    });
}

void Window::addTo(const Place &album, const QStringList &files, const QStringList &folders, int index)
{
    auto *in = of(album);
    const auto *a = in->album(album.id);
    const int before = a ? a->photos : 0;
    if (!folders.isEmpty()) {
        const auto rest = folders.mid(1);
        in->post(Player::albumPath(album.id, u"/photos"_s), {{u"folder"_s, folders.first()}, {u"unique"_s, true}}, this, [=, this](const Answer &a) {
            if (!a.ok()) {
                check(a);
            } else if (!rest.isEmpty() || !files.isEmpty()) {
                addTo(album, files, rest);
            } else {
                m_tutorials->did(u"added"_s);
                say(i18nc("@info", "The photos of the folder are in “%1”", Album::of(a.json).title), true);
            }
        });
        return;
    }
    if (files.isEmpty()) {
        return;
    }
    QJsonObject body{{u"files"_s, QJsonArray::fromStringList(files)}, {u"unique"_s, true}};
    if (index >= 0) {
        body[u"index"] = index;
    }
    in->post(Player::albumPath(album.id, u"/photos"_s), body, this, [this, before](const Answer &a) {
        if (!a.ok()) {
            check(a);
            return;
        }
        const auto now = Album::of(a.json);
        const int added = now.photos - before;
        m_tutorials->did(u"added"_s);
        say(added > 0 ? i18np("%1 photo added to “%2”", "%1 photos added to “%2”", added, now.title) : i18nc("@info", "“%1” has these photos already", now.title), true);
    });
}

void Window::renameAlbum(const Place &album)
{
    auto *in = of(album);
    const auto id = album.id;
    const auto *a = in->album(id);
    if (!a) {
        return;
    }
    bool ok = false;
    const auto name = QInputDialog::getText(this, i18nc("@title:window", "Rename album"), i18nc("@label:textbox of an album", "Name:"), QLineEdit::Normal, a->title, &ok).trimmed();
    a = in->album(id);
    if (!ok || name.isEmpty() || !a || name == a->title) {
        return;
    }
    in->put(Player::albumPath(id), {{u"title"_s, name}}, this, [this](const Answer &a) {
        check(a);
    }, a->version);
}

void Window::deleteAlbum(const Place &album)
{
    auto *in = of(album);
    const auto id = album.id;
    const auto *a = in->album(id);
    if (!a) {
        return;
    }
    const auto answer = KMessageBox::warningContinueCancel(this,
                                                           album.own() ? i18nc("@info", "“%1” is deleted here and on the player, with its order, crops and captions. The photos themselves stay in your library.", a->title)
                                                                       : i18nc("@info", "“%1” is deleted for all devices, with its order, crops and captions. The photos themselves stay in the library.", a->title),
                                                           i18nc("@title:window", "Delete the album?"),
                                                           KStandardGuiItem::del(),
                                                           KStandardGuiItem::cancel(),
                                                           {},
                                                           KMessageBox::Notify | KMessageBox::Dangerous);
    a = in->album(id);
    if (answer != KMessageBox::Continue || !a) {
        return;
    }
    in->remove(Player::albumPath(id), this, [this, gone = album](const Answer &a) {
        check(a);
        if (a.ok() && m_undoIn == gone) {
            m_undos.clear();
            updateActions();
        }
        if (a.ok() && m_place == gone) {
            open({Place::AFolder, {}, gone.side});
        }
    }, a->version);
}

// ---- cards ----

void Window::cardMenu(const QString &udi, const QPoint &at)
{
    QMenu menu;
    menu.addAction(QIcon::fromTheme(u"edit-copy"_s), i18nc("@action", "Copy Photos into the Library…"), this, [this, udi] {
        openCard(udi);
    });
    menu.addAction(QIcon::fromTheme(u"media-eject"_s), i18nc("@action", "Safely Remove"), this, [this, udi] {
        m_cards->eject(udi, this, [this](const QString &why) {
            say(why.isEmpty() ? i18nc("@info", "The card can be taken out.") : why, why.isEmpty());
        });
    });
    menu.exec(at);
}

void Window::openCard(const QString &udi)
{
    m_cards->open(udi, this, [this, udi](const QString &path, const QString &why) {
        if (path.isEmpty()) {
            say(why);
            return;
        }
        const auto all = m_cards->all();
        const auto it = std::ranges::find(all, udi, &Card::udi);
        copyFrom({path}, it == all.end() ? nameOf(path) : it->name);
    });
}

void Window::copyFrom(const QStringList &paths)
{
    if (paths.isEmpty()) {
        return;
    }
    if (!m_begun) {
        // Soon it is known where to.
        m_toCopy = paths;
        return;
    }
    if (!m_own->isSetUp() && !m_player->pairing().valid()) {
        // There is no library yet.
        m_toCopy = paths;
        setUp();
        return;
    }
    // A card by its name, not that of its folder.
    const auto card = Cards::cardOf(paths.first());
    const auto all = m_cards->all();
    const auto it = std::ranges::find(all, card, &Card::udi);
    const auto name = paths.size() > 1 ? i18np("%1 file", "%1 files", paths.size()) : it != all.end() ? it->name : nameOf(paths.first());
    copyFrom(paths, name);
}

void Window::copyFrom(const QStringList &paths, const QString &name)
{
    const auto side = home().side;
    auto *d = new ImportDialog(of(side), m_own, m_cards, paths, name, this);
    connect(d, &ImportDialog::albumWanted, this, [this, side](const QString &id) {
        open({Place::AnAlbum, id, side});
    });
    connect(d, &ImportDialog::folderWanted, this, [this, side](const QString &path) {
        open({Place::AFolder, path, side});
    });
    connect(d, &ImportDialog::copied, this, [this] {
        m_tutorials->did(u"copied"_s);
    });
    m_imports.append(d);
    d->show();
    m_tutorials->did(u"import"_s);
}

bool Window::queryClose()
{
    const bool copying = std::ranges::any_of(m_imports, [](const auto &d) {
        return d && d->copying();
    });
    if (copying) {
        const auto answer = KMessageBox::warningContinueCancel(this,
                                                               i18nc("@info", "Photos are still being copied. If you quit now, the rest of them are not."),
                                                               i18nc("@title:window", "Quit?"),
                                                               KStandardGuiItem::quit());
        if (answer != KMessageBox::Continue) {
            return false;
        }
    }
    m_page->saveCaption();
    return true;
}

namespace
{
QStringList localFiles(const QMimeData *m)
{
    QStringList all;
    const auto urls = m->urls();
    for (const auto &u : urls) {
        if (u.isLocalFile()) {
            all.append(u.toLocalFile());
        }
    }
    return all;
}
}

void Window::dragEnterEvent(QDragEnterEvent *e)
{
    // Files of this computer, from the file manager.
    if (!localFiles(e->mimeData()).isEmpty()) {
        e->setDropAction(Qt::CopyAction);
        e->accept();
    }
}

void Window::dropEvent(QDropEvent *e)
{
    const auto files = localFiles(e->mimeData());
    if (!files.isEmpty()) {
        e->setDropAction(Qt::CopyAction);
        e->accept();
        // The file manager waits for the end of this.
        QMetaObject::invokeMethod(this, [this, files] {
            copyFrom(files);
        }, Qt::QueuedConnection);
    }
}
