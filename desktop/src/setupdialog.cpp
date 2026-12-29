#include "setupdialog.h"

#include "cardfiles.h"
#include "files.h"
#include "own.h"
#include "pairdialog.h"
#include "workflow.h"

#include <KLocalizedString>
#include <KPageWidgetItem>
#include <KUrlRequester>

#include <QCheckBox>
#include <QDir>
#include <QFormLayout>
#include <QJsonArray>
#include <QLabel>
#include <QLineEdit>
#include <QPushButton>
#include <QVBoxLayout>

using namespace Qt::StringLiterals;

namespace
{
QLabel *paragraph(const QString &html = {})
{
    auto *l = new QLabel(html);
    l->setTextFormat(Qt::RichText);
    l->setWordWrap(true);
    // Beside a field as wide as it.
    auto policy = l->sizePolicy();
    policy.setHorizontalPolicy(QSizePolicy::Expanding);
    l->setSizePolicy(policy);
    return l;
}

/// The path of the folder a row stands for.
constexpr int Path = Qt::UserRole;
}

FolderChoice::FolderChoice(QWidget *parent)
    : QTreeWidget(parent)
{
    setHeaderHidden(true);
    setUniformRowHeights(true);
    setMinimumHeight(120);
    connect(this, &QTreeWidget::itemExpanded, this, [this](QTreeWidgetItem *i) {
        // Folders are looked into when someone opens them.
        if (i->childCount() == 0) {
            const QSignalBlocker quiet(this);
            fill(i);
        }
    });
    connect(this, &QTreeWidget::itemChanged, this, [this](QTreeWidgetItem *i) {
        const auto path = i->data(0, Path).toString();
        const bool copied = i->checkState(0) == Qt::Checked;
        // What is in the folder goes with it, either way.
        m_hereOnly.removeIf([&path](const QString &f) {
            return f == path || f.startsWith(path + u'/');
        });
        if (!copied) {
            m_hereOnly.append(path);
        }
        const QSignalBlocker quiet(this);
        mark(i, copied);
    });
}

void FolderChoice::show(const QString &root, const QStringList &hereOnly)
{
    const QSignalBlocker quiet(this);
    m_root = root;
    m_hereOnly = hereOnly;
    clear();
    fill(invisibleRootItem());
}

void FolderChoice::fill(QTreeWidgetItem *parent)
{
    const auto below = parent == invisibleRootItem() ? QString() : parent->data(0, Path).toString();
    const auto all = Files::allFolders(m_root, below, {});
    for (const auto &f : all) {
        auto *i = new QTreeWidgetItem(parent, {f.name});
        i->setIcon(0, QIcon::fromTheme(u"folder"_s));
        i->setData(0, Path, f.path);
        i->setCheckState(0, m_hereOnly.contains(f.path) ? Qt::Unchecked : Qt::Checked);
        if (f.folders > 0) {
            i->setChildIndicatorPolicy(QTreeWidgetItem::ShowIndicator);
        }
    }
    mark(parent, parent == invisibleRootItem() || (parent->checkState(0) == Qt::Checked && !parent->isDisabled()));
}

void FolderChoice::mark(QTreeWidgetItem *parent, bool copied)
{
    for (int n = 0; n < parent->childCount(); ++n) {
        auto *i = parent->child(n);
        const bool chosen = !m_hereOnly.contains(i->data(0, Path).toString());
        i->setDisabled(!copied);
        i->setCheckState(0, copied && chosen ? Qt::Checked : Qt::Unchecked);
        mark(i, copied && chosen);
    }
}

SetupDialog::SetupDialog(Own *own, Player *player, QWidget *parent)
    : KAssistantDialog(parent)
    , m_own(own)
    , m_player(player)
{
    setWindowTitle(i18nc("@title:window", "Your photo library"));
    // “Help” would open KDE's handbook, which has nothing about this.
    button(QDialogButtonBox::Help)->hide();

    QList<QWidget *> first{new WayOfPhotos};
    first.append(Workflow::idea());
    page(i18nc("@title", "How prmp Photos works"), u"io.github.hofheinz.prmp.photos"_s, first);

    m_folder = new KUrlRequester;
    m_folder->setMode(KFile::Directory | KFile::LocalOnly);
    m_folder->setUrl(QUrl::fromLocalFile(own->isSetUp() ? own->path() : own->suggested()));
    m_there = paragraph();
    m_name = new QLineEdit(own->name());
    m_problem = paragraph();
    m_problem->setTextFormat(Qt::PlainText);
    auto *form = new QWidget;
    auto *rows = new QFormLayout(form);
    rows->setContentsMargins(0, 8, 0, 8);
    rows->addRow(i18nc("@label:chooser", "Folder:"), m_folder);
    rows->addRow({}, m_there);
    rows->addRow(i18nc("@label:textbox", "Your name:"), m_name);
    rows->addRow({}, paragraph(i18nc("@info", "The others see your photos and albums under this name, in the app and on the player.")));
    m_library = page(i18nc("@title", "Where are your photos on this computer?"), u"folder-pictures"_s,
                     {paragraph(i18nc("@info",
                                      "Choose the folder that has your photos, or is to have them. Photos and folders in it stay as they are. prmp Photos puts new photos there and otherwise changes only what you change with it.")),
                      form,
                      m_problem});

    m_paired = paragraph();
    m_pair = new QPushButton(QIcon::fromTheme(u"network-connect"_s), i18nc("@action:button", "Pair…"));
    auto *button = new QWidget;
    auto *row = new QHBoxLayout(button);
    row->setContentsMargins(0, 0, 0, 0);
    row->addWidget(m_pair);
    row->addStretch();
    m_copying = new QCheckBox(i18nc("@option:check", "Copy my library to the player"));
    m_copying->setChecked(own->copying());
    m_which = paragraph();
    m_folders = new FolderChoice;
    page(i18nc("@title", "The player at home"), u"network-server"_s,
         {m_paired,
          button,
          m_copying,
          paragraph(i18nc("@info",
                          "With the copy, the TV and the app can show your photos while this computer is switched off or away. It also is a second place for them if this computer breaks. Everyone who is paired with the player can see it.")),
          m_which,
          m_folders,
          paragraph(i18nc("@info", "You can also pair later, in the settings. Until then you can copy, sort and show photos on this computer."))});

    auto last = Workflow::daily();
    last.append(paragraph(i18nc("@info", "All this is also in the menu: “How prmp Photos Works”. The tutorials, which open beside your photos now, show it step by step.")));
    page(i18nc("@title", "What to do with new photos"), u"camera-photo"_s, last);

    connect(m_folder, &KUrlRequester::textChanged, this, &SetupDialog::changed);
    connect(m_name, &QLineEdit::textChanged, this, &SetupDialog::changed);
    connect(player, &Player::stateChanged, this, &SetupDialog::showPlayer);
    connect(m_copying, &QCheckBox::toggled, m_folders, &QWidget::setEnabled);
    connect(this, &KPageDialog::currentPageChanged, this, &SetupDialog::showFolders);
    connect(m_pair, &QPushButton::clicked, this, [this] {
        PairDialog d(this);
        if (d.exec() == QDialog::Accepted) {
            m_player->start(Settings::pairing());
            m_own->handOver();
        }
    });
    changed();
    showPlayer();
    resize(760, 640);
}

