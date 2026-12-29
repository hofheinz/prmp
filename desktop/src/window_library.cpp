// The part of the main window that is about whole libraries: whose place is
// shown, the files of the own library, its way onto the TV, and setting it up.

#include "window.h"

#include "files.h"
#include "outgoing.h"
#include "own.h"
#include "pairdialog.h"
#include "phonedialog.h"
#include "photomodel.h"
#include "photopage.h"
#include "photoview.h"
#include "player.h"
#include "settings.h"
#include "settingsdialog.h"
#include "setupdialog.h"
#include "sidebar.h"
#include "slideshow.h"
#include "tutorials.h"
#include "workflow.h"

#include <KIO/FileUndoManager>
#include <KIO/Global>
#include <KActionCollection>
#include <KIO/OpenFileManagerWindowJob>
#include <KLocalizedString>
#include <KMessageBox>
#include <KMessageWidget>
#include <KToolBar>

#include <QAction>
#include <QDir>
#include <QGuiApplication>
#include <QInputDialog>
#include <QJsonArray>
#include <QJsonObject>
#include <QMenu>
#include <QScreen>
#include <QStackedWidget>
#include <QToolBar>

#include <memory>

using namespace Qt::StringLiterals;

// ---- whose it is ----

Player *Window::of(Side side) const
{
    return side == Side::Own ? m_own->photos() : m_player;
}

bool Window::editable() const
{
    if (m_place.kind != Place::AnAlbum) {
        return false;
    }
    const auto *a = of(m_place)->album(m_place.id);
    return a && a->library.isEmpty();
}

bool Window::ownFiles() const
{
    return m_place.own() && (m_place.kind == Place::AFolder || m_place.kind == Place::Loose || m_place.kind == Place::New);
}

bool Window::canEdit() const
{
    return editable() ? Settings::editInAlbums() : ownFiles() && Settings::editInFolders().value_or(true);
}

Place Window::home() const
{
    return {Place::AFolder, {}, m_own->isSetUp() ? Side::Own : Side::Player};
}

QString Window::titleOf(const Place &place) const
{
    switch (place.kind) {
    case Place::AnAlbum: {
        const auto *a = of(place)->album(place.id);
        return a ? a->fullTitle() : QString();
    }
    case Place::Loose:
        return i18nc("@item photos", "In no album");
    case Place::New:
        return i18nc("@item photos of the last weeks", "New");
    case Place::AFolder:
        if (place.id.isEmpty()) {
            return place.own() ? i18nc("@item", "My photos") : i18nc("@item", "Photo library");
        }
        return place.id.section(u'/', -1);
    default:
        return {};
    }
}

QStringList Window::chosenFolders() const
{
    QStringList all;
    if (!onPhoto()) {
        const auto rows = m_view->selectionModel()->selectedIndexes();
        for (const auto &i : rows) {
            if (const auto *f = m_model->folder(i)) {
                all.append(f->path);
            }
        }
    }
    return all;
}

std::optional<std::pair<QStringList, QStringList>> Window::onPlayer(const QStringList &files, const QStringList &folders)
{
    const auto &c = m_own->copy();
    const auto hidden = [this](const QString &path) {
        return m_own->isHereOnly(path);
    };
    if (std::ranges::any_of(files + folders, hidden)) {
        say(i18nc("@info", "Some of this is only on this computer. An album on the player can only have photos that are there, too."));
        return {};
    }
    if (c.state != CopyState::Done || c.folder.isEmpty()) {
        say(i18nc("@info", "An album on the player can only have photos that are there, too. Try again when the status bar says “Copied to the player”."));
        return {};
    }
    std::pair<QStringList, QStringList> out;
    for (const auto &f : files) {
        out.first.append(c.folder + u'/' + f);
    }
    for (const auto &f : folders) {
        out.second.append(f.isEmpty() ? c.folder : c.folder + u'/' + f);
    }
    return out;
}

void Window::dropOn(const Place &to, Side from, const QStringList &files, const QStringList &folders)
{
    if (to.kind == Place::AFolder) {
        moveInto(to.id, files, folders);
        return;
    }
    auto what = std::make_pair(files, folders);
    if (from == Side::Own && !to.own()) {
        const auto there = onPlayer(files, folders);
        if (!there) {
            return;
        }
        what = *there;
    }
    if (to.kind == Place::AnAlbum) {
        addTo(to, what.first, what.second);
    } else {
        const bool folder = what.first.isEmpty() && what.second.size() == 1;
        newAlbum(to.side, what.first, folder ? what.second.first() : QString(), folder ? what.second.first().section(u'/', -1) : QString());
    }
}

