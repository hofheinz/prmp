#include "importdialog.h"

#include "cards.h"
#include "copyjob.h"
#include "own.h"
#include "player.h"
#include "settings.h"

#include <KFileItem>
#include <KFormat>
#include <KIO/PreviewJob>
#include <KLocalizedString>
#include <KMessageWidget>
#include <KUiServerV2JobTracker>

#include <QCheckBox>
#include <QCloseEvent>
#include <QComboBox>
#include <QFormLayout>
#include <QJsonArray>
#include <QLabel>
#include <QLineEdit>
#include <QListView>
#include <QPainter>
#include <QProgressBar>
#include <QPushButton>
#include <QStackedWidget>
#include <QStyledItemDelegate>
#include <QVBoxLayout>
#include <QtConcurrentRun>

using namespace Qt::StringLiterals;

namespace
{
constexpr int Picture = 150;
constexpr int Margin = 8;
/// Previews made by one job: those asked for meanwhile come after it.
constexpr int AtOnce = 12;

QString sizeText(qint64 bytes)
{
    return KFormat().formatByteSize(bytes, 1, KFormat::MetricBinaryDialect);
}

/// A tile with a tick for whether it is copied.
class CardTiles : public QStyledItemDelegate
{
public:
    CardTiles(CardModel *model, QListView *view)
        : QStyledItemDelegate(view)
        , m_model(model)
        , m_view(view)
    {
    }

    QSize sizeHint(const QStyleOptionViewItem &, const QModelIndex &) const override
    {
        return m_view->gridSize();
    }

    void paint(QPainter *p, const QStyleOptionViewItem &option, const QModelIndex &i) const override
    {
        QStyleOptionViewItem o(option);
        o.rect = o.rect.adjusted(2, 2, -2, -2);
        const auto *style = m_view->style();
        // What is ticked says it: with most of them ticked, their background
        // would be all one sees.
        const bool ticked = o.state & QStyle::State_Selected;
        o.state &= ~QStyle::State_Selected;
        style->drawPrimitive(QStyle::PE_PanelItemViewItem, &o, p, m_view);
        const auto &f = m_model->file(i);
        const int line = o.fontMetrics.height();
        const QRect in = o.rect.adjusted(Margin, Margin, -Margin, -Margin);
        const QRect picture = in.adjusted(0, 0, 0, -line - 4);
        p->save();
        p->setRenderHints(QPainter::Antialiasing | QPainter::SmoothPixmapTransform);
        const bool there = f.known == CardFile::There;
        QRect at = picture;
        const auto pix = i.data(Qt::DecorationRole).value<QPixmap>();
        if (!pix.isNull()) {
            at = QRect({}, QSizeF(pix.size()).scaled(picture.size(), Qt::KeepAspectRatio).toSize());
            at.moveCenter(picture.center());
            p->setOpacity(there ? 0.45 : 1);
            p->drawPixmap(at, pix);
            p->setOpacity(1);
        } else {
            QRect icon(0, 0, 48, 48);
            icon.moveCenter(picture.center());
            QIcon::fromTheme(u"image-x-generic"_s).paint(p, icon);
        }
        QStyleOptionButton tick;
        tick.palette = o.palette;
        tick.state = QStyle::State_Enabled | (ticked ? QStyle::State_On : QStyle::State_Off);
        const int t = style->pixelMetric(QStyle::PM_IndicatorWidth) + 4;
        tick.rect = QRect(in.left(), in.top(), t, t);
        style->drawPrimitive(QStyle::PE_IndicatorCheckBox, &tick, p, m_view);
        QColor c = o.palette.color(QPalette::Text);
        c.setAlphaF(there ? 0.6 : 0.9);
        p->setPen(c);
        p->setFont(o.font);
        const auto write = [&](int y, const QString &text) {
            p->drawText(QRect(in.left(), y, in.width(), line), Qt::AlignCenter, o.fontMetrics.elidedText(text, Qt::ElideMiddle, in.width()));
        };
        const QString text = there ? i18nc("@info a photo of a memory card", "In the library") : f.known == CardFile::Gone ? i18nc("@info a photo of a memory card", "Was in the library") : f.name();
        write(picture.bottom() + 5, text);
        // Without a preview, only its name says which one it is.
        if (pix.isNull() && text != f.name()) {
            write(picture.bottom() - line, f.name());
        }
        p->restore();
    }

private:
    CardModel *m_model;
    QListView *m_view;
};

/// The tiles fill its width.
class CardView : public QListView
{
public:
    CardView()
    {
        setFlow(LeftToRight);
        setWrapping(true);
        setResizeMode(Adjust);
        setUniformItemSizes(true);
        setVerticalScrollMode(ScrollPerPixel);
        setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
        setVerticalScrollBarPolicy(Qt::ScrollBarAlwaysOn);
        // Each click ticks one or takes its tick away; dragging does so with
        // several.
        setSelectionMode(MultiSelection);
        setSelectionRectVisible(true);
    }

protected:
    void resizeEvent(QResizeEvent *e) override
    {
        const int least = Picture + 2 * Margin + 4;
        const int width = viewport()->width() - 1;
        setGridSize({width / std::max(width / least, 1), least + fontMetrics().height() + 4});
        QListView::resizeEvent(e);
    }
};
}