KPageWidgetItem *SetupDialog::page(const QString &title, const QString &icon, const QList<QWidget *> &content)
{
    auto *w = new QWidget;
    auto *all = new QVBoxLayout(w);
    for (auto *c : content) {
        all->addWidget(c);
    }
    all->addStretch();
    auto *p = addPage(w, title);
    p->setIcon(QIcon::fromTheme(icon));
    return p;
}

void SetupDialog::changed()
{
    const QDir dir(m_folder->url().toLocalFile());
    const auto path = dir.path();
    QString text;
    if (!m_folder->url().isLocalFile() || path == QDir::homePath() || path == u"/") {
        text = i18nc("@info", "Choose a folder for photos, not all of your files.");
    } else if (!dir.exists()) {
        text = i18nc("@info", "The folder is made.");
    } else {
        // Only a first look: not into every folder of a large library.
        const auto photo = [](const QDir &d) {
            const auto files = d.entryList(QDir::Files);
            return std::ranges::any_of(files, &CardFiles::isPhoto);
        };
        const auto folders = dir.entryList(QDir::Dirs | QDir::NoDotAndDotDot);
        const bool some = photo(dir) || !folders.isEmpty();
        text = some ? i18nc("@info", "What is in this folder becomes your library.") : i18nc("@info", "This folder is empty: a new library.");
    }
    m_there->setText(text);
    m_problem->clear();
    const bool good = m_folder->url().isLocalFile() && path != QDir::homePath() && path != u"/" && Files::isName(m_name->text());
    setValid(m_library, good);
}

void SetupDialog::showFolders()
{
    const auto path = QDir(m_folder->url().toLocalFile()).path();
    if (path == m_shown) {
        return;
    }
    m_shown = path;
    m_folders->show(path, m_own->allHereOnly());
    const bool some = m_folders->topLevelItemCount() > 0;
    m_folders->setVisible(some);
    m_which->setText(some ? i18nc("@info", "<b>These folders are copied.</b> Take the tick from those that are to stay on this computer. You can change that at any time: right click on a folder, “Only on This Computer”.")
                          : i18nc("@info", "Folders that are to stay on this computer you can mark later: right click, “Only on This Computer”."));
}

void SetupDialog::showPlayer()
{
    const bool paired = m_player->pairing().valid() && m_player->state() != Player::Rejected;
    m_paired->setText(paired ? i18nc("@info %1: name or address of the player", "This computer is paired with the player %1.", u"<b>"_s + (m_player->name().isEmpty() ? m_player->pairing().host : m_player->name()).toHtmlEscaped() + u"</b>"_s)
                             : i18nc("@info", "This computer is not paired with the player yet. For that you need to be at home and a code from the player: “prmpctl pair” there shows one."));
    m_pair->setVisible(!paired);
    m_copying->setEnabled(true);
}

void SetupDialog::save(const std::function<void()> &then)
{
    setEnabled(false);
    showFolders();
    QJsonObject change{{u"name"_s, m_name->text().trimmed()},
                       {u"copying"_s, m_copying->isChecked()},
                       {u"here_only"_s, QJsonArray::fromStringList(m_folders->hereOnly())}};
    if (const auto path = m_folder->url().toLocalFile(); QDir(path).path() != m_own->path()) {
        change[u"path"] = QDir(path).path();
    }
    m_own->set(change, this, [this, then](const Answer &a) {
        setEnabled(true);
        if (a.ok()) {
            then();
        } else {
            setCurrentPage(m_library);
            m_problem->setText(a.text());
        }
    });
}

void SetupDialog::accept()
{
    save([this] {
        KAssistantDialog::accept();
    });
}