void Window::placeMenu(const Place &place, const QPoint &at)
{
    QMenu menu;
    const auto add = [&menu, this](const QString &icon, const QString &text, const std::function<void()> &does) {
        return menu.addAction(QIcon::fromTheme(icon), text, this, does);
    };
    if (place.kind == Place::Albums) {
        add(u"folder-image"_s, i18nc("@action", "New Album…"), [this, place] {
            newAlbum(place.side, {});
        });
    }
    if (place.shows()) {
        if (m_player->pairing().valid()) {
            add(u"video-television"_s, i18nc("@action", "Show on the TV"), [this, place] {
                showOnTv(wish(place));
            });
            add(u"media-playlist-shuffle"_s, i18nc("@action", "Show on the TV in Random Order"), [this, place] {
                showOnTv(wish(place, 0, true));
            });
        }
        add(u"view-presentation"_s, i18nc("@action", "Slideshow on This Computer"), [this, place] {
            showHere(place);
        });
        menu.addSeparator();
    }
    if (place.kind == Place::AnAlbum) {
        const auto *a = of(place)->album(place.id);
        if (a && a->library.isEmpty()) {
            add(u"edit-rename"_s, i18nc("@action", "Rename Album…"), [this, place] {
                renameAlbum(place);
            });
            add(u"edit-delete"_s, i18nc("@action", "Delete Album…"), [this, place] {
                deleteAlbum(place);
            });
        }
    } else if (place.kind == Place::AFolder) {
        if (!place.id.isEmpty()) {
            add(u"folder-image"_s, i18nc("@action", "Make an Album of It…"), [this, place] {
                newAlbum(place.side, {}, place.id, titleOf(place));
            });
        }
        if (place.own()) {
            add(u"folder-new"_s, i18nc("@action", "New Folder in It…"), [this, place] {
                newFolder(place.id);
            });
            add(u"system-file-manager"_s, i18nc("@action", "Show in the File Manager"), [this, place] {
                showInFiles({place.id});
            });
        }
        if (place.own() && !place.id.isEmpty()) {
            menu.addSeparator();
            const bool on = m_own->isHereOnly(place.id);
            auto *a = add(u"network-disconnect"_s, i18nc("@action a folder that is not copied", "Only on This Computer"), [this, place, on] {
                setHereOnly(place.id, !on);
            });
            a->setCheckable(true);
            a->setChecked(on);
            // One within such a folder is so because of that.
            a->setEnabled(!on || m_own->hereOnly().contains(place.id));
            menu.addSeparator();
            add(u"edit-rename"_s, i18nc("@action files", "Rename…"), [this, place] {
                renameFolder(place.id);
            });
            add(u"user-trash"_s, i18nc("@action files", "Move to Trash…"), [this, place] {
                trash({}, {place.id});
            });
        }
    }
    if (!menu.isEmpty()) {
        menu.exec(at);
    }
}

// ---- files of the own library ----

void Window::rescan(Side side)
{
    of(side)->post(u"/photos/rescan"_s, {}, this, [this, side](const Answer &a) {
        // It is looking already.
        if (a.error != u"busy"_s) {
            check(a);
        }
        if (side == Side::Own) {
            // The service does not tell about folders without photos.
            Q_EMIT of(side)->libraryChanged();
        }
    });
}

void Window::newFolder(const QString &in)
{
    bool ok = false;
    const auto label = in.isEmpty() ? i18nc("@label:textbox of a folder", "Name:") : i18nc("@label:textbox %1: a folder", "Name of the folder in “%1”:", in);
    const auto name = QInputDialog::getText(this, i18nc("@title:window", "New folder"), label, QLineEdit::Normal, {}, &ok).trimmed();
    if (!ok || name.isEmpty()) {
        return;
    }
    const auto path = in.isEmpty() ? name : in + u'/' + name;
    if (!Files::isName(name)) {
        say(i18nc("@info", "A folder cannot be called “%1”.", name));
    } else if (!QDir(m_own->path()).mkdir(path)) {
        say(QFileInfo::exists(m_own->path() + u'/' + path) ? i18nc("@info", "There is a folder “%1” already.", name) : i18nc("@info", "The folder “%1” could not be made.", name));
    } else {
        m_tutorials->did(u"folder"_s);
        say(i18nc("@info", "The folder “%1” is there. Drag photos onto it, and they move into it.", name), true);
        rescan(Side::Own);
    }
}