// ---- the photos ----

void CardModel::set(const QList<CardFile> &files)
{
    m_files = files;
    setOnlyNew(m_onlyNew);
}

void CardModel::setOnlyNew(bool on)
{
    beginResetModel();
    m_onlyNew = on;
    m_rows.clear();
    for (int n = 0; n < m_files.size(); ++n) {
        if (m_files[n].photo && !(on && m_files[n].known == CardFile::There)) {
            m_rows.append(n);
        }
    }
    endResetModel();
}

int CardModel::rowCount(const QModelIndex &parent) const
{
    return parent.isValid() ? 0 : m_rows.size();
}

QVariant CardModel::data(const QModelIndex &i, int role) const
{
    if (!i.isValid()) {
        return {};
    }
    const auto &f = file(i);
    switch (role) {
    case Qt::DisplayRole:
        return f.name();
    case Qt::ToolTipRole:
        return QString(f.name() + u'\n' + dateText(f.taken) + u'\n' + sizeText(f.bytes));
    case Qt::DecorationRole: {
        const auto p = m_pictures.constFind(f.path);
        if (p != m_pictures.cend()) {
            return *p;
        }
        m_wanted.removeOne(f.path);
        m_wanted.append(f.path);
        QMetaObject::invokeMethod(const_cast<CardModel *>(this), &CardModel::previews, Qt::QueuedConnection);
        return {};
    }
    default:
        return {};
    }
}

void CardModel::previews()
{
    if (m_job || m_wanted.isEmpty()) {
        return;
    }
    KFileItemList items;
    while (!m_wanted.isEmpty() && items.size() < AtOnce) {
        const auto path = m_wanted.takeLast();
        // Asked for once; what has none keeps the icon.
        m_pictures.insert(path, {});
        items.append(KFileItem(QUrl::fromLocalFile(path)));
    }
    // What is no longer seen is asked for again when it is.
    if (m_wanted.size() > 100) {
        m_wanted = m_wanted.last(100);
    }
    auto *job = KIO::filePreview(items, QSize(Picture, Picture) * 2);
    job->setScaleType(KIO::PreviewJob::ScaledAndCached);
    m_job = job;
    connect(job, &KIO::PreviewJob::generated, this, [this](const KFileItem &item, const QImage &p) {
        m_pictures.insert(item.localPath(), QPixmap::fromImage(p));
        if (!m_rows.isEmpty()) {
            Q_EMIT dataChanged(index(0), index(m_rows.size() - 1), {Qt::DecorationRole});
        }
    });
    connect(job, &KJob::finished, this, [this] {
        m_job = nullptr;
        previews();
    });
}

// ---- the dialog ----

