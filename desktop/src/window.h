// The main window.

#pragma once

#include "types.h"

#include <KXmlGuiWindow>

#include <QJsonArray>
#include <QPointer>
#include <QQueue>
#include <QTimer>

#include <functional>

class Cards;
class ImportDialog;
class KActionMenu;
class KJob;
class KMessageWidget;
class Outgoing;
class Own;
class PhotoModel;
class PhotoPage;
class PhotoView;
class Player;
class QAction;
class QLabel;
class QSlider;
class QStackedWidget;
class Sidebar;
class PhoneDialog;
class Pointer;
class Thumbs;
class Tutorials;
struct Answer;

class Window : public KXmlGuiWindow
{
    Q_OBJECT

public:
    Window(Player *player, Own *own, Cards *cards);

    /// Offer to copy the photos that are there.
    void copyFrom(const QStringList &paths);

protected:
    bool queryClose() override;
    void dragEnterEvent(QDragEnterEvent *e) override;
    void dropEvent(QDropEvent *e) override;

private:
    using Then = std::function<void(const Answer &)>;
    using Does = std::function<void(const Then &done)>;
    /// A photo of an album, wherever in it it is now: its file, and which
    /// of several with that file.
    using Entry = std::pair<QString, int>;

    void makeActions();
    void updateActions();
    void updateConnection();
    void updateNotices();
    void updateQuestion();
    void say(const QString &text, bool good = false);
    /// Say what went wrong, if something did.
    void check(const Answer &a);

    // Whose things these are: the own library's or the player's.
    Player *of(Side side) const;
    Player *of(const Place &place) const
    {
        return of(place.side);
    }
    /// The place shown is there and can be changed: an album.
    bool editable() const;
    /// The photos shown are files of the own library: to move and rename.
    bool ownFiles() const;
    /// They can be turned and cropped here, as the settings say.
    bool canEdit() const;
    /// Turning or cropping changes files here. False: the user does not want
    /// that, now that they know.
    bool mayChangeFiles();
    /// The library itself: the own one, or without it the player's.
    Place home() const;
    QString titleOf(const Place &place) const;

    // What is shown.
    void open(const Place &place, const QString &photo = {});
    void reload(const std::function<void()> &then = {});
    void showPhoto(int photo);
    void leavePhoto();
    bool onPhoto() const;
    void updateOnTv();
    void updateStatus();

    // The photos meant: the one shown large, or those chosen.
    QList<int> meant() const;
    QStringList chosenFolders() const;
    QList<Entry> entries(const QList<int> &photos) const;
    QList<int> places(const QList<Entry> &entries) const;

    // Albums. Changes of the one shown are made one after the other, each
    // on what came of the one before.
    // `more`: it belongs to the one before, and is undone with it.
    void change(const Does &does, bool more = false);
    void nextChange();
    void canUndo(const Does &does);
    void undo();
    void put(const QList<int> &order, const Then &done);
    void arrange(const QList<int> &order, const Then &done);
    void edit(int photo, const QJsonObject &change, const Then &done);
    void turn(bool clockwise);
    /// Turn and crop files of the own library for good.
    void changeFiles(const QStringList &files, int rotate, const Crop &crop, const Then &done);
    void sayWhatStayed(const QJsonArray &failed);
    void removeChosen();
    void putBack(const QString &album, QList<std::pair<int, Photo>> photos, const Then &done);
    void sortBy(bool taken);
    void move(const QList<int> &photos, int to);
    void newAlbum(Side side, const QStringList &files, const QString &folder = {}, const QString &title = {});
    void addTo(const Place &album, const QStringList &files, const QStringList &folders = {}, int index = -1);
    void renameAlbum(const Place &album);
    void deleteAlbum(const Place &album);
    void dropOn(const Place &to, Side from, const QStringList &files, const QStringList &folders);
    void placeMenu(const Place &place, const QPoint &at);

    // Files of the own library.
    void newFolder(const QString &in);
    void renameFolder(const QString &folder);
    void renameFiles(const QStringList &files);
    void moveInto(const QString &folder, const QStringList &files, const QStringList &folders);
    void trash(const QStringList &files, const QStringList &folders);
    /// At the end of a job with files. `undo`: it can be taken back.
    void filesChanged(KJob *job, const QString &done, bool undo);
    /// Look at the library now, not only when it is quiet.
    void rescan(Side side);
    void setHereOnly(const QString &folder, bool on);
    void showInFiles(const QStringList &files);
    /// Put the photos and folders meant on the clipboard, for other programs.
    void copyOut();
    /// What the player calls photos and folders of the own library; empty, and
    /// it is said why: they are not all there.
    std::optional<std::pair<QStringList, QStringList>> onPlayer(const QStringList &files, const QStringList &folders);