void Window::renameFolder(const QString &folder)
{
    const auto was = folder.section(u'/', -1);
    bool ok = false;
    const auto name = QInputDialog::getText(this, i18nc("@title:window", "Rename folder"), i18nc("@label:textbox of a folder", "Name:"), QLineEdit::Normal, was, &ok).trimmed();
    if (!ok || name.isEmpty() || name == was) {
        return;
    }
    const auto to = folder.contains(u'/') ? folder.section(u'/', 0, -2) + u'/' + name : name;
    const auto move = [this](const QString &from, const QString &to) {
        QDir root(m_own->path());
        if (!Files::isName(to.section(u'/', -1)) || root.exists(to) || !root.rename(from, to)) {
            say(i18nc("@info", "The folder cannot be called “%1”: there is one already, or it is no name for a folder.", to.section(u'/', -1)));
            return false;
        }
        // What was only here stays so.
        auto here = m_own->hereOnly();
        bool changed = false;
        for (auto &f : here) {
            if (f == from || f.startsWith(from + u'/')) {
                f = to + f.mid(from.size());
                changed = true;
            }
        }
        if (changed) {
            m_own->set({{u"here_only"_s, QJsonArray::fromStringList(here)}}, this, [this](const Answer &a) {
                check(a);
            });
        }
        if (m_place.own() && m_place.kind == Place::AFolder && (m_place.id == from || m_place.id.startsWith(from + u'/'))) {
            open({Place::AFolder, to + m_place.id.mid(from.size()), Side::Own});
        }
        rescan(Side::Own);
        return true;
    };
    if (move(folder, to)) {
        m_undos.clear();
        canUndo([this, move, folder, to](const Then &done) {
            move(to, folder);
            done(Answer::good());
        });
        updateActions();
    }
}

void Window::renameFiles(const QStringList &files)
{
    if (files.isEmpty()) {
        return;
    }
    const auto first = files.first().section(u'/', -1);
    const auto label = files.size() == 1 ? i18nc("@label:textbox of a file", "Name:") : i18np("Name of the photo:", "Name of the %1 photos; each gets a number, in the order they have here:", files.size());
    bool ok = false;
    const auto name = QInputDialog::getText(this, i18nc("@title:window", "Rename"), label, QLineEdit::Normal, first.section(u'.', 0, -2), &ok).trimmed();
    if (!ok || name.isEmpty()) {
        return;
    }
    if (!Files::isName(name)) {
        say(i18nc("@info", "A photo cannot be called “%1”.", name));
        return;
    }
    QString taken;
    const auto all = Files::names(m_own->path(), files, name, &taken);
    if (all.isEmpty()) {
        say(i18nc("@info", "There is a file “%1” already.", taken));
        return;
    }
    if (const auto why = Files::rename(all); !why.isEmpty()) {
        say(why);
        return;
    }
    // Albums find them by what is in them.
    say(i18np("%1 photo has another name now", "%1 photos have other names now", files.size()), true);
    m_undos.clear();
    canUndo([this, all](const Then &done) {
        if (const auto why = Files::rename(Files::back(all)); !why.isEmpty()) {
            say(why);
        }
        rescan(Side::Own);
        done(Answer::good());
    });
    m_message->addAction(m_undo);
    updateActions();
    rescan(Side::Own);
}

bool Window::mayChangeFiles()
{
    if (!ownFiles() || Settings::editInFolders()) {
        return !ownFiles() || *Settings::editInFolders();
    }
    const auto answer = KMessageBox::questionTwoActions(this,
                                                        i18nc("@info",
                                                              "<p>In a folder, turning or cropping changes <b>the photo’s file itself</b>. It then looks that way everywhere: on this computer, on the player and in every album. This is right for a photo that lies on its side, for example.</p>"
                                                              "<p>Turning loses nothing. When you crop a photo, the file as it was goes to the trash of this computer.</p>"
                                                              "<p>To show a photo turned or cropped in one album only, open the album and do it there. Its file then stays as it is.</p>"
                                                              "<p>In the settings, you can switch off either of the two.</p>"),
                                                        i18nc("@title:window", "Change the photos’ files?"),
                                                        KGuiItem(i18nc("@action:button", "Change Files"), u"dialog-ok-apply"_s),
                                                        KStandardGuiItem::cancel());
    if (answer != KMessageBox::PrimaryAction) {
        return false;
    }
    Settings::setEditInFolders(true);
    return true;
}