ImportDialog::ImportDialog(Player *player, const Own *own, Cards *cards, const QStringList &paths, const QString &name, QWidget *parent)
    : QDialog(parent)
    , m_player(player)
    , m_own(own)
    , m_cards(cards)
    , m_paths(paths)
    , m_name(name)
    , m_card(paths.isEmpty() ? QString() : Cards::cardOf(paths.first()))
    , m_model(new CardModel(this))
{
    setWindowTitle(i18nc("@title:window", "Copy photos into the library"));
    setAttribute(Qt::WA_DeleteOnClose);
    resize(860, 700);
    auto *all = new QVBoxLayout(this);
    const bool mine = player->side() == Side::Own;

    // What happens here, for whoever does it for the first time.
    auto *about = new QLabel(mine ? i18nc("@info %1: a folder", "The photos ticked are copied into your library on this computer (%1). Nothing on the card or in the folder they come from is changed or deleted. The player at home then gets them from here by itself.", own->path())
                                  : i18nc("@info", "The photos ticked are copied into the library of the player. Nothing on the card or in the folder they come from is changed or deleted."));
    about->setTextFormat(Qt::PlainText);
    about->setWordWrap(true);
    about->setForegroundRole(QPalette::PlaceholderText);
    all->addWidget(about);

    m_summary = new QLabel;
    m_summary->setTextFormat(Qt::PlainText);
    m_onlyNew = new QCheckBox(i18nc("@option:check", "Hide those in the library"));
    m_onlyNew->setChecked(true);
    auto *top = new QHBoxLayout;
    top->addWidget(m_summary, 1);
    top->addWidget(m_onlyNew);
    all->addLayout(top);

    m_message = new KMessageWidget;
    m_message->setWordWrap(true);
    m_message->setCloseButtonVisible(false);
    m_message->hide();
    all->addWidget(m_message);

    m_view = new CardView;
    m_view->setModel(m_model);
    m_view->setItemDelegate(new CardTiles(m_model, m_view));
    m_wait = new QLabel;
    m_wait->setAlignment(Qt::AlignCenter);
    m_wait->setWordWrap(true);
    m_pages = new QStackedWidget;
    m_pages->addWidget(m_wait);
    m_pages->addWidget(m_view);
    all->addWidget(m_pages, 1);

    m_options = new QWidget;
    auto *form = new QFormLayout(m_options);
    form->setContentsMargins(0, 0, 0, 0);
    m_where = new QComboBox;
    m_where->addItem({});
    m_where->setSizeAdjustPolicy(QComboBox::AdjustToContents);
    if (!mine) {
        m_where->setToolTip(i18nc("@info:tooltip", "The usual folder can be changed in the settings."));
    }
    m_where->addItem(i18nc("@item:inlistbox a folder of the library", "This one:"));
    m_folderName = new QLineEdit;
    m_folderName->setPlaceholderText(i18nc("@info:placeholder", "Name of the folder"));
    m_folderName->hide();
    auto *where = new QHBoxLayout;
    where->addWidget(m_where);
    where->addWidget(m_folderName, 1);
    where->addStretch();
    form->addRow(i18nc("@label:listbox", "Folder in the library:"), where);
    m_albums = new QComboBox;
    m_albums->setSizeAdjustPolicy(QComboBox::AdjustToContents);
    m_albumName = new QLineEdit;
    m_albumName->setPlaceholderText(i18nc("@info:placeholder", "Name of the album"));
    m_albumName->hide();
    auto *album = new QHBoxLayout;
    album->addWidget(m_albums);
    album->addWidget(m_albumName, 1);
    album->addStretch();
    form->addRow(i18nc("@label:listbox", "Add to album:"), album);
    m_others = new QCheckBox;
    m_others->setChecked(Settings::copyOthers());
    m_others->setToolTip(i18nc("@info:tooltip", "The library keeps them beside the photos. prmp does not show them."));
    form->addRow({}, m_others);
    all->addWidget(m_options);

    m_progress = new QWidget;
    auto *progress = new QVBoxLayout(m_progress);
    progress->setContentsMargins(0, 0, 0, 0);
    m_progressText = new QLabel;
    m_bar = new QProgressBar;
    m_bar->setRange(0, 1000);
    m_bar->setTextVisible(false);
    progress->addWidget(m_progressText);
    progress->addWidget(m_bar);
    m_progress->hide();
    all->addWidget(m_progress);

    auto *buttons = new QHBoxLayout;
    m_eject = new QPushButton(QIcon::fromTheme(u"media-eject"_s), i18nc("@action:button a memory card", "Safely Remove"));
    m_eject->hide();
    m_open = new QPushButton(QIcon::fromTheme(u"document-open-folder"_s), {});
    m_open->hide();
    m_go = new QPushButton(QIcon::fromTheme(u"edit-copy"_s), {});
    m_go->setDefault(true);
    m_close = new QPushButton;
    buttons->addWidget(m_eject);
    buttons->addStretch();
    for (auto *b : {m_open, m_go, m_close}) {
        buttons->addWidget(b);
    }
    all->addLayout(buttons);

    connect(m_onlyNew, &QCheckBox::toggled, this, [this](bool on) {
        // The ticks of those that stay are kept.
        QSet<QString> ticked;
        const auto rows = m_view->selectionModel()->selectedIndexes();
        for (const auto &i : rows) {
            ticked.insert(m_model->file(i).path);
        }
        m_model->setOnlyNew(on);
        update();
        QItemSelection s;
        for (int n = 0; n < m_model->rowCount(); ++n) {
            const auto i = m_model->index(n);
            if (ticked.contains(m_model->file(i).path)) {
                s.select(i, i);
            }
        }
        m_view->selectionModel()->select(s, QItemSelectionModel::ClearAndSelect);
    });
    connect(m_view->selectionModel(), &QItemSelectionModel::selectionChanged, this, &ImportDialog::update);
    connect(m_where, &QComboBox::currentIndexChanged, this, [this](int n) {
        m_folderName->setVisible(n == 1);
        if (n == 1) {
            m_folderName->setFocus();
        }
        update();
    });
    connect(m_albums, &QComboBox::currentIndexChanged, this, [this](int n) {
        m_albumName->setVisible(n == 1);
        if (n == 1) {
            // The folder's name is a likely one.
            if (m_albumName->text().isEmpty() && m_where->currentIndex() == 1) {
                m_albumName->setText(m_folderName->text());
            }
            m_albumName->setFocus();
        }
        update();
    });
    connect(m_folderName, &QLineEdit::textChanged, this, &ImportDialog::update);
    connect(m_albumName, &QLineEdit::textChanged, this, &ImportDialog::update);
    connect(m_others, &QCheckBox::toggled, this, [this](bool on) {
        Settings::setCopyOthers(on);
        update();
    });
    connect(m_go, &QPushButton::clicked, this, &ImportDialog::copy);
    connect(m_eject, &QPushButton::clicked, this, &ImportDialog::eject);
    connect(m_close, &QPushButton::clicked, this, [this] {
        if (m_job) {
            m_job->kill(KJob::EmitResult);
        } else {
            reject();
        }
    });
    connect(m_open, &QPushButton::clicked, this, [this] {
        if (!m_album.isEmpty()) {
            Q_EMIT albumWanted(m_album);
        } else {
            Q_EMIT folderWanted(m_folder);
        }
        accept();
    });
    connect(player, &Player::stateChanged, this, &ImportDialog::ask);
    connect(player, &Player::albumsChanged, this, &ImportDialog::fill);
    fill();
    update();
    read();
}

