// Copying the photos of a memory card or a folder into the library, and into
// an album.

#pragma once

#include "cardfiles.h"

#include <QAbstractListModel>
#include <QDialog>
#include <QHash>
#include <QPixmap>
#include <QPointer>

#include <atomic>
#include <memory>

class Cards;
class CopyJob;
class KFileItem;
class KJob;
class KMessageWidget;
class Own;
class Player;
class QCheckBox;
class QComboBox;
class QLabel;
class QLineEdit;
class QListView;
class QProgressBar;
class QPushButton;
class QStackedWidget;

/// The photos of a card, those that are new first of all.
class CardModel : public QAbstractListModel
{
    Q_OBJECT

public:
    using QAbstractListModel::QAbstractListModel;

    void set(const QList<CardFile> &files);
    /// Leave out those that are in the library.
    void setOnlyNew(bool on);
    const CardFile &file(const QModelIndex &i) const
    {
        return m_files[m_rows[i.row()]];
    }
    /// All of them, films and raw files, too.
    const QList<CardFile> &files() const
    {
        return m_files;
    }

    int rowCount(const QModelIndex &parent = {}) const override;
    QVariant data(const QModelIndex &i, int role) const override;

private:
    void previews();

    QList<CardFile> m_files;
    QList<int> m_rows;
    bool m_onlyNew = true;
    mutable QHash<QString, QPixmap> m_pictures;
    /// Asked for by the view, the latest at the end.
    mutable QStringList m_wanted;
    QPointer<KJob> m_job;
};

class ImportDialog : public QDialog
{
    Q_OBJECT

public:
    /// `player`: whose library they go into, the player's or the user's own.
    /// `name`: of the card or folder, for a person.
    ImportDialog(Player *player, const Own *own, Cards *cards, const QStringList &paths, const QString &name, QWidget *parent);
    ~ImportDialog() override;

    /// While files are being copied, it only hides: they go on, and it comes
    /// back at the end.
    void reject() override;
    bool copying() const;

Q_SIGNALS:
    /// An album or a folder is to be opened.
    void albumWanted(const QString &id);
    void folderWanted(const QString &path);
    /// Files are in the library.
    void copied();

protected:
    void closeEvent(QCloseEvent *e) override;

private:
    void read();
    void ask();
    void fill();
    void update();
    void copy();
    void finished(KJob *job);
    void intoAlbum(const QStringList &photos);
    void ended(const QString &text, bool good);
    void eject();
    QList<CardFile> files() const;

    Player *m_player;
    const Own *m_own;
    Cards *m_cards;
    QStringList m_paths;
    QString m_name;
    /// The card, if it is one that can be taken out.
    QString m_card;
    std::shared_ptr<std::atomic_bool> m_stop = std::make_shared<std::atomic_bool>(false);
    QList<CardFile> m_read;
    bool m_reading = true;
    bool m_asked = false;
    /// What is there is known.
    bool m_ready = false;
    QPointer<CopyJob> m_job;
    QString m_album;
    QString m_folder;

    QLabel *m_summary;
    KMessageWidget *m_message;
    QStackedWidget *m_pages;
    QLabel *m_wait;
    CardModel *m_model;
    QListView *m_view;
    QWidget *m_options;
    QCheckBox *m_onlyNew;
    QComboBox *m_where;
    QLineEdit *m_folderName;
    QComboBox *m_albums;
    QLineEdit *m_albumName;
    QCheckBox *m_others;
    QWidget *m_progress;
    QLabel *m_progressText;
    QProgressBar *m_bar;
    QPushButton *m_go;
    QPushButton *m_open;
    QPushButton *m_eject;
    QPushButton *m_close;
};