    // The TV, the player, cards.
    /// What is to be on the TV.
    struct Wish {
        Place place;
        /// From this photo on; by its file in a folder, as the TV counts the
        /// photos of the folders in it, too.
        int index = 0;
        QString file;
        std::optional<bool> shuffle;
    };
    Wish wish(const Place &place, int index = 0, std::optional<bool> shuffle = {}) const;
    void showOnTv(const Wish &wish, bool force = false);
    /// Of the own library: once its photos are on the player.
    void showCopy();
    void showHere(const Place &place, const QString &file = {});
    void pair();
    void setUp();
    void explain();
    /// Photos from a phone in the same network.
    void fromPhone();
    /// Whether photos of a phone that wait on the player are the user's.
    void updateSenders();
    void updateBoth();
    /// The tutorials beside the photos; `id`: right one of them.
    void teach(const QString &id = {});
    /// Show where something is, for a tutorial: a part of the sidebar (see
    /// Sidebar::rectOf()), `photos`, `status`, `menu`, or an action of the
    /// toolbar (`action:slideshow`).
    void pointAt(const QString &what);
    /// With an own library or without one: what to show first.
    void begin();
    void settings();
    void openCard(const QString &udi);
    void cardMenu(const QString &udi, const QPoint &at);
    void copyFrom(const QStringList &paths, const QString &name);

    Player *m_player;
    Own *m_own;
    Cards *m_cards;
    Thumbs *m_thumbs;
    PhotoModel *m_model;
    Sidebar *m_sidebar;
    PhotoView *m_view;
    PhotoPage *m_page;
    QStackedWidget *m_pages;
    Tutorials *m_tutorials;
    Pointer *m_pointer;
    QWidget *m_copyStatus;
    QPointer<PhoneDialog> m_phone;
    /// Photos on their way to the clipboard.
    QPointer<Outgoing> m_outgoing;
    QLabel *m_status;
    QSlider *m_zoom;

    KMessageWidget *m_connection;
    KMessageWidget *m_question;
    /// Whose photos those of a phone are.
    KMessageWidget *m_whose;
    /// Of which album there are two versions now.
    KMessageWidget *m_both;
    /// The one asked about.
    QString m_sender;
    KMessageWidget *m_fresh;
    KMessageWidget *m_hint;
    KMessageWidget *m_message;
    QTimer m_messageOver;
    QTimer m_scanOver;

    KActionMenu *m_addTo;
    QAction *m_new;
    QAction *m_copy;
    QAction *m_fromPhone;
    QAction *m_remove;
    QAction *m_undo;
    QAction *m_copyOut;
    QAction *m_open;
    QAction *m_back;
    QAction *m_left;
    QAction *m_right;
    QAction *m_crop;
    QAction *m_caption;
    QAction *m_show;
    QAction *m_showShuffled;
    QAction *m_showFrom;
    QAction *m_slideshow;
    QAction *m_folderOf;
    QAction *m_newFolder;
    QAction *m_inFiles;
    QAction *m_rename;
    QAction *m_delete;
    QAction *m_byDate;
    QAction *m_byName;
    QAction *m_rescan;

    /// It is known what there is, and the first of it was shown.
    bool m_begun = false;
    /// The photo service cannot be started.
    bool m_alone = false;
    Place m_place;
    /// The answer waited for; one to an earlier question is not used.
    int m_asked = 0;
    QTimer m_reloadSoon;
    /// The photo shown large.
    int m_photo = -1;
    QString m_photoFile;
    /// To be shown once its album is there.
    QString m_wantedPhoto;
    struct Change {
        Does does;
        bool more;
    };
    QQueue<Change> m_changes;
    bool m_changing = false;
    /// What takes the last change back, and the album it was made in.
    QList<Does> m_undos;
    Place m_undoIn;
    QList<QPointer<ImportDialog>> m_imports;
    /// To be shown on the TV as soon as it is on the player.
    std::optional<Wish> m_waiting;
    /// To be copied as soon as it is known where to.
    QStringList m_toCopy;
};