ImportDialog::~ImportDialog()
{
    *m_stop = true;
}

void ImportDialog::reject()
{
    if (m_job) {
        hide();
        return;
    }
    QDialog::reject();
}

void ImportDialog::closeEvent(QCloseEvent *e)
{
    if (m_job) {
        hide();
        e->ignore();
        return;
    }
    QDialog::closeEvent(e);
}

bool ImportDialog::copying() const
{
    return m_job;
}

void ImportDialog::fill()
{
    const QSignalBlocker quiet(m_albums);
    const int n = std::max(m_albums->currentIndex(), 0);
    const auto id = m_albums->currentData().toString();
    m_albums->clear();
    m_albums->addItem(i18nc("@item:inlistbox no album", "None"));
    m_albums->addItem(i18nc("@item:inlistbox", "A new one:"));
    const auto &all = m_player->albums();
    if (!all.isEmpty()) {
        m_albums->insertSeparator(2);
    }
    for (const auto &a : all) {
        // (Not into those of others.)
        if (a.library.isEmpty()) {
            m_albums->addItem(a.title, a.id);
        }
    }
    const int again = id.isEmpty() ? (n < 2 ? n : 0) : m_albums->findData(id);
    m_albums->setCurrentIndex(std::max(again, 0));
}

void ImportDialog::read()
{
    m_wait->setText(i18nc("@info", "Looking for photos…"));
    QtConcurrent::run([paths = m_paths, stop = m_stop, self = QPointer(this)] {
        return CardFiles::read(paths, [&](int n) {
            if (n % 50 == 0) {
                QMetaObject::invokeMethod(qApp, [self, n] {
                    if (self) {
                        self->m_wait->setText(i18nc("@info", "Looking for photos…") + u'\n' + i18np("%1 file", "%1 files", n));
                    }
                });
            }
            return stop->load();
        });
    }).then(this, [this](const QList<CardFile> &files) {
        m_reading = false;
        m_read = files;
        if (files.isEmpty()) {
            m_wait->setText(i18nc("@info", "There are no photos, films or raw files here that the library could take."));
            update();
            return;
        }
        ask();
    });
}