namespace
{
/// As long as there is one, the pointer says that something goes on; not
/// before half a second, as most is done by then.
struct Busy {
    Busy()
    {
        m_soon.setSingleShot(true);
        m_soon.callOnTimeout([this] {
            m_shown = true;
            QGuiApplication::setOverrideCursor(Qt::BusyCursor);
        });
        m_soon.start(500);
    }
    ~Busy()
    {
        if (m_shown) {
            QGuiApplication::restoreOverrideCursor();
        }
    }
    Q_DISABLE_COPY_MOVE(Busy)

    QTimer m_soon;
    bool m_shown = false;
};
}

void Window::copyOut()
{
    QList<Photo> photos;
    for (const int n : meant()) {
        if (const auto &p = m_model->photos()[n]; p.state != Photo::Missing) {
            photos.append(p);
        }
    }
    const auto folders = ownFiles() ? chosenFolders() : QStringList();
    if (photos.isEmpty() && folders.isEmpty()) {
        return;
    }
    delete m_outgoing;
    m_outgoing = new Outgoing(of(m_place), m_place.own() ? m_own->path() : QString(), photos, folders, this);
    const auto shown = std::make_shared<bool>(false);
    connect(m_outgoing, &Outgoing::progress, this, [this, shown](int done, int all) {
        if (all == 1) {
            return;
        }
        say(i18nc("@info %1 of %2 photos", "Photos are being copied to the clipboard: %1 of %2 are there.", done, all), true);
        m_messageOver.stop();
        auto *stop = new QAction(QIcon::fromTheme(u"dialog-cancel"_s), i18nc("@action:button", "Cancel"), m_message);
        connect(stop, &QAction::triggered, this, [this] {
            delete m_outgoing;
            m_message->animatedHide();
        });
        m_message->addAction(stop);
        *shown = true;
    });
    connect(m_outgoing, &Outgoing::finished, this, [this, shown, busy = std::make_shared<Busy>()](const QString &error) {
        if (!error.isEmpty()) {
            say(error);
        } else if (*shown) {
            say(i18nc("@info", "The photos are on the clipboard. Paste them in another program or in a folder."), true);
        }
    });
}

void Window::changeFiles(const QStringList &files, int rotate, const Crop &crop, const Then &done)
{
    QJsonObject body{{u"files"_s, QJsonArray::fromStringList(files)}, {u"rotate"_s, rotate}};
    if (!crop.whole()) {
        body[u"crop"_s] = crop.numbers();
    }
    // A large HEIC photo can take ten seconds.
    m_own->photos()->post(u"/library/change"_s, body, this, [this, done, busy = std::make_shared<Busy>()](const Answer &a) {
        if (!a.ok()) {
            done(a);
            return;
        }
        if (const auto &n = a.json[u"undo"]; n.isDouble()) {
            m_tutorials->did(u"changed"_s);
            canUndo([this, n](const Then &done) {
                m_own->photos()->post(u"/library/undo"_s, {{u"undo"_s, n}}, this, [this, done](const Answer &a) {
                    sayWhatStayed(a.json[u"failed"].toArray());
                    done(a);
                }, 10);
            });
        }
        if (a.json[u"kept"].toBool()) {
            const int count = a.json[u"changed"].toInt();
            say(i18np("%1 photo changed. The file as it was is in the trash.", "%1 photos changed. The files as they were are in the trash.", count), true);
            m_message->addAction(m_undo);
        }
        sayWhatStayed(a.json[u"failed"].toArray());
        done(a);
    }, 10);
}

/// Photos whose files could not be changed.
void Window::sayWhatStayed(const QJsonArray &failed)
{
    if (failed.isEmpty()) {
        return;
    }
    QStringList lines;
    for (const auto &v : failed) {
        const auto f = v.toObject();
        const auto name = f[u"file"].toString().section(u'/', -1);
        const auto code = f[u"error"].toString();
        lines.append(code == u"protected" ? i18nc("@info", "“%1” stays as it is: the file is protected against changes.", name)
                         : code == u"moving" ? i18nc("@info", "“%1” stays as it is: it is a picture that moves.", name)
                         : code == u"changed" ? i18nc("@info", "“%1” stays as it is: another program changed or moved the file.", name)
                                              : i18nc("@info %2: the reason, in English", "“%1” stays as it is (%2).", name, f[u"why"].toString()));
        if (lines.size() == 3 && failed.size() > 4) {
            lines.append(i18np("%1 more photo stays as it is, too.", "%1 more photos stay as they are, too.", failed.size() - 3));
            break;
        }
    }
    for (auto &l : lines) {
        l = l.toHtmlEscaped();
    }
    say(lines.join(u"<br>"_s));
}

