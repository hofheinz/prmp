// The first steps: how it all works, where the library is, and the player.

#pragma once

#include <KAssistantDialog>

#include <QTreeWidget>

class KPageWidgetItem;
class KUrlRequester;
class Own;
class Player;
class QCheckBox;
class QLabel;
class QLineEdit;
class QPushButton;

/// The folders of a library with a tick each: those without it stay on this
/// computer, with all that is in them.
class FolderChoice : public QTreeWidget
{
    Q_OBJECT

public:
    explicit FolderChoice(QWidget *parent = nullptr);

    /// Show the folders of the library at `root`; `hereOnly` have no tick.
    void show(const QString &root, const QStringList &hereOnly);
    /// Those without a tick, also such as are not there.
    QStringList hereOnly() const
    {
        return m_hereOnly;
    }

private:
    void fill(QTreeWidgetItem *parent);
    void mark(QTreeWidgetItem *parent, bool copied);

    QString m_root;
    QStringList m_hereOnly;
};

class SetupDialog : public KAssistantDialog
{
    Q_OBJECT

public:
    SetupDialog(Own *own, Player *player, QWidget *parent);

    void accept() override;

private:
    KPageWidgetItem *page(const QString &title, const QString &icon, const QList<QWidget *> &content);
    void changed();
    void showFolders();
    void showPlayer();
    void save(const std::function<void()> &then);

    Own *m_own;
    Player *m_player;
    KPageWidgetItem *m_library;
    KUrlRequester *m_folder;
    QLabel *m_there;
    QLineEdit *m_name;
    QLabel *m_problem;
    QLabel *m_paired;
    QPushButton *m_pair;
    QCheckBox *m_copying;
    QLabel *m_which;
    FolderChoice *m_folders;
    /// The library `m_folders` shows.
    QString m_shown;
};