/// Ask the player which of the files it has.
void ImportDialog::ask()
{
    if (m_asked || m_read.isEmpty()) {
        return;
    }
    if (m_player->state() != Player::Ready) {
        m_wait->setText(m_player->state() == Player::Connecting ? i18nc("@info", "Connecting with the library…") : i18nc("@info", "The library does not answer. The program tries again by itself."));
        return;
    }
    m_asked = true;
    m_wait->setText(i18nc("@info", "Comparing with the library…"));
    QStringList prints;
    for (const auto &f : std::as_const(m_read)) {
        if (!f.fingerprint.isEmpty()) {
            prints.append(f.fingerprint);
        }
    }
    // The player takes a thousand at a time.
    auto known = std::make_shared<QHash<QString, QString>>();
    auto left = std::make_shared<int>((prints.size() + 999) / 1000);
    for (int n = 0; n < prints.size(); n += 1000) {
        const QJsonObject body{{u"fingerprints"_s, QJsonArray::fromStringList(prints.mid(n, 1000))}};
        m_player->post(u"/photos/uploads/known"_s, body, this, [this, known, left](const Answer &a) {
            if (*left < 0) {
                return;
            }
            if (!a.ok()) {
                *left = -1;
                m_asked = false;
                m_wait->setText(a.text());
                return;
            }
            const auto all = a.json[u"known"].toArray();
            for (const auto &k : all) {
                known->insert(k[u"fingerprint"].toString(), k[u"file"].toString());
            }
            if (--*left > 0) {
                return;
            }
            for (auto &f : m_read) {
                if (const auto k = known->constFind(f.fingerprint); k != known->cend()) {
                    f.known = k->isEmpty() ? CardFile::Gone : CardFile::There;
                }
            }
            m_model->set(m_read);
            m_ready = true;
            // What never came is what one wants.
            QItemSelection s;
            for (int n = 0; n < m_model->rowCount(); ++n) {
                const auto i = m_model->index(n);
                if (m_model->file(i).known == CardFile::New) {
                    s.select(i, i);
                }
            }
            m_view->selectionModel()->select(s, QItemSelectionModel::ClearAndSelect);
            m_view->setFocus();
            update();
        });
    }
}

QList<CardFile> ImportDialog::files() const
{
    QStringList chosen;
    const auto rows = m_view->selectionModel()->selectedIndexes();
    for (const auto &i : rows) {
        chosen.append(m_model->file(i).path);
    }
    return CardFiles::toCopy(m_model->files(), chosen, m_others->isChecked());
}