void Window::filesChanged(KJob *job, const QString &done, bool undo)
{
    if (!job) {
        return;
    }
    connect(job, &KJob::result, this, [this, done, undo](KJob *job) {
        rescan(Side::Own);
        if (job->error() == KJob::KilledJobError || job->error() == KIO::ERR_USER_CANCELED) {
            return;
        }
        if (job->error()) {
            say(job->errorString());
            return;
        }
        say(done, true);
        m_tutorials->did(u"moved"_s);
        if (!undo) {
            return;
        }
        m_undos.clear();
        // Other KDE programs share the list of what can be undone: only what
        // was the last of all.
        auto *undos = KIO::FileUndoManager::self();
        canUndo([this, undos, serial = undos->currentCommandSerialNumber()](const Then &done) {
            if (undos->currentCommandSerialNumber() != serial || !undos->isUndoAvailable()) {
                say(i18nc("@info", "This cannot be undone here any more. The file manager can move the files back."));
                done(Answer::good());
                return;
            }
            connect(undos, &KIO::FileUndoManager::undoJobFinished, this, [this, done] {
                rescan(Side::Own);
                done(Answer::good());
            }, Qt::SingleShotConnection);
            undos->undo();
        });
        m_message->addAction(m_undo);
        updateActions();
    });
}

void Window::moveInto(const QString &folder, const QStringList &files, const QStringList &folders)
{
    const int count = files.size();
    const auto name = folder.isEmpty() ? i18nc("@item", "My photos") : folder.section(u'/', -1);
    filesChanged(Files::moveInto(m_own->path(), folder, files, folders, this),
                 count > 0 ? i18np("%1 photo moved to “%2”", "%1 photos moved to “%2”", count, name) : i18nc("@info", "Moved to “%1”", name),
                 true);
}

void Window::trash(const QStringList &files, const QStringList &folders)
{
    if (files.isEmpty() && folders.isEmpty()) {
        return;
    }
    if (onPhoto()) {
        leavePhoto();
    }
    filesChanged(Files::trash(m_own->path(), files, folders, this), i18nc("@info", "Moved to the trash"), true);
}

void Window::showInFiles(const QStringList &files)
{
    QList<QUrl> urls;
    for (const auto &f : files.isEmpty() ? QStringList{m_place.kind == Place::AFolder ? m_place.id : QString()} : files) {
        urls.append(QUrl::fromLocalFile(f.isEmpty() ? m_own->path() : m_own->path() + u'/' + f));
    }
    KIO::highlightInFileManager(urls);
}

void Window::setHereOnly(const QString &folder, bool on)
{
    if (on) {
        const auto answer = KMessageBox::questionTwoActions(this,
                                                            i18nc("@info", "The photos in “%1” are then not copied to the player, and those that are there are deleted there, also from its trash. Nobody else can see them, and there is no second copy of them.", folder),
                                                            i18nc("@title:window", "Only on this computer?"),
                                                            KGuiItem(i18nc("@action:button", "Only on This Computer"), u"network-disconnect"_s),
                                                            KStandardGuiItem::cancel(),
                                                            u"OnlyHere"_s);
        if (answer != KMessageBox::PrimaryAction) {
            return;
        }
    }
    m_own->setHereOnly(folder, on, this, [this](const Answer &a) {
        check(a);
    });
}

// ---- the copy ----

void Window::updateQuestion()
{
    const auto &c = m_own->copy();
    const auto question = m_own->isSetUp() ? c.question : CopyState::None;
    if (question == CopyState::None) {
        m_question->animatedHide();
        m_question->setText({});
        return;
    }
    const auto text = question == CopyState::Gone
        ? i18nc("@info",
                "%1 of the %2 files that were in your library are gone. Did you delete or move them out of it yourself? If not: is the disk they are on plugged in? Until you answer, the player keeps its copy as it is.",
                c.gone,
                c.of)
        : i18nc("@info", "The player has a library “%1” from another computer already. If that is yours, and this is your new computer, its photos and albums come here. If it is somebody else’s, choose another name for yours.", m_own->name());
    if (text == m_question->text()) {
        return;
    }
    const auto old = m_question->actions();
    for (auto *a : old) {
        m_question->removeAction(a);
        a->deleteLater();
    }
    const auto answer = [this](const QString &icon, const QString &text, const std::function<void()> &does) {
        auto *a = new QAction(QIcon::fromTheme(icon), text, m_question);
        connect(a, &QAction::triggered, this, does);
        m_question->addAction(a);
    };
    if (question == CopyState::Gone) {
        answer(u"edit-delete"_s, i18nc("@action:button", "Yes, Remove Them from the Player"), [this] {
            m_own->order(u"remove"_s);
        });
        answer(u"edit-undo"_s, i18nc("@action:button", "No, Bring Them Back"), [this] {
            m_own->order(u"restore"_s);
        });
    } else {
        answer(u"computer-laptop"_s, i18nc("@action:button", "It Is Mine"), [this] {
            m_own->order(u"take_over"_s);
        });
        answer(u"edit-rename"_s, i18nc("@action:button", "Another Name…"), [this] {
            bool ok = false;
            const auto name = QInputDialog::getText(this, i18nc("@title:window", "Name of your library"), i18nc("@label:textbox", "Your name:"), QLineEdit::Normal, m_own->name(), &ok).trimmed();
            if (ok && !name.isEmpty()) {
                m_own->set({{u"name"_s, name}}, this, [this](const Answer &a) {
                    check(a);
                });
            }
        });
    }
    m_question->setText(text);
    m_question->animatedShow();
}

