// The main window.

#pragma once

#include "types.h"

#include <KXmlGuiWindow>

#include <QPointer>
#include <QQueue>
#include <QTimer>

#include <functional>

class Cards;
class ImportDialog;
class KActionMenu;
class KMessageWidget;
class PhotoModel;
class PhotoPage;
class PhotoView;
class Player;
class QAction;
class QLabel;
class QSlider;
class QStackedWidget;
class Sidebar;
class Thumbs;
struct Answer;

class Window : public KXmlGuiWindow
{
    Q_OBJECT

public:
    Window(Player *player, Cards *cards);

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
    void say(const QString &text, bool good = false);
    /// Say what went wrong, if something did.
    void check(const Answer &a);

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
    void removeChosen();
    void putBack(const QString &album, QList<std::pair<int, Photo>> photos, const Then &done);
    void sortBy(bool taken);
    void move(const QList<int> &photos, int to);
    void newAlbum(const QStringList &files, const QString &folder = {}, const QString &title = {});
    void addTo(const QString &album, const QStringList &files, const QStringList &folders = {}, int index = -1);
    void renameAlbum(const QString &id);
    void deleteAlbum(const QString &id);
    void placeMenu(const Place &place, const QPoint &at);

    // The TV, the player, cards.
    void showOnTv(const Place &place, int index, std::optional<bool> shuffle = {}, bool force = false);
    void pair();
    void settings();
    void openCard(const QString &udi);
    void cardMenu(const QString &udi, const QPoint &at);
    void copyFrom(const QStringList &paths, const QString &name);

    Player *m_player;
    Cards *m_cards;
    Thumbs *m_thumbs;
    PhotoModel *m_model;
    Sidebar *m_sidebar;
    PhotoView *m_view;
    PhotoPage *m_page;
    QStackedWidget *m_pages;
    QLabel *m_status;
    QSlider *m_zoom;

    KMessageWidget *m_connection;
    KMessageWidget *m_fresh;
    KMessageWidget *m_hint;
    KMessageWidget *m_message;
    QTimer m_messageOver;
    QTimer m_scanOver;

    KActionMenu *m_addTo;
    QAction *m_new;
    QAction *m_copy;
    QAction *m_remove;
    QAction *m_undo;
    QAction *m_open;
    QAction *m_back;
    QAction *m_left;
    QAction *m_right;
    QAction *m_crop;
    QAction *m_caption;
    QAction *m_show;
    QAction *m_showShuffled;
    QAction *m_showHere;
    QAction *m_folderOf;
    QAction *m_rename;
    QAction *m_delete;
    QAction *m_byDate;
    QAction *m_byName;
    QAction *m_rescan;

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
};