void ImportDialog::update()
{
    const bool ready = m_ready;
    const bool copying = m_job;
    const auto &all = m_model->files();
    const auto is = [](CardFile::Known k) {
        return [k](const CardFile &f) {
            return f.photo && f.known == k;
        };
    };
    const int photos = std::ranges::count_if(all, &CardFile::photo);
    const int there = std::ranges::count_if(all, is(CardFile::There));
    const int fresh = std::ranges::count_if(all, is(CardFile::New));
    m_summary->setText(ready ? i18nc("@info name of a memory card: photos, new ones", "%1: %2, %3", m_name, i18np("%1 photo", "%1 photos", photos), i18np("%1 of them new", "%1 of them new", fresh)) : m_name);
    m_onlyNew->setVisible(ready && there > 0);
    if (ready) {
        m_wait->setText(photos > 0 ? i18nc("@info", "All photos are in the library.") : i18nc("@info", "There are only films and raw files here."));
        m_pages->setCurrentWidget(m_model->rowCount() > 0 ? static_cast<QWidget *>(m_view) : m_wait);
    }
    m_eject->setVisible(ready && !copying && !m_card.isEmpty());
    m_view->setEnabled(!copying);
    m_onlyNew->setEnabled(!copying);

    QList<CardFile> others;
    for (const auto &f : all) {
        if (!f.photo && f.known == CardFile::New) {
            others.append(f);
        }
    }
    m_options->setVisible(ready && !copying && m_go->isVisibleTo(this) && (m_model->rowCount() > 0 || !others.isEmpty()));
    const auto usual = Settings::copyFolder();
    m_where->setItemText(0, m_player->side() == Side::Own ? i18nc("@item:inlistbox %1: such as 2026/2026-07", "By month, such as %1", QDate::currentDate().toString(u"yyyy/yyyy-MM"_s)) :
                            Settings::copyMonthly() ? i18nc("@item:inlistbox %1 is a folder with one for each month in it", "%1, by month", usual) : usual);
    m_others->setVisible(!others.isEmpty());
    m_others->setText(i18ncp("@option:check %2: their size", "Also copy %1 film or raw file (%2)", "Also copy %1 films and raw files (%2)", others.size(), sizeText(CopyJob::bytes(others))));

    const auto files = this->files();
    const int chosen = std::ranges::count_if(files, &CardFile::photo);
    const bool named = (m_where->currentIndex() == 0 || !m_folderName->text().trimmed().isEmpty()) && (m_albums->currentIndex() != 1 || !m_albumName->text().trimmed().isEmpty());
    m_go->setText(files.isEmpty() ? i18nc("@action:button", "Copy")
                                  : chosen > 0 ? i18ncp("@action:button", "Copy %1 Photo", "Copy %1 Photos", chosen) : i18ncp("@action:button", "Copy %1 File", "Copy %1 Files", files.size()));
    m_go->setEnabled(ready && !copying && !files.isEmpty() && named);
    m_go->setToolTip(files.isEmpty() ? QString() : sizeText(CopyJob::bytes(files)));
    if (copying) {
        m_close->setText(i18nc("@action:button end the copying", "Stop"));
        m_close->setIcon(QIcon::fromTheme(u"process-stop"_s));
    } else {
        m_close->setText(i18nc("@action:button", "Close"));
        m_close->setIcon(QIcon::fromTheme(u"dialog-close"_s));
    }
}

void ImportDialog::copy()
{
    const auto files = this->files();
    if (files.isEmpty() || m_job) {
        return;
    }
    const bool usual = m_where->currentIndex() == 0;
    // The own library sorts by month itself.
    const bool mine = m_player->side() == Side::Own;
    const auto folder = !usual ? m_folderName->text().trimmed() : mine ? QString() : Settings::copyFolder();
    m_job = new CopyJob(m_player, files, folder, usual && !mine && Settings::copyMonthly(), m_name, nullptr);
    static KUiServerV2JobTracker tracker;
    tracker.registerJob(m_job);
    connect(m_job, &KJob::processedAmountChanged, this, [this](KJob *, KJob::Unit unit, qulonglong now) {
        if (unit == KJob::Bytes && m_job) {
            const auto all = m_job->totalAmount(KJob::Bytes);
            m_bar->setValue(all > 0 ? int(now * 1000 / all) : 0);
            m_progressText->setText(i18nc("@info:progress files, size", "%1 of %2 files, %3 of %4", m_job->done(), m_job->total(), sizeText(now), sizeText(all)));
        }
    });
    connect(m_job, &KJob::result, this, &ImportDialog::finished);
    m_message->animatedHide();
    m_bar->setValue(0);
    m_progress->show();
    m_job->start();
    update();
}