// ---- showing ----

Window::Wish Window::wish(const Place &place, int index, std::optional<bool> shuffle) const
{
    Wish w{place, index, {}, shuffle};
    if (place.kind == Place::AFolder && place == m_place && onPhoto()) {
        w.file = m_photoFile;
    }
    return w;
}

void Window::showOnTv(const Wish &w, bool force)
{
    if (w.place.own()) {
        m_waiting = w;
        showCopy();
        return;
    }
    QJsonObject body{{u"kind"_s, u"photos"_s}, {u"force"_s, force}};
    body[w.place.kind == Place::AnAlbum ? u"album"_s : u"folder"_s] = w.place.id;
    if (w.file.isEmpty()) {
        body[u"index"] = w.index;
    } else {
        body[u"file"] = w.file;
    }
    if (w.shuffle) {
        body[u"shuffle"] = *w.shuffle;
    }
    m_player->put(u"/player/overlay"_s, body, this, [this, w](const Answer &a) {
        if (a.error == u"tv_in_use"_s) {
            const auto answer = KMessageBox::questionTwoActions(this,
                                                                i18nc("@info", "The TV is showing another input. Switch it to the player?"),
                                                                i18nc("@title:window", "The TV is in use"),
                                                                KGuiItem(i18nc("@action:button", "Switch"), u"video-television"_s),
                                                                KStandardGuiItem::cancel());
            if (answer == KMessageBox::PrimaryAction) {
                showOnTv(w, true);
            }
            return;
        }
        check(a);
        if (a.ok()) {
            m_tutorials->did(u"tv"_s);
        }
    });
}

/// Ask whether the photos wanted on the TV are on the player, again and again
/// until enough of them are.
void Window::showCopy()
{
    if (!m_waiting) {
        return;
    }
    const auto w = *m_waiting;
    // What to do instead is said with it.
    const auto no = [this, w](const QString &why) {
        m_waiting.reset();
        say(why);
        auto *a = new QAction(QIcon::fromTheme(u"view-presentation"_s), i18nc("@action:button", "Show on This Computer"), m_message);
        connect(a, &QAction::triggered, this, [this, w] {
            m_message->animatedHide();
            showHere(w.place, w.file);
        });
        m_message->addAction(a);
    };
    const auto &c = m_own->copy();
    if (w.place.kind == Place::AFolder && m_own->isHereOnly(w.place.id)) {
        no(i18nc("@info", "This folder is only on this computer, so the TV cannot show it."));
        return;
    }
    if (!m_own->copying()) {
        no(i18nc("@info", "Your library is not copied to the player, so the TV cannot show it. The copy can be switched on in the settings."));
        return;
    }
    if (m_player->state() != Player::Ready) {
        no(i18nc("@info", "The player does not answer: this computer is not at home, or the player is switched off."));
        return;
    }
    if (c.state == CopyState::Waiting || c.state == CopyState::Failed) {
        no(c.error.isEmpty() ? i18nc("@info", "The library cannot be copied to the player until the question above is answered.") : c.error);
        return;
    }
    const QJsonObject part{{w.place.kind == Place::AnAlbum ? u"album"_s : u"folder"_s, w.place.id}};
    m_own->photos()->post(u"/library/show"_s, part, this, [this, w, no](const Answer &a) {
        if (!m_waiting) {
            return;
        }
        if (!a.ok()) {
            m_waiting.reset();
            check(a);
            return;
        }
        const int photos = a.json[u"photos"].toInt();
        if (photos == 0) {
            no(i18nc("@info", "There is no photo in it that is on the player."));
            return;
        }
        if (a.json[u"ready"].toBool()) {
            m_waiting.reset();
            m_message->animatedHide();
            const auto source = a.json[u"source"].toObject();
            Wish on = w;
            on.place = {w.place.kind, source[w.place.kind == Place::AnAlbum ? u"album" : u"folder"].toString(), Side::Player};
            if (!w.file.isEmpty()) {
                // From the folder shown to the library's own.
                const auto root = w.place.id.isEmpty() ? on.place.id : on.place.id.chopped(w.place.id.size() + 1);
                on.file = root + u'/' + w.file;
            }
            showOnTv(on);
            return;
        }
        say(i18nc("@info %1 of %2 photos", "The photos are being copied to the player: %1 of %2 are there. The slideshow begins by itself as soon as the first ones are.", a.json[u"there"].toInt(), photos), true);
        m_messageOver.stop();
        auto *stop = new QAction(QIcon::fromTheme(u"dialog-cancel"_s), i18nc("@action:button", "Do Not Wait"), m_message);
        connect(stop, &QAction::triggered, this, [this] {
            m_waiting.reset();
            m_message->animatedHide();
        });
        m_message->addAction(stop);
        QTimer::singleShot(1500, this, &Window::showCopy);
    });
}

void Window::showHere(const Place &place, const QString &file)
{
    const auto begin = [this, place, file](const QList<Photo> &all) {
        QList<Photo> photos;
        int first = 0;
        for (const auto &p : all) {
            if (p.state != Photo::Missing) {
                if (p.file == file) {
                    first = photos.size();
                }
                photos.append(p);
            }
        }
        if (photos.isEmpty()) {
            say(i18nc("@info", "There are no photos to show here."));
            return;
        }
        auto *s = new Slideshow(titleOf(place), photos, first, home().own() ? m_own->photos()->settings() : m_player->settings(), m_thumbs, this);
        s->setGeometry(screen()->geometry());
        s->showFullScreen();
        s->activateWindow();
        m_tutorials->did(u"slideshow"_s);
    };
    if (place.kind != Place::AFolder && place == m_place) {
        begin(m_model->photos());
        return;
    }
    const auto came = [this, begin, side = place.side](const Answer &a) {
        check(a);
        if (a.ok()) {
            begin(photosOf(a.json[u"photos"], side));
        }
    };
    if (place.kind == Place::AnAlbum) {
        of(place)->get(Player::albumPath(place.id), {}, this, came);
    } else {
        // As on the TV: with the folders in it.
        of(place)->get(u"/photos/folder"_s, {{u"folder"_s, place.id}, {u"below"_s, u"true"_s}}, this, came);
    }
}

// ---- the player, and how all this works ----

void Window::pair()
{
    PairDialog d(this);
    if (d.exec() == QDialog::Accepted) {
        m_player->start(Settings::pairing());
        m_own->handOver();
    }
}

void Window::setUp()
{
    auto *d = new SetupDialog(m_own, m_player, this);
    d->setAttribute(Qt::WA_DeleteOnClose);
    connect(d, &QDialog::finished, this, [this](int result) {
        // Shown by itself only once; it is at the left whenever it is wanted.
        Settings::setIntroduced();
        if (result == QDialog::Accepted) {
            open({Place::AFolder, {}, Side::Own});
            if (!Settings::tutorialsOffered()) {
                teach();
            }
        }
        if (m_own->isSetUp() || m_player->pairing().valid()) {
            copyFrom(std::exchange(m_toCopy, {}));
        }
        m_toCopy.clear();
    });
    d->open();
}

void Window::explain()
{
    auto *d = new WorkflowDialog(m_own, this);
    connect(d, &WorkflowDialog::tutorialsWanted, this, [this] {
        teach();
    });
    d->show();
}

void Window::teach(const QString &id)
{
    Settings::setTutorialsOffered();
    if (id.isEmpty()) {
        m_tutorials->showList();
    } else {
        m_tutorials->begin(id);
    }
    m_tutorials->show();
}