void ImportDialog::finished(KJob *j)
{
    auto *job = static_cast<CopyJob *>(j);
    m_job = nullptr;
    m_progress->hide();
    for (auto &f : m_read) {
        if (job->there().contains(f.path)) {
            f.known = CardFile::There;
        }
    }

    QStringList text;
    if (job->copied() > 0) {
        Q_EMIT copied();
        text.append(i18np("%1 new file is in the library.", "%1 new files are in the library.", job->copied()));
    }
    if (job->error() == KJob::KilledJobError) {
        text.append(i18nc("@info", "Stopped; the other files are only here."));
    } else if (job->error()) {
        text.append(job->errorString());
    }
    if (!job->failures().isEmpty()) {
        QStringList names;
        for (const auto &f : job->failures()) {
            if (names.size() == 8) {
                names.append(u"…"_s);
                break;
            }
            names.append(f.path.section(u'/', -1) + u": " + f.why);
        }
        text.append(i18np("%1 file could not be copied:", "%1 files could not be copied:", job->failures().size()) + u'\n' + names.join(u'\n'));
    }
    // What stays only here is said, so that nobody formats the card too soon.
    int left = 0;
    for (const auto &f : std::as_const(m_read)) {
        left += !f.photo && f.known == CardFile::New;
    }
    if (!job->error() && job->failures().isEmpty() && left > 0) {
        text.append(i18np("%1 film or raw file was not copied.", "%1 films and raw files were not copied.", left));
    }
    const bool good = !job->error() && job->failures().isEmpty();
    if (good && m_player->side() == Side::Own && m_own->copying()) {
        text.append(m_own->copy().state == CopyState::Away ? i18nc("@info", "The player gets them by itself as soon as this computer is at home again.") : i18nc("@info", "The player gets them by itself."));
    }
    if (good && !m_card.isEmpty()) {
        text.append(i18nc("@info", "To take the card out, press “Safely Remove” first."));
    }
    const auto photos = job->photos();
    m_folder = photos.isEmpty() ? m_player->uploads() : photos.last().section(u'/', 0, -2);

    const int album = m_albums->currentIndex();
    if (album == 0 || photos.isEmpty()) {
        ended(text.join(u'\n'), good);
        return;
    }
    const auto then = [this, text, good](const Answer &a) {
        auto lines = text;
        if (a.ok()) {
            const auto it = Album::of(a.json);
            m_album = it.id;
            lines.append(i18nc("@info", "The photos are in the album “%1”.", it.title));
        } else {
            lines.append(i18nc("@info", "They could not be added to the album: %1", a.text()));
        }
        ended(lines.join(u'\n'), good && a.ok());
    };
    if (album == 1) {
        m_player->post(u"/photos/albums"_s, {{u"title"_s, m_albumName->text().trimmed()}, {u"files"_s, QJsonArray::fromStringList(photos)}}, this, then);
        return;
    }
    // Those the album has already are left out.
    const auto id = m_albums->currentData().toString();
    m_player->post(Player::albumPath(id, u"/photos"_s), {{u"files"_s, QJsonArray::fromStringList(photos)}, {u"unique"_s, true}}, this, then);
}

void ImportDialog::ended(const QString &text, bool good)
{
    m_message->setMessageType(good ? KMessageWidget::Positive : KMessageWidget::Warning);
    m_message->setText(text.toHtmlEscaped().replace(u'\n', "<br>"_L1));
    m_message->animatedShow();
    m_open->setText(m_album.isEmpty() ? i18nc("@action:button", "Open the Folder") : i18nc("@action:button", "Open the Album"));
    m_open->show();
    m_open->setDefault(good);
    (good ? m_open : m_close)->setFocus();
    m_go->setVisible(!good);
    m_model->set(m_read);
    // Whatever is left can be tried again.
    QItemSelection s;
    for (int n = 0; n < m_model->rowCount() && !good; ++n) {
        const auto i = m_model->index(n);
        if (m_model->file(i).known == CardFile::New) {
            s.select(i, i);
        }
    }
    m_view->selectionModel()->select(s, QItemSelectionModel::ClearAndSelect);
    update();
    show();
}

void ImportDialog::eject()
{
    m_eject->setEnabled(false);
    m_cards->eject(m_card, this, [this](const QString &why) {
        m_eject->setEnabled(true);
        m_message->setMessageType(why.isEmpty() ? KMessageWidget::Positive : KMessageWidget::Warning);
        m_message->setText(why.isEmpty() ? i18nc("@info", "The card can be taken out.") : why.toHtmlEscaped());
        m_message->animatedShow();
        if (why.isEmpty()) {
            m_card.clear();
            m_go->hide();
            update();
        }
    });
}