void Window::pointAt(const QString &what)
{
    const auto of = [this](const QWidget *w, const QRect &r) {
        return QRect(w->mapTo(this, r.topLeft()), r.size());
    };
    if (what == u"photos") {
        m_pointer->point(of(m_pages, m_pages->rect()));
        return;
    }
    if (what == u"status") {
        m_pointer->point(of(m_copyStatus, m_copyStatus->rect()));
        return;
    }
    if (const auto r = m_sidebar->rectOf(what); r.isValid()) {
        m_pointer->point(of(m_sidebar->viewport(), r));
        return;
    }
    // What is not in the toolbar is in the menu.
    const auto name = what.startsWith(u"action:") ? what.mid(7) : u"hamburger_menu"_s;
    for (const auto &n : {name, u"hamburger_menu"_s}) {
        const auto *w = toolBar(u"mainToolBar"_s)->widgetForAction(actionCollection()->action(n));
        if (w && w->isVisible()) {
            m_pointer->point(of(w, w->rect()));
            return;
        }
    }
}

// ---- photos from phones ----

void Window::fromPhone()
{
    if (!m_own->isSetUp()) {
        setUp();
        return;
    }
    if (m_phone) {
        m_phone->raise();
        m_phone->activateWindow();
        return;
    }
    m_phone = new PhoneDialog(m_own, this);
    connect(m_phone, &PhoneDialog::newWanted, this, [this] {
        open({Place::New, {}, Side::Own});
    });
    connect(m_phone, &PhoneDialog::photosCame, this, [this] {
        m_tutorials->did(u"came"_s);
    });
    m_phone->show();
    m_tutorials->did(u"code"_s);
}

void Window::updateBoth()
{
    // One message for the last of them, as long as both are there; the others
    // are in the album list, too.
    const auto &all = m_own->copy().both;
    const auto there = [this](const QString &title) {
        return std::ranges::any_of(m_own->photos()->albums(), [&title](const Album &a) {
            return a.title == title;
        });
    };
    if (all.isEmpty() || !there(all.last().first) || !there(all.last().second)) {
        m_both->animatedHide();
        return;
    }
    const auto [title, other] = all.last();
    const auto text = i18nc("@info %1, %2: albums", "The album “%1” was changed here and in the app. Both versions are kept: “%1” is as you left it here, “%2” is as it was in the app. Delete the one you do not need.", title, other);
    if (text == m_both->text()) {
        return;
    }
    m_both->setText(text);
    m_both->animatedShow();
}

void Window::updateSenders()
{
    const auto strangers = Settings::strangers();
    const auto &all = m_player->senders();
    const auto it = std::ranges::find_if(all, [&strangers](const Sender &s) {
        return s.photos > 0 && s.library.isEmpty() && !strangers.contains(s.name);
    });
    // (Until the player knows the library, nothing can come into it.)
    if (it == all.end() || !m_own->isSetUp() || !m_own->isOnPlayer()) {
        m_whose->animatedHide();
        m_sender.clear();
        return;
    }
    m_whose->setText(i18ncp("@info %2: a device", "%1 photo from “%2” waits on the player. Is it yours? Then it comes into your library, and the next ones by themselves.",
                            "%1 photos from “%2” wait on the player. Are they yours? Then they come into your library, and the next ones by themselves.",
                            it->photos,
                            it->name));
    if (m_sender == it->name) {
        return;
    }
    m_sender = it->name;
    const auto old = m_whose->actions();
    for (auto *a : old) {
        m_whose->removeAction(a);
        a->deleteLater();
    }
    auto *yes = new QAction(QIcon::fromTheme(u"dialog-ok-apply"_s), i18nc("@action:button these photos are mine", "Yes, Mine"), m_whose);
    connect(yes, &QAction::triggered, this, [this, sender = m_sender] {
        m_own->setSender(sender, true, this, [this, sender](const Answer &a) {
            if (a.ok()) {
                say(i18nc("@info %1: a device", "The photos from “%1” come into your library now. You find them at the left under “New”. In the app on this device you can also change your albums.", sender), true);
            } else {
                check(a);
            }
        });
    });
    auto *no = new QAction(QIcon::fromTheme(u"dialog-cancel"_s), i18nc("@action:button these photos are not mine", "No"), m_whose);
    no->setToolTip(i18nc("@info:tooltip", "You are not asked about them again. You can still take them, in the settings."));
    connect(no, &QAction::triggered, this, [this, sender = m_sender] {
        Settings::setStrangers(Settings::strangers() << sender);
        updateSenders();
    });
    m_whose->addAction(yes);
    m_whose->addAction(no);
    m_whose->animatedShow();
}

void Window::settings()
{
    auto *d = new SettingsDialog(m_player, m_own, this);
    connect(d, &SettingsDialog::pairWanted, this, &Window::pair, Qt::QueuedConnection);
    connect(d, &SettingsDialog::setUpWanted, this, &Window::setUp, Qt::QueuedConnection);
    connect(d, &QDialog::accepted, this, &Window::updateActions);
    d->open();
}
